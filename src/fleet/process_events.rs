use super::Generation;
use crate::agents::AgentId;

/// Receives what agent processes do, from their background threads.
pub trait ProcessEvents: Clone + Send + 'static {
    fn output(&self, agent: AgentId, generation: Generation, bytes: Vec<u8>);
    fn exited(&self, agent: AgentId, generation: Generation, code: Option<u32>);
}
