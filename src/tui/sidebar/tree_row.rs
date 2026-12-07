use std::path::PathBuf;

use crate::agents::AgentId;
use crate::fleet::Agent;
use crate::git::{Repo, same_path};

/// One line of the sidebar tree: repo → worktrees → agents. Rows name what they
/// show by identity (paths, ids), so a cursor survives refreshes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeRow {
    Repo(PathBuf),
    Worktree { repo: PathBuf, path: PathBuf },
    Agent(AgentId),
    /// Heading for agents whose folder belongs to no listed repo.
    Elsewhere,
}

impl TreeRow {
    /// The rows in display order. Repos keep the order they were added in;
    /// worktrees follow git's order (main first); agents their launch order.
    pub fn build(repos: &[Repo], agents: &[Agent]) -> Vec<TreeRow> {
        let mut rows = Vec::new();
        let mut placed: Vec<AgentId> = Vec::new();
        for repo in repos {
            rows.push(TreeRow::Repo(repo.root().to_path_buf()));
            for wt in repo.worktrees() {
                rows.push(TreeRow::Worktree { repo: repo.root().to_path_buf(), path: wt.path().to_path_buf() });
                let here: Vec<AgentId> = agents
                    .iter()
                    .filter(|a| !placed.contains(&a.id()))
                    .filter(|a| repo.worktree_containing(a.cwd()).is_some_and(|w| same_path(w.path(), wt.path())))
                    .map(Agent::id)
                    .collect();
                placed.extend(&here);
                rows.extend(here.into_iter().map(TreeRow::Agent));
            }
        }
        let rest: Vec<TreeRow> = agents.iter().filter(|a| !placed.contains(&a.id())).map(|a| TreeRow::Agent(a.id())).collect();
        if !rest.is_empty() {
            rows.push(TreeRow::Elsewhere);
            rows.extend(rest);
        }
        rows
    }

    pub fn agent(&self) -> Option<AgentId> {
        match self {
            TreeRow::Agent(id) => Some(*id),
            TreeRow::Repo(_) | TreeRow::Worktree { .. } | TreeRow::Elsewhere => None,
        }
    }

    /// The agents in display order: what `1`…`9` and `j`/`k` go through.
    pub fn agent_order(rows: &[TreeRow]) -> Vec<AgentId> {
        rows.iter().filter_map(TreeRow::agent).collect()
    }
}
