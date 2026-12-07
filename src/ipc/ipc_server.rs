use std::io::Read;
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result};

use super::{IpcEndpoint, IpcMessage};

/// Messages are small (a handoff note at most); anything bigger is not ours.
const MAX_MESSAGE: u64 = 4 * 1024 * 1024;

/// Accepts messages from agents' process trees on a loopback port in a background thread.
#[derive(Debug, Clone, Default)]
pub struct IpcServer {
    endpoint: IpcEndpoint,
}

impl IpcServer {
    /// Binds a free loopback port and hands every valid message to `on_message`.
    /// Messages with the wrong token or bad JSON are dropped.
    pub fn start(on_message: impl Fn(IpcMessage) + Send + 'static) -> Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).context("binding the IPC port")?;
        let port = listener.local_addr()?.port();
        let token = uuid::Uuid::new_v4().simple().to_string();
        let endpoint = IpcEndpoint::new(port, token.clone());
        thread::Builder::new().name("ipc".into()).spawn(move || {
            for stream in listener.incoming().flatten() {
                match read_message(stream) {
                    Ok(message) if message.token() == token => on_message(message),
                    Ok(_) => tracing::warn!("IPC message with a wrong token dropped"),
                    Err(e) => tracing::warn!("bad IPC message: {e:#}"),
                }
            }
        })?;
        Ok(IpcServer { endpoint })
    }

    pub fn endpoint(&self) -> &IpcEndpoint {
        &self.endpoint
    }
}

fn read_message(stream: TcpStream) -> Result<IpcMessage> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut body = Vec::new();
    stream.take(MAX_MESSAGE).read_to_end(&mut body)?;
    Ok(serde_json::from_slice(&body)?)
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use serde_json::json;

    use super::*;
    use crate::agents::{AgentId, AgentKind};
    use crate::ipc::{AgentMessage, HookEvent, ipc_client};

    #[test]
    fn delivers_messages_with_the_right_token_only() {
        let (tx, rx) = mpsc::channel();
        let server = IpcServer::start(move |m| tx.send(m).unwrap()).unwrap();
        let endpoint = server.endpoint().clone();
        let stop = || AgentMessage::Hook(HookEvent::new(AgentKind::Claude, "Stop".into(), json!({})));
        let wrong = IpcMessage::new("nope".into(), AgentId::new(1), stop());
        ipc_client::send(&endpoint, &wrong).unwrap();
        let right = IpcMessage::new(endpoint.token().into(), AgentId::new(2), stop());
        ipc_client::send(&endpoint, &right).unwrap();
        let got = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(got.agent(), AgentId::new(2));
    }
}
