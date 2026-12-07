use ratatui::style::Color;

/// How many colors the hosting terminal can show. Copied from grove: without
/// truecolor, palette colors fall back to the nearest xterm-256 entry.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ColorDepth {
    #[default]
    TrueColor,
    Indexed256,
}

impl ColorDepth {
    /// Truecolor when `COLORTERM` says so or when running inside Windows Terminal.
    pub fn detect() -> Self {
        let colorterm = std::env::var("COLORTERM").unwrap_or_default().to_lowercase();
        let truecolor = colorterm.contains("truecolor")
            || colorterm.contains("24bit")
            || std::env::var_os("WT_SESSION").is_some();
        if truecolor {
            ColorDepth::TrueColor
        } else {
            ColorDepth::Indexed256
        }
    }

    pub fn color(self, hex: u32) -> Color {
        let (r, g, b) = ((hex >> 16) as u8, (hex >> 8) as u8, hex as u8);
        match self {
            ColorDepth::TrueColor => Color::Rgb(r, g, b),
            ColorDepth::Indexed256 => Color::Indexed(rgb_to_256(r, g, b)),
        }
    }
}

/// Nearest xterm-256 entry, picking between the 6×6×6 cube and the gray ramp.
fn rgb_to_256(r: u8, g: u8, b: u8) -> u8 {
    let level = |v: u8| -> u8 {
        if v < 48 {
            0
        } else if v < 115 {
            1
        } else {
            (v - 35) / 40
        }
    };
    let steps = [0u8, 95, 135, 175, 215, 255];
    let (cr, cg, cb) = (level(r), level(g), level(b));
    let cube = 16 + 36 * cr + 6 * cg + cb;
    let cube_rgb = (steps[cr as usize], steps[cg as usize], steps[cb as usize]);
    let avg = (r as u32 + g as u32 + b as u32) / 3;
    let gray_idx = if avg > 238 { 23 } else { (avg.saturating_sub(3) / 10) as u8 };
    let gray_v = 8 + 10 * gray_idx as u32;
    let dist = |x: (u32, u32, u32)| {
        let d = |a: u32, b: u8| (a as i64 - b as i64).pow(2);
        d(x.0, r) + d(x.1, g) + d(x.2, b)
    };
    if dist((gray_v, gray_v, gray_v)) < dist((cube_rgb.0 as u32, cube_rgb.1 as u32, cube_rgb.2 as u32)) {
        232 + gray_idx
    } else {
        cube
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_primaries_into_the_cube_and_grays_into_the_ramp() {
        assert_eq!(rgb_to_256(255, 0, 0), 196);
        assert_eq!(rgb_to_256(0, 0, 0), 16);
        assert!(rgb_to_256(0x80, 0x80, 0x80) >= 232);
    }
}
