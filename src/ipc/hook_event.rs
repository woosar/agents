use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::agents::AgentKind;

/// One hook event as `agents hook` forwards it: the name it was registered under
/// and the JSON payload the agent CLI passed in.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HookEvent {
    kind: AgentKind,
    event: String,
    payload: Value,
}

impl HookEvent {
    pub fn new(kind: AgentKind, event: String, payload: Value) -> Self {
        HookEvent { kind, event, payload }
    }

    pub fn kind(&self) -> AgentKind {
        self.kind
    }

    pub fn event(&self) -> &str {
        &self.event
    }

    pub fn payload(&self) -> &Value {
        &self.payload
    }
}
