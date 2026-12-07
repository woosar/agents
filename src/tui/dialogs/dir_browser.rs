use std::path::{Path, PathBuf};

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_width::UnicodeWidthStr;

use super::TextInput;
use super::fuzzy::rank;
use super::popup::keep_visible;
use crate::git::resolve;
use crate::style::{Theme, glyphs};

/// One subfolder of the folder being browsed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Folder {
    name: String,
    path: PathBuf,
    kind: FolderKind,
}

/// Whether a folder is the root of a checkout (it has a `.git` of its own:
/// a directory for a repository, a file for a linked worktree).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum FolderKind {
    #[default]
    Plain,
    Checkout,
}

/// What the browser asks its owner to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Browsed {
    /// Open this folder, or the repository it belongs to.
    Pick(PathBuf),
    Cancel,
}

/// A folder browser, ported from grove: lists the subfolders of one folder
/// (the drives above a drive root on Windows), typing filters them, and typing a
/// path that ends in `\` or `/` jumps there. Checkouts are marked; `⏎` on one
/// picks it, on any other folder goes into it. `ctrl-s` picks the folder shown.
#[derive(Debug, Clone, Default)]
pub struct DirBrowser {
    /// `None` lists the drives.
    dir: Option<PathBuf>,
    folders: Vec<Folder>,
    names: Vec<String>,
    filter: TextInput,
    /// Indices into `folders` matching the filter, best first.
    shown: Vec<usize>,
    selected: usize,
    offset: usize,
    error: Option<String>,
}

impl DirBrowser {
    /// Starts at the root: the drive list on Windows (with `near`'s drive
    /// selected), `/` elsewhere.
    pub fn at_root(near: &Path) -> Self {
        let mut browser = DirBrowser::default();
        if cfg!(windows) {
            let drive = near.components().next().map(|c| format!("{}\\", c.as_os_str().to_string_lossy()));
            browser.go(None, drive.as_deref());
        } else {
            browser.go(Some(PathBuf::from("/")), None);
        }
        browser
    }

    /// Lists `dir` (the drives for `None`) and selects the entry named `select`.
    fn go(&mut self, dir: Option<PathBuf>, select: Option<&str>) {
        self.error = None;
        self.folders = match &dir {
            Some(d) => match std::fs::read_dir(d) {
                Ok(entries) => {
                    let mut out: Vec<Folder> = entries
                        .filter_map(Result::ok)
                        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                        .map(|e| Folder::new(e.file_name().to_string_lossy().into_owned(), e.path()))
                        .collect();
                    out.sort_by_key(|f| f.name.to_lowercase());
                    out
                }
                Err(e) => {
                    self.error = Some(format!("can't read {}: {e}", d.display()));
                    Vec::new()
                }
            },
            None => drives(),
        };
        self.names = self.folders.iter().map(|f| f.name.clone()).collect();
        self.dir = dir;
        self.filter = TextInput::default();
        self.refilter();
        if let Some(name) = select
            && let Some(i) = self.shown.iter().position(|&i| self.folders[i].name.eq_ignore_ascii_case(name))
        {
            self.selected = i;
        }
    }

    fn refilter(&mut self) {
        let query = self.filter.value();
        // Hidden folders only when asked for.
        let show_hidden = query.starts_with('.');
        self.shown = rank(query, &self.names).into_iter().filter(|&i| show_hidden || !self.folders[i].name.starts_with('.')).collect();
        self.selected = 0;
        self.offset = 0;
    }

    fn selected_folder(&self) -> Option<&Folder> {
        self.shown.get(self.selected).map(|&i| &self.folders[i])
    }

    fn up(&mut self) {
        let Some(dir) = self.dir.clone() else {
            return;
        };
        let name = dir.file_name().map(|n| n.to_string_lossy().into_owned());
        match dir.parent() {
            Some(parent) => self.go(Some(parent.to_path_buf()), name.as_deref()),
            // Above a drive root: the drive list (only Windows has one).
            None if cfg!(windows) => {
                let drive = format!("{}\\", dir.to_string_lossy().trim_end_matches(['\\', '/']));
                self.go(None, Some(&drive));
            }
            None => {}
        }
    }

    fn enter_selected(&mut self) {
        if let Some(path) = self.selected_folder().map(|f| f.path.clone()) {
            self.go(Some(path), None);
        }
    }

