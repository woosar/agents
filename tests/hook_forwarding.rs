//! `agents hook <kind> <event>` as the agent CLIs run it: reads the payload from
//! stdin, forwards it to the TUI's loopback port, prints nothing, exits 0.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::time::Duration;

fn run_hook(env: &[(&str, &str)], stdin: &str) -> std::process::Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_agents"))
        .args(["hook", "claude", "Stop"])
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

#[test]
fn forwards_the_event_to_the_tui() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("{}:secret", listener.local_addr().unwrap().port());
    let output = run_hook(&[("AGENTS_IPC", &endpoint), ("AGENTS_AGENT_ID", "7")], r#"{"session_id":"abc","hook_event_name":"Stop"}"#);
    assert!(output.status.success());
    assert!(output.stdout.is_empty(), "hooks must print nothing: {:?}", String::from_utf8_lossy(&output.stdout));

    let (mut stream, _) = listener.accept().unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut body = String::new();
    stream.read_to_string(&mut body).unwrap();
    let message: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(message["token"], "secret");
    assert_eq!(message["agent"], 7);
    assert_eq!(message["kind"], "claude");
    assert_eq!(message["event"], "Stop");
    assert_eq!(message["payload"]["session_id"], "abc");
}

#[test]
fn stays_silent_outside_the_tui() {
    let output = run_hook(&[], "{}");
    assert!(output.status.success());
    assert!(output.stdout.is_empty());
    assert!(output.stderr.is_empty());
}
