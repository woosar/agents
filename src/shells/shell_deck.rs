use ratatui::layout::Rect;

use super::{Arrangement, PaneId, PaneTree, PaneView, Placement, Shell, ShellId, SplitDirection};
use crate::terminal::PaneSize;

/// The terminals open next to one agent, how they are laid out, and which pane
/// gets the keys. The focused pane always exists.
#[derive(Debug, Default)]
pub struct ShellDeck {
    shells: Vec<Shell>,
    layout: DeckLayout,
}

/// The panes without the terminals in them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct DeckLayout {
    tree: PaneTree,
    view: PaneView,
    focus: PaneId,
}

/// Room found for a terminal that isn't running yet.
#[derive(Debug, Clone)]
pub struct ShellSlot {
    layout: DeckLayout,
    size: PaneSize,
}

impl ShellSlot {
    pub fn size(&self) -> PaneSize {
        self.size
    }
}

impl ShellDeck {
    pub fn is_empty(&self) -> bool {
        self.shells.is_empty()
    }

    pub fn len(&self) -> usize {
        self.shells.len()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Shell> {
        self.shells.iter()
    }

    pub fn view(&self) -> PaneView {
        self.layout.view
    }

    /// Switches between all panes together and one at a time.
    pub fn toggle_view(&mut self) {
        self.layout.view = match self.layout.view {
            PaneView::Split => PaneView::Layered,
            PaneView::Layered => PaneView::Split,
        };
    }

    /// Finds room for a terminal `id` next to the focused pane, or `None` when
    /// splitting would leave a pane too small to use.
    pub fn slot(&self, id: ShellId, placement: Placement, area: Rect) -> Option<ShellSlot> {
        let layout = self.layout.with_new(PaneId::Shell(id), placement, area)?;
        let size = layout.arrange(area).pane(layout.focus).map(|p| p.size()).unwrap_or_default();
        Some(ShellSlot { layout, size })
    }

    /// Adds the terminal `slot` was made for and focuses it.
    pub fn add(&mut self, shell: Shell, slot: ShellSlot) {
        self.shells.push(shell);
        self.layout = slot.layout;
    }

    /// Takes a terminal out; the pane it was split with gets its space and focus.
    pub fn remove(&mut self, id: ShellId) -> Option<Shell> {
        let index = self.shells.iter().position(|s| s.id() == id)?;
        self.layout.remove(PaneId::Shell(id));
        Some(self.shells.remove(index))
    }

    pub fn shell_mut(&mut self, id: ShellId) -> Option<&mut Shell> {
        self.shells.iter_mut().find(|s| s.id() == id)
    }

    pub fn focus(&self) -> PaneId {
        self.layout.focus
    }

    /// Moves the focus; panes that don't exist (any more) are ignored.
    pub fn focus_on(&mut self, pane: PaneId) {
        if self.layout.tree.panes().contains(&pane) {
            self.layout.focus = pane;
        }
    }

    /// The pane after the focused one in screen order, then the agent again.
    pub fn next_pane(&self) -> PaneId {
        self.layout.next_pane()
    }

    /// The focused terminal, or `None` while the agent has the focus.
    pub fn focused(&self) -> Option<&Shell> {
        self.shells.iter().find(|s| PaneId::Shell(s.id()) == self.layout.focus)
    }

    pub fn focused_mut(&mut self) -> Option<&mut Shell> {
        let focus = self.layout.focus;
        self.shells.iter_mut().find(|s| PaneId::Shell(s.id()) == focus)
    }

    pub fn arrange(&self, area: Rect) -> Arrangement {
        self.layout.arrange(area)
    }

    /// Resizes the terminals to their panes.
    pub fn fit(&mut self, arrangement: &Arrangement) {
        for shell in &mut self.shells {
            if let Some(pane) = arrangement.pane(PaneId::Shell(shell.id())) {
                shell.resize(pane.size());
            }
        }
    }

    /// Ends every terminal and waits briefly until they are gone.
    pub fn close_all(&mut self) {
        self.layout = DeckLayout::default();
        for shell in self.shells.drain(..) {
            shell.close();
        }
    }
}

impl DeckLayout {
    fn arrange(&self, area: Rect) -> Arrangement {
        Arrangement::new(&self.tree, self.view, area)
    }

