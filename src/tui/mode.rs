use super::copy_mode::CopyMode;
use super::dialogs::Dialog;

/// What keys do right now.
#[derive(Debug, Clone, Default)]
pub enum Mode {
    /// Keys go to the active agent's focused pane.
    #[default]
    Normal,
    /// The prefix was pressed; the next key is a tool command.
    Prefix,
    /// Moving through the sidebar tree.
    Browse,
    Copy(CopyMode),
    Dialog(Dialog),
}
