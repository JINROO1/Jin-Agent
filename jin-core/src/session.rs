//! Session model, automatic persistence organized by working directory,
//! `--continue`, `--session <id|path>`, `--no-session`, cross-directory forking,
//! transcript search with match highlights, and jump-to-latest support.

use crate::error::CoreError;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// Role of a message inside a session transcript.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// User prompt.
    User,
    /// Assistant reply.
    Assistant,
    /// Tool result payload.
    Tool,
    /// System/compaction notice.
    System,
}

/// Tool call recorded on an assistant turn.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCallRecord {
    /// Call ID.
    pub id: String,
    /// Tool name.
    pub name: String,
    /// Raw JSON arguments.
    pub arguments: String,
}

/// Single message inside a [`Session`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    /// Unique message ID.
    pub id: String,
    /// Author role.
    pub role: Role,
    /// Text body.
    pub content: String,
    /// Optional thinking block.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking: Option<String>,
    /// Tool calls attached to an assistant message.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<ToolCallRecord>,
    /// Tool name for `Role::Tool`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_name: Option<String>,
    /// Tool call ID for `Role::Tool`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    /// Tool success flag for `Role::Tool`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_success: Option<bool>,
    /// Whether replaced by compaction.
    #[serde(default)]
    pub compacted: bool,
    /// UTC timestamp.
    pub timestamp: DateTime<Utc>,
}

/// Search match returned by [`Session::search`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    /// Index in `session.messages`.
    pub message_index: usize,
    /// Message ID.
    pub message_id: String,
    /// Role.
    pub role: Role,
    /// Match start byte offset.
    pub byte_start: usize,
    /// Match end byte offset.
    pub byte_end: usize,
    /// Contextual excerpt.
    pub snippet: String,
}

/// Persistent conversation session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    /// Session UUID.
    pub id: Uuid,
    /// Display name.
    pub name: String,
    /// Working directory.
    pub workdir: PathBuf,
    /// Ordered messages.
    pub messages: Vec<Message>,
    /// Parent session ID if forked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<Uuid>,
    /// False for ephemeral (`--no-session`) sessions.
    #[serde(default = "default_true")]
    pub persist: bool,
    /// Created timestamp.
    pub created_at: DateTime<Utc>,
    /// Updated timestamp.
    pub updated_at: DateTime<Utc>,
}

fn default_true() -> bool { true }

