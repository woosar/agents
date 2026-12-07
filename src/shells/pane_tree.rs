use ratatui::layout::Rect;

use super::{PaneId, SplitDirection};

/// How an agent's panes divide their area: a single pane, or two halves that
/// are divided further on their own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaneTree {
    Leaf(PaneId),
    Split { direction: SplitDirection, first: Box<PaneTree>, second: Box<PaneTree> },
}

impl Default for PaneTree {
    fn default() -> Self {
        PaneTree::Leaf(PaneId::Agent)
    }
}

impl PaneTree {
    /// Halves the pane `target` and puts `new` right of or below it. All other
    /// panes stay where they are.
    #[must_use]
    pub fn with_split(self, target: PaneId, direction: SplitDirection, new: PaneId) -> Self {
        match self {
            PaneTree::Leaf(id) if id == target => {
                PaneTree::Split { direction, first: Box::new(PaneTree::Leaf(id)), second: Box::new(PaneTree::Leaf(new)) }
            }
            PaneTree::Leaf(_) => self,
            PaneTree::Split { direction: own, first, second } => PaneTree::Split {
                direction: own,
                first: Box::new(first.with_split(target, direction, new)),
                second: Box::new(second.with_split(target, direction, new)),
            },
        }
    }

    /// Takes a pane out; the other half of its split gets the space. Returns the
    /// first pane of that half, or `None` if the pane isn't in a split here.
    pub fn remove(&mut self, id: PaneId) -> Option<PaneId> {
        let PaneTree::Split { first, second, .. } = self else {
            return None;
        };
        let sibling = if **first == PaneTree::Leaf(id) {
            second
        } else if **second == PaneTree::Leaf(id) {
            first
        } else {
            return first.remove(id).or_else(|| second.remove(id));
        };
        *self = std::mem::take(&mut **sibling);
        Some(self.first_pane())
    }

    fn first_pane(&self) -> PaneId {
        match self {
            PaneTree::Leaf(id) => *id,
            PaneTree::Split { first, .. } => first.first_pane(),
        }
    }

    /// Every pane in screen order. New panes go after the one they split, so the
    /// agent is always first.
    pub fn panes(&self) -> Vec<PaneId> {
        self.cells(Rect::ZERO).into_iter().map(|(id, _)| id).collect()
    }

    /// Every pane with its part of `area`, in screen order.
    pub fn cells(&self, area: Rect) -> Vec<(PaneId, Rect)> {
        match self {
            PaneTree::Leaf(id) => vec![(*id, area)],
            PaneTree::Split { direction, first, second } => {
                let [a, b] = direction.halves(area);
                [first.cells(a), second.cells(b)].concat()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shells::ShellId;

    const AREA: Rect = Rect::new(32, 1, 141, 41);

    fn shells() -> [PaneId; 3] {
        let a = ShellId::default();
        [a, a.next(), a.next().next()].map(PaneId::Shell)
    }

    fn cell(tree: &PaneTree, id: PaneId) -> Rect {
        tree.cells(AREA).into_iter().find(|(p, _)| *p == id).unwrap().1
    }

    #[test]
    fn right_then_below_stacks_the_terminals_next_to_the_agent() {
        let [a, b, _] = shells();
        let one = PaneTree::default().with_split(PaneId::Agent, SplitDirection::Right, a);
        let two = one.clone().with_split(a, SplitDirection::Below, b);
        assert_eq!(cell(&two, PaneId::Agent), cell(&one, PaneId::Agent));
        assert_eq!(cell(&two, PaneId::Agent), Rect::new(32, 1, 70, 41));
        assert_eq!(cell(&two, a), Rect::new(103, 1, 70, 20));
        assert_eq!(cell(&two, b), Rect::new(103, 21, 70, 21));
    }

    #[test]
    fn splitting_the_agent_again_leaves_its_terminals_alone() {
        let [a, b, c] = shells();
        let before = PaneTree::default().with_split(PaneId::Agent, SplitDirection::Right, a).with_split(a, SplitDirection::Below, b);
        let after = before.clone().with_split(PaneId::Agent, SplitDirection::Below, c);
        assert_eq!(after.panes(), [PaneId::Agent, c, a, b]);
        assert_eq!((cell(&after, a), cell(&after, b)), (cell(&before, a), cell(&before, b)));
        let cells = after.cells(AREA);
        for (i, (_, x)) in cells.iter().enumerate() {
            assert_eq!(x.intersection(AREA), *x);
            assert!(cells[i + 1..].iter().all(|(_, y)| !x.intersects(*y)), "{cells:?}");
        }
    }

    #[test]
    fn a_removed_pane_gives_its_space_to_the_other_half() {
        let [a, b, c] = shells();
        let one = PaneTree::default().with_split(PaneId::Agent, SplitDirection::Right, a);
        let mut tree = one.clone().with_split(a, SplitDirection::Below, b);
        assert_eq!(tree.remove(c), None);
        assert_eq!(tree.remove(b), Some(a));
        assert_eq!(tree, one);
        assert_eq!(tree.remove(a), Some(PaneId::Agent));
        assert_eq!(tree, PaneTree::default());
        assert_eq!(tree.remove(PaneId::Agent), None);
    }
}
