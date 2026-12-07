use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use super::git_command::{git, is_within, same_path};

/// Whether removing a worktree also deletes its branch.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BranchCleanup {
    #[default]
    Keep,
    /// `git branch -d`: only if merged.
    DeleteMerged,
    /// `git branch -D`: even unmerged work is dropped.
    DeleteForce,
}

/// A sequence of git commands and file operations, shown to the user under
/// "will run" before it runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GitPlan {
    steps: Vec<GitStep>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum GitStep {
    Git { cwd: PathBuf, args: Vec<String> },
    CopyFiles { from: PathBuf, to: PathBuf, files: Vec<PathBuf> },
    CreateDir(PathBuf),
    /// Deletes what's left of a removed worktree and its now-empty parents, never
    /// going up to `stop_at` itself.
    RemoveLeftover { path: PathBuf, stop_at: PathBuf },
}

impl GitPlan {
    /// `git worktree add` for an existing local branch.
    pub fn add_existing(root: &Path, branch: &str, path: &Path, copy: CopyList) -> Self {
        let mut plan = GitPlan::git(root, vec!["worktree".into(), "add".into(), path_arg(path), branch.into()]);
        plan.copy(root, path, copy);
        plan
    }

    /// `git worktree add -b <branch> <path> <start>`: a new branch from `start`
    /// (a base branch, or a remote branch to track).
    pub fn add_new(root: &Path, branch: &str, start: &str, path: &Path, copy: CopyList) -> Self {
        let args = vec!["worktree".into(), "add".into(), "-b".into(), branch.into(), path_arg(path), start.into()];
        let mut plan = GitPlan::git(root, args);
        plan.copy(root, path, copy);
        plan
    }

    /// Moves a worktree to `to` (unless it is there already) and optionally
    /// renames its branch.
    pub fn rename(root: &Path, from: &Path, to: &Path, branch: Option<(&str, &str)>) -> Self {
        let mut steps = Vec::new();
        if !same_path(from, to) {
            if let Some(parent) = to.parent().filter(|p| !p.exists()) {
                steps.push(GitStep::CreateDir(parent.to_path_buf()));
            }
            steps.push(GitStep::Git { cwd: root.to_path_buf(), args: vec!["worktree".into(), "move".into(), path_arg(from), path_arg(to)] });
        }
        if let Some((old, new)) = branch.filter(|(old, new)| old != new) {
            steps.push(GitStep::Git { cwd: root.to_path_buf(), args: vec!["branch".into(), "-m".into(), old.into(), new.into()] });
        }
        GitPlan { steps }
    }

    /// `git worktree remove`, cleanup of leftovers below `container`, then the
    /// branch per `cleanup`.
    pub fn remove(root: &Path, container: &Path, path: &Path, branch: Option<&str>, cleanup: BranchCleanup, force: Force) -> Self {
        let mut args = vec!["worktree".into(), "remove".into()];
        if force == Force::Yes {
            args.push("--force".into());
        }
        args.push(path_arg(path));
        let mut steps = vec![
            GitStep::Git { cwd: root.to_path_buf(), args },
            GitStep::RemoveLeftover { path: path.to_path_buf(), stop_at: container.to_path_buf() },
        ];
        let flag = match cleanup {
            BranchCleanup::Keep => None,
            BranchCleanup::DeleteMerged => Some("-d"),
            BranchCleanup::DeleteForce => Some("-D"),
        };
        if let (Some(flag), Some(branch)) = (flag, branch) {
            steps.push(GitStep::Git { cwd: root.to_path_buf(), args: vec!["branch".into(), flag.into(), branch.into()] });
        }
        GitPlan { steps }
    }

    fn git(root: &Path, args: Vec<String>) -> Self {
        GitPlan { steps: vec![GitStep::Git { cwd: root.to_path_buf(), args }] }
    }

    fn copy(&mut self, from: &Path, to: &Path, copy: CopyList) {
        if !copy.files.is_empty() {
            self.steps.push(GitStep::CopyFiles { from: from.to_path_buf(), to: to.to_path_buf(), files: copy.files });
        }
    }

    /// One line per step, as a shell would show it.
    pub fn display_lines(&self) -> Vec<String> {
        self.steps.iter().map(GitStep::display).collect()
    }

    /// Runs the steps in order and stops at the first failure.
    pub fn run(&self) -> Result<()> {
        self.steps.iter().try_for_each(GitStep::run)
    }
}

