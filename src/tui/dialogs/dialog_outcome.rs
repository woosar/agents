use crate::tui::AppCommand;

/// What a dialog wants after handling a key.
#[derive(Debug, Clone)]
pub enum DialogOutcome {
    /// Keep the dialog open.
    Stay,
    /// Close it without doing anything.
    Close,
    /// Close it and run the command.
    Run(AppCommand),
    /// Run the command and keep the dialog open (live previews).
    RunAndStay(AppCommand),
}
