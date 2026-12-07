//! `agents statusline`: Claude Code runs it as its status line command after
//! each response, which is how the TUI learns the account's usage.

use std::io::Read;

use anyhow::{Context, Result};
use serde_json::Value;

use crate::agents::AgentId;
use crate::ipc::{AgentMessage, IpcEndpoint, IpcMessage, ipc_client};
use crate::usage::UsageReport;

/// Forwards the usage. Never fails visibly and prints nothing: output would
/// show up as a status line inside the agent.
pub fn forward() {
    if let Err(e) = try_forward() {
        tracing::debug!("usage not forwarded: {e:#}");
    }
}

fn try_forward() -> Result<()> {
    let endpoint = IpcEndpoint::from_env().context("not started by the agents TUI")?;
    let agent: AgentId = std::env::var(IpcEndpoint::AGENT_ENV)?.parse()?;
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input)?;
    let report = UsageReport::from_status_line(&serde_json::from_str::<Value>(&input)?);
    if report.is_empty() {
        return Ok(());
    }
    ipc_client::send(&endpoint, &IpcMessage::new(endpoint.token().to_string(), agent, AgentMessage::Usage(report)))
}
