use serde::{Deserialize, Serialize};

use super::AgentMessage;
use crate::agents::AgentId;

/// One message on the wire: the endpoint's token, the agent it comes from and
/// what it says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IpcMessage {
    token: String,
    agent: AgentId,
    #[serde(flatten)]
    message: AgentMessage,
}

impl IpcMessage {
    pub fn new(token: String, agent: AgentId, message: AgentMessage) -> Self {
        IpcMessage { token, agent, message }
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    pub fn agent(&self) -> AgentId {
        self.agent
    }

    pub fn into_message(self) -> AgentMessage {
        self.message
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::agents::AgentKind;
    use crate::ipc::{HandoffRequest, HookEvent};
    use crate::usage::{UsageReport, UsageWindow};

    #[test]
    fn all_messages_round_trip() {
        let hook = AgentMessage::Hook(HookEvent::new(AgentKind::Claude, "Stop".into(), json!({"session_id": "abc"})));
        let handoff = AgentMessage::Handoff(HandoffRequest::new("goal: x".into(), Some("next".into())));
        let usage = AgentMessage::Usage(UsageReport::new(Some(UsageWindow::default()), None));
        for message in [hook, handoff, usage] {
            let wire = IpcMessage::new("tok".into(), AgentId::new(3), message);
            let back: IpcMessage = serde_json::from_slice(&serde_json::to_vec(&wire).unwrap()).unwrap();
            assert_eq!(back, wire);
        }
    }
}
