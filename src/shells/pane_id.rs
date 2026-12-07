use super::ShellId;

/// One of the panes shown for an agent: the agent itself or one of its terminals.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PaneId {
    #[default]
    Agent,
    Shell(ShellId),
}
