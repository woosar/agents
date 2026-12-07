use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use anyhow::Result;
use ratatui::crossterm::event::KeyEvent;

use super::{ShellCommand, ShellId};
use crate::terminal::{PaneSize, PtySession, TerminalScreen};

/// How long closing waits for the shell's process to be gone.
const CLOSE_WAIT: Duration = Duration::from_millis(500);

/// One open terminal: a running shell and its screen.
#[derive(Debug)]
pub struct Shell {
    id: ShellId,
    label: String,
    screen: TerminalScreen,
    session: PtySession,
    /// Gets a message (or is disconnected) once the process has ended.
    ended: Receiver<()>,
}

impl Shell {
    pub fn open(
        id: ShellId,
        command: &ShellCommand,
        cwd: &Path,
        size: PaneSize,
        on_output: impl Fn(Vec<u8>) + Send + 'static,
        on_exit: impl FnOnce(Option<u32>) + Send + 'static,
    ) -> Result<Self> {
        let (tx, ended) = channel();
        let session = PtySession::spawn(command.builder(cwd), size, on_output, move |code| {
            let _ = tx.send(());
            on_exit(code);
        })?;
        Ok(Shell { id, label: command.label(), screen: TerminalScreen::new(size), session, ended })
    }

    pub fn id(&self) -> ShellId {
        self.id
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn screen(&self) -> &TerminalScreen {
        &self.screen
    }

    pub fn screen_mut(&mut self) -> &mut TerminalScreen {
        &mut self.screen
    }

    /// Feeds the screen and answers the program's terminal queries.
    pub fn on_output(&mut self, bytes: &[u8]) {
        let replies = self.screen.process(bytes);
        if !replies.is_empty() {
            self.write(&replies);
        }
    }

    /// Sends a key press; keys a terminal can't express are dropped.
    pub fn send_key(&mut self, key: &KeyEvent) {
        if let Some(bytes) = self.screen.encode_key(key) {
            self.screen.scroll_to_live();
            self.write(&bytes);
        }
    }

    pub fn send_paste(&mut self, text: &str) {
        let bytes = self.screen.encode_paste(text);
        self.screen.scroll_to_live();
        self.write(&bytes);
    }

    fn write(&mut self, bytes: &[u8]) {
        if let Err(e) = self.session.write(bytes) {
            tracing::warn!("writing to a terminal: {e}");
        }
    }

    pub fn resize(&mut self, size: PaneSize) {
        if size == self.screen.size() {
            return;
        }
        self.screen.resize(size);
        if let Err(e) = self.session.resize(size) {
            tracing::warn!("resizing a terminal: {e:#}");
        }
    }

    /// Ends the shell and waits briefly until it is gone: on Windows a running
    /// process keeps its folder from being deleted.
    pub fn close(self) {
        drop(self.session);
        let _ = self.ended.recv_timeout(CLOSE_WAIT);
    }
}
