/// A branch a new worktree could check out: one no worktree has checked out yet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BranchCandidate {
    /// The local branch name (for a remote branch: what the local branch will be called).
    name: String,
    /// `Some("origin/x")` for a remote branch with no local branch yet.
    remote: Option<String>,
}

impl BranchCandidate {
    pub fn local(name: impl Into<String>) -> Self {
        BranchCandidate { name: name.into(), remote: None }
    }

    pub fn remote(name: impl Into<String>, remote_ref: impl Into<String>) -> Self {
        BranchCandidate { name: name.into(), remote: Some(remote_ref.into()) }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn remote_ref(&self) -> Option<&str> {
        self.remote.as_deref()
    }
}
