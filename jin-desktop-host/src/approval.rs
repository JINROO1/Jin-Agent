//! Async approval broker bridging `jin_core::ApprovalHandler` to UI confirmation dialogs.

use crate::types::{ApprovalDecisionDto, HostEvent};
use jin_core::{ApprovalDecision, ApprovalHandler, ApprovalRequest};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::sync::{broadcast, oneshot};
use uuid::Uuid;

#[derive(Clone)]
pub struct ApprovalBroker {
    pending: Arc<Mutex<HashMap<String, oneshot::Sender<ApprovalDecision>>>>,
    events: broadcast::Sender<HostEvent>,
}

impl ApprovalBroker {
    pub fn new(events: broadcast::Sender<HostEvent>) -> Self {
        Self {
            pending: Arc::new(Mutex::new(HashMap::new())),
            events,
        }
    }

    /// Resolves a pending approval request by ID. Returns `true` if a waiter received it.
    pub fn resolve(&self, id: &str, decision: ApprovalDecisionDto) -> bool {
        let mapped = match decision {
            ApprovalDecisionDto::AllowOnce => ApprovalDecision::AllowOnce,
            ApprovalDecisionDto::AllowSession => ApprovalDecision::AllowSession,
            ApprovalDecisionDto::AlwaysAllowRule => ApprovalDecision::AlwaysAllowRule,
            ApprovalDecisionDto::Deny => ApprovalDecision::Deny,
        };
        let tx = self
            .pending
            .lock()
            .ok()
            .and_then(|mut map| map.remove(id));
        if let Some(sender) = tx {
            let sent = sender.send(mapped).is_ok();
            let _ = self.events.send(HostEvent::ApprovalResolved {
                id: id.to_string(),
                decision,
            });
            sent
        } else {
            false
        }
    }

    /// Denies and clears all pending approval requests (e.g. when a turn is cancelled).
    pub fn cancel_all(&self) {
        if let Ok(mut map) = self.pending.lock() {
            for (id, sender) in map.drain() {
                let _ = sender.send(ApprovalDecision::Deny);
                let _ = self.events.send(HostEvent::ApprovalResolved {
                    id,
                    decision: ApprovalDecisionDto::Deny,
                });
            }
        }
    }

    pub fn pending_count(&self) -> usize {
        self.pending.lock().map(|m| m.len()).unwrap_or(0)
    }
}

#[async_trait::async_trait]
impl ApprovalHandler for ApprovalBroker {
    async fn request_approval(&self, req: ApprovalRequest) -> ApprovalDecision {
        let id = Uuid::new_v4().to_string();
        let (tx, rx) = oneshot::channel();
        if let Ok(mut map) = self.pending.lock() {
            map.insert(id.clone(), tx);
        } else {
            return ApprovalDecision::Deny;
        }
        let _ = self.events.send(HostEvent::ApprovalRequested {
            id: id.clone(),
            tool: req.tool,
            summary: req.summary,
            detail: req.detail,
        });
        match tokio::time::timeout(std::time::Duration::from_secs(300), rx).await {
            Ok(Ok(decision)) => decision,
            _ => {
                if let Ok(mut map) = self.pending.lock() {
                    map.remove(&id);
                }
                let _ = self.events.send(HostEvent::ApprovalResolved {
                    id,
                    decision: ApprovalDecisionDto::Deny,
                });
                ApprovalDecision::Deny
            }
        }
    }
}
