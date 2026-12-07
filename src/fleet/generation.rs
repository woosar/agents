/// Counts the launches of one agent. Output and exit events carry the generation
/// of the process that produced them, so late events of a process that was
/// replaced by a relaunch are ignored.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Generation(u32);

impl Generation {
    #[must_use]
    pub fn next(self) -> Self {
        Generation(self.0.wrapping_add(1))
    }
}
