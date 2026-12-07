use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::agents::{AgentKind, SessionId};
use crate::git::same_path;
use crate::usage::UsageReport;

/// How many recently used directories the picker remembers.
const RECENT_LIMIT: usize = 30;

/// What the tool remembers between runs. Written by the tool only; the shape is
/// internal to this crate.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    theme: Option<String>,
    repos: Vec<PathBuf>,
    recent_dirs: Vec<PathBuf>,
    agents: Vec<SavedAgent>,
    created_worktrees: Vec<PathBuf>,
    usage: UsageReport,
}

impl State {
    /// Reads the state file; a missing or unreadable file starts fresh.
    pub fn load(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else {
            return State::default();
        };
        serde_json::from_str(&text).unwrap_or_else(|e| {
            tracing::warn!("ignoring unreadable state file {}: {e}", path.display());
            State::default()
        })
    }

    /// Writes atomically: to a temp file first, then renamed over the old one.
    pub fn save(&self, path: &Path) -> Result<()> {
        let temp = path.with_extension("json.tmp");
        std::fs::write(&temp, serde_json::to_string_pretty(self)?).with_context(|| format!("writing {}", temp.display()))?;
        std::fs::rename(&temp, path).with_context(|| format!("replacing {}", path.display()))
    }

    pub fn theme(&self) -> Option<&str> {
        self.theme.as_deref()
    }

    pub fn set_theme(&mut self, id: String) {
        self.theme = Some(id);
    }

    pub fn repos(&self) -> &[PathBuf] {
        &self.repos
    }

    pub fn add_repo(&mut self, root: &Path) {
        if !self.repos.iter().any(|r| same_path(r, root)) {
            self.repos.push(root.to_path_buf());
        }
    }

    pub fn remove_repo(&mut self, root: &Path) {
        self.repos.retain(|r| !same_path(r, root));
    }

    pub fn recent_dirs(&self) -> &[PathBuf] {
        &self.recent_dirs
    }

    /// Moves `dir` to the front of the recent list.
    pub fn touch_recent(&mut self, dir: &Path) {
        self.recent_dirs.retain(|d| !same_path(d, dir));
        self.recent_dirs.insert(0, dir.to_path_buf());
        self.recent_dirs.truncate(RECENT_LIMIT);
    }

    pub fn agents(&self) -> &[SavedAgent] {
        &self.agents
    }

    pub fn set_agents(&mut self, agents: Vec<SavedAgent>) {
        self.agents = agents;
    }

    /// The account's usage as last reported.
    pub fn usage(&self) -> UsageReport {
        self.usage
    }

    pub fn set_usage(&mut self, usage: UsageReport) {
        self.usage = usage;
    }

    pub fn is_created_worktree(&self, path: &Path) -> bool {
        self.created_worktrees.iter().any(|p| same_path(p, path))
    }

    pub fn mark_created_worktree(&mut self, path: &Path) {
        if !self.is_created_worktree(path) {
            self.created_worktrees.push(path.to_path_buf());
        }
    }

    pub fn forget_worktree(&mut self, path: &Path) {
        self.created_worktrees.retain(|p| !same_path(p, path));
    }
}

/// An agent to offer for restoring on the next start.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedAgent {
    kind: AgentKind,
    name: String,
    cwd: PathBuf,
    session: Option<SessionId>,
}

impl SavedAgent {
    pub fn new(kind: AgentKind, name: String, cwd: PathBuf, session: Option<SessionId>) -> Self {
        SavedAgent { kind, name, cwd, session }
    }

    pub fn kind(&self) -> AgentKind {
        self.kind
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn cwd(&self) -> &Path {
        &self.cwd
    }

    pub fn session(&self) -> Option<&SessionId> {
        self.session.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_the_file() {
        let path = std::env::temp_dir().join(format!("agents-state-{}.json", uuid::Uuid::new_v4().simple()));
        let mut state = State::default();
        state.set_theme("kanagawa light".into());
        state.add_repo(Path::new("C:/DEV/api"));
        state.add_repo(Path::new("C:/DEV/api/"));
        state.touch_recent(Path::new("C:/DEV/a"));
        state.touch_recent(Path::new("C:/DEV/b"));
        state.touch_recent(Path::new("C:/DEV/a"));
        state.mark_created_worktree(Path::new("C:/DEV/api.wt/x"));
        state.set_agents(vec![SavedAgent::new(AgentKind::Copilot, "copilot".into(), "C:/DEV/api".into(), None)]);
        state.save(&path).unwrap();
        let loaded = State::load(&path);
        assert_eq!(loaded, state);
        assert_eq!(loaded.repos().len(), 1);
        assert_eq!(loaded.recent_dirs()[0], Path::new("C:/DEV/a"));
        assert!(loaded.is_created_worktree(Path::new("C:/DEV/api.wt/x/")));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_missing_file_starts_fresh() {
        assert_eq!(State::load(Path::new("Z:/does/not/exist.json")), State::default());
    }
}
