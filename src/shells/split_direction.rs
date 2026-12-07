use ratatui::layout::Rect;

/// On which side of a pane its new neighbour goes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SplitDirection {
    #[default]
    Right,
    Below,
}

impl SplitDirection {
    pub const ALL: [SplitDirection; 2] = [SplitDirection::Right, SplitDirection::Below];

    /// The two halves of `area`. Columns have a one-cell gap between them for a
    /// line; rows need none, their titles separate them.
    pub fn halves(self, area: Rect) -> [Rect; 2] {
        match self {
            SplitDirection::Right => {
                let usable = area.width.saturating_sub(1);
                let left = usable / 2;
                let right = usable - left;
                [Rect { width: left, ..area }, Rect { x: area.right() - right, width: right, ..area }]
            }
            SplitDirection::Below => {
                let top = area.height / 2;
                [Rect { height: top, ..area }, Rect { y: area.y + top, height: area.height - top, ..area }]
            }
        }
    }
}
