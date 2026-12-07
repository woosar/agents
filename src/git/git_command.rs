//! Running git and comparing the paths it prints.

use std::path::{Component, MAIN_SEPARATOR_STR, Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Result, bail};

use crate::process::hide_console;

/// Runs `git -C <cwd> <args>` and returns stdout. A non-zero exit becomes an error
/// carrying git's own message.
pub fn git(cwd: &Path, args: &[&str]) -> Result<String> {
    let mut command = Command::new("git");
    command.arg("-C").arg(cwd).args(args).stdin(Stdio::null());
    hide_console(&mut command);
    let output = command.output()?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let message = stderr.trim();
        bail!("git {}: {}", args.join(" "), if message.is_empty() { "failed" } else { message });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// A path as git printed it, in this platform's form (git uses `/` on Windows too).
pub fn native_path(git_path: &str) -> PathBuf {
    PathBuf::from(git_path.trim().replace('/', MAIN_SEPARATOR_STR))
}

/// `path` joined onto `base` when relative, with `.` and `..` resolved
/// lexically, so prefix comparisons see the real location.
pub fn resolve(base: &Path, path: &Path) -> PathBuf {
    let joined = if path.is_absolute() { path.to_path_buf() } else { base.join(path) };
    let mut out = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => out.push(component),
        }
    }
    out
}

/// Whether two paths name the same directory, ignoring separators, a trailing
/// separator and (on Windows) case.
pub fn same_path(a: &Path, b: &Path) -> bool {
    path_key(a) == path_key(b)
}

/// Whether `path` is `dir` or inside it.
pub fn is_within(path: &Path, dir: &Path) -> bool {
    let (p, d) = (path_key(path), path_key(dir));
    p == d || p.starts_with(&format!("{d}/"))
}

fn path_key(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let text = text.strip_prefix("//?/").unwrap_or(&text).trim_end_matches('/').to_string();
    if cfg!(windows) { text.to_lowercase() } else { text }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_dot_dot_before_comparing() {
        let base = Path::new("/work");
        assert_eq!(resolve(base, Path::new("demo/../demo.wt/side")), Path::new("/work/demo.wt/side"));
        assert_eq!(resolve(base, Path::new("/abs/./x")), Path::new("/abs/x"));
    }

    #[test]
    fn compares_paths_like_the_platform_does() {
        assert!(same_path(Path::new("C:/DEV/api/"), &native_path("C:/DEV/api")));
        assert!(is_within(Path::new("C:/DEV/api/src"), Path::new("C:/DEV/api")));
        assert!(!is_within(Path::new("C:/DEV/api2"), Path::new("C:/DEV/api")));
        if cfg!(windows) {
            assert!(same_path(Path::new(r"c:\dev\API"), Path::new("C:/DEV/api")));
        }
    }
}
