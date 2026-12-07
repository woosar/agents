//! The loopback channel from processes inside an agent's tree (hooks, status
//! lines, `agents handoff`) to the running TUI. Both ends are this binary, so the wire shapes
//! are internal and may change freely.

mod agent_message;
mod handoff_request;
mod hook_event;
pub mod ipc_client;
mod ipc_endpoint;
mod ipc_message;
mod ipc_server;

pub use agent_message::AgentMessage;
pub use handoff_request::HandoffRequest;
pub use hook_event::HookEvent;
pub use ipc_endpoint::IpcEndpoint;
pub use ipc_message::IpcMessage;
pub use ipc_server::IpcServer;
