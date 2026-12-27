//! Async subagent manager supporting isolated execution, steering, resume,
//! stop, wait, reply, sequential/parallel workflows, and parent wakeup events.

use crate::error::SubagentError;
use crate::types::{
    SubagentEvent, SubagentId, SubagentMessage, SubagentRecord, SubagentState, WorkflowMode,
    WorkflowSpec,
};
use async_trait::async_trait;
use chrono::Utc;
use futures_util::future::join_all;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, watch, Notify, RwLock};
use uuid::Uuid;

/// Execution hook injected by callers so subagents run isolated loops.
#[async_trait]
pub trait SubagentRunner: Send + Sync {
    /// Executes a subagent prompt with inherited tools and steering messages.
    async fn run(
        &self,
        id: SubagentId,
        prompt: String,
        inherited_tools: Vec<String>,
        steer_rx: watch::Receiver<Vec<SubagentMessage>>,
        mut cancel_rx: watch::Receiver<bool>,
    ) -> Result<String, String>;
}

/// Default lightweight runner used in standalone tests.
#[derive(Debug, Default)]
pub struct EchoSubagentRunner;

#[async_trait]
impl SubagentRunner for EchoSubagentRunner {
    async fn run(
        &self,
        id: SubagentId,
        prompt: String,
        inherited_tools: Vec<String>,
        _steer_rx: watch::Receiver<Vec<SubagentMessage>>,
        mut cancel_rx: watch::Receiver<bool>,
    ) -> Result<String, String> {
        tokio::select! {
            _ = cancel_rx.changed() => {
                if *cancel_rx.borrow() {
                    return Err("cancelled by parent".to_string());
                }
            }
            _ = tokio::time::sleep(Duration::from_millis(10)) => {}
        }
        Ok(format!(
            "Subagent {id} completed prompt ({} tools inherited): {prompt}",
            inherited_tools.len()
        ))
    }
}

struct RuntimeHandle {
    cancel_tx: watch::Sender<bool>,
    steer_tx: watch::Sender<Vec<SubagentMessage>>,
    done_notify: Arc<Notify>,
}

/// Thread-safe async orchestrator for background subagents.
pub struct SubagentManager {
    records: Arc<RwLock<HashMap<SubagentId, SubagentRecord>>>,
    handles: Arc<RwLock<HashMap<SubagentId, RuntimeHandle>>>,
    runner: Arc<dyn SubagentRunner>,
    wakeup_tx: Option<mpsc::Sender<SubagentEvent>>,
}

impl SubagentManager {
    /// Creates a new manager with a custom runner and optional parent wakeup channel.
    pub fn new(
        runner: Arc<dyn SubagentRunner>,
        wakeup_tx: Option<mpsc::Sender<SubagentEvent>>,
    ) -> Self {
        Self {
            records: Arc::new(RwLock::new(HashMap::new())),
            handles: Arc::new(RwLock::new(HashMap::new())),
            runner,
            wakeup_tx,
        }
    }

    /// Creates a standalone manager with the default echo runner.
    pub fn standalone() -> Self {
        Self::new(Arc::new(EchoSubagentRunner), None)
    }

    /// Spawns a new isolated background subagent task inheriting `inherited_tools`.
    pub async fn spawn(
        &self,
        name: impl Into<String>,
        prompt: impl Into<String>,
        inherited_tools: Vec<String>,
        parent_session_id: Option<Uuid>,
        workflow_id: Option<Uuid>,
    ) -> SubagentId {
        let id = Uuid::new_v4();
        let name = name.into();
        let prompt = prompt.into();
        let now = Utc::now();
        let record = SubagentRecord {
            id,
            name: name.clone(),
            prompt: prompt.clone(),
            inherited_tools: inherited_tools.clone(),
            state: SubagentState::Running,
            result: None,
            error: None,
            inbox: Vec::new(),
            created_at: now,
            updated_at: now,
            parent_session_id,
            workflow_id,
        };
        self.records.write().await.insert(id, record);
        self.launch_task(id, name, prompt, inherited_tools, Vec::new()).await;
        id
    }

