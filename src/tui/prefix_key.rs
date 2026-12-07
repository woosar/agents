use std::fmt;
use std::str::FromStr;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// The chord that starts a tool command; everything else goes to the agent.
/// Configured as `ctrl-<key>`, e.g. `ctrl-space` or `ctrl-b`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrefixKey {
    key: char,
}

impl Default for PrefixKey {
    fn default() -> Self {
        PrefixKey { key: ' ' }
    }
}

impl PrefixKey {
    pub fn matches(&self, event: &KeyEvent) -> bool {
        let ctrl = event.modifiers.contains(KeyModifiers::CONTROL);
        // AltGr arrives as Ctrl+Alt on Windows and must not trigger the prefix.
        let alt = event.modifiers.contains(KeyModifiers::ALT);
        match event.code {
            // Ctrl+Space sends NUL, which terminals also report as Ctrl+@ or Ctrl+2.
            KeyCode::Char('@' | '2') if self.key == ' ' => ctrl && !alt,
            KeyCode::Char(c) => ctrl && !alt && c.eq_ignore_ascii_case(&self.key),
            // Some terminals report Ctrl+Space as a NUL key.
            KeyCode::Null => self.key == ' ',
            _ => false,
        }
    }
}

impl fmt::Display for PrefixKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.key {
            ' ' => f.write_str("ctrl-space"),
            c => write!(f, "ctrl-{c}"),
        }
    }
}

impl FromStr for PrefixKey {
    type Err = InvalidPrefix;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let rest = s.trim().to_lowercase();
        let rest = rest.strip_prefix("ctrl-").or_else(|| rest.strip_prefix("ctrl+")).ok_or_else(|| InvalidPrefix(s.into()))?;
        let key = match rest {
            "space" => ' ',
            other => {
                let mut chars = other.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) if c.is_ascii_alphanumeric() => c,
                    _ => return Err(InvalidPrefix(s.into())),
                }
            }
        };
        Ok(PrefixKey { key })
    }
}

/// The configured prefix isn't `ctrl-<letter, digit or space>`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InvalidPrefix(String);

impl fmt::Display for InvalidPrefix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "prefix \"{}\" is not ctrl-<letter, digit or space>", self.0)
    }
}

impl std::error::Error for InvalidPrefix {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_matches() {
        let p: PrefixKey = "ctrl-space".parse().unwrap();
        assert!(p.matches(&KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL)));
        assert!(p.matches(&KeyEvent::new(KeyCode::Null, KeyModifiers::NONE)));
        assert!(p.matches(&KeyEvent::new(KeyCode::Char('@'), KeyModifiers::CONTROL)));
        assert!(!p.matches(&KeyEvent::new(KeyCode::Char('@'), KeyModifiers::CONTROL | KeyModifiers::ALT)), "AltGr+Q types '@'");
        assert!(!p.matches(&KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE)));
        let b: PrefixKey = "Ctrl+B".parse().unwrap();
        assert!(b.matches(&KeyEvent::new(KeyCode::Char('b'), KeyModifiers::CONTROL)));
        assert!(!b.matches(&KeyEvent::new(KeyCode::Char('b'), KeyModifiers::CONTROL | KeyModifiers::ALT)));
        assert_eq!(b.to_string(), "ctrl-b");
        assert!("alt-x".parse::<PrefixKey>().is_err());
        assert!("ctrl-xy".parse::<PrefixKey>().is_err());
    }
}
