use crate::agents::SessionId;

/// Which conversation a launch starts or resumes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum SessionPlan {
    /// A new conversation with an id chosen by us (Claude: `--session-id`).
    Assign(SessionId),
    /// A new conversation; the CLI picks the id and reports it through a hook.
    #[default]
    Fresh,
    /// Exactly this conversation.
    Resume(SessionId),
    /// Whichever the user picks in the CLI's own list (`--resume` without an id);
    /// the CLI reports its id through a hook.
    Pick,
}
