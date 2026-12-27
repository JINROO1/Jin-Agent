//! Atomic file writes, per-turn file checkpoints with real rollback, and
//! multi-file transactional edits that revert automatically on error.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

/// Writes `bytes` to `path` atomically using a sibling temporary file + rename.
pub fn atomic_write_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    let tmp_name = format!(".{file_name}.{}.tmp", uuid::Uuid::new_v4().simple());
    let tmp_path = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.join(tmp_name),
        _ => PathBuf::from(tmp_name),
    };
    if let Err(err) = std::fs::write(&tmp_path, bytes) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err);
    }
    if let Err(err) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err);
    }
    Ok(())
}

/// Snapshot of files touched during a single agent turn.
#[derive(Debug, Clone)]
pub struct TurnCheckpoint {
    /// Human-readable label (e.g. turn number or prompt prefix).
    pub label: String,
    /// Original file bytes (`None` if the file did not exist before the turn).
    originals: BTreeMap<PathBuf, Option<Vec<u8>>>,
}

impl TurnCheckpoint {
    /// Returns the number of tracked files in this checkpoint.
    pub fn file_count(&self) -> usize {
        self.originals.len()
    }

    /// Returns the tracked paths in deterministic order.
    pub fn paths(&self) -> Vec<PathBuf> {
        self.originals.keys().cloned().collect()
    }
}

/// Manages a bounded stack of lightweight per-turn file checkpoints for `/undo`.
#[derive(Debug, Clone)]
pub struct CheckpointManager {
    max_history: usize,
    active: Option<TurnCheckpoint>,
    history: Vec<TurnCheckpoint>,
}

impl Default for CheckpointManager {
    fn default() -> Self {
        Self::new(20)
    }
}

impl CheckpointManager {
    /// Creates a checkpoint manager keeping up to `max_history` committed turns.
    pub fn new(max_history: usize) -> Self {
        Self {
            max_history: max_history.max(1),
            active: None,
            history: Vec::new(),
        }
    }

    /// Starts recording file mutations for a new turn.
    pub fn begin_turn(&mut self, label: impl Into<String>) {
        self.active = Some(TurnCheckpoint {
            label: label.into(),
            originals: BTreeMap::new(),
        });
    }

    /// Records the pre-edit state of `path` (only captured once per turn).
    pub fn snapshot_file(&mut self, path: &Path) {
        let Some(ref mut cp) = self.active else {
            return;
        };
        let key = if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()
                .map(|cwd| cwd.join(path))
                .unwrap_or_else(|_| path.to_path_buf())
        };
        if cp.originals.contains_key(&key) {
            return;
        }
        let prior = if key.exists() {
            std::fs::read(&key).ok()
        } else {
            None
        };
        cp.originals.insert(key, prior);
    }

    /// Commits the active checkpoint if at least one file was recorded.
    pub fn commit_turn(&mut self) {
        if let Some(cp) = self.active.take() {
            if !cp.originals.is_empty() {
                self.history.push(cp);
                if self.history.len() > self.max_history {
                    let drop_n = self.history.len() - self.max_history;
                    self.history.drain(0..drop_n);
                }
            }
        }
    }

    /// Discards the active uncommitted checkpoint without modifying files.
    pub fn discard_active(&mut self) {
        self.active = None;
    }

    /// Returns the number of committed checkpoints available for rollback.
    pub fn len(&self) -> usize {
        self.history.len()
    }

    /// Returns `true` when there are no committed checkpoints.
    pub fn is_empty(&self) -> bool {
        self.history.is_empty()
    }

    /// Restores all files touched in the most recent committed turn.
    /// Returns `(label, restored_paths)` if a checkpoint existed.
    pub fn rollback_last(&mut self) -> io::Result<Option<(String, Vec<PathBuf>)>> {
        let Some(cp) = self.history.pop() else {
            return Ok(None);
        };
        let mut restored = Vec::with_capacity(cp.originals.len());
        for (path, prior) in cp.originals {
            match prior {
                Some(bytes) => {
                    atomic_write_file(&path, &bytes)?;
                }
                None => {
                    if path.exists() {
                        let _ = std::fs::remove_file(&path);
                    }
                }
            }
            restored.push(path);
        }
        Ok(Some((cp.label, restored)))
    }

    /// Returns `(label, paths)` for committed checkpoints ordered from newest to oldest.
    pub fn summaries(&self) -> Vec<(String, Vec<PathBuf>)> {
        self.history
            .iter()
            .rev()
            .map(|cp| (cp.label.clone(), cp.paths()))
            .collect()
    }

    /// Rolls back up to `count` of the most recent committed checkpoints, newest first.
    pub fn rollback_n(&mut self, count: usize) -> io::Result<Vec<(String, Vec<PathBuf>)>> {
        let mut undone = Vec::new();
        for _ in 0..count {
            match self.rollback_last()? {
                Some(entry) => undone.push(entry),
                None => break,
            }
        }
        Ok(undone)
    }
}

/// Applies multiple file writes atomically as an all-or-nothing transaction.
/// If any write fails, all previously applied files are restored.
#[derive(Debug, Default)]
pub struct FileTransaction {
    staged: Vec<(PathBuf, Vec<u8>)>,
}

impl FileTransaction {
    /// Creates an empty multi-file transaction.
    pub fn new() -> Self {
        Self::default()
    }

    /// Queues a write of `content` to `path`.
    pub fn stage_write(&mut self, path: impl Into<PathBuf>, content: impl Into<Vec<u8>>) {
        self.staged.push((path.into(), content.into()));
    }

    /// Commits all staged writes atomically, rolling back every touched file on error.
    pub fn commit(self) -> io::Result<usize> {
        let mut backups: Vec<(PathBuf, Option<Vec<u8>>)> = Vec::with_capacity(self.staged.len());
        for (path, bytes) in &self.staged {
            let prior = if path.exists() {
                match std::fs::read(path) {
                    Ok(data) => Some(data),
                    Err(e) => {
                        Self::restore_backups(&backups);
                        return Err(e);
                    }
                }
            } else {
                None
            };
            backups.push((path.clone(), prior));
            if let Err(err) = atomic_write_file(path, bytes) {
                Self::restore_backups(&backups);
                return Err(err);
            }
        }
        Ok(backups.len())
    }

    fn restore_backups(backups: &[(PathBuf, Option<Vec<u8>>)]) {
        for (path, prior) in backups.iter().rev() {
            match prior {
                Some(bytes) => {
                    let _ = atomic_write_file(path, bytes);
                }
                None => {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
    }
}