    /// Lists all subagent records sorted by creation time.
    pub async fn list_all(&self) -> Vec<SubagentRecord> {
        let mut items: Vec<SubagentRecord> = self.records.read().await.values().cloned().collect();
        items.sort_by_key(|r| r.created_at);
        items
    }

    /// Returns the status record for a single subagent.
    pub async fn status(&self, id: &SubagentId) -> Result<SubagentRecord, SubagentError> {
        self.records.read().await.get(id).cloned().ok_or(SubagentError::NotFound(*id))
    }

    /// Sends steering guidance to a subagent.
    pub async fn steer(&self, id: &SubagentId, instruction: impl Into<String>) -> Result<(), SubagentError> {
        self.deliver_message(id, "steer", instruction.into()).await
    }

    /// Sends a direct reply message to a subagent.
    pub async fn reply(&self, id: &SubagentId, content: impl Into<String>) -> Result<(), SubagentError> {
        self.deliver_message(id, "reply", content.into()).await
    }

    /// Stops a running subagent and emits a wakeup event.
    pub async fn stop(&self, id: &SubagentId) -> Result<(), SubagentError> {
        let name = {
            let mut records = self.records.write().await;
            let rec = records.get_mut(id).ok_or(SubagentError::NotFound(*id))?;
            rec.state = SubagentState::Stopped;
            rec.updated_at = Utc::now();
            rec.name.clone()
        };
        if let Some(handle) = self.handles.read().await.get(id) {
            let _ = handle.cancel_tx.send(true);
            handle.done_notify.notify_waiters();
        }
        self.emit_wakeup(SubagentEvent::Stopped { id: *id, name }).await;
        Ok(())
    }

    /// Resumes a stopped, paused, completed, or failed subagent.
    pub async fn resume(&self, id: &SubagentId, additional_prompt: Option<String>) -> Result<(), SubagentError> {
        let (name, prompt, tools, inbox) = {
            let mut records = self.records.write().await;
            let rec = records.get_mut(id).ok_or(SubagentError::NotFound(*id))?;
            if rec.state == SubagentState::Running {
                return Err(SubagentError::InvalidState {
                    id: *id,
                    expected: "stopped/paused/completed/failed".to_string(),
                    actual: rec.state.to_string(),
                });
            }
            if let Some(extra) = additional_prompt {
                rec.inbox.push(SubagentMessage {
                    sender: "resume".to_string(),
                    content: extra.clone(),
                    timestamp: Utc::now(),
                });
                rec.prompt = format!("{}\n\n[Resumed]: {}", rec.prompt, extra);
            }
            rec.state = SubagentState::Running;
            rec.error = None;
            rec.updated_at = Utc::now();
            (rec.name.clone(), rec.prompt.clone(), rec.inherited_tools.clone(), rec.inbox.clone())
        };
        self.launch_task(*id, name, prompt, tools, inbox).await;
        Ok(())
    }

    /// Waits until a subagent finishes or `timeout` elapses.
    pub async fn wait(&self, id: &SubagentId, timeout: Duration) -> Result<SubagentRecord, SubagentError> {
        let notify = self.handles.read().await.get(id).map(|h| Arc::clone(&h.done_notify));
        let rec = self.status(id).await?;
        if matches!(rec.state, SubagentState::Completed | SubagentState::Stopped | SubagentState::Failed) {
            return Ok(rec);
        }
        if let Some(notify) = notify {
            let wait_fut = async {
                loop {
                    let notified = notify.notified();
                    let current = self.status(id).await?;
                    if matches!(current.state, SubagentState::Completed | SubagentState::Stopped | SubagentState::Failed) {
                        return Ok::<SubagentRecord, SubagentError>(current);
                    }
                    notified.await;
                }
            };
            tokio::time::timeout(timeout, wait_fut)
                .await
                .map_err(|_| SubagentError::Timeout(*id))?
        } else {
            Ok(rec)
        }
    }

