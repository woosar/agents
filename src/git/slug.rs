/// The last path segment of a branch name with filesystem-unfriendly characters
/// replaced, e.g. `feat/retry logic` → `retry-logic`.
pub fn slug(name: &str) -> String {
    let last = name.trim().rsplit('/').next().unwrap_or(name);
    let slug: String = last
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '-' })
        .collect();
    if slug.is_empty() { "worktree".to_string() } else { slug }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_keep_the_last_segment() {
        assert_eq!(slug("feat/retry logic"), "retry-logic");
        assert_eq!(slug("v1.2"), "v1.2");
        assert_eq!(slug("/"), "worktree");
    }
}
