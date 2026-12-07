use std::num::NonZeroU16;

/// The size of the area an agent's terminal is drawn into. Never zero: vt100 and
/// ConPTY both reject empty terminals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PaneSize {
    rows: NonZeroU16,
    cols: NonZeroU16,
}

impl Default for PaneSize {
    fn default() -> Self {
        PaneSize::new(24, 80)
    }
}

impl PaneSize {
    /// Clamps both dimensions to at least 1.
    pub fn new(rows: u16, cols: u16) -> Self {
        PaneSize { rows: NonZeroU16::new(rows).unwrap_or(NonZeroU16::MIN), cols: NonZeroU16::new(cols).unwrap_or(NonZeroU16::MIN) }
    }

    pub fn rows(self) -> NonZeroU16 {
        self.rows
    }

    pub fn cols(self) -> NonZeroU16 {
        self.cols
    }
}

impl From<PaneSize> for portable_pty::PtySize {
    fn from(size: PaneSize) -> Self {
        portable_pty::PtySize { rows: size.rows.get(), cols: size.cols.get(), pixel_width: 0, pixel_height: 0 }
    }
}
