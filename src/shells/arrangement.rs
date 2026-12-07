use ratatui::layout::Rect;

use super::{PaneId, PaneTree};
use crate::terminal::PaneSize;

/// Panes smaller than this are shown layered instead.
const MIN_COLS: u16 = 20;
const MIN_ROWS: u16 = 3;

/// Whether an agent's panes are shown together or one at a time.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PaneView {
    #[default]
    Split,
    /// One pane at a time, at full size.
    Layered,
}

/// Where one pane is drawn: its title row (none while it is alone) and content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaneArea {
    id: PaneId,
    title: Option<Rect>,
    body: Rect,
}

/// The panes of one agent, laid out in an area.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Arrangement {
    /// The view in effect: layered when the area is too small for the splits.
    view: PaneView,
    panes: Vec<PaneArea>,
}

impl Arrangement {
    pub fn new(tree: &PaneTree, view: PaneView, area: Rect) -> Self {
        let cells = tree.cells(area);
        if let [(id, body)] = cells[..] {
            return Arrangement { view, panes: vec![PaneArea { id, title: None, body }] };
        }
        let split: Vec<PaneArea> = cells.iter().map(|&(id, cell)| PaneArea::titled(id, cell)).collect();
        if view == PaneView::Split && !split.iter().any(PaneArea::is_cramped) {
            return Arrangement { view, panes: split };
        }
        Arrangement { view: PaneView::Layered, panes: cells.iter().map(|&(id, _)| PaneArea::titled(id, area)).collect() }
    }

    pub fn view(&self) -> PaneView {
        self.view
    }

    pub fn panes(&self) -> &[PaneArea] {
        &self.panes
    }

    pub fn pane(&self, id: PaneId) -> Option<&PaneArea> {
        self.panes.iter().find(|p| p.id == id)
    }

    /// The panes on screen: all when split, only the focused one when layered.
    pub fn visible(&self, focused: PaneId) -> impl Iterator<Item = &PaneArea> {
        self.panes.iter().filter(move |p| self.view == PaneView::Split || p.id == focused)
    }
}

impl PaneArea {
    /// Takes the first row of `cell` for the title.
    fn titled(id: PaneId, cell: Rect) -> Self {
        let title = Rect { height: cell.height.min(1), ..cell };
        let body = Rect { y: cell.y + title.height, height: cell.height - title.height, ..cell };
        PaneArea { id, title: Some(title), body }
    }

    fn is_cramped(&self) -> bool {
        self.body.width < MIN_COLS || self.body.height < MIN_ROWS
    }

    pub fn id(&self) -> PaneId {
        self.id
    }

    pub fn title(&self) -> Option<Rect> {
        self.title
    }

    pub fn body(&self) -> Rect {
        self.body
    }

    pub fn size(&self) -> PaneSize {
        PaneSize::new(self.body.height, self.body.width)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shells::{ShellId, SplitDirection};

    #[test]
    fn an_agent_alone_fills_the_area_without_a_title() {
        let area = Rect::new(32, 1, 100, 40);
        for view in [PaneView::Split, PaneView::Layered] {
            let arranged = Arrangement::new(&PaneTree::default(), view, area);
            assert_eq!(arranged.panes(), [PaneArea { id: PaneId::Agent, title: None, body: area }]);
        }
    }

    #[test]
    fn layered_and_cramped_areas_show_only_the_focused_pane() {
        let shell = PaneId::Shell(ShellId::default());
        let tree = |direction| PaneTree::default().with_split(PaneId::Agent, direction, shell);
        let (right, below) = (tree(SplitDirection::Right), tree(SplitDirection::Below));
        let roomy = Rect::new(0, 0, 100, 30);
        assert_eq!(Arrangement::new(&right, PaneView::Split, roomy).visible(shell).count(), 2);
        for (tree, view, area) in [
            (&right, PaneView::Layered, roomy),
            (&right, PaneView::Split, Rect::new(0, 0, 30, 30)),
            (&below, PaneView::Split, Rect::new(0, 0, 100, 5)),
            (&below, PaneView::Split, Rect::ZERO),
        ] {
            let arranged = Arrangement::new(tree, view, area);
            assert_eq!(arranged.view(), PaneView::Layered);
            assert_eq!(arranged.visible(shell).map(PaneArea::id).collect::<Vec<_>>(), [shell]);
        }
    }
}
