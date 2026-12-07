use std::fmt;

use serde::{Deserialize, Serialize};

/// The agent CLIs this tool can host. A closed set: adding one means adding a
/// variant and handling it at every `match`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum AgentKind {
    #[default]
    Claude,
    Copilot,
}

impl AgentKind {
    pub const ALL: [AgentKind; 2] = [AgentKind::Claude, AgentKind::Copilot];

    /// Short lowercase name, used for default agent names and on the command line.
    pub fn label(self) -> &'static str {
        match self {
            AgentKind::Claude => "claude",
            AgentKind::Copilot => "copilot",
        }
    }

    /// What the UI calls the product.
    pub fn title(self) -> &'static str {
        match self {
            AgentKind::Claude => "Claude Code",
            AgentKind::Copilot => "GitHub Copilot CLI",
        }
    }
}

impl fmt::Display for AgentKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}
