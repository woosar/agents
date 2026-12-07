use std::path::{Path, PathBuf};

use portable_pty::CommandBuilder;

use super::{SessionPlan, SessionStore};
use crate::agents::{AgentId, AgentKind, SessionId};
use crate::ipc::IpcEndpoint;
use crate::process::{pty_command, runs_in_cmd};
use crate::status::HookFiles;
use crate::store::{Config, HookInjection};

/// Everything needed to start an agent: the configured commands, the generated
/// hook files, the endpoint the hooks report to, where the CLIs keep their
/// conversations and this executable (which agents run to report back).
#[derive(Debug, Clone, Default)]
pub struct LaunchContext {
    config: Config,
    hooks: HookFiles,
    endpoint: IpcEndpoint,
    sessions: SessionStore,
    exe: PathBuf,
}

impl LaunchContext {
    pub fn new(config: Config, hooks: HookFiles, endpoint: IpcEndpoint, sessions: SessionStore, exe: PathBuf) -> Self {
        LaunchContext { config, hooks, endpoint, sessions, exe }
    }

    /// The `agents` executable, as the agents' processes can run it.
    pub fn exe(&self) -> &Path {
        &self.exe
    }

    /// Whether the CLI saved a conversation with this id, so it can be resumed.
    pub fn has_conversation(&self, kind: AgentKind, id: &SessionId) -> bool {
        self.sessions.has_conversation(kind, id)
    }

    /// The full command for one launch; `name` labels a new Claude session.
    pub fn command(&self, kind: AgentKind, agent: AgentId, cwd: &Path, plan: &SessionPlan, name: &str) -> CommandBuilder {
        let mut command = pty_command(self.config.program(kind));
        let name = if runs_in_cmd(&command) { without_cmd_syntax(name) } else { name.to_string() };
        command.args(self.args(kind, plan, &name));
        command.cwd(cwd);
        command.env(IpcEndpoint::ENV, self.endpoint.to_string());
        command.env(IpcEndpoint::AGENT_ENV, agent.to_string());
        // Claude Code refuses to start when it thinks it runs inside itself.
        command.env_remove("CLAUDECODE");
        command
    }

    fn args(&self, kind: AgentKind, plan: &SessionPlan, name: &str) -> Vec<String> {
        let configured = self.config.command(kind);
        let mut args: Vec<String> = configured.args().to_vec();
        if configured.hooks() == HookInjection::Inject {
            args.extend(self.hooks.launch_args(kind));
        }
        args.extend(session_args(kind, plan));
        if kind == AgentKind::Claude && matches!(plan, SessionPlan::Assign(_)) {
            args.extend(["-n".to_string(), name.to_string()]);
        }
        args
    }
}

/// The name without characters `cmd.exe` acts on. Agents name their successors,
/// so a name must not be able to run a command.
fn without_cmd_syntax(name: &str) -> String {
    name.replace(|c: char| c.is_control() || "&|<>^%!\"()".contains(c), "_")
}

fn session_args(kind: AgentKind, plan: &SessionPlan) -> Vec<String> {
    match (kind, plan) {
        (AgentKind::Claude, SessionPlan::Assign(id)) => vec!["--session-id".into(), id.to_string()],
        (AgentKind::Claude, SessionPlan::Resume(id)) => vec!["--resume".into(), id.to_string()],
        (AgentKind::Copilot, SessionPlan::Resume(id)) => vec![format!("--resume={id}")],
        (AgentKind::Claude | AgentKind::Copilot, SessionPlan::Pick) => vec!["--resume".into()],
        (AgentKind::Copilot, SessionPlan::Assign(_)) | (AgentKind::Claude | AgentKind::Copilot, SessionPlan::Fresh) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::SessionId;

    #[test]
    fn names_cannot_carry_cmd_syntax() {
        assert_eq!(without_cmd_syntax("fix \"a\"&calc %PATH%"), "fix _a__calc _PATH_");
        assert_eq!(without_cmd_syntax("größe-fix 2"), "größe-fix 2");
    }

    #[test]
    fn session_flags_per_cli() {
        let id = SessionId::try_from("abc").unwrap();
        assert_eq!(session_args(AgentKind::Claude, &SessionPlan::Assign(id.clone())), ["--session-id", "abc"]);
        assert_eq!(session_args(AgentKind::Claude, &SessionPlan::Resume(id.clone())), ["--resume", "abc"]);
        assert_eq!(session_args(AgentKind::Copilot, &SessionPlan::Resume(id)), ["--resume=abc"]);
        assert!(session_args(AgentKind::Copilot, &SessionPlan::Fresh).is_empty());
        for kind in AgentKind::ALL {
            assert_eq!(session_args(kind, &SessionPlan::Pick), ["--resume"]);
        }
    }
}
