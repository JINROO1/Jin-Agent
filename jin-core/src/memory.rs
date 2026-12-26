//! Persistent Memory Bank supporting `retain`, `recall`, `reflect`, `memory_edit`,
//! and `learn` with real async HTTP CASS backend support plus atomic local JSON fallback.

use crate::error::CoreError;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;
use uuid::Uuid;

/// Environment variable supplying an optional Bearer token for remote CASS endpoints.
pub const CASS_API_KEY_ENV: &str = "CASS_API_KEY";

/// Category of stored memory item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MemoryKind {
    /// Stored fact.
    Fact,
    /// Learned lesson/preference.
    Lesson,
    /// Synthesized reflection.
    Reflection,
}

/// Single entry inside the Memory Bank.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryEntry {
    /// Unique identifier.
    pub id: Uuid,
    /// Entry category.
    pub kind: MemoryKind,
    /// Content body.
    pub content: String,
    /// Search tags.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Importance (1..=10).
    pub importance: u8,
    /// Created timestamp.
    pub created_at: DateTime<Utc>,
    /// Updated timestamp.
    pub updated_at: DateTime<Utc>,
}

/// Memory Bank backed by an atomic local JSON file and optional remote HTTP CASS service.
#[derive(Debug, Clone)]
pub struct MemoryBank {
    store_path: PathBuf,
    cass_endpoint: Option<String>,
    cass_api_key: Option<String>,
    http: reqwest::Client,
}

impl MemoryBank {
    /// Creates a Memory Bank persisted at `<dir>/memories.json`.
    pub fn new(dir: impl Into<PathBuf>, cass_endpoint: Option<String>) -> Self {
        let cass_api_key = std::env::var(CASS_API_KEY_ENV)
            .ok()
            .filter(|s| !s.trim().is_empty());
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .build()
            .unwrap_or_default();
        Self {
            store_path: dir.into().join("memories.json"),
            cass_endpoint: cass_endpoint.map(|s| s.trim_end_matches('/').to_string()),
            cass_api_key,
            http,
        }
    }

    /// Overrides the optional Bearer token used for remote CASS requests.
    pub fn with_api_key(mut self, token: Option<String>) -> Self {
        self.cass_api_key = token.filter(|s| !s.trim().is_empty());
        self
    }

    /// Returns `"cass"` when a CASS endpoint is configured, else `"local"`.
    pub fn backend_name(&self) -> &str {
        if self.cass_endpoint.is_some() {
            "cass"
        } else {
            "local"
        }
    }

    fn apply_auth(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        if let Some(ref key) = self.cass_api_key {
            req.bearer_auth(key)
        } else {
            req
        }
    }

    /// Stores a new fact asynchronously (uses remote CASS HTTP API if configured).
    pub async fn retain_async(
        &self,
        content: impl Into<String>,
        tags: Vec<String>,
        importance: u8,
    ) -> Result<MemoryEntry, CoreError> {
        self.insert_async(MemoryKind::Fact, content.into(), tags, importance)
            .await
    }

    /// Stores a learned lesson asynchronously.
    pub async fn learn_async(
        &self,
        content: impl Into<String>,
        tags: Vec<String>,
        importance: u8,
    ) -> Result<MemoryEntry, CoreError> {
        self.insert_async(MemoryKind::Lesson, content.into(), tags, importance)
            .await
    }

