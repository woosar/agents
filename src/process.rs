//! Starting processes from the TUI.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

use portable_pty::CommandBuilder;

/// The file types Windows can start directly, in the order `cmd.exe` tries them.
const EXECUTABLE_EXTENSIONS: [&str; 4] = ["com", "exe", "bat", "cmd"];

/// Keeps a child process from flashing a console window when started from the
/// TUI on Windows.
pub fn hide_console(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

/// A command for `program` in a pseudo-terminal. On Windows the program is looked
/// up here: portable-pty would pick the extensionless shell script that npm puts
/// next to `copilot.cmd`, which Windows can't run.
pub fn pty_command(program: impl AsRef<OsStr>) -> CommandBuilder {
    let program = program.as_ref();
    let command = CommandBuilder::new(program);
    if !cfg!(windows) {
        return command;
    }
    // The builder's PATH, not ours: it includes changes made since we started.
    match command.get_env("PATH").and_then(|path| find_executable(Path::new(program), path)) {
        Some(found) if has_extension(&found, &["bat", "cmd"]) => batch_command(&found),
        Some(found) => CommandBuilder::new(found),
        None => command,
    }
}

/// Runs a batch file. Windows would also start it directly, but then `cmd.exe` gets
/// a line that starts with a quote, drops the outer quotes and splits a path like
/// `C:\Program Files` as soon as an argument is quoted too. `call` in front stops that.
fn batch_command(file: &Path) -> CommandBuilder {
    let mut command = CommandBuilder::new("cmd.exe");
    command.args(["/d", "/c", "call"]);
    command.arg(file);
    command
}

/// Whether this command runs through `cmd.exe`, which gives characters like `&` in
/// its arguments a meaning.
pub fn runs_in_cmd(command: &CommandBuilder) -> bool {
    cfg!(windows) && command.get_argv().first().and_then(|program| Path::new(program).file_stem()).is_some_and(|stem| stem.eq_ignore_ascii_case("cmd"))
}

fn find_executable(program: &Path, path: &OsStr) -> Option<PathBuf> {
    let names: Vec<PathBuf> = if has_extension(program, &EXECUTABLE_EXTENSIONS) {
        vec![program.to_path_buf()]
    } else {
        EXECUTABLE_EXTENSIONS.iter().map(|extension| with_appended(program, extension)).collect()
    };
    // Joining an absolute program gives that program, so those resolve here too.
    std::env::split_paths(path).flat_map(|dir| names.iter().map(move |name| dir.join(name))).find(|candidate| candidate.is_file())
}

fn has_extension(program: &Path, extensions: &[&str]) -> bool {
    program.extension().is_some_and(|actual| extensions.iter().any(|extension| actual.eq_ignore_ascii_case(extension)))
}

/// Appends instead of replacing, so `tool-1.2` becomes `tool-1.2.exe`.
fn with_appended(program: &Path, extension: &str) -> PathBuf {
    let mut name = program.as_os_str().to_os_string();
    name.push(".");
    name.push(extension);
    name.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_the_shell_script_npm_puts_next_to_the_cmd_file() {
        let root = std::env::temp_dir().join(format!("agents process {}", uuid::Uuid::new_v4().simple()));
        let (first, second) = (root.join("first"), root.join("second"));
        std::fs::create_dir_all(&first).unwrap();
        std::fs::create_dir_all(&second).unwrap();
        for file in [first.join("copilot"), first.join("copilot.cmd"), second.join("copilot.exe"), second.join("tool-1.2.exe")] {
            std::fs::write(file, "").unwrap();
        }
        let path = std::env::join_paths([&first, &second]).unwrap();
        let find = |program: &Path| find_executable(program, &path);
        assert_eq!(find(Path::new("copilot")), Some(first.join("copilot.cmd")));
        assert_eq!(find(&first.join("copilot")), Some(first.join("copilot.cmd")));
        assert_eq!(find(Path::new("copilot.exe")), Some(second.join("copilot.exe")));
        assert_eq!(find(Path::new("tool-1.2")), Some(second.join("tool-1.2.exe")));
        assert_eq!(find(Path::new("missing")), None);
        let _ = std::fs::remove_dir_all(root);
    }
}
