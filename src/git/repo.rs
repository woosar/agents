use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use super::git_command::{git, is_within, same_path};
use super::slug::slug;
use super::{BranchCandidate, Worktree};

/// A git repository with all of its worktrees, opened from any of its checkouts;
/// or a plain folder outside git, which counts as its own only worktree.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Repo {
    /// The main worktree's directory (or the plain folder); identifies the repo.
    root: PathBuf,
    name: String,
    worktrees: Vec<Worktree>,
}

impl Repo {
    /// Opens the repository `path` belongs to. `path` may be the main checkout, a
    /// linked worktree or any directory inside one. Outside git, opens the folder
    /// itself.
    pub fn open(path: &Path) -> Result<Self> {
        if !path.is_dir() {
            bail!("{} is not a directory", path.display());
        }
        let worktrees = match list_worktrees(path) {
            Ok(worktrees) => worktrees,
            // A repository git can't read is a problem to report, not a plain folder.
            Err(e) if path.ancestors().any(has_git) => return Err(e.context(format!("reading the git repository of {}", path.display()))),
            Err(_) => vec![Worktree::folder(path)],
        };
        let Some(main) = worktrees.first() else {
            bail!("git listed no worktrees for {}", path.display());
        };
        let root = main.path().to_path_buf();
        let name = main.folder_name();
        Ok(Repo { root, name, worktrees })
    }

    /// Re-reads the worktree list. A plain folder becomes a repository once it
    /// was made one (`git init`).
    pub fn refresh(&mut self) -> Result<()> {
        if self.is_git() {
            self.worktrees = list_worktrees(&self.root)?;
        } else if has_git(&self.root) {
            let worktrees = list_worktrees(&self.root)?;
            if worktrees.first().is_some_and(|main| same_path(main.path(), &self.root)) {
                self.worktrees = worktrees;
            }
        }
        Ok(())
    }

    /// Whether this is a git repository and not just a folder.
    pub fn is_git(&self) -> bool {
        !self.worktrees.iter().any(Worktree::is_folder)
    }

    /// The repo and worktree of `repos` that `path` lies in. The deepest one wins:
    /// a listed folder may contain listed repos.
    pub fn locate<'a>(repos: &'a [Repo], path: &Path) -> Option<(&'a Repo, &'a Worktree)> {
        repos.iter().filter_map(|r| Some((r, r.worktree_containing(path)?))).max_by_key(|(_, w)| w.path().as_os_str().len())
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn worktrees(&self) -> &[Worktree] {
        &self.worktrees
    }

    pub fn worktree(&self, path: &Path) -> Option<&Worktree> {
        self.worktrees.iter().find(|w| same_path(w.path(), path))
    }

    /// The worktree `path` lies in (the deepest one, since worktrees may nest).
    pub fn worktree_containing(&self, path: &Path) -> Option<&Worktree> {
        self.worktrees.iter().filter(|w| is_within(path, w.path())).max_by_key(|w| w.path().as_os_str().len())
    }

    /// `<parent>\<repo>.wt`: where this tool puts new worktrees.
    pub fn worktree_base(&self) -> PathBuf {
        let parent = self.root.parent().map(Path::to_path_buf).unwrap_or_default();
        parent.join(format!("{}.wt", self.name))
    }

    /// The parent of the main checkout: cleanup never goes above it.
    pub fn container(&self) -> PathBuf {
        self.root.parent().map(Path::to_path_buf).unwrap_or_else(|| self.root.clone())
    }

    /// `<repo>.wt\<slug>` for a branch or worktree name, with `-2`, `-3`… when taken.
    pub fn suggest_worktree_path(&self, name: &str) -> PathBuf {
        let base = self.worktree_base();
        let slug = slug(name);
        let taken = |p: &Path| p.exists() || self.worktree(p).is_some();
        let first = base.join(&slug);
        if !taken(&first) {
            return first;
        }
        (2..)
            .map(|n| base.join(format!("{slug}-{n}")))
            .find(|p| !taken(p))
            .expect("an unbounded range always yields a free name")
    }

    /// The branch checked out in the main worktree, the usual base for new branches.
    pub fn main_branch(&self) -> Option<&str> {
        self.worktrees.first().and_then(Worktree::branch)
    }

    pub fn is_checked_out(&self, branch: &str) -> bool {
        self.worktrees.iter().any(|w| w.branch() == Some(branch))
    }

    /// Local branches no worktree has checked out, then remote branches without a
    /// local one, most recently committed first.
    pub fn branch_candidates(&self) -> Result<Vec<BranchCandidate>> {
        let refs = |pattern: &str| -> Result<Vec<String>> {
            let out = git(&self.root, &["for-each-ref", "--sort=-committerdate", "--format=%(refname:short)", pattern])?;
            Ok(out.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect())
        };
        let locals = refs("refs/heads")?;
        let free_locals = locals.iter().filter(|b| !self.is_checked_out(b)).map(BranchCandidate::local);
        let remotes: Vec<BranchCandidate> = refs("refs/remotes")?
            .into_iter()
            .filter_map(|r| {
                let (_, name) = r.split_once('/')?;
                let wanted = name != "HEAD" && !locals.iter().any(|l| l == name);
                wanted.then(|| BranchCandidate::remote(name, r.as_str()))
            })
            .collect();
        let mut out: Vec<BranchCandidate> = free_locals.collect();
        for candidate in remotes {
            if !out.iter().any(|c| c.name() == candidate.name()) {
                out.push(candidate);
            }
        }
        Ok(out)
    }

    /// Whether the worktree at `path` has no uncommitted or untracked changes,
    /// not counting the untracked files in `copied` (config files this tool
    /// copied in when it created the worktree).
    pub fn is_clean(&self, path: &Path, copied: &[String]) -> Result<bool> {
        let status = git(path, &["status", "--porcelain"])?;
        let is_copy = |file: &str| copied.iter().any(|c| c.replace('\\', "/") == file);
        Ok(status.lines().filter(|l| !l.trim().is_empty()).all(|line| line.strip_prefix("?? ").is_some_and(|f| is_copy(f.trim_matches('"')))))
    }

    /// Commits on the worktree's HEAD that the main branch doesn't have.
    pub fn commits_ahead(&self, path: &Path) -> Result<usize> {
        let base = self.main_branch().unwrap_or("HEAD");
        let out = git(path, &["rev-list", "--count", &format!("{base}..HEAD")])?;
        Ok(out.trim().parse()?)
    }
}

