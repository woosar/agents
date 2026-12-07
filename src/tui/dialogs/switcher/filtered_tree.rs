use crate::tui::dialogs::fuzzy::rank;

/// The rows of a tree that a query keeps: every match plus its ancestors, in
/// tree order, so each match is shown where it lives.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilteredTree {
    /// Indices into the tree, in tree order.
    rows: Vec<usize>,
    /// Per tree index: whether it matched (ancestors kept for context did not).
    matched: Vec<bool>,
    /// The best match.
    best: Option<usize>,
}

impl FilteredTree {
    /// `searches[i]` is the text row `i` is matched on; `parents[i]` its parent row.
    pub fn new(searches: &[String], parents: &[Option<usize>], query: &str) -> Self {
        let ranked = rank(query, searches);
        let mut matched = vec![false; searches.len()];
        let mut shown = vec![false; searches.len()];
        for &i in &ranked {
            matched[i] = true;
            let mut at = Some(i);
            while let Some(row) = at.filter(|&r| !shown[r]) {
                shown[row] = true;
                at = parents[row];
            }
        }
        let rows = (0..searches.len()).filter(|&i| shown[i]).collect();
        FilteredTree { rows, matched, best: ranked.first().copied() }
    }

    pub fn rows(&self) -> &[usize] {
        &self.rows
    }

    pub fn is_match(&self, index: usize) -> bool {
        self.matched.get(index).copied().unwrap_or(false)
    }

    pub fn best(&self) -> Option<usize> {
        self.best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// api → main → claude; api → retry → fixer; web → main
    fn tree() -> (Vec<String>, Vec<Option<usize>>) {
        let searches = ["api", "api/main", "api/main/claude", "api/retry", "api/retry/fixer", "web", "web/main"];
        let parents = vec![None, Some(0), Some(1), Some(0), Some(3), None, Some(5)];
        (searches.iter().map(|s| s.to_string()).collect(), parents)
    }

    #[test]
    fn empty_query_keeps_everything() {
        let (s, p) = tree();
        let f = FilteredTree::new(&s, &p, "");
        assert_eq!(f.rows(), [0, 1, 2, 3, 4, 5, 6]);
        assert_eq!(f.best(), Some(0));
    }

    #[test]
    fn a_match_keeps_its_ancestors_in_tree_order() {
        let (s, p) = tree();
        let f = FilteredTree::new(&s, &p, "fixer");
        assert_eq!(f.rows(), [0, 3, 4]);
        assert_eq!(f.best(), Some(4));
        assert!(f.is_match(4));
        assert!(!f.is_match(0), "the repo is shown for context only");
    }

    #[test]
    fn a_repo_name_keeps_its_subtree() {
        let (s, p) = tree();
        let f = FilteredTree::new(&s, &p, "web");
        assert_eq!(f.rows(), [5, 6]);
        assert_eq!(f.best(), Some(5));
        assert!(FilteredTree::new(&s, &p, "zzz").rows().is_empty());
    }
}
