//! `agents handoff` as an agent runs it from its shell tool: reads the note from
//! stdin or a file, sends it to the TUI's loopback port, tells the agent to stop.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

fn run_handoff(args: &[&str], env: &[(&str, &str)], stdin: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_agents"))
        .arg("handoff")
        .args(args)
        .env_remove("AGENTS_IPC")
        .env_remove("AGENTS_AGENT_ID")
        .envs(env.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    child.wait_with_output().unwrap()
}

fn receive(listener: &TcpListener) -> serde_json::Value {
    let (mut stream, _) = listener.accept().unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut body = String::new();
    stream.read_to_string(&mut body).unwrap();
    serde_json::from_str(&body).unwrap()
}

#[test]
fn sends_the_note_from_stdin() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("{}:secret", listener.local_addr().unwrap().port());
    let output = run_handoff(&["--name", "next"], &[("AGENTS_IPC", &endpoint), ("AGENTS_AGENT_ID", "4")], "\n  Goal: ship it\nNext: tests\n\n");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(String::from_utf8_lossy(&output.stdout).contains("Handed off"));

    let message = receive(&listener);
    assert_eq!(message["token"], "secret");
    assert_eq!(message["agent"], 4);
    assert_eq!(message["message"], "handoff");
    assert_eq!(message["note"], "Goal: ship it\nNext: tests");
    assert_eq!(message["name"], "next");
}

#[test]
fn sends_the_note_from_a_file() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("{}:secret", listener.local_addr().unwrap().port());
    let file = std::env::temp_dir().join(format!("agents-handoff-{}.md", uuid::Uuid::new_v4().simple()));
    std::fs::write(&file, "Goal: from a file").unwrap();
    let output = run_handoff(&[file.to_str().unwrap()], &[("AGENTS_IPC", &endpoint), ("AGENTS_AGENT_ID", "4")], "");
    let _ = std::fs::remove_file(&file);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let message = receive(&listener);
    assert_eq!(message["note"], "Goal: from a file");
    assert!(message["name"].is_null());
}

#[test]
fn refuses_an_empty_note_and_life_outside_the_tui() {
    let output = run_handoff(&[], &[("AGENTS_IPC", "1:secret"), ("AGENTS_AGENT_ID", "4")], "  \n");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("empty"));

    let output = run_handoff(&[], &[], "Goal: x");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("agents TUI"));
}