/// Whether `dir` has a `.git` of its own: a directory, or a file in a linked worktree.
fn has_git(dir: &Path) -> bool {
    dir.join(".git").exists()
}

fn list_worktrees(path: &Path) -> Result<Vec<Worktree>> {
    let text = match git(path, &["worktree", "list", "--porcelain", "-z"]) {
        Ok(text) => text,
        // Git before 2.36 has no -z for worktree list.
        Err(_) => git(path, &["worktree", "list", "--porcelain"])?,
    };
    Ok(Worktree::parse_porcelain(&text))
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    fn run(cwd: &Path, args: &[&str]) {
        let ok = Command::new("git").arg("-C").arg(cwd).args(args).output().unwrap().status.success();
        assert!(ok, "git {args:?}");
    }

    /// A repo `api` with one commit and a linked worktree `api.wt/retry`.
    fn fixture() -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("agents-test-{}", uuid::Uuid::new_v4().simple()));
        let repo = dir.join("api");
        std::fs::create_dir_all(&repo).unwrap();
        run(&repo, &["init", "-q", "-b", "main"]);
        run(&repo, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "init"]);
        run(&repo, &["worktree", "add", "-q", "-b", "feat/retry", "../api.wt/retry"]);
        (dir, repo)
    }

    #[test]
    fn opening_a_worktree_finds_the_main_repo_and_all_worktrees() {
        let (dir, repo) = fixture();
        let wt = dir.join("api.wt").join("retry");
        let from_wt = Repo::open(&wt).unwrap();
        let from_main = Repo::open(&repo).unwrap();
        assert!(same_path(from_wt.root(), &repo));
        assert_eq!(from_wt.name(), "api");
        assert_eq!(from_wt.worktrees().len(), 2);
        assert_eq!(from_main, from_wt);
        let inner = wt.join("src");
        std::fs::create_dir_all(&inner).unwrap();
        assert_eq!(from_main.worktree_containing(&inner).and_then(Worktree::branch), Some("feat/retry"));
        assert!(same_path(&from_main.suggest_worktree_path("feat/retry"), &dir.join("api.wt").join("retry-2")));
        assert!(same_path(&from_main.suggest_worktree_path("x y"), &dir.join("api.wt").join("x-y")));
        assert!(from_main.branch_candidates().unwrap().is_empty(), "both branches are checked out");
        assert!(from_main.is_clean(&wt, &[]).unwrap());
        std::fs::write(wt.join(".env"), "x").unwrap();
        assert!(from_main.is_clean(&wt, &[".env".into()]).unwrap(), "copied config files don't count");
        assert!(!from_main.is_clean(&wt, &[]).unwrap());
        std::fs::remove_file(wt.join(".env")).unwrap();
        assert_eq!(from_main.commits_ahead(&wt).unwrap(), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_plain_folder_opens_as_itself_until_it_becomes_a_repo() {
        let dir = std::env::temp_dir().join(format!("agents-test-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let mut folder = Repo::open(&dir).unwrap();
        assert!(!folder.is_git());
        assert!(same_path(folder.root(), &dir));
        assert!(folder.worktree_containing(&dir.join("sub")).is_some_and(Worktree::is_folder));
        folder.refresh().unwrap();
        assert!(!folder.is_git());
        run(&dir, &["init", "-q", "-b", "main"]);
        folder.refresh().unwrap();
        assert!(folder.is_git());
        assert_eq!(folder.main_branch(), Some("main"));
        assert!(Repo::open(&dir.join("missing")).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_broken_repository_is_reported_and_not_opened_as_a_folder() {
        let dir = std::env::temp_dir().join(format!("agents-test-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(".git"), "gitdir: nowhere").unwrap();
        assert!(Repo::open(&dir).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_repo_inside_a_listed_folder_keeps_its_own_agents() {
        let (dir, repo) = fixture();
        let repos = [Repo::open(&dir).unwrap(), Repo::open(&repo).unwrap()];
        let root_of = |path: &Path| Repo::locate(&repos, path).map(|(r, _)| r.root().to_path_buf());
        assert!(same_path(&root_of(&repo.join("src")).unwrap(), &repo));
        assert!(same_path(&root_of(&dir.join("notes")).unwrap(), &dir));
        assert_eq!(Repo::locate(&repos, Path::new("/elsewhere")), None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