impl GitStep {
    fn display(&self) -> String {
        match self {
            GitStep::Git { args, .. } => format!("git {}", args.iter().map(|a| quote(a)).collect::<Vec<_>>().join(" ")),
            GitStep::CopyFiles { files, .. } => {
                let names: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
                format!("copy {}", names.join(", "))
            }
            GitStep::CreateDir(path) => format!("mkdir {}", quote(&path.display().to_string())),
            GitStep::RemoveLeftover { path, .. } => format!("clean up {}", quote(&path.display().to_string())),
        }
    }

    fn run(&self) -> Result<()> {
        match self {
            GitStep::Git { cwd, args } => {
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                git(cwd, &args).map(drop)
            }
            GitStep::CopyFiles { from, to, files } => files.iter().try_for_each(|file| {
                let target = to.join(file);
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::copy(from.join(file), &target).with_context(|| format!("copying {}", file.display())).map(drop)
            }),
            GitStep::CreateDir(path) => Ok(std::fs::create_dir_all(path)?),
            GitStep::RemoveLeftover { path, stop_at } => remove_leftover(path, stop_at),
        }
    }
}

/// Whether to remove a worktree that has local changes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Force {
    #[default]
    No,
    Yes,
}

/// Untracked config files (like `.env`) to copy into a new worktree.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CopyList {
    files: Vec<PathBuf>,
}

impl CopyList {
    /// The files of `candidates` that exist in `source`.
    pub fn existing(source: &Path, candidates: &[String]) -> Self {
        CopyList { files: candidates.iter().map(PathBuf::from).filter(|f| source.join(f).is_file()).collect() }
    }

    pub fn files(&self) -> &[PathBuf] {
        &self.files
    }
}

fn path_arg(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn quote(word: &str) -> String {
    if !word.is_empty() && word.chars().all(|c| c.is_alphanumeric() || "-_./:=@,+%^~".contains(c)) {
        word.to_string()
    } else {
        format!("\"{word}\"")
    }
}

fn remove_leftover(path: &Path, stop_at: &Path) -> Result<()> {
    let below = |p: &Path| is_within(p, stop_at) && !same_path(p, stop_at);
    if !below(path) {
        return Ok(());
    }
    if path.exists() {
        std::fs::remove_dir_all(path).with_context(|| format!("removing {}", path.display()))?;
    }
    let mut dir = path.parent();
    while let Some(d) = dir.filter(|d| below(d)) {
        let empty = std::fs::read_dir(d).map(|mut it| it.next().is_none()).unwrap_or(false);
        if !empty || std::fs::remove_dir(d).is_err() {
            break;
        }
        dir = d.parent();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_the_commands_it_will_run() {
        let root = Path::new("C:/DEV/api");
        let plan = GitPlan::add_new(root, "feat/x", "main", Path::new("C:/DEV/api.wt/x"), CopyList { files: vec![".env".into()] });
        assert_eq!(plan.display_lines(), ["git worktree add -b feat/x C:/DEV/api.wt/x main", "copy .env"]);
        let plan = GitPlan::rename(root, Path::new("C:/DEV/api.wt/x"), Path::new("C:/DEV/api.wt/x"), Some(("a", "b")));
        assert_eq!(plan.display_lines(), ["git branch -m a b"], "a folder that stays is not moved");
        let plan = GitPlan::rename(root, Path::new("C:/DEV/x"), Path::new("C:/DEV/api.wt/y"), Some(("a", "a")));
        assert_eq!(plan.display_lines().last().unwrap(), "git worktree move C:/DEV/x C:/DEV/api.wt/y", "an unchanged branch name is not renamed");
        let plan = GitPlan::remove(root, Path::new("C:/DEV"), Path::new("C:/DEV/api.wt/x"), Some("feat/x"), BranchCleanup::DeleteMerged, Force::No);
        assert_eq!(plan.display_lines(), ["git worktree remove C:/DEV/api.wt/x", "clean up C:/DEV/api.wt/x", "git branch -d feat/x"]);
    }

    #[test]
    fn leftover_cleanup_removes_empty_parents_but_never_the_container() {
        let root = std::env::temp_dir().join(format!("agents-test-{}", uuid::Uuid::new_v4().simple()));
        let wt = root.join("api.wt").join("x");
        std::fs::create_dir_all(wt.join("target")).unwrap();
        remove_leftover(&wt, &root).unwrap();
        assert!(!root.join("api.wt").exists());
        assert!(root.exists());
        remove_leftover(&root, &root).unwrap();
        assert!(root.exists(), "the container itself is off limits");
        let _ = std::fs::remove_dir_all(root);
    }
}
