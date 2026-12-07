use serde::{Deserialize, Serialize};

/// An agent asks to be replaced by a fresh one that continues from its note.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffRequest {
    note: String,
    name: Option<String>,
}

impl HandoffRequest {
    pub fn new(note: String, name: Option<String>) -> Self {
        HandoffRequest { note, name }
    }

    pub fn note(&self) -> &str {
        &self.note
    }

    /// The name the agent chose for its successor, if any.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }
}
