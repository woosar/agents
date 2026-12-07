use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use portable_pty::CommandBuilder;

use crate::ipc::IpcEndpoint;
use crate::process::pty_command;
use crate::store::TerminalCommand;

/// Which shell new terminals run.
#[derive(Debug, Clone, Default)]
pub struct ShellCommand {
    program: Program,
    args: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
enum Program {
    /// The user's own shell, started as a login shell (`ComSpec` on Windows).
    #[default]
    Login,
    Named(PathBuf),
}

impl ShellCommand {
    /// The configured shell, or the system's usual one when none is configured.
    /// Reads `PATH`, so call it once at startup.
    pub fn detect(configured: &TerminalCommand) -> Self {
        let program = match configured.command() {
            Some(command) => Program::Named(command.into()),
            None if cfg!(windows) => find_powershell(std::env::var_os("PATH").as_deref()),
            None => Program::Login,
        };
        // A login shell takes no arguments from portable-pty: name it instead.
        let program = match program {
            Program::Login if !configured.args().is_empty() => Program::Named(CommandBuilder::new_default_prog().get_shell().into()),
            Program::Login | Program::Named(_) => program,
        };
        ShellCommand { program, args: configured.args().to_vec() }
    }

    /// The command for one terminal in `cwd`. It doesn't carry the hosted agent's
    /// variables: a CLI the user starts there by hand must not report as that agent.
    pub fn builder(&self, cwd: &Path) -> CommandBuilder {
        let mut command = match &self.program {
            Program::Login => CommandBuilder::new_default_prog(),
            Program::Named(program) => {
                let mut command = pty_command(program);
                command.args(&self.args);
                command
            }
        };
        command.cwd(cwd);
        for name in [IpcEndpoint::ENV, IpcEndpoint::AGENT_ENV, "CLAUDECODE"] {
            command.env_remove(name);
        }
        if cfg!(unix) {
            // What our emulator understands, whatever terminal the TUI runs in.
            command.env("TERM", "xterm-256color");
        }
        command
    }

    /// The shell's short name: `zsh`, `powershell`, `cmd`.
    pub fn label(&self) -> String {
        let program = match &self.program {
            Program::Login => PathBuf::from(CommandBuilder::new_default_prog().get_shell()),
            Program::Named(program) => program.clone(),
        };
        program.file_stem().map_or_else(|| "shell".into(), |stem| stem.to_string_lossy().to_lowercase())
    }
}

/// PowerShell 7 if installed, else Windows PowerShell, else `ComSpec`.
fn find_powershell(path: Option<&OsStr>) -> Program {
    let dirs: Vec<PathBuf> = path.map(|p| std::env::split_paths(p).collect()).unwrap_or_default();
    ["pwsh.exe", "powershell.exe"]
        .iter()
        .find_map(|name| dirs.iter().map(|dir| dir.join(name)).find(|candidate| candidate.exists()))
        .map_or(Program::Login, Program::Named)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_powershell_7_then_windows_powershell_then_the_default() {
        let root = std::env::temp_dir().join(format!("agents-shell-{}", uuid::Uuid::new_v4().simple()));
        let (old, new) = (root.join("old"), root.join("new"));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(&new).unwrap();
        let path = std::env::join_paths([&old, &new]).unwrap();
        assert_eq!(find_powershell(Some(&path)), Program::Login);
        std::fs::write(old.join("powershell.exe"), "").unwrap();
        assert_eq!(find_powershell(Some(&path)), Program::Named(old.join("powershell.exe")));
        std::fs::write(new.join("pwsh.exe"), "").unwrap();
        assert_eq!(find_powershell(Some(&path)), Program::Named(new.join("pwsh.exe")));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn terminals_do_not_pose_as_the_hosted_agent() {
        let command = ShellCommand::default().builder(Path::new("."));
        assert!(command.get_env(IpcEndpoint::ENV).is_none());
        assert!(command.get_env(IpcEndpoint::AGENT_ENV).is_none());
    }

    #[test]
    fn labels_are_the_bare_program_name() {
        let shell = ShellCommand { program: Program::Named("some/dir/PowerShell.exe".into()), args: Vec::new() };
        assert_eq!(shell.label(), "powershell");
    }
}
