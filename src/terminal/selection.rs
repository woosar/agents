/// A text selection over the visible terminal view, from an anchor cell to the
/// cursor cell, in reading order (rows wrap like text, not a rectangle).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Selection {
    anchor: (u16, u16),
    cursor: (u16, u16),
}

impl Selection {
    pub fn new(anchor: (u16, u16), cursor: (u16, u16)) -> Self {
        Selection { anchor, cursor }
    }

    /// Start and end cell, the earlier one first.
    pub fn ordered(&self) -> ((u16, u16), (u16, u16)) {
        if self.anchor <= self.cursor { (self.anchor, self.cursor) } else { (self.cursor, self.anchor) }
    }

    pub fn contains(&self, row: u16, col: u16) -> bool {
        let (start, end) = self.ordered();
        (row, col) >= start && (row, col) <= end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_in_reading_order_either_way_round() {
        let s = Selection::new((2, 5), (1, 3));
        assert_eq!(s.ordered(), ((1, 3), (2, 5)));
        assert!(s.contains(1, 70), "the rest of the first row");
        assert!(s.contains(2, 0));
        assert!(!s.contains(1, 2));
        assert!(!s.contains(2, 6));
    }
}
