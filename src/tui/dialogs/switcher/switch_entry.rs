use std::path::PathBuf;

use crate::tui::sidebar::{StatusBadge, TreeRow};

/// How deep a row sits in the repo → worktree → agent tree.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Depth {
    /// A repo, or the heading for agents outside any repo.
    #[default]
    Group,
    Worktree,
    Agent,
}

/// One row of the switcher, captured from the sidebar tree when it opens.
#[derive(Debug, Clone)]
pub struct SwitchEntry {
    row: TreeRow,
    label: String,
    note: String,
    badge: Option<StatusBadge>,
    /// Where "+ new agent" starts one for this row.
    start_in: Option<PathBuf>,
}

impl SwitchEntry {
    pub fn new(row: TreeRow, label: impl Into<String>) -> Self {
        SwitchEntry { row, label: label.into(), note: String::new(), badge: None, start_in: None }
    }

    /// Text shown dimmed beside the label.
    #[must_use]
    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.note = note.into();
        self
    }

    /// An agent's status.
    #[must_use]
    pub fn with_badge(mut self, badge: StatusBadge) -> Self {
        self.badge = Some(badge);
        self
    }

    /// The folder new agents for this repo or worktree start in.
    #[must_use]
    pub fn with_start_in(mut self, dir: PathBuf) -> Self {
        self.start_in = Some(dir);
        self
    }

    pub fn row(&self) -> &TreeRow {
        &self.row
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn note(&self) -> &str {
        &self.note
    }

    pub fn badge(&self) -> Option<&StatusBadge> {
        self.badge.as_ref()
    }

    pub fn start_in(&self) -> Option<&PathBuf> {
        self.start_in.as_ref()
    }

    pub fn depth(&self) -> Depth {
        match self.row {
            TreeRow::Repo(_) | TreeRow::Elsewhere => Depth::Group,
            TreeRow::Worktree { .. } => Depth::Worktree,
            TreeRow::Agent(_) => Depth::Agent,
        }
    }
}