impl Session {
    /// Creates a persistent session.
    pub fn new(name: impl Into<String>, workdir: impl Into<PathBuf>) -> Self {
        let now = Utc::now();
        Self { id: Uuid::new_v4(), name: name.into(), workdir: workdir.into(), messages: Vec::new(), parent_id: None, persist: true, created_at: now, updated_at: now }
    }
    /// Creates an ephemeral (`--no-session`) session.
    pub fn ephemeral(name: impl Into<String>, workdir: impl Into<PathBuf>) -> Self {
        let mut s = Self::new(name, workdir);
        s.persist = false;
        s
    }
    /// Forks into `target_workdir` even if original workdir no longer exists.
    pub fn fork(&self, new_name: impl Into<String>, target_workdir: impl Into<PathBuf>) -> Self {
        let now = Utc::now();
        Self { id: Uuid::new_v4(), name: new_name.into(), workdir: target_workdir.into(), messages: self.messages.clone(), parent_id: Some(self.id), persist: true, created_at: now, updated_at: now }
    }
    /// Appends a user message.
    pub fn add_user_message(&mut self, content: &str) {
        self.messages.push(Message { id: Uuid::new_v4().to_string(), role: Role::User, content: content.to_string(), thinking: None, tool_calls: Vec::new(), tool_name: None, tool_call_id: None, tool_success: None, compacted: false, timestamp: Utc::now() });
        self.updated_at = Utc::now();
    }
    /// Appends an assistant message.
    pub fn add_assistant_message(&mut self, content: &str, thinking: Option<String>, tool_calls: Vec<ToolCallRecord>) {
        self.messages.push(Message { id: Uuid::new_v4().to_string(), role: Role::Assistant, content: content.to_string(), thinking: thinking.filter(|s| !s.is_empty()), tool_calls, tool_name: None, tool_call_id: None, tool_success: None, compacted: false, timestamp: Utc::now() });
        self.updated_at = Utc::now();
    }
    /// Appends a tool result message.
    pub fn add_tool_result(&mut self, tool_call_id: &str, tool_name: &str, result: &str, success: bool) {
        self.messages.push(Message { id: Uuid::new_v4().to_string(), role: Role::Tool, content: result.to_string(), thinking: None, tool_calls: Vec::new(), tool_name: Some(tool_name.to_string()), tool_call_id: Some(tool_call_id.to_string()), tool_success: Some(success), compacted: false, timestamp: Utc::now() });
        self.updated_at = Utc::now();
    }
    /// Appends a system notice message.
    pub fn add_system_message(&mut self, content: &str) {
        self.messages.push(Message { id: Uuid::new_v4().to_string(), role: Role::System, content: content.to_string(), thinking: None, tool_calls: Vec::new(), tool_name: None, tool_call_id: None, tool_success: None, compacted: false, timestamp: Utc::now() });
        self.updated_at = Utc::now();
    }
    /// Returns messages.
    pub fn messages(&self) -> &[Message] { &self.messages }
    /// Returns workdir.
    pub fn workdir(&self) -> &Path { &self.workdir }
    /// Estimates token count (~4 chars/token).
    pub fn token_count(&self) -> usize {
        self.messages.iter().map(|m| m.content.len() / 4 + m.thinking.as_ref().map_or(0, |s| s.len() / 4) + m.tool_calls.iter().map(|c| (c.name.len() + c.arguments.len()) / 4).sum::<usize>() + 4).sum()
    }
    /// Searches transcript case-insensitively.
    pub fn search(&self, query: &str) -> Vec<SearchHit> {
        let needle = query.trim().to_ascii_lowercase();
        if needle.is_empty() { return Vec::new(); }
        let mut hits = Vec::new();
        for (idx, msg) in self.messages.iter().enumerate() {
            let hay = msg.content.to_ascii_lowercase();
            let mut offset = 0;
            while let Some(pos) = hay[offset..].find(&needle) {
                let start = offset + pos;
                let end = start + needle.len();
                let s0 = floor_char_boundary(&msg.content, start.saturating_sub(24));
                let s1 = ceil_char_boundary(&msg.content, (end + 24).min(msg.content.len()));
                hits.push(SearchHit { message_index: idx, message_id: msg.id.clone(), role: msg.role, byte_start: start, byte_end: end, snippet: msg.content[s0..s1].to_string() });
                offset = end;
            }
        }
        hits
    }
    /// Latest message index.
    pub fn latest_index(&self) -> usize { self.messages.len().saturating_sub(1) }
}

/// Manages session persistence under `<sessions_dir>/<workdir-hash>/<id>.json`.
#[derive(Debug, Clone)]
pub struct SessionManager { sessions_dir: PathBuf }

impl SessionManager {
    /// Creates a new manager storing files under `sessions_dir`.
    pub fn new(sessions_dir: impl Into<PathBuf>) -> Self { Self { sessions_dir: sessions_dir.into() } }

    /// Bucket directory for `workdir`.
    pub fn dir_for_workdir(&self, workdir: &Path) -> PathBuf {
        let mut hasher = Sha256::new();
        hasher.update(workdir.to_string_lossy().as_bytes());
        let short_hex: String = hasher.finalize().iter().take(6).map(|b| format!("{b:02x}")).collect();
        let label = workdir.file_name().map(|n| n.to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect::<String>()).unwrap_or_else(|| "root".to_string());
        self.sessions_dir.join(format!("{label}-{short_hex}"))
    }

