use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand};

use crate::agents::AgentKind;

/// A terminal multiplexer for coding agents: Claude Code and GitHub Copilot CLI
/// side by side, grouped by repository and worktree, with live status.
#[derive(Debug, Clone, Parser)]
#[command(version, about)]
pub struct Cli {
    /// A folder to add on start. One inside a git repository or worktree adds the whole repository.
    path: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Command>,
}

impl Cli {
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn command(&self) -> Option<&Command> {
        self.command.as_ref()
    }
}

#[derive(Debug, Clone, Subcommand)]
pub enum Command {
    /// Forwards a hook event from an agent CLI to the running TUI (used by the
    /// generated hook configuration; reads the event's JSON from stdin).
    #[command(hide = true)]
    Hook { kind: AgentKind, event: String },
    /// Forwards the account's usage from Claude Code to the running TUI (used by
    /// the generated settings; reads the status line JSON from stdin).
    #[command(hide = true)]
    Statusline,
    /// Hands this agent's work to a fresh agent (run by the agent itself, from
    /// inside the TUI): the TUI starts a new agent of the same kind in the same
    /// folder and gives it the note as its first prompt.
    Handoff {
        /// A file holding the handoff note; without one (or with `-`) the note is read from stdin.
        file: Option<PathBuf>,
        /// A name for the new agent; by default the old name with the next number.
        #[arg(long)]
        name: Option<String>,
    },
}