    /// Retrieves ranked memories matching `query` asynchronously.
    pub async fn recall_async(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<MemoryEntry>, CoreError> {
        if let Some(ref base) = self.cass_endpoint {
            let url = format!("{base}/memories/search");
            let req = self
                .apply_auth(self.http.get(&url))
                .query(&[("q", query), ("limit", &limit.max(1).to_string())]);
            let resp = req.send().await.map_err(|e| CoreError::Tool {
                tool: "recall".to_string(),
                message: format!("CASS HTTP request failed: {e}"),
            })?;
            let status = resp.status();
            if !status.is_success() {
                let body = resp.text().await.unwrap_or_default();
                return Err(CoreError::Tool {
                    tool: "recall".to_string(),
                    message: format!("CASS HTTP {status}: {body}"),
                });
            }
            let items: Vec<MemoryEntry> = resp.json().await.map_err(|e| CoreError::Tool {
                tool: "recall".to_string(),
                message: format!("invalid CASS search payload: {e}"),
            })?;
            return Ok(items);
        }
        self.recall(query, limit)
    }

    /// Synthesizes a reflection across matching memories asynchronously.
    pub async fn reflect_async(&self, topic: &str) -> Result<MemoryEntry, CoreError> {
        let relevant = self.recall_async(topic, 10).await?;
        let summary = if relevant.is_empty() {
            format!("Reflection on '{topic}': no prior memories matched.")
        } else {
            let bullets: Vec<String> = relevant
                .iter()
                .map(|m| format!("- ({:?}) {}", m.kind, m.content))
                .collect();
            format!(
                "Reflection on '{topic}' synthesizing {} memories:\n{}",
                relevant.len(),
                bullets.join("\n")
            )
        };
        self.insert_async(
            MemoryKind::Reflection,
            summary,
            vec!["reflection".to_string(), topic.to_string()],
            7,
        )
        .await
    }

    /// Updates or deletes a memory entry asynchronously.
    pub async fn edit_async(
        &self,
        id: Uuid,
        new_content: Option<String>,
        new_tags: Option<Vec<String>>,
        delete: bool,
    ) -> Result<Option<MemoryEntry>, CoreError> {
        if let Some(ref base) = self.cass_endpoint {
            let url = format!("{base}/memories/{id}");
            if delete {
                let resp = self
                    .apply_auth(self.http.delete(&url))
                    .send()
                    .await
                    .map_err(|e| CoreError::Tool {
                        tool: "memory_edit".to_string(),
                        message: format!("CASS DELETE failed: {e}"),
                    })?;
                if !resp.status().is_success() {
                    let status = resp.status();
                    let body = resp.text().await.unwrap_or_default();
                    return Err(CoreError::Tool {
                        tool: "memory_edit".to_string(),
                        message: format!("CASS DELETE {status}: {body}"),
                    });
                }
                return Ok(None);
            }
            let payload = serde_json::json!({
                "content": new_content,
                "tags": new_tags,
            });
            let resp = self
                .apply_auth(self.http.patch(&url).json(&payload))
                .send()
                .await
                .map_err(|e| CoreError::Tool {
                    tool: "memory_edit".to_string(),
                    message: format!("CASS PATCH failed: {e}"),
                })?;
            if !resp.status().is_success() {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                return Err(CoreError::Tool {
                    tool: "memory_edit".to_string(),
                    message: format!("CASS PATCH {status}: {body}"),
                });
            }
            let updated: MemoryEntry = resp.json().await.map_err(|e| CoreError::Tool {
                tool: "memory_edit".to_string(),
                message: format!("invalid CASS PATCH response: {e}"),
            })?;
            return Ok(Some(updated));
        }
        self.edit(id, new_content, new_tags, delete)
    }

    async fn insert_async(
        &self,
        kind: MemoryKind,
        content: String,
        tags: Vec<String>,
        importance: u8,
    ) -> Result<MemoryEntry, CoreError> {
        let now = Utc::now();
        let entry = MemoryEntry {
            id: Uuid::new_v4(),
            kind,
            content,
            tags,
            importance: importance.clamp(1, 10),
            created_at: now,
            updated_at: now,
        };
        if let Some(ref base) = self.cass_endpoint {
            let url = format!("{base}/memories");
            let resp = self
                .apply_auth(self.http.post(&url).json(&entry))
                .send()
                .await
                .map_err(|e| CoreError::Tool {
                    tool: "retain".to_string(),
                    message: format!("CASS POST failed: {e}"),
                })?;
            if !resp.status().is_success() {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                return Err(CoreError::Tool {
                    tool: "retain".to_string(),
                    message: format!("CASS POST {status}: {body}"),
                });
            }
            let saved: MemoryEntry = resp.json().await.unwrap_or(entry);
            return Ok(saved);
        }
        let mut entries = self.load_all()?;
        entries.push(entry.clone());
        self.save_all(&entries)?;
        Ok(entry)
    }

    /// Stores a new fact in the local JSON store.
    pub fn retain(
        &self,
        content: impl Into<String>,
        tags: Vec<String>,
        importance: u8,
    ) -> Result<MemoryEntry, CoreError> {
        self.insert(MemoryKind::Fact, content.into(), tags, importance)
    }

    /// Stores a learned lesson in the local JSON store.
    pub fn learn(
        &self,
        content: impl Into<String>,
        tags: Vec<String>,
        importance: u8,
    ) -> Result<MemoryEntry, CoreError> {
        self.insert(MemoryKind::Lesson, content.into(), tags, importance)
    }

    /// Retrieves ranked memories matching `query` from the local JSON store.
    pub fn recall(&self, query: &str, limit: usize) -> Result<Vec<MemoryEntry>, CoreError> {
        let entries = self.load_all()?;
        let terms: Vec<String> = query
            .to_ascii_lowercase()
            .split_whitespace()
            .map(str::to_string)
            .collect();
        if terms.is_empty() {
            return Ok(entries.into_iter().take(limit.max(1)).collect());
        }
        let mut scored: Vec<(usize, MemoryEntry)> = entries
            .into_iter()
            .filter_map(|e| {
                let hay = format!(
                    "{} {}",
                    e.content.to_ascii_lowercase(),
                    e.tags.join(" ").to_ascii_lowercase()
                );
                let hits = terms.iter().filter(|t| hay.contains(t.as_str())).count();
                if hits > 0 {
                    Some((hits * 10 + usize::from(e.importance), e))
                } else {
                    None
                }
            })
            .collect();
        scored.sort_by_key(|(s, _)| std::cmp::Reverse(*s));
        Ok(scored
            .into_iter()
            .take(limit.max(1))
            .map(|(_, e)| e)
            .collect())
    }

    /// Synthesizes a reflection across matching local memories.
    pub fn reflect(&self, topic: &str) -> Result<MemoryEntry, CoreError> {
        let relevant = self.recall(topic, 10)?;
        let summary = if relevant.is_empty() {
            format!("Reflection on '{topic}': no prior memories matched.")
        } else {
            let bullets: Vec<String> = relevant
                .iter()
                .map(|m| format!("- ({:?}) {}", m.kind, m.content))
                .collect();
            format!(
                "Reflection on '{topic}' synthesizing {} memories:\n{}",
                relevant.len(),
                bullets.join("\n")
            )
        };
        self.insert(
            MemoryKind::Reflection,
            summary,
            vec!["reflection".to_string(), topic.to_string()],
            7,
        )
    }

    /// Updates or deletes a local memory entry.
    pub fn edit(
        &self,
        id: Uuid,
        new_content: Option<String>,
        new_tags: Option<Vec<String>>,
        delete: bool,
    ) -> Result<Option<MemoryEntry>, CoreError> {
        let mut entries = self.load_all()?;
        let pos = entries
            .iter()
            .position(|e| e.id == id)
            .ok_or_else(|| CoreError::Tool {
                tool: "memory_edit".to_string(),
                message: format!("memory entry not found: {id}"),
            })?;
        if delete {
            entries.remove(pos);
            self.save_all(&entries)?;
            return Ok(None);
        }
        if let Some(c) = new_content {
            entries[pos].content = c;
        }
        if let Some(t) = new_tags {
            entries[pos].tags = t;
        }
        entries[pos].updated_at = Utc::now();
        let updated = entries[pos].clone();
        self.save_all(&entries)?;
        Ok(Some(updated))
    }

    /// Lists all entries in the local JSON store.
    pub fn load_all(&self) -> Result<Vec<MemoryEntry>, CoreError> {
        if !self.store_path.exists() {
            return Ok(Vec::new());
        }
        let raw = std::fs::read_to_string(&self.store_path)?;
        serde_json::from_str(&raw).map_err(|e| CoreError::Tool {
            tool: "memory".to_string(),
            message: format!("failed to read memory bank: {e}"),
        })
    }

    fn insert(
        &self,
        kind: MemoryKind,
        content: String,
        tags: Vec<String>,
        importance: u8,
    ) -> Result<MemoryEntry, CoreError> {
        let mut entries = self.load_all()?;
        let now = Utc::now();
        let entry = MemoryEntry {
            id: Uuid::new_v4(),
            kind,
            content,
            tags,
            importance: importance.clamp(1, 10),
            created_at: now,
            updated_at: now,
        };
        entries.push(entry.clone());
        self.save_all(&entries)?;
        Ok(entry)
    }

    fn save_all(&self, entries: &[MemoryEntry]) -> Result<(), CoreError> {
        if let Some(parent) = self.store_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let data = serde_json::to_string_pretty(entries).map_err(|e| CoreError::Tool {
            tool: "memory".to_string(),
            message: format!("failed to serialize memory bank: {e}"),
        })?;
        let tmp = self.store_path.with_extension("json.tmp");
        std::fs::write(&tmp, data)?;
        std::fs::rename(&tmp, &self.store_path)?;
        Ok(())
    }
}
