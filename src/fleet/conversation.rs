/// Which conversation a new agent begins with.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Conversation {
    #[default]
    New,
    /// The user picks a past one from the CLI's own list.
    PickPast,
}