    /// The layout with `new` next to the focused pane, and focused.
    fn with_new(&self, new: PaneId, placement: Placement, area: Rect) -> Option<Self> {
        let split = |direction| DeckLayout {
            tree: self.tree.clone().with_split(self.focus, direction, new),
            view: PaneView::Split,
            focus: new,
        };
        let fits = |layout: &DeckLayout| layout.arrange(area).view() == PaneView::Split;
        match placement {
            Placement::Split(direction) => Some(split(direction)).filter(fits),
            // Layered always fits; a split that does too lets the user switch views.
            Placement::Layered => {
                let layout = SplitDirection::ALL.into_iter().map(split).find(fits).unwrap_or_else(|| split(SplitDirection::Right));
                Some(DeckLayout { view: PaneView::Layered, ..layout })
            }
        }
    }

    fn remove(&mut self, pane: PaneId) {
        let heir = self.tree.remove(pane);
        if self.focus == pane {
            self.focus = heir.unwrap_or_default();
        }
    }

    fn next_pane(&self) -> PaneId {
        self.tree.panes().into_iter().skip_while(|&p| p != self.focus).nth(1).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect::new(0, 0, 78, 28);
    const RIGHT: Placement = Placement::Split(SplitDirection::Right);
    const BELOW: Placement = Placement::Split(SplitDirection::Below);

    fn two() -> [PaneId; 2] {
        let first = ShellId::default();
        [PaneId::Shell(first), PaneId::Shell(first.next())]
    }

    fn right_then_below() -> DeckLayout {
        let [a, b] = two();
        DeckLayout::default().with_new(a, RIGHT, AREA).unwrap().with_new(b, BELOW, AREA).unwrap()
    }

    #[test]
    fn focus_cycles_through_the_agent_and_every_terminal() {
        let [a, b] = two();
        let mut layout = right_then_below();
        assert_eq!(layout.focus, b, "a new terminal has the focus");
        for expected in [PaneId::Agent, a, b] {
            layout.focus = layout.next_pane();
            assert_eq!(layout.focus, expected);
        }
        assert_eq!(DeckLayout::default().next_pane(), PaneId::Agent);
    }

    #[test]
    fn closing_a_terminal_hands_its_focus_to_the_pane_it_was_split_with() {
        let [a, b] = two();
        let mut layout = right_then_below();
        layout.remove(b);
        assert_eq!(layout.focus, a);
        layout.remove(a);
        assert_eq!(layout, DeckLayout::default());

        let mut layout = DeckLayout { focus: PaneId::Agent, ..right_then_below() };
        layout.remove(b);
        assert_eq!(layout.focus, PaneId::Agent, "an unfocused terminal changes nothing");
    }

    #[test]
    fn a_split_without_room_is_refused_but_layered_always_works() {
        let [a, b] = two();
        let one = DeckLayout::default().with_new(a, RIGHT, AREA).unwrap();
        assert_eq!(one.with_new(b, RIGHT, AREA), None, "19 columns are too few");
        let layered = one.with_new(b, Placement::Layered, AREA).unwrap();
        assert_eq!(layered.arrange(AREA).view(), PaneView::Layered);
        assert_eq!(layered.tree, right_then_below().tree, "ready for the split view");
        assert!(one.with_new(b, Placement::Layered, Rect::ZERO).is_some());
    }

    #[test]
    fn splitting_leaves_the_layered_view() {
        let [a, b] = two();
        let layered = DeckLayout::default().with_new(a, Placement::Layered, AREA).unwrap();
        assert_eq!(layered.with_new(b, BELOW, AREA).unwrap().view, PaneView::Split);
    }
}
