//! The sending side of the channel, used by `agents hook` and `agents handoff`.

use std::io::Write;
use std::net::{Shutdown, TcpStream};
use std::time::Duration;

use anyhow::Result;

use super::{IpcEndpoint, IpcMessage};

/// Sends one message to the TUI. Gives up quickly: a hook must never slow the agent down.
pub fn send(endpoint: &IpcEndpoint, message: &IpcMessage) -> Result<()> {
    let mut stream = TcpStream::connect_timeout(&endpoint.address(), Duration::from_millis(500))?;
    stream.set_write_timeout(Some(Duration::from_secs(1)))?;
    stream.write_all(&serde_json::to_vec(message)?)?;
    stream.shutdown(Shutdown::Write)?;
    Ok(())
}