    /// The filter as a path: `D:\`, `..\`, `src\` relative to the folder shown.
    fn jump_to_typed(&mut self) -> bool {
        let typed = PathBuf::from(self.filter.value());
        let target = match &self.dir {
            Some(dir) => resolve(dir, &typed),
            None if typed.is_absolute() => resolve(Path::new(""), &typed),
            None => return false,
        };
        if target.is_dir() {
            self.go(Some(target), None);
            true
        } else {
            false
        }
    }

    /// A separator right after a name jumps there, or into the only match.
    fn jump_with_separator(&mut self, separator: char) -> bool {
        let before = self.filter.value().to_string();
        self.filter.set(format!("{before}{separator}"));
        if self.jump_to_typed() {
            return true;
        }
        self.filter.set(before);
        self.refilter();
        if self.shown.len() == 1 {
            self.enter_selected();
            return true;
        }
        false
    }

    pub fn paste(&mut self, text: &str) {
        self.filter.paste(text);
        if !self.jump_to_typed() {
            self.refilter();
        }
    }

    pub fn handle_key(&mut self, key: &KeyEvent) -> Option<Browsed> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let n = self.shown.len();
        let step = |at: usize, by: isize| if n == 0 { 0 } else { (at as isize + by).clamp(0, n as isize - 1) as usize };
        match key.code {
            KeyCode::Esc if !self.filter.value().is_empty() => {
                self.filter = TextInput::default();
                self.refilter();
            }
            KeyCode::Esc => return Some(Browsed::Cancel),
            KeyCode::Down => self.selected = step(self.selected, 1),
            KeyCode::Up => self.selected = step(self.selected, -1),
            KeyCode::Char('n' | 'j') if ctrl => self.selected = step(self.selected, 1),
            KeyCode::Char('p' | 'k') if ctrl => self.selected = step(self.selected, -1),
            KeyCode::PageDown => self.selected = step(self.selected, 10),
            KeyCode::PageUp => self.selected = step(self.selected, -10),
            KeyCode::Char('s') if ctrl => return self.dir.clone().map(Browsed::Pick),
            KeyCode::Right | KeyCode::Tab => self.enter_selected(),
            KeyCode::Left => self.up(),
            KeyCode::Backspace if self.filter.value().is_empty() => self.up(),
            KeyCode::Enter => match self.selected_folder().map(|f| (f.kind, f.path.clone())) {
                Some((FolderKind::Checkout, path)) => return Some(Browsed::Pick(path)),
                Some((FolderKind::Plain, _)) => self.enter_selected(),
                None if !self.filter.value().is_empty() && !self.jump_to_typed() => {
                    self.error = Some(format!("no folder matches {}", self.filter.value()));
                }
                None => {}
            },
            KeyCode::Char(c @ ('/' | '\\')) if !ctrl => {
                if self.filter.value().is_empty() || !self.jump_with_separator(c) {
                    self.filter.handle(key);
                    self.refilter();
                }
            }
            _ => {
                if self.filter.handle(key) {
                    self.error = None;
                    self.refilter();
                }
            }
        }
        None
    }

    /// Where the browser is, for the dialog title.
    pub fn location(&self) -> String {
        self.dir.as_ref().map_or_else(|| "drives".to_string(), |d| d.display().to_string())
    }

    pub fn draw(&mut self, f: &mut Frame, area: Rect, t: &Theme) {
        let w = area.width as usize;
        let [input, list, footer] = Layout::vertical([Constraint::Length(2), Constraint::Min(1), Constraint::Length(1)]).areas(area);
        let mut line = self.filter.line(t.text(), true);
        line.spans.insert(0, Span::styled(format!("{} ", glyphs::POINTER), t.s(t.accent())));
        line.spans.push(match &self.error {
            Some(e) => Span::styled(format!("  {e}"), t.s(t.err())),
            None => Span::styled(format!("  {} of {} folders", self.shown.len(), self.folders.len()), t.dimmed()),
        });
        f.render_widget(Paragraph::new(vec![line, Line::from(Span::styled("─".repeat(w), t.s(t.border())))]), input);

        let h = list.height as usize;
        keep_visible(&mut self.offset, self.selected, h);
        let mut lines: Vec<Line> = self
            .shown
            .iter()
            .enumerate()
            .skip(self.offset)
            .take(h)
            .map(|(row, &i)| {
                let folder = &self.folders[i];
                let selected = row == self.selected;
                let pointer = if selected { glyphs::POINTER } else { " " };
                let (tag, style) = match folder.kind {
                    FolderKind::Checkout => ("git", t.bold(t.branch())),
                    FolderKind::Plain => ("", t.text()),
                };
                let name = format!("{}\\", folder.name.trim_end_matches(['\\', '/']));
                let room = w.saturating_sub(4 + tag.len() + 2);
                let pad = room.saturating_sub(name.width());
                t.row(
                    vec![
                        Span::styled(format!("{pointer} "), t.s(t.accent())),
                        Span::styled(name, style),
                        Span::raw(" ".repeat(pad + 2)),
                        Span::styled(tag, t.dimmed()),
                    ],
                    w,
                    selected,
                )
            })
            .collect();
        if lines.is_empty() && self.error.is_none() {
            let msg = if self.filter.value().is_empty() { "no folders in here: ctrl-s opens this one, ← goes up" } else { "no folder matches: esc clears the filter" };
            lines.push(Line::from(Span::styled(msg, t.dimmed())));
        }
        f.render_widget(Paragraph::new(lines), list);
        f.render_widget(
            Paragraph::new(t.hints(&[("→/←", "in/up"), (glyphs::ENTER, "open/pick git"), ("ctrl-s", "open this folder"), ("esc", "back")])),
            footer,
        );
    }
}