    /// Saves atomically (no-op for ephemeral sessions).
    pub fn save(&self, session: &Session) -> Result<Option<PathBuf>, CoreError> {
        if !session.persist { return Ok(None); }
        let dir = self.dir_for_workdir(&session.workdir);
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{}.json", session.id));
        let tmp = dir.join(format!("{}.json.tmp", session.id));
        let data = serde_json::to_string_pretty(session).map_err(|e| CoreError::Session(format!("serialize failed: {e}")))?;
        std::fs::write(&tmp, data)?;
        std::fs::rename(&tmp, &path)?;
        Ok(Some(path))
    }

    /// Loads by explicit path or UUID across all workdir buckets.
    pub fn load_by_id_or_path(&self, id_or_path: &str) -> Result<Session, CoreError> {
        let candidate = Path::new(id_or_path);
        if candidate.is_file() { return Self::load_file(candidate); }
        let target_uuid = Uuid::parse_str(id_or_path).map_err(|e| CoreError::Session(format!("invalid session id or path '{id_or_path}': {e}")))?;
        let filename = format!("{target_uuid}.json");
        if !self.sessions_dir.exists() { return Err(CoreError::Session(format!("session not found: {id_or_path}"))); }
        for entry in std::fs::read_dir(&self.sessions_dir)? {
            let path = entry?.path();
            if path.is_dir() {
                let file = path.join(&filename);
                if file.is_file() { return Self::load_file(&file); }
            } else if path.file_name().is_some_and(|n| n == filename.as_str()) {
                return Self::load_file(&path);
            }
        }
        Err(CoreError::Session(format!("session not found: {id_or_path}")))
    }

    /// Loads latest session for `workdir`.
    pub fn load_latest_for_workdir(&self, workdir: &Path) -> Result<Session, CoreError> {
        let mut sessions = self.list_for_workdir(workdir)?;
        sessions.sort_by_key(|s| std::cmp::Reverse(s.updated_at));
        sessions.into_iter().next().ok_or_else(|| CoreError::Session(format!("no saved session for {}", workdir.display())))
    }

    /// Lists sessions for `workdir`.
    pub fn list_for_workdir(&self, workdir: &Path) -> Result<Vec<Session>, CoreError> {
        let dir = self.dir_for_workdir(workdir);
        if !dir.exists() { return Ok(Vec::new()); }
        Self::read_sessions_in_dir(&dir)
    }

    /// Lists all sessions across all directories.
    pub fn list_all(&self) -> Result<Vec<Session>, CoreError> {
        if !self.sessions_dir.exists() { return Ok(Vec::new()); }
        let mut all = Vec::new();
        for entry in std::fs::read_dir(&self.sessions_dir)? {
            let path = entry?.path();
            if path.is_dir() {
                all.extend(Self::read_sessions_in_dir(&path)?);
            } else if path.extension().is_some_and(|e| e == "json") {
                if let Ok(s) = Self::load_file(&path) { all.push(s); }
            }
        }
        all.sort_by_key(|s| std::cmp::Reverse(s.updated_at));
        Ok(all)
    }

    /// Forks a session (even if original dir is deleted) into `target_workdir`.
    pub fn fork_to_workdir(&self, source_id_or_path: &str, new_name: impl Into<String>, target_workdir: &Path) -> Result<Session, CoreError> {
        let source = self.load_by_id_or_path(source_id_or_path)?;
        let forked = source.fork(new_name, target_workdir);
        self.save(&forked)?;
        Ok(forked)
    }

    fn read_sessions_in_dir(dir: &Path) -> Result<Vec<Session>, CoreError> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            let path = entry?.path();
            if path.extension().is_some_and(|e| e == "json") {
                if let Ok(session) = Self::load_file(&path) { out.push(session); }
            }
        }
        out.sort_by_key(|s| std::cmp::Reverse(s.updated_at));
        Ok(out)
    }

    fn load_file(path: &Path) -> Result<Session, CoreError> {
        let data = std::fs::read_to_string(path)?;
        serde_json::from_str(&data).map_err(|e| CoreError::Session(format!("corrupt session {}: {e}", path.display())))
    }
}

fn floor_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) { idx -= 1; }
    idx
}

fn ceil_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx < s.len() && !s.is_char_boundary(idx) { idx += 1; }
    idx
}
