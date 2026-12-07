//! Plain terminals the user opens next to an agent.

mod arrangement;
mod pane_id;
mod pane_tree;
mod placement;
mod shell;
mod shell_command;
mod shell_deck;
mod shell_id;
mod split_direction;

pub use arrangement::{Arrangement, PaneArea, PaneView};
pub use pane_id::PaneId;
pub use pane_tree::PaneTree;
pub use placement::Placement;
pub use shell::Shell;
pub use shell_command::ShellCommand;
pub use shell_deck::ShellDeck;
pub use shell_id::ShellId;
pub use split_direction::SplitDirection;
