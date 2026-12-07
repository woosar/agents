use std::path::{Path, PathBuf};

use crate::agents::{AgentKind, SessionId};

/// Where the agent CLIs keep their conversations, to check before resuming one:
/// a CLI only saves a conversation once something was actually sent, so an id
/// handed out at launch may never have been written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionStore {
    /// `~/.claude/projects`: one folder per working directory, `<id>.jsonl` inside.
    claude_projects: Option<PathBuf>,
    /// `~/.copilot/session-state`: one folder per session id.
    copilot_sessions: Option<PathBuf>,
}

impl SessionStore {
    pub fn new(claude_home: Option<PathBuf>, copilot_home: Option<PathBuf>) -> Self {
        SessionStore {
            claude_projects: claude_home.map(|h| h.join("projects")),
            copilot_sessions: copilot_home.map(|h| h.join("session-state")),
        }
    }

    /// The standard locations, honoring `CLAUDE_CONFIG_DIR` and `COPILOT_HOME`.
    /// Read once at startup.
    pub fn from_environment() -> Self {
        let home = dirs::home_dir();
        let claude = std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).or_else(|| home.as_ref().map(|h| h.join(".claude")));
        let copilot = std::env::var_os("COPILOT_HOME").map(PathBuf::from).or_else(|| home.as_ref().map(|h| h.join(".copilot")));
        SessionStore::new(claude, copilot)
    }

    /// Whether the CLI has a saved conversation with this id.
    pub fn has_conversation(&self, kind: AgentKind, id: &SessionId) -> bool {
        match kind {
            AgentKind::Claude => self.claude_projects.as_deref().is_some_and(|dir| claude_has(dir, id)),
            AgentKind::Copilot => self.copilot_sessions.as_deref().is_some_and(|dir| dir.join(id.to_string()).exists()),
        }
    }
}

/// Claude names project folders after the working directory with every
/// non-alphanumeric character replaced; searching all of them avoids
/// depending on that encoding.
fn claude_has(projects: &Path, id: &SessionId) -> bool {
    let file = format!("{id}.jsonl");
    std::fs::read_dir(projects)
        .map(|entries| entries.filter_map(Result::ok).any(|e| e.path().join(&file).is_file()))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_only_conversations_that_were_written() {
        let root = std::env::temp_dir().join(format!("agents-store-{}", uuid::Uuid::new_v4().simple()));
        let saved = SessionId::generate();
        let never_saved = SessionId::generate();
        std::fs::create_dir_all(root.join("claude/projects/C--DEV-api")).unwrap();
        std::fs::write(root.join(format!("claude/projects/C--DEV-api/{saved}.jsonl")), "{}").unwrap();
        std::fs::create_dir_all(root.join(format!("copilot/session-state/{saved}"))).unwrap();
        let store = SessionStore::new(Some(root.join("claude")), Some(root.join("copilot")));
        assert!(store.has_conversation(AgentKind::Claude, &saved));
        assert!(!store.has_conversation(AgentKind::Claude, &never_saved));
        assert!(store.has_conversation(AgentKind::Copilot, &saved));
        assert!(!store.has_conversation(AgentKind::Copilot, &never_saved));
        assert!(!SessionStore::default().has_conversation(AgentKind::Claude, &saved));
        let _ = std::fs::remove_dir_all(root);
    }
}
