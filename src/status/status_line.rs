use std::path::PathBuf;

use serde_json::Value;

/// Who provides Claude Code's status line in the agents started here. Passing
/// ours with `--settings` would replace the user's own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StatusLine {
    /// Ours, which prints nothing and reports usage to the TUI.
    #[default]
    Report,
    /// The user configured one, so usage isn't reported.
    UsersOwn,
}

impl StatusLine {
    /// Looks into the user's Claude settings, honoring `CLAUDE_CONFIG_DIR`. Read
    /// once at startup.
    pub fn from_environment() -> Self {
        let home = std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).or_else(|| dirs::home_dir().map(|h| h.join(".claude")));
        let settings = home.and_then(|h| std::fs::read_to_string(h.join("settings.json")).ok());
        StatusLine::for_settings(&settings.unwrap_or_default())
    }

    fn for_settings(text: &str) -> Self {
        let settings: Value = serde_json::from_str(text).unwrap_or_default();
        match settings.get("statusLine") {
            Some(line) if !line.is_null() => StatusLine::UsersOwn,
            Some(_) | None => StatusLine::Report,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_users_own_status_line_wins() {
        assert_eq!(StatusLine::for_settings(r#"{"statusLine": {"type": "command", "command": "x"}}"#), StatusLine::UsersOwn);
        assert_eq!(StatusLine::for_settings(r#"{"model": "opus"}"#), StatusLine::Report);
        assert_eq!(StatusLine::for_settings(""), StatusLine::Report);
    }
}
