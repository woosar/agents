use serde_json::Value;

use super::AgentStatus;
use crate::agents::{AgentKind, SessionId};

/// What one hook event tells us: maybe a new status, maybe the session id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HookSignal {
    status: Option<AgentStatus>,
    session: Option<SessionId>,
}

impl HookSignal {
    /// Interprets `event` (the name the hook was registered under) and its JSON
    /// payload for an agent of `kind`.
    pub fn parse(kind: AgentKind, event: &str, payload: &Value) -> Self {
        let status = match kind {
            AgentKind::Claude => claude_status(event, payload),
            AgentKind::Copilot => copilot_status(event, payload),
        };
        let session = ["session_id", "sessionId"]
            .iter()
            .find_map(|key| payload.get(key).and_then(Value::as_str))
            .and_then(|id| SessionId::try_from(id).ok());
        HookSignal { status, session }
    }

    pub fn status(&self) -> Option<AgentStatus> {
        self.status
    }

    pub fn session(&self) -> Option<&SessionId> {
        self.session.as_ref()
    }
}

fn claude_status(event: &str, payload: &Value) -> Option<AgentStatus> {
    match event {
        "UserPromptSubmit" | "PreToolUse" | "PostToolUse" => Some(AgentStatus::Working),
        "PermissionRequest" => Some(AgentStatus::NeedsInput),
        "Notification" => notification_status(payload),
        "Stop" | "SessionStart" => Some(AgentStatus::Idle),
        _ => None,
    }
}

fn copilot_status(event: &str, payload: &Value) -> Option<AgentStatus> {
    match event {
        "userPromptSubmitted" | "preToolUse" | "postToolUse" => Some(AgentStatus::Working),
        "permissionRequest" => Some(AgentStatus::NeedsInput),
        "notification" => notification_status(payload),
        "agentStop" | "sessionStart" => Some(AgentStatus::Idle),
        "errorOccurred" => Some(AgentStatus::Error),
        _ => None,
    }
}

/// Both CLIs name the notification kind `notification_type`.
fn notification_status(payload: &Value) -> Option<AgentStatus> {
    match payload.get("notification_type").and_then(Value::as_str)? {
        "permission_prompt" | "elicitation_dialog" => Some(AgentStatus::NeedsInput),
        "idle_prompt" => Some(AgentStatus::Idle),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn claude_events_map_to_statuses_and_carry_the_session() {
        let s = HookSignal::parse(AgentKind::Claude, "Stop", &json!({"session_id": "abc", "stop_hook_active": false}));
        assert_eq!(s.status(), Some(AgentStatus::Idle));
        assert_eq!(s.session().map(SessionId::as_str), Some("abc"));
        let s = HookSignal::parse(AgentKind::Claude, "Notification", &json!({"notification_type": "permission_prompt"}));
        assert_eq!(s.status(), Some(AgentStatus::NeedsInput));
        let s = HookSignal::parse(AgentKind::Claude, "SessionEnd", &json!({}));
        assert_eq!(s, HookSignal::default());
    }

    #[test]
    fn copilot_events_use_camel_case_names() {
        let s = HookSignal::parse(AgentKind::Copilot, "sessionStart", &json!({"sessionId": "s-1", "source": "startup"}));
        assert_eq!(s.status(), Some(AgentStatus::Idle));
        assert_eq!(s.session().map(SessionId::as_str), Some("s-1"));
        let s = HookSignal::parse(AgentKind::Copilot, "permissionRequest", &json!({"toolName": "bash"}));
        assert_eq!(s.status(), Some(AgentStatus::NeedsInput));
        let s = HookSignal::parse(AgentKind::Copilot, "Stop", &json!({}));
        assert_eq!(s.status(), None, "PascalCase aliases are not registered by us");
    }
}
