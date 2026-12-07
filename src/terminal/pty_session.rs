use std::io::{Read, Write};
use std::thread;

use anyhow::{Context, Result};
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, native_pty_system};

use super::PaneSize;

/// A child process running in its own pseudo-terminal (ConPTY on Windows).
/// Output and exit are reported from background threads through callbacks.
/// Dropping the session kills the child.
pub struct PtySession {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    killer: Box<dyn ChildKiller + Send + Sync>,
}

impl std::fmt::Debug for PtySession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PtySession").finish_non_exhaustive()
    }
}

impl PtySession {
    pub fn spawn(
        command: CommandBuilder,
        size: PaneSize,
        on_output: impl Fn(Vec<u8>) + Send + 'static,
        on_exit: impl FnOnce(Option<u32>) + Send + 'static,
    ) -> Result<Self> {
        let pair = native_pty_system().openpty(size.into()).context("opening a pseudo-terminal")?;
        let mut child = pair.slave.spawn_command(command).context("starting the program")?;
        // The slave handle must not stay open here, or reads never see the end.
        drop(pair.slave);
        let killer = child.clone_killer();
        let mut reader = pair.master.try_clone_reader()?;
        let writer = pair.master.take_writer()?;

        thread::Builder::new().name("pty-read".into()).spawn(move || {
            let mut buf = [0u8; 16 * 1024];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => on_output(buf[..n].to_vec()),
                }
            }
        })?;
        thread::Builder::new().name("pty-wait".into()).spawn(move || {
            let code = child.wait().ok().map(|status| status.exit_code());
            on_exit(code);
        })?;

        Ok(PtySession { master: pair.master, writer, killer })
    }

    pub fn write(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.writer.write_all(bytes)?;
        self.writer.flush()
    }

    pub fn resize(&self, size: PaneSize) -> Result<()> {
        self.master.resize(size.into())
    }

    pub fn kill(&mut self) {
        if let Err(e) = self.killer.kill() {
            tracing::debug!("killing a hosted process: {e}");
        }
    }
}

impl Drop for PtySession {
    fn drop(&mut self) {
        self.kill();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use super::*;
    use crate::terminal::TerminalScreen;

    #[test]
    fn runs_a_program_and_reports_output_and_exit() {
        let mut command = if cfg!(windows) { CommandBuilder::new("cmd.exe") } else { CommandBuilder::new("sh") };
        command.args(if cfg!(windows) { ["/c", "echo hello-from-pty"] } else { ["-c", "echo hello-from-pty"] });
        assert_prints(command, "hello-from-pty");
    }

    /// How npm installs CLIs, in a directory like `C:\Program Files\nodejs`.
    #[cfg(windows)]
    #[test]
    fn runs_an_npm_cli_from_a_directory_with_spaces() {
        let dir = std::env::temp_dir().join(format!("agents npm {}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("copilot"), "#!/bin/sh\n").unwrap();
        std::fs::write(dir.join("copilot.cmd"), "@echo got [%~1] [%~2]\r\n").unwrap();
        let mut command = crate::process::pty_command(dir.join("copilot"));
        command.args(["--plugin-dir", "C:\\some dir\\x"]);
        assert_prints(command, "got [--plugin-dir] [C:\\some dir\\x]");
        let _ = std::fs::remove_dir_all(dir);
    }

    fn assert_prints(command: CommandBuilder, expected: &str) {
        let (out_tx, out_rx) = mpsc::channel();
        let (exit_tx, exit_rx) = mpsc::channel();
        let on_output = move |b| {
            let _ = out_tx.send(b);
        };
        let on_exit = move |c| {
            let _ = exit_tx.send(c);
        };
        let mut session = PtySession::spawn(command, PaneSize::new(10, 60), on_output, on_exit).unwrap();
        let mut screen = TerminalScreen::new(PaneSize::new(10, 60));
        let deadline = Instant::now() + Duration::from_secs(10);
        while !screen.screen().contents().contains(expected) {
            assert!(Instant::now() < deadline, "no output: {:?}", screen.screen().contents());
            if let Ok(bytes) = out_rx.recv_timeout(Duration::from_millis(200)) {
                // ConPTY asks for the cursor position first and waits for the answer.
                let replies = screen.process(&bytes);
                session.write(&replies).unwrap();
            }
        }
        assert_eq!(exit_rx.recv_timeout(Duration::from_secs(10)).unwrap(), Some(0));
    }
}
