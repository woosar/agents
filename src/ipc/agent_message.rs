use serde::{Deserialize, Serialize};

use super::{HandoffRequest, HookEvent};
use crate::usage::UsageReport;

/// What a process inside an agent's tree tells the TUI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "message", rename_all = "lowercase")]
pub enum AgentMessage {
    Hook(HookEvent),
    Handoff(HandoffRequest),
    Usage(UsageReport),
}
