use std::path::Path;

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::agents::AgentKind;

/// What `config.toml` looks like when the tool creates it.
const TEMPLATE: &str = r#"# agents configuration. Delete a line to get the default back.

# The key that starts a command. Examples: "ctrl-space", "ctrl-b", "ctrl-a".
# macOS may use ctrl-space to switch input sources: turn that off or pick another key.
prefix = "ctrl-space"

# Untracked files copied into new worktrees when they exist in the source checkout.
copy_files = [".env", ".env.local"]

[claude]
command = "claude"
args = []
# "inject" passes status hooks to each launch (--settings); "off" relies on output only.
hooks = "inject"

[copilot]
command = "copilot"
args = []
# "inject" passes status hooks to each launch (--plugin-dir); "off" relies on output only.
hooks = "inject"

# The shell that prefix t opens next to an agent.
[terminal]
# Empty = your default shell (PowerShell on Windows). Examples: "cmd.exe", "powershell.exe", "bash", "zsh".
command = ""
args = []
"#;

/// The user's settings from `config.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    prefix: String,
    copy_files: Vec<String>,
    claude: AgentCommand,
    copilot: AgentCommand,
    terminal: TerminalCommand,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            prefix: "ctrl-space".into(),
            copy_files: vec![".env".into(), ".env.local".into()],
            claude: AgentCommand::new("claude"),
            copilot: AgentCommand::new("copilot"),
            terminal: TerminalCommand::default(),
        }
    }
}

impl Config {
    /// Reads the config, writing the commented template first if there is none.
    pub fn load_or_create(path: &Path) -> Result<Self> {
        if !path.exists() {
            std::fs::write(path, TEMPLATE).with_context(|| format!("writing {}", path.display()))?;
        }
        let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        toml::from_str(&text).with_context(|| format!("{} is not valid", path.display()))
    }

    pub fn prefix(&self) -> &str {
        &self.prefix
    }

    pub fn copy_files(&self) -> &[String] {
        &self.copy_files
    }

    pub fn terminal(&self) -> &TerminalCommand {
        &self.terminal
    }

    pub fn command(&self, kind: AgentKind) -> &AgentCommand {
        match kind {
            AgentKind::Claude => &self.claude,
            AgentKind::Copilot => &self.copilot,
        }
    }

    /// The program to start for `kind`; the CLI's usual name when not configured.
    pub fn program(&self, kind: AgentKind) -> &str {
        let configured = self.command(kind).command.trim();
        if configured.is_empty() { kind.label() } else { configured }
    }
}

/// How to start one agent CLI.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AgentCommand {
    command: String,
    args: Vec<String>,
    hooks: HookInjection,
}

impl Default for AgentCommand {
    fn default() -> Self {
        AgentCommand::new("")
    }
}

impl AgentCommand {
    fn new(command: &str) -> Self {
        AgentCommand { command: command.into(), args: Vec::new(), hooks: HookInjection::Inject }
    }

    pub fn args(&self) -> &[String] {
        &self.args
    }

    pub fn hooks(&self) -> HookInjection {
        self.hooks
    }
}

/// Which shell to run in terminals next to an agent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TerminalCommand {
    command: String,
    args: Vec<String>,
}

impl TerminalCommand {
    /// The configured program, or `None` for the system's default shell.
    pub fn command(&self) -> Option<&str> {
        Some(self.command.trim()).filter(|c| !c.is_empty())
    }

    pub fn args(&self) -> &[String] {
        &self.args
    }
}

/// Whether launches get status hooks passed on their command line.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HookInjection {
    #[default]
    Inject,
    Off,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_template_parses_to_the_defaults() {
        let parsed: Config = toml::from_str(TEMPLATE).unwrap();
        assert_eq!(parsed, Config::default());
    }

    #[test]
    fn missing_keys_fall_back_to_defaults() {
        let parsed: Config = toml::from_str("[copilot]\nhooks = \"off\"\n").unwrap();
        assert_eq!(parsed.command(AgentKind::Copilot).hooks(), HookInjection::Off);
        assert_eq!(parsed.program(AgentKind::Copilot), "copilot");
        assert_eq!(parsed.prefix(), "ctrl-space");
        assert_eq!(parsed.terminal().command(), None);
    }
}
