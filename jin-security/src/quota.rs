//! Runtime resource quota enforcement for tool calls, bytes processed, and risk budget.

use crate::error::SecurityError;
use serde::{Deserialize, Serialize};

/// Configurable runtime resource ceilings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceQuota {
    /// Maximum tool invocations per session.
    pub max_tool_calls: u64,
    /// Maximum cumulative argument/payload bytes.
    pub max_bytes: u64,
    /// Maximum cumulative risk score points.
    pub max_risk_points: u64,
    /// Maximum command execution timeout in seconds.
    pub max_command_timeout_secs: u64,
}

impl Default for ResourceQuota {
    fn default() -> Self {
        Self {
            max_tool_calls: 500,
            max_bytes: 50 * 1024 * 1024,
            max_risk_points: 2_500,
            max_command_timeout_secs: 120,
        }
    }
}

/// Snapshot of runtime quota consumption.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct QuotaSnapshot {
    /// Tool invocations recorded so far.
    pub tool_calls_used: u64,
    /// Bytes recorded so far.
    pub bytes_used: u64,
    /// Risk points consumed so far.
    pub risk_points_used: u64,
    /// Configured ceilings.
    pub quota: ResourceQuota,
}

/// Mutable tracker enforcing [`ResourceQuota`] limits.
#[derive(Debug, Clone)]
pub struct QuotaTracker {
    quota: ResourceQuota,
    tool_calls_used: u64,
    bytes_used: u64,
    risk_points_used: u64,
}

impl QuotaTracker {
    /// Creates a new tracker for the given quota.
    pub fn new(quota: ResourceQuota) -> Self {
        Self {
            quota,
            tool_calls_used: 0,
            bytes_used: 0,
            risk_points_used: 0,
        }
    }

    /// Charges a tool call against all quota counters, failing before mutating if exceeded.
    pub fn record_tool_call(&mut self, risk_points: u64, bytes: u64) -> Result<(), SecurityError> {
        let next_calls = self.tool_calls_used.saturating_add(1);
        if next_calls > self.quota.max_tool_calls {
            return Err(SecurityError::QuotaExceeded {
                resource: "tool_calls".to_string(),
                used: next_calls,
                limit: self.quota.max_tool_calls,
            });
        }
        let next_bytes = self.bytes_used.saturating_add(bytes);
        if next_bytes > self.quota.max_bytes {
            return Err(SecurityError::QuotaExceeded {
                resource: "bytes".to_string(),
                used: next_bytes,
                limit: self.quota.max_bytes,
            });
        }
        let next_risk = self.risk_points_used.saturating_add(risk_points);
        if next_risk > self.quota.max_risk_points {
            return Err(SecurityError::QuotaExceeded {
                resource: "risk_points".to_string(),
                used: next_risk,
                limit: self.quota.max_risk_points,
            });
        }
        self.tool_calls_used = next_calls;
        self.bytes_used = next_bytes;
        self.risk_points_used = next_risk;
        Ok(())
    }

    /// Resets all usage counters to zero.
    pub fn reset(&mut self) {
        self.tool_calls_used = 0;
        self.bytes_used = 0;
        self.risk_points_used = 0;
    }

    /// Returns a read-only snapshot of current usage.
    pub fn snapshot(&self) -> QuotaSnapshot {
        QuotaSnapshot {
            tool_calls_used: self.tool_calls_used,
            bytes_used: self.bytes_used,
            risk_points_used: self.risk_points_used,
            quota: self.quota.clone(),
        }
    }
}
