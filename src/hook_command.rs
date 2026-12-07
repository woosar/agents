//! `agents hook <kind> <event>`: runs inside an agent's process tree whenever one
//! of the injected hooks fires and passes the event on to the TUI.

use std::io::Read;

use anyhow::{Context, Result};
use serde_json::Value;

use crate::agents::{AgentId, AgentKind};
use crate::ipc::{AgentMessage, HookEvent, IpcEndpoint, IpcMessage, ipc_client};

/// Forwards one hook event. Never fails visibly and prints nothing: some agents
/// add a hook's output to the conversation, and a broken status display must
/// not disturb the agent.
pub fn forward(kind: AgentKind, event: &str) {
    if let Err(e) = try_forward(kind, event) {
        // Only visible when running the command by hand.
        tracing::debug!("hook not forwarded: {e:#}");
    }
}

fn try_forward(kind: AgentKind, event: &str) -> Result<()> {
    let endpoint = IpcEndpoint::from_env().context("not started by the agents TUI")?;
    let agent: AgentId = std::env::var(IpcEndpoint::AGENT_ENV)?.parse()?;
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input)?;
    let payload = serde_json::from_str(&input).unwrap_or(Value::Null);
    let hook = AgentMessage::Hook(HookEvent::new(kind, event.to_string(), payload));
    ipc_client::send(&endpoint, &IpcMessage::new(endpoint.token().to_string(), agent, hook))
}