    /// Executes a sequential or parallel workflow.
    pub async fn run_workflow(
        &self,
        spec: WorkflowSpec,
        default_tools: Vec<String>,
        parent_session_id: Option<Uuid>,
        step_timeout: Duration,
    ) -> Result<Vec<SubagentRecord>, SubagentError> {
        if spec.steps.is_empty() {
            return Err(SubagentError::InvalidWorkflow("workflow must contain at least one step".to_string()));
        }
        let workflow_id = Uuid::new_v4();
        match spec.mode {
            WorkflowMode::Sequential => {
                let mut results = Vec::with_capacity(spec.steps.len());
                let mut previous_output = String::new();
                for step in spec.steps {
                    let prompt = step.prompt.replace("{{prev}}", &previous_output);
                    let tools = step.tools.unwrap_or_else(|| default_tools.clone());
                    let id = self.spawn(format!("{}:{}", spec.name, step.name), prompt, tools, parent_session_id, Some(workflow_id)).await;
                    let rec = self.wait(&id, step_timeout).await?;
                    previous_output = rec.result.clone().unwrap_or_default();
                    let failed = rec.state == SubagentState::Failed;
                    results.push(rec);
                    if failed {
                        break;
                    }
                }
                Ok(results)
            }
            WorkflowMode::Parallel => {
                let mut ids = Vec::with_capacity(spec.steps.len());
                for step in spec.steps {
                    let tools = step.tools.unwrap_or_else(|| default_tools.clone());
                    let id = self.spawn(format!("{}:{}", spec.name, step.name), step.prompt, tools, parent_session_id, Some(workflow_id)).await;
                    ids.push(id);
                }
                let waiters = ids.iter().map(|id| self.wait(id, step_timeout));
                let joined = join_all(waiters).await;
                let mut records = Vec::with_capacity(joined.len());
                for item in joined {
                    records.push(item?);
                }
                Ok(records)
            }
        }
    }

    async fn deliver_message(&self, id: &SubagentId, sender: &str, content: String) -> Result<(), SubagentError> {
        let msg = SubagentMessage { sender: sender.to_string(), content, timestamp: Utc::now() };
        let snapshot = {
            let mut records = self.records.write().await;
            let rec = records.get_mut(id).ok_or(SubagentError::NotFound(*id))?;
            rec.inbox.push(msg);
            rec.updated_at = Utc::now();
            rec.inbox.clone()
        };
        if let Some(handle) = self.handles.read().await.get(id) {
            let _ = handle.steer_tx.send(snapshot);
        }
        Ok(())
    }

    async fn launch_task(
        &self,
        id: SubagentId,
        name: String,
        prompt: String,
        inherited_tools: Vec<String>,
        initial_inbox: Vec<SubagentMessage>,
    ) {
        let (cancel_tx, cancel_rx) = watch::channel(false);
        let (steer_tx, steer_rx) = watch::channel(initial_inbox);
        let done_notify = Arc::new(Notify::new());
        self.handles.write().await.insert(id, RuntimeHandle { cancel_tx, steer_tx, done_notify: Arc::clone(&done_notify) });
        let runner = Arc::clone(&self.runner);
        let records = Arc::clone(&self.records);
        let wakeup_tx = self.wakeup_tx.clone();

        tokio::spawn(async move {
            if let Some(tx) = &wakeup_tx {
                let _ = tx.send(SubagentEvent::Started { id, name: name.clone() }).await;
            }
            let outcome = runner.run(id, prompt, inherited_tools, steer_rx, cancel_rx).await;
            let event = {
                let mut map = records.write().await;
                if let Some(rec) = map.get_mut(&id) {
                    if rec.state == SubagentState::Stopped {
                        None
                    } else {
                        rec.updated_at = Utc::now();
                        match outcome {
                            Ok(result) => {
                                rec.state = SubagentState::Completed;
                                rec.result = Some(result.clone());
                                rec.error = None;
                                Some(SubagentEvent::Completed { id, name, result })
                            }
                            Err(error) => {
                                rec.state = SubagentState::Failed;
                                rec.error = Some(error.clone());
                                Some(SubagentEvent::Failed { id, name, error })
                            }
                        }
                    }
                } else {
                    None
                }
            };
            if let (Some(tx), Some(evt)) = (wakeup_tx, event) {
                let _ = tx.send(evt).await;
            }
            done_notify.notify_waiters();
        });
    }

