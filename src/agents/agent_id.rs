use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// Identifies one hosted agent for the lifetime of the TUI process. Hook
/// processes get it through the environment and send it back with each event.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AgentId(u64);

impl AgentId {
    #[cfg(test)]
    pub fn new(value: u64) -> Self {
        AgentId(value)
    }

    #[must_use]
    pub fn next(self) -> Self {
        AgentId(self.0 + 1)
    }
}

impl fmt::Display for AgentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for AgentId {
    type Err = std::num::ParseIntError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        s.trim().parse().map(AgentId)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_text() {
        let id = AgentId::new(41).next();
        assert_eq!(id.to_string().parse::<AgentId>().unwrap(), AgentId::new(42));
    }
}
