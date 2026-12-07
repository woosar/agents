use std::fmt;

use serde::{Deserialize, Serialize};

/// An agent CLI's own conversation id, used to resume exactly that conversation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SessionId(String);

impl SessionId {
    /// A fresh random id, for CLIs that accept one at launch (`claude --session-id`).
    pub fn generate() -> Self {
        SessionId(uuid::Uuid::new_v4().to_string())
    }

    #[cfg(test)]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<&str> for SessionId {
    type Error = EmptySessionId;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        let value = value.trim();
        if value.is_empty() {
            Err(EmptySessionId)
        } else {
            Ok(SessionId(value.to_string()))
        }
    }
}

impl fmt::Display for SessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A hook payload carried an empty session id.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EmptySessionId;

impl fmt::Display for EmptySessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("empty session id")
    }
}

impl std::error::Error for EmptySessionId {}
