use std::path::{Path, PathBuf};

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};

use super::fuzzy::rank;
use super::popup::{centered, keep_visible};
use super::{Browsed, DialogOutcome, DirBrowser, TextInput};
use crate::git::resolve;
use crate::style::{Theme, glyphs};
use crate::tui::AppCommand;

const LIST_ROWS: usize = 12;

/// Which way of finding a folder is showing.
#[derive(Debug, Clone, Default)]
enum View {
    /// Recent folders, filtered by what is typed, or a typed path.
    #[default]
    Recent,
    /// Browsing the file system from the drives down.
    Browse(Box<DirBrowser>),
}

/// Picks a folder to add: recent folders filtered as you type, a typed path, or
/// browsing from the drives (ctrl-b). Any folder inside a repository or one of
/// its worktrees adds the whole repo; any other folder is added as it is.
#[derive(Debug, Clone, Default)]
pub struct DirPicker {
    view: View,
    base: PathBuf,
    input: TextInput,
    recent: Vec<PathBuf>,
    labels: Vec<String>,
    matches: Vec<usize>,
    selected: usize,
    offset: usize,
    error: Option<String>,
}

impl DirPicker {
    /// `base` is where relative typed paths start from.
    pub fn new(recent: &[PathBuf], base: PathBuf) -> Self {
        let labels = recent.iter().map(|p| p.display().to_string()).collect();
        // With nothing recent yet, browsing is the only useful start.
        let view = if recent.is_empty() { View::Browse(Box::new(DirBrowser::at_root(&base))) } else { View::Recent };
        let mut picker = DirPicker { view, base, recent: recent.to_vec(), labels, ..DirPicker::default() };
        picker.refilter();
        picker
    }

    fn refilter(&mut self) {
        self.matches = rank(self.input.value(), &self.labels);
        self.selected = 0;
        self.offset = 0;
    }

    fn typed_dir(&self) -> Option<PathBuf> {
        let text = self.input.value().trim().trim_matches('"');
        if text.is_empty() {
            return None;
        }
        let path = Path::new(text);
        let path = resolve(&self.base, path);
        path.is_dir().then_some(path)
    }

    fn selected_dir(&self) -> Option<&PathBuf> {
        self.matches.get(self.selected).map(|&i| &self.recent[i])
    }

    pub fn paste(&mut self, text: &str) {
        match &mut self.view {
            View::Browse(browser) => browser.paste(text),
            View::Recent => {
                self.input.paste(text);
                self.refilter();
            }
        }
    }

    pub fn handle_key(&mut self, key: &KeyEvent) -> DialogOutcome {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if let View::Browse(browser) = &mut self.view {
            return match browser.handle_key(key) {
                Some(Browsed::Pick(dir)) => DialogOutcome::Run(AppCommand::AddRepo(dir)),
                Some(Browsed::Cancel) if self.recent.is_empty() => DialogOutcome::Close,
                Some(Browsed::Cancel) => {
                    self.view = View::Recent;
                    DialogOutcome::Stay
                }
                None => DialogOutcome::Stay,
            };
        }
        if ctrl && key.code == KeyCode::Char('b') {
            self.view = View::Browse(Box::new(DirBrowser::at_root(&self.base)));
            return DialogOutcome::Stay;
        }
        let count = self.matches.len();
        match key.code {
            KeyCode::Esc => return DialogOutcome::Close,
            KeyCode::Down | KeyCode::Char('n') if count > 0 && (ctrl || key.code == KeyCode::Down) => {
                self.selected = (self.selected + 1) % count;
            }
            KeyCode::Up | KeyCode::Char('p') if count > 0 && (ctrl || key.code == KeyCode::Up) => {
                self.selected = (self.selected + count - 1) % count;
            }
            KeyCode::Tab => {
                if let Some(dir) = self.selected_dir() {
                    let text = dir.display().to_string();
                    self.input.set(text);
                    self.refilter();
                }
            }
            KeyCode::Enter => {
                let chosen = self.typed_dir().or_else(|| self.selected_dir().cloned());
                return match chosen {
                    Some(dir) => DialogOutcome::Run(AppCommand::AddRepo(dir)),
                    None => {
                        self.error = Some("no such folder".into());
                        DialogOutcome::Stay
                    }
                };
            }
            _ => {
                if self.input.handle(key) {
                    self.error = None;
                    self.refilter();
                }
            }
        }
        keep_visible(&mut self.offset, self.selected, LIST_ROWS);
        DialogOutcome::Stay
    }

    pub fn draw(&mut self, f: &mut Frame, t: &Theme) {
        let area = centered(f.area(), 80, LIST_ROWS as u16 + 8);
        if let View::Browse(browser) = &mut self.view {
            let block = t.modal(format!("Open a folder {} {}", glyphs::SEP, browser.location()), "esc back", t.accent());
            let inner = block.inner(area);
            f.render_widget(Clear, area);
            f.render_widget(block, area);
            browser.draw(f, inner, t);
            return;
        }
        let block = t.modal("Open a folder", "esc cancel", t.accent());
        let inner = block.inner(area);
        f.render_widget(Clear, area);
        f.render_widget(block, area);
        let w = inner.width as usize;

        let mut input_line = vec![Span::styled("path  ", t.dimmed())];
        input_line.extend(self.input.line(t.text(), true).spans.into_iter().map(|s| s.patch_style(Style::new().bg(t.sel()))));
        let mut lines = vec![Line::from(input_line), Line::raw("")];
        if self.matches.is_empty() {
            lines.push(Line::from(Span::styled("no recent folder matches", t.dimmed())));
        }
        let end = (self.offset + LIST_ROWS).min(self.matches.len());
        for row in self.offset..end {
            let picked = row == self.selected;
            let label = &self.labels[self.matches[row]];
            let pointer = if picked { glyphs::POINTER } else { " " };
            let spans = vec![
                Span::styled(format!("{pointer} "), t.s(t.accent())),
                Span::styled(label.clone(), if picked { t.bold(t.fg()) } else { t.text() }),
            ];
            lines.push(t.row(spans, w, picked));
        }
        while lines.len() < LIST_ROWS + 3 {
            lines.push(Line::raw(""));
        }
        lines.push(match &self.error {
            Some(e) => Line::from(Span::styled(e.clone(), t.s(t.err()))),
            None => Line::from(Span::styled("any folder works; inside a git repo it adds the repo with its worktrees", t.dimmed())),
        });
        lines.push(t.hints(&[("↑/↓", "pick"), ("tab", "complete"), (glyphs::ENTER, "open"), ("ctrl-b", "browse drives")]));
        f.render_widget(Paragraph::new(lines), inner);
    }
}
