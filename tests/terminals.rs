//! Opens real shells next to a stand-in agent: typing into them, switching
//! panes, splitting them, the layered view and closing them with `exit`.

mod common;

use std::time::Duration;

use common::{TempDir, Tui};

const WAIT: Duration = Duration::from_secs(30);

/// The stand-in agent: a plain shell that stays open.
const AGENT: (&str, &str) = if cfg!(windows) { ("cmd.exe", r#"["/k"]"#) } else { ("sh", r#"["-c", "exec sh -i"]"#) };

fn prefix(tui: &mut Tui, key: &[u8]) {
    tui.send(common::CTRL_SPACE);
    tui.send(key);
}

/// Runs the whole flow with `shell` next to agent number `pick` in the picker.
/// `echo` prints `sum-42`, which the typed command itself doesn't contain.
fn drive(kind: &str, pick: &[u8], shell: &str, label: &str, echo: &str) {
    let dir = TempDir::new("terminals");
    let home = dir.path().join("home");
    let repo = dir.path().join("demo");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&repo).unwrap();
    let init = std::process::Command::new("git").arg("-C").arg(&repo).args(["init", "-q", "-b", "main"]).status().unwrap();
    assert!(init.success());
    let (program, args) = AGENT;
    let config = format!("[{kind}]\ncommand = \"{program}\"\nargs = {args}\nhooks = \"off\"\n[terminal]\ncommand = \"{shell}\"\n");
    std::fs::write(home.join("config.toml"), config).unwrap();

    let mut tui = Tui::start(&home, &repo);
    tui.wait_for("Start an agent in", WAIT);
    tui.send(pick);
    tui.wait_for("then t", WAIT);

    // A first terminal, right of the agent. It opens in the agent's folder.
    prefix(&mut tui, b"t");
    tui.wait_for("Open a terminal", WAIT);
    tui.send(b"v");
    tui.wait_for(&format!("1 {label}"), WAIT);
    tui.wait_for_prompt();
    tui.send(format!("{echo}\r").as_bytes());
    tui.wait_for("sum-42", WAIT);
    tui.send(b"echo here > made-in-terminal.txt\r");
    tui.wait_until(|| repo.join("made-in-terminal.txt").exists(), WAIT);

    // A second one below the first: only the first one's pane is split.
    let first = tui.position(&format!(" 1 {label} "));
    prefix(&mut tui, b"t");
    tui.send(b"h");
    tui.wait_for(&format!("2 {label}"), WAIT);
    assert_eq!(tui.position(&format!(" 1 {label} ")), first, "the first terminal stays right of the agent:\n{}", tui.screen());
    let second = tui.position(&format!(" 2 {label} "));
    assert!(second.0 > first.0 && second.1 == first.1 && first.1 > 60, "{first:?} {second:?}:\n{}", tui.screen());
    tui.wait_for_prompt();

    // Back to the agent: what is typed now reaches its pane.
    prefix(&mut tui, b"0");
    tui.send(b"echo to-the-agent > from-agent.txt\r");
    tui.wait_until(|| repo.join("from-agent.txt").exists(), WAIT);

    // Layered shows only the agent, then only the first terminal.
    prefix(&mut tui, b"l");
    tui.wait_for("layered", WAIT);
    tui.wait_for("to-the-agent", WAIT);
    tui.wait_until_gone("sum-42", WAIT);
    prefix(&mut tui, b"0");
    tui.wait_until_gone("to-the-agent", WAIT);

    // `exit` closes the terminals one by one and leaves the agent alone.
    tui.send(b"exit\r");
    tui.wait_until_gone(&format!("2 {label}"), WAIT);
    tui.send(b"exit\r");
    tui.wait_until_gone(&format!("1 {label}"), WAIT);
    tui.wait_for("to-the-agent", WAIT);
    tui.quit();
}

#[cfg(windows)]
#[test]
fn cmd_next_to_claude() {
    drive("claude", b"1", "cmd.exe", "cmd", "for %i in (42) do @echo sum-%i");
}

#[cfg(windows)]
#[test]
fn powershell_next_to_copilot() {
    drive("copilot", b"2", "powershell.exe", "powershell", "\"sum-$(40+2)\"");
}

/// No shell configured: the one from `$SHELL`, or PowerShell.
#[test]
fn the_default_shell_next_to_copilot() {
    let label = if cfg!(windows) {
        let found = std::process::Command::new("where").args(["/q", "pwsh.exe"]).status().is_ok_and(|s| s.success());
        if found { "pwsh".to_string() } else { "powershell".to_string() }
    } else {
        let shell = std::env::var("SHELL").expect("SHELL is set");
        shell.rsplit('/').next().unwrap().to_string()
    };
    let echo = if cfg!(windows) { "\"sum-$(40+2)\"" } else { "echo sum-$((40+2))" };
    drive("copilot", b"2", "", &label, echo);
}

#[cfg(unix)]
#[test]
fn bash_next_to_claude() {
    drive("claude", b"1", "bash", "bash", "echo sum-$((40+2))");
}

/// zsh is the macOS default; on Linux it may not be installed.
#[cfg(unix)]
#[test]
fn zsh_next_to_copilot() {
    if std::process::Command::new("zsh").arg("--version").output().is_err() {
        eprintln!("skipped: zsh is not installed");
        return;
    }
    drive("copilot", b"2", "zsh", "zsh", "echo sum-$((40+2))");
}
