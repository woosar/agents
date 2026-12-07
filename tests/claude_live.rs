//! Starts the user's real Claude Code inside the TUI and checks that the
//! injected status hooks report back. Sends no prompt. Needs `claude` on PATH
//! and a trusted folder, so it only runs on demand:
//! `cargo test --test claude_live -- --ignored`

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use common::{TempDir, Tui};

#[test]
#[ignore = "starts the real Claude Code"]
fn claude_hooks_report_to_the_tui() {
    let home = TempDir::new("claude-live");
    // This crate's own folder: a git repo the user already runs Claude in.
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut tui = Tui::start(home.path(), repo);

    tui.wait_for("Start an agent in", Duration::from_secs(20));
    tui.send(b"1");

    let log = home.path().join("agents.log");
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let text = std::fs::read_to_string(&log).unwrap_or_default();
        if text.contains("hooks active for agent") {
            break;
        }
        assert!(Instant::now() < deadline, "no hook arrived. Screen:\n{}\nLog:\n{text}", tui.screen());
        tui.wait_for("", Duration::from_millis(500));
    }
    tui.quit();
}
