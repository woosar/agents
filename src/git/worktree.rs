use std::path::{Path, PathBuf};

use super::git_command::native_path;
use super::slug::slug;

/// Which checkout of a repository a worktree is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum WorktreeRole {
    /// The repository's own checkout, listed first by git.
    #[default]
    Main,
    /// One added with `git worktree add`.
    Linked,
    /// Not a checkout at all: a folder outside any repository.
    Folder,
}

/// A directory agents work in: one entry of `git worktree list --porcelain`, or a
/// plain folder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Worktree {
    path: PathBuf,
    role: WorktreeRole,
    /// Short branch name; `None` when detached.
    branch: Option<String>,
    prunable: Option<String>,
}

impl Worktree {
    /// Parses NUL-separated porcelain output (`-z`); also accepts the newline form.
    pub fn parse_porcelain(text: &str) -> Vec<Worktree> {
        let separator = if text.contains('\0') { '\0' } else { '\n' };
        let mut out: Vec<Worktree> = Vec::new();
        let mut current: Option<Worktree> = None;
        for field in text.split(separator) {
            if field.is_empty() {
                out.extend(current.take());
                continue;
            }
            let (key, value) = field.split_once(' ').unwrap_or((field, ""));
            if key == "worktree" {
                out.extend(current.take());
                let role = if out.is_empty() { WorktreeRole::Main } else { WorktreeRole::Linked };
                current = Some(Worktree { path: native_path(value), role, branch: None, prunable: None });
                continue;
            }
            let Some(wt) = current.as_mut() else { continue };
            match key {
                "branch" => wt.branch = Some(value.strip_prefix("refs/heads/").unwrap_or(value).to_string()),
                "prunable" => wt.prunable = Some(value.to_string()),
                _ => {}
            }
        }
        out.extend(current);
        out
    }

    /// A folder that belongs to no repository.
    pub fn folder(path: &Path) -> Self {
        Worktree { path: path.to_path_buf(), role: WorktreeRole::Folder, branch: None, prunable: None }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn is_main(&self) -> bool {
        self.role == WorktreeRole::Main
    }

    pub fn is_folder(&self) -> bool {
        self.role == WorktreeRole::Folder
    }

    pub fn branch(&self) -> Option<&str> {
        self.branch.as_deref()
    }

    /// Git lost track of its directory (deleted by hand).
    pub fn is_prunable(&self) -> bool {
        self.prunable.is_some()
    }

    /// The worktree's folder name.
    pub fn folder_name(&self) -> String {
        self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| self.path.display().to_string())
    }

    /// How lists name it: the branch for the main checkout, the folder otherwise.
    pub fn display_name(&self) -> String {
        match self.role {
            WorktreeRole::Main => self.branch().unwrap_or("detached").to_string(),
            WorktreeRole::Linked | WorktreeRole::Folder => self.folder_name(),
        }
    }

    /// What lists show beside the name: `main`, a branch that differs from the
    /// folder, `detached` or `missing`; empty when there is nothing to add.
    pub fn display_note(&self) -> String {
        if self.is_prunable() {
            return "missing".to_string();
        }
        match (self.role, self.branch()) {
            (WorktreeRole::Main, _) => "main".to_string(),
            (WorktreeRole::Folder, _) => String::new(),
            (WorktreeRole::Linked, Some(b)) if slug(b) == self.folder_name() => String::new(),
            (WorktreeRole::Linked, Some(b)) => b.to_string(),
            (WorktreeRole::Linked, None) => "detached".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_main_and_linked_worktrees() {
        let text = "worktree C:/DEV/api\0HEAD abc\0branch refs/heads/main\0\0\
                    worktree C:/DEV/api.wt/retry\0HEAD def\0branch refs/heads/feat/retry\0\0\
                    worktree C:/DEV/api.wt/old\0HEAD 123\0detached\0prunable gitdir file points to non-existent location\0\0";
        let wts = Worktree::parse_porcelain(text);
        assert_eq!(wts.len(), 3);
        assert!(wts[0].is_main());
        assert_eq!(wts[0].branch(), Some("main"));
        assert!(!wts[1].is_main());
        assert_eq!(wts[1].branch(), Some("feat/retry"));
        assert_eq!(wts[1].folder_name(), "retry");
        assert_eq!(wts[2].branch(), None);
        assert!(wts[2].is_prunable());
    }

    #[test]
    fn parses_the_newline_form() {
        let wts = Worktree::parse_porcelain("worktree /r\nHEAD abc\nbranch refs/heads/main\n\nworktree /r.wt/x\nHEAD def\ndetached\n");
        assert_eq!(wts.len(), 2);
        assert_eq!(wts[1].branch(), None);
    }
}
