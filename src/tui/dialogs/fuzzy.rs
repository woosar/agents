//! Fuzzy filtering for the pickers.

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};

/// Indices of `items` matching `query`, best first; an exact match always leads
/// and equal scores keep the original order. An empty query keeps everything.
pub fn rank(query: &str, items: &[String]) -> Vec<usize> {
    let query = query.trim();
    if query.is_empty() {
        return (0..items.len()).collect();
    }
    let mut matcher = Matcher::new(Config::DEFAULT.match_paths());
    let pattern = Pattern::parse(query, CaseMatching::Smart, Normalization::Smart);
    let mut buf = Vec::new();
    let mut scored: Vec<(bool, u32, usize)> = items
        .iter()
        .enumerate()
        .filter_map(|(i, item)| pattern.score(Utf32Str::new(item, &mut buf), &mut matcher).map(|s| (item == query, s, i)))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(a.2.cmp(&b.2)));
    scored.into_iter().map(|(_, _, i)| i).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_first_then_fuzzy() {
        let items: Vec<String> = ["feat/retry", "retry", "main"].iter().map(|s| s.to_string()).collect();
        assert_eq!(rank("retry", &items), [1, 0]);
        assert_eq!(rank("", &items), [0, 1, 2]);
        assert!(rank("zzz", &items).is_empty());
    }
}
