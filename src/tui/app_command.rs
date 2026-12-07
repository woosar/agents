use std::path::PathBuf;

use crate::agents::{AgentId, AgentKind};
use crate::fleet::Conversation;
use crate::git::GitPlan;
use crate::shells::{Placement, ShellId};
use crate::style::Palette;

/// What a dialog asks the app to do once the user confirms it.
#[derive(Debug, Clone)]
pub enum AppCommand {
    /// Add the repository a directory belongs to (with all its worktrees), or the
    /// directory itself outside git.
    AddRepo(PathBuf),
    /// Show an agent in the pane.
    ActivateAgent(AgentId),
    /// Ask which agent CLI to start in a folder.
    ChooseAgentKind(PathBuf),
    StartAgent { cwd: PathBuf, kind: AgentKind, conversation: Conversation },
    CreateWorktree { repo: PathBuf, plan: GitPlan, path: PathBuf, start: Option<AgentKind> },
    MoveWorktree { repo: PathBuf, plan: GitPlan, from: PathBuf, to: PathBuf },
    RemoveWorktree { repo: PathBuf, plan: GitPlan, path: PathBuf },
    RenameAgent { agent: AgentId, name: String },
    /// Kill the agent and drop its entry; may offer to clean up its worktree.
    StopAgent(AgentId),
    /// Open a terminal next to the agent's focused pane.
    OpenShell { agent: AgentId, placement: Placement },
    CloseShell { agent: AgentId, shell: ShellId },
    RemoveRepo(PathBuf),
    PreviewTheme(&'static Palette),
    SetTheme(&'static Palette),
    Quit,
}
