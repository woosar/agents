use super::SplitDirection;

/// Where the user wants a new terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    /// In one half of the focused pane.
    Split(SplitDirection),
    /// On top of the other panes, at full size.
    Layered,
}

impl Default for Placement {
    fn default() -> Self {
        Placement::Split(SplitDirection::Right)
    }
}

impl Placement {
    pub const ALL: [Placement; 3] = [Placement::Split(SplitDirection::Right), Placement::Split(SplitDirection::Below), Placement::Layered];

    pub fn label(self) -> &'static str {
        match self {
            Placement::Split(SplitDirection::Right) => "side by side",
            Placement::Split(SplitDirection::Below) => "stacked",
            Placement::Layered => "layered",
        }
    }

    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Placement::Split(SplitDirection::Right) => Placement::Split(SplitDirection::Below),
            Placement::Split(SplitDirection::Below) => Placement::Layered,
            Placement::Layered => Placement::Split(SplitDirection::Right),
        }
    }
}
