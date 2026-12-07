use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::{Map, Value, json};

use super::StatusLine;
use crate::agents::AgentKind;

/// Claude Code hook events the TUI listens to.
const CLAUDE_EVENTS: [&str; 7] =
    ["SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse", "PermissionRequest", "Notification", "Stop"];
/// Copilot CLI hook events the TUI listens to (camelCase names: their payloads
/// carry `sessionId`).
const COPILOT_EVENTS: [&str; 8] = [
    "sessionStart",
    "userPromptSubmitted",
    "preToolUse",
    "postToolUse",
    "permissionRequest",
    "notification",
    "agentStop",
    "errorOccurred",
];

/// The generated files that inject status hooks into one launch of an agent CLI,
/// without touching the user's own configuration: a settings file for
/// `claude --settings` and a plugin directory for `copilot --plugin-dir`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HookFiles {
    claude_settings: PathBuf,
    copilot_plugin: PathBuf,
}

impl HookFiles {
    /// Writes the files into `dir`; every hook runs `exe hook <kind> <event>`,
    /// the status line `exe statusline`.
    pub fn write(dir: &Path, exe: &Path, status_line: StatusLine) -> Result<Self> {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        let exe = exe.to_string_lossy().replace('\\', "/");

        let claude_settings = dir.join("claude-settings.json");
        write_json(&claude_settings, &claude_settings_json(&exe, status_line))?;

        let copilot_plugin = dir.join("copilot-plugin");
        std::fs::create_dir_all(&copilot_plugin)?;
        write_json(
            &copilot_plugin.join("plugin.json"),
            &json!({
                "name": "agents-status",
                "description": "Reports agent status to the agents TUI",
                "version": env!("CARGO_PKG_VERSION"),
            }),
        )?;
        write_json(&copilot_plugin.join("hooks.json"), &copilot_hooks_json(&exe))?;

        Ok(HookFiles { claude_settings, copilot_plugin })
    }

    /// The command-line arguments that load the hooks into a CLI of `kind`.
    pub fn launch_args(&self, kind: AgentKind) -> Vec<String> {
        match kind {
            AgentKind::Claude => vec!["--settings".into(), self.claude_settings.to_string_lossy().into_owned()],
            AgentKind::Copilot => vec!["--plugin-dir".into(), self.copilot_plugin.to_string_lossy().into_owned()],
        }
    }
}

fn write_json(path: &Path, value: &Value) -> Result<()> {
    let text = serde_json::to_string_pretty(value)?;
    std::fs::write(path, text).with_context(|| format!("writing {}", path.display()))
}

fn claude_settings_json(exe: &str, status_line: StatusLine) -> Value {
    let hooks: Map<String, Value> = CLAUDE_EVENTS
        .iter()
        .map(|event| {
            let handler = json!({
                "type": "command",
                "command": format!("\"{exe}\" hook claude {event}"),
                "timeout": 5,
            });
            (event.to_string(), json!([{ "hooks": [handler] }]))
        })
        .collect();
    match status_line {
        StatusLine::Report => json!({ "hooks": hooks, "statusLine": { "type": "command", "command": status_line_command(exe) } }),
        StatusLine::UsersOwn => json!({ "hooks": hooks }),
    }
}

/// Quoted only when needed: without Git Bash, Claude Code runs the status line in
/// PowerShell, where a quoted path alone is a string and not a command.
fn status_line_command(exe: &str) -> String {
    if exe.contains(|c: char| !c.is_ascii_alphanumeric() && !"/:._-".contains(c)) {
        format!("\"{exe}\" statusline")
    } else {
        format!("{exe} statusline")
    }
}

fn copilot_hooks_json(exe: &str) -> Value {
    let hooks: Map<String, Value> = COPILOT_EVENTS
        .iter()
        .map(|event| {
            let handler = json!({
                "type": "command",
                "bash": format!("\"{exe}\" hook copilot {event}"),
                "powershell": format!("& \"{exe}\" hook copilot {event}"),
                "timeoutSec": 5,
            });
            (event.to_string(), json!([handler]))
        })
        .collect();
    json!({ "version": 1, "hooks": hooks })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_settings_register_every_event_with_our_command() {
        let v = claude_settings_json("C:/x/agents.exe", StatusLine::Report);
        for event in CLAUDE_EVENTS {
            let cmd = v["hooks"][event][0]["hooks"][0]["command"].as_str().unwrap();
            assert_eq!(cmd, format!("\"C:/x/agents.exe\" hook claude {event}"));
        }
    }

    #[test]
    fn the_status_line_is_ours_unless_the_user_has_one() {
        let command = |exe, line| claude_settings_json(exe, line)["statusLine"]["command"].as_str().map(str::to_string);
        assert_eq!(command("C:/x/agents.exe", StatusLine::Report).unwrap(), "C:/x/agents.exe statusline");
        assert_eq!(command("C:/my x/agents.exe", StatusLine::Report).unwrap(), "\"C:/my x/agents.exe\" statusline");
        assert_eq!(command("C:/x/agents.exe", StatusLine::UsersOwn), None);
    }

    #[test]
    fn copilot_plugin_has_both_shell_forms() {
        let v = copilot_hooks_json("C:/x/agents.exe");
        assert_eq!(v["version"], 1);
        let h = &v["hooks"]["agentStop"][0];
        assert_eq!(h["powershell"], "& \"C:/x/agents.exe\" hook copilot agentStop");
        assert_eq!(h["bash"], "\"C:/x/agents.exe\" hook copilot agentStop");
    }
}