impl Folder {
    fn new(name: String, path: PathBuf) -> Self {
        let kind = if path.join(".git").exists() { FolderKind::Checkout } else { FolderKind::Plain };
        Folder { name, path, kind }
    }
}

/// Drive roots that exist (Windows); empty elsewhere.
fn drives() -> Vec<Folder> {
    if !cfg!(windows) {
        return Vec::new();
    }
    (b'A'..=b'Z')
        .map(|c| format!("{}:\\", c as char))
        .filter(|d| Path::new(d).is_dir())
        .map(|d| Folder::new(d.clone(), PathBuf::from(d)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(b: &mut DirBrowser, code: KeyCode) -> Option<Browsed> {
        b.handle_key(&KeyEvent::new(code, KeyModifiers::NONE))
    }

    fn typing(b: &mut DirBrowser, text: &str) {
        for c in text.chars() {
            press(b, KeyCode::Char(c));
        }
    }

    #[test]
    fn browses_filters_and_picks_a_checkout() {
        let root = std::env::temp_dir().join(format!("agents-browse-{}", uuid::Uuid::new_v4().simple()));
        for d in ["work/alpha/.git", "work/beta-service/.git", "work/notes", "work/.hidden"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        let mut b = DirBrowser::default();
        b.go(Some(root.clone()), None);
        assert_eq!(b.shown.len(), 1);
        // ⏎ on a plain folder goes in; hidden folders stay out of the list.
        press(&mut b, KeyCode::Enter);
        assert!(b.location().ends_with("work"));
        assert_eq!(b.shown.len(), 3);
        // Typing filters fuzzily; ⏎ on a checkout picks it.
        typing(&mut b, "bsv");
        assert_eq!(b.shown.len(), 1);
        assert_eq!(press(&mut b, KeyCode::Enter), Some(Browsed::Pick(root.join("work").join("beta-service"))));
        // Esc clears the filter first, then cancels.
        press(&mut b, KeyCode::Esc);
        assert_eq!(b.shown.len(), 3);
        // ← goes up and lands on the folder it came from.
        press(&mut b, KeyCode::Left);
        assert_eq!(b.selected_folder().map(|f| f.name.as_str()), Some("work"));
        // A typed path with a separator jumps; a unique fuzzy hit goes in.
        typing(&mut b, "work\\not\\");
        assert!(b.location().ends_with("notes"), "{}", b.location());
        typing(&mut b, "..\\");
        assert!(b.location().ends_with("work"), "{}", b.location());
        let ctrl_s = KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL);
        assert!(matches!(b.handle_key(&ctrl_s), Some(Browsed::Pick(_))));
        assert_eq!(press(&mut b, KeyCode::Esc), Some(Browsed::Cancel));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    #[cfg(windows)]
    fn starts_at_the_drive_list_with_the_current_drive_selected() {
        let b = DirBrowser::at_root(Path::new(r"C:\DEV\agents"));
        assert_eq!(b.location(), "drives");
        assert_eq!(b.selected_folder().map(|f| f.name.as_str()), Some("C:\\"));
    }
}
