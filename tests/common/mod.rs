//! Drives the real `agents` binary in a pseudo-terminal, the way a user's
//! terminal would.

// Each test binary uses its own part of this.
#![allow(dead_code)]

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use portable_pty::{Child, CommandBuilder, PtySize, native_pty_system};

pub const CTRL_SPACE: &[u8] = b"\x00";

/// A fresh temp directory, removed on drop.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(label: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("agents-{label}-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Answers the cursor position query ConPTY sends on start.
#[derive(Default)]
struct Replies(Vec<u8>);

impl vt100::Callbacks for Replies {
    fn unhandled_csi(&mut self, screen: &mut vt100::Screen, i1: Option<u8>, _: Option<u8>, params: &[&[u16]], c: char) {
        let first = params.first().and_then(|p| p.first()).copied().unwrap_or(0);
        if i1.is_none() && c == 'n' && first == 6 {
            let (r, col) = screen.cursor_position();
            self.0.extend(format!("\x1b[{};{}R", r + 1, col + 1).into_bytes());
        }
    }
}

pub struct Tui {
    parser: vt100::Parser<Replies>,
    rx: mpsc::Receiver<Vec<u8>>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn Child + Send + Sync>,
}

impl Tui {
    /// Starts `agents <arg>` with its config and state in `home`.
    pub fn start(home: &Path, arg: &Path) -> Self {
        let pair = native_pty_system().openpty(PtySize { rows: 30, cols: 110, pixel_width: 0, pixel_height: 0 }).unwrap();
        let mut cmd = CommandBuilder::new(env!("CARGO_BIN_EXE_agents"));
        cmd.arg(arg);
        cmd.env("AGENTS_HOME", home);
        cmd.env_remove("CLAUDECODE");
        let child = pair.slave.spawn_command(cmd).unwrap();
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        let writer = pair.master.take_writer().unwrap();
        // Keep the master alive as long as the TUI runs.
        std::mem::forget(pair.master);
        let parser = vt100::Parser::new_with_callbacks(30.try_into().unwrap(), 110.try_into().unwrap(), 0, Replies::default());
        Tui { parser, rx, writer, child }
    }

    fn pump(&mut self) {
        while let Ok(bytes) = self.rx.recv_timeout(Duration::from_millis(50)) {
            self.parser.process(&bytes);
            let replies = std::mem::take(&mut self.parser.callbacks_mut().0);
            if !replies.is_empty() {
                self.writer.write_all(&replies).unwrap();
            }
        }
    }

    pub fn screen(&self) -> String {
        self.parser.screen().contents()
    }

    /// The row and column where `text` is on screen.
    pub fn position(&self, text: &str) -> (usize, usize) {
        let found = self.parser.screen().rows(0, 110).enumerate().find_map(|(row, line)| Some((row, line[..line.find(text)?].chars().count())));
        found.unwrap_or_else(|| panic!("{text:?} is not on screen:\n{}", self.screen()))
    }

    pub fn wait_for(&mut self, text: &str, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        loop {
            self.pump();
            if self.screen().contains(text) {
                return;
            }
            assert!(Instant::now() < deadline, "never showed {text:?}:\n{}", self.screen());
        }
    }

    /// Keeps the TUI running until `done` holds.
    pub fn wait_until(&mut self, done: impl Fn() -> bool, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        while !done() {
            self.pump();
            assert!(Instant::now() < deadline, "never happened:\n{}", self.screen());
        }
    }

    pub fn wait_until_gone(&mut self, text: &str, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        loop {
            self.pump();
            if !self.screen().contains(text) {
                return;
            }
            assert!(Instant::now() < deadline, "still shows {text:?}:\n{}", self.screen());
        }
    }

    /// Gives a freshly opened shell time to load its profile and draw its prompt.
    pub fn wait_for_prompt(&mut self) {
        let until = Instant::now() + Duration::from_secs(3);
        while Instant::now() < until {
            self.pump();
        }
    }

    pub fn send(&mut self, bytes: &[u8]) {
        self.writer.write_all(bytes).unwrap();
        self.writer.flush().unwrap();
        std::thread::sleep(Duration::from_millis(300));
    }

    /// Quits through prefix + q, confirming if agents run, and waits for exit.
    pub fn quit(&mut self) {
        self.send(CTRL_SPACE);
        self.send(b"q");
        self.pump();
        if self.screen().contains("Quit?") {
            self.send(b"y");
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            self.pump();
            if let Some(status) = self.child.try_wait().unwrap() {
                assert!(status.success(), "exit status {status:?}");
                return;
            }
            assert!(Instant::now() < deadline, "did not quit:\n{}", self.screen());
        }
    }
}
