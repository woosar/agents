/// Identifies one terminal for the lifetime of the TUI process. Never reused, so
/// late events of a closed terminal can't reach another one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct ShellId(u64);

impl ShellId {
    #[must_use]
    pub fn next(self) -> Self {
        ShellId(self.0 + 1)
    }
}
