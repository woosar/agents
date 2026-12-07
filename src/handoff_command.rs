//! `agents handoff [FILE]`: run by an agent (through its shell tool) to hand its
//! work to a fresh agent. The TUI starts the successor and gives it the note as
//! its first prompt.

use std::io::{IsTerminal, Read};
use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::agents::AgentId;
use crate::ipc::{AgentMessage, HandoffRequest, IpcEndpoint, IpcMessage, ipc_client};

/// Sends the note from `file`, or from stdin when there is none.
pub fn run(file: Option<&Path>, name: Option<&str>) -> Result<()> {
    let endpoint = IpcEndpoint::from_env().context("this only works inside an agent started by the agents TUI")?;
    let agent: AgentId = std::env::var(IpcEndpoint::AGENT_ENV)
        .context("this only works inside an agent started by the agents TUI")?
        .parse()
        .context("the agent id in the environment is not valid")?;
    let note = read_note(file)?;
    let request = AgentMessage::Handoff(HandoffRequest::new(note, name.map(str::to_string)));
    ipc_client::send(&endpoint, &IpcMessage::new(endpoint.token().to_string(), agent, request)).context("the agents TUI did not answer")?;
    println!("Handed off. The agents TUI is starting a new agent with your note as its first prompt; stop here and do no further work.");
    Ok(())
}

fn read_note(file: Option<&Path>) -> Result<String> {
    let note = match file {
        Some(path) if path != Path::new("-") => std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?,
        Some(_) | None => {
            let mut stdin = std::io::stdin();
            if stdin.is_terminal() {
                bail!("pipe the note into this command, or pass a file with it");
            }
            let mut text = String::new();
            stdin.read_to_string(&mut text).context("reading the note from stdin")?;
            text
        }
    };
    let note = note.trim();
    if note.is_empty() {
        bail!("the handoff note is empty");
    }
    Ok(note.to_string())
}