    async fn emit_wakeup(&self, event: SubagentEvent) {
        if let Some(tx) = &self.wakeup_tx {
            let _ = tx.send(event).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::WorkflowStep;

    #[tokio::test]
    async fn spawn_wait_and_wakeup_event() {
        let (tx, mut rx) = mpsc::channel(16);
        let mgr = SubagentManager::new(Arc::new(EchoSubagentRunner), Some(tx));
        let id = mgr.spawn("worker-1", "audit security", vec!["read".into(), "grep".into()], None, None).await;
        let rec = mgr.wait(&id, Duration::from_secs(5)).await.expect("wait");
        assert_eq!(rec.state, SubagentState::Completed);
        assert!(rec.result.unwrap_or_default().contains("audit security"));
        let mut saw_completed = false;
        while let Ok(Some(evt)) = tokio::time::timeout(Duration::from_millis(500), rx.recv()).await {
            if matches!(evt, SubagentEvent::Completed { .. }) {
                saw_completed = true;
                break;
            }
        }
        assert!(saw_completed);
    }

    #[tokio::test]
    async fn sequential_and_parallel_workflows() {
        let mgr = SubagentManager::standalone();
        let seq = WorkflowSpec {
            name: "seq-wf".into(),
            mode: WorkflowMode::Sequential,
            steps: vec![
                WorkflowStep { name: "step1".into(), prompt: "first".into(), tools: None },
                WorkflowStep { name: "step2".into(), prompt: "second using {{prev}}".into(), tools: None },
            ],
        };
        let seq_res = mgr.run_workflow(seq, vec!["read".into()], None, Duration::from_secs(5)).await.expect("seq");
        assert_eq!(seq_res.len(), 2);
        assert!(seq_res[1].result.clone().unwrap_or_default().contains("first"));

        let par = WorkflowSpec {
            name: "par-wf".into(),
            mode: WorkflowMode::Parallel,
            steps: vec![
                WorkflowStep { name: "a".into(), prompt: "alpha".into(), tools: None },
                WorkflowStep { name: "b".into(), prompt: "beta".into(), tools: None },
            ],
        };
        let par_res = mgr.run_workflow(par, vec!["ls".into()], None, Duration::from_secs(5)).await.expect("par");
        assert_eq!(par_res.len(), 2);
    }

    #[tokio::test]
    async fn steer_stop_and_resume() {
        let mgr = SubagentManager::standalone();
        let id = mgr.spawn("steerable", "task", vec![], None, None).await;
        mgr.steer(&id, "focus on tests").await.expect("steer");
        mgr.reply(&id, "approved").await.expect("reply");
        let rec = mgr.wait(&id, Duration::from_secs(5)).await.expect("wait");
        assert_eq!(rec.inbox.len(), 2);
        mgr.stop(&id).await.expect("stop");
        assert_eq!(mgr.status(&id).await.expect("status").state, SubagentState::Stopped);
        mgr.resume(&id, Some("continue".into())).await.expect("resume");
        let rec2 = mgr.wait(&id, Duration::from_secs(5)).await.expect("wait2");
        assert_eq!(rec2.state, SubagentState::Completed);
    }
}
