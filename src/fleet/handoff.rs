//! The two prompts of a handoff: the one asking the old agent for a note, and
//! the one opening the new agent's conversation with it.

use std::path::Path;

/// Asks an agent to write a handoff note and deliver it with `exe handoff`.
pub fn instructions(exe: &Path) -> String {
    let exe = exe.to_string_lossy().replace('\\', "/");
    format!(
        "Hand this work off to a fresh agent: this conversation has grown long, and a new agent with a clean context will continue it.

Write a handoff note for an agent that has seen none of this conversation. It must stand on its own:
- Goal: what the user wants overall, and the decisions and preferences they stated.
- Done: what changed (files, commits) and what was verified (tests, builds), with results.
- State: what is in progress, broken, or unverified right now.
- Next: the concrete next steps, in order.
- Gotchas: dead ends already tried, constraints, non-obvious facts you learned.
Point to files by path instead of pasting their contents. Keep it as short as completeness allows.

Then deliver it by piping the note into this command (in PowerShell, put & in front):
\"{exe}\" handoff
or save it to a file and pass the path: \"{exe}\" handoff <file>

The command starts the new agent. Do not continue the task yourself afterwards."
    )
}

/// The new agent's first prompt: the note, introduced.
pub fn opening(from: &str, note: &str) -> String {
    format!("You are taking over from the agent \"{from}\", which handed its work to you with the note below. Continue from it.\n\n{note}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instructions_name_the_command_with_forward_slashes() {
        let text = instructions(Path::new(r"C:\tools\agents.exe"));
        assert!(text.contains("\"C:/tools/agents.exe\" handoff"));
    }
}
