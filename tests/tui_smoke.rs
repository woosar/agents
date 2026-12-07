//! Runs the real TUI in a pseudo-terminal: it starts, shows an opened repo with
//! its worktrees, starts an agent, and quits on prefix + q.

mod common;

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use common::{TempDir, Tui};

fn git(cwd: &Path, args: &[&str]) {
    assert!(Command::new("git").arg("-C").arg(cwd).args(args).output().unwrap().status.success(), "git {args:?}");
}

#[test]
fn starts_shows_the_repo_starts_an_agent_and_quits() {
    let dir = TempDir::new("smoke");
    let home = dir.path().join("home");
    let repo = dir.path().join("demo");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "init"]);
    git(&repo, &["worktree", "add", "-q", "-b", "feat/side", "../demo.wt/side"]);
    // A stand-in agent: a shell that ignores the agent flags and stays open.
    let (program, args) = if cfg!(windows) { ("cmd.exe", r#"["/k"]"#) } else { ("sh", "[]") };
    std::fs::write(home.join("config.toml"), format!("[claude]\ncommand = \"{program}\"\nargs = {args}\nhooks = \"off\"\n")).unwrap();

    let mut tui = Tui::start(&home, &repo.join("..").join("demo.wt").join("side"));

    // Opening the linked worktree added the whole repo and offers to start an agent there.
    tui.wait_for("Start an agent in demo / side", Duration::from_secs(20));
    let screen = tui.screen();
    assert!(screen.contains("main"), "the main checkout is listed:\n{screen}");

    tui.send(b"\r");
    tui.wait_for("Claude Code", Duration::from_secs(20));

    // prefix o: the quick switcher filters the tree as you type.
    tui.send(common::CTRL_SPACE);
    tui.send(b"o");
    tui.wait_for("Switch to", Duration::from_secs(10));
    tui.send(b"zzz");
    tui.wait_for("nothing matches", Duration::from_secs(10));
    tui.send(b"");
    tui.quit();

    let state = std::fs::read_to_string(home.join("state.json")).unwrap();
    assert!(state.contains("\"kind\": \"claude\""), "the agent is remembered for next time: {state}");
}
