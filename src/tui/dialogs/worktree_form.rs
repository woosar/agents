use std::path::PathBuf;

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};

use super::fuzzy::rank;
use super::popup::{centered, keep_visible};
use super::{DialogOutcome, TextInput};
use crate::agents::AgentKind;
use crate::git::{BranchCandidate, CopyList, GitPlan, Repo};
use crate::style::{Theme, glyphs};
use crate::tui::AppCommand;

/// Branch rows shown at once in "existing branch" mode.
const LIST_ROWS: usize = 8;
const LABEL_W: usize = 10;

/// Check out a branch that exists, or create a new one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Existing,
    New,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Field {
    Mode,
    #[default]
    Branch,
    Base,
    Path,
    Copy,
    Agent,
}

/// Whether to copy untracked config files into the new worktree.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum CopyConfig {
    #[default]
    Copy,
    Skip,
}

/// The "New worktree" form, ported from grove. In "existing branch" mode the
/// branch field filters the branches nobody has checked out and ↑/↓ picks one;
/// in "new branch" mode it names a new branch created from "from". ctrl-t
/// switches. The folder follows the branch as `<repo>.wt\<branch-slug>` until
/// edited. Shows the exact commands under "will run", and can start an agent
/// in the new worktree right away.
#[derive(Debug, Clone, Default)]
pub struct WorktreeForm {
    repo: Repo,
    copy_candidates: Vec<String>,
    candidates: Vec<BranchCandidate>,
    names: Vec<String>,
    /// Every local branch, checked out or not.
    locals: Vec<String>,
    mode: Mode,
    branch: TextInput,
    base: TextInput,
    path: TextInput,
    path_edited: bool,
    copy: CopyConfig,
    start: Option<AgentKind>,
    focus: Field,
    matches: Vec<usize>,
    selected: usize,
    offset: usize,
}

impl WorktreeForm {
    pub fn new(repo: Repo, candidates: Vec<BranchCandidate>, copy_candidates: Vec<String>) -> Self {
        let names = candidates.iter().map(|c| c.name().to_string()).collect();
        let locals = candidates
            .iter()
            .filter(|c| c.remote_ref().is_none())
            .map(|c| c.name().to_string())
            .chain(repo.worktrees().iter().filter_map(|w| w.branch().map(str::to_string)))
            .collect();
        let base = repo.main_branch().unwrap_or("HEAD").to_string();
        let mode = if candidates.is_empty() { Mode::New } else { Mode::Existing };
        let mut form = WorktreeForm {
            repo,
            copy_candidates,
            candidates,
            names,
            locals,
            mode,
            base: TextInput::new(base),
            start: Some(AgentKind::Claude),
            ..WorktreeForm::default()
        };
        form.refilter();
        form.suggest_path();
        form
    }

    fn fields(&self) -> &'static [Field] {
        match self.mode {
            Mode::Existing => &[Field::Mode, Field::Branch, Field::Path, Field::Copy, Field::Agent],
            Mode::New => &[Field::Mode, Field::Branch, Field::Base, Field::Path, Field::Copy, Field::Agent],
        }
    }

    fn move_focus(&mut self, forward: bool) {
        let fields = self.fields();
        let n = fields.len();
        let at = fields.iter().position(|&f| f == self.focus).unwrap_or(0);
        self.focus = fields[if forward { (at + 1) % n } else { (at + n - 1) % n }];
    }

    fn toggle_mode(&mut self) {
        self.mode = match self.mode {
            Mode::Existing => Mode::New,
            Mode::New => Mode::Existing,
        };
        if !self.fields().contains(&self.focus) {
            self.focus = Field::Branch;
        }
        self.refilter();
        self.suggest_path();
    }

    fn refilter(&mut self) {
        self.matches = rank(self.branch.value(), &self.names);
        self.selected = 0;
        self.offset = 0;
    }

    fn move_selection(&mut self, down: bool) {
        let n = self.matches.len();
        if n == 0 {
            return;
        }
        self.selected = if down { (self.selected + 1) % n } else { (self.selected + n - 1) % n };
        keep_visible(&mut self.offset, self.selected, LIST_ROWS);
        self.suggest_path();
    }

    fn selected_candidate(&self) -> Option<&BranchCandidate> {
        self.matches.get(self.selected).map(|&i| &self.candidates[i])
    }

    /// The branch the worktree will have checked out.
    fn target_name(&self) -> &str {
        match self.mode {
            Mode::Existing => self.selected_candidate().map_or("", BranchCandidate::name),
            Mode::New => self.branch.value().trim(),
        }
    }

    fn suggest_path(&mut self) {
        if self.path_edited {
            return;
        }
        let name = self.target_name();
        let suggested = self.repo.suggest_worktree_path(if name.is_empty() { "new" } else { name });
        self.path.set(suggested.display().to_string());
    }

    fn copy_list(&self) -> CopyList {
        match self.copy {
            CopyConfig::Copy => CopyList::existing(self.repo.root(), &self.copy_candidates),
            CopyConfig::Skip => CopyList::default(),
        }
    }

    /// The plan to run and the new worktree's path, or why the form isn't ready.
    fn plan(&self) -> Result<(GitPlan, PathBuf), String> {
        let root = self.repo.root();
        let path = PathBuf::from(self.path.value().trim());
        if path.as_os_str().is_empty() {
            return Err("type a path".into());
        }
        if path.exists() {
            return Err(format!("{} already exists", path.display()));
        }
        let plan = match self.mode {
            Mode::Existing => {
                let Some(c) = self.selected_candidate() else {
                    return Err(if self.candidates.is_empty() {
                        "every branch is checked out somewhere: ctrl-t for a new one".into()
                    } else {
                        format!("no free branch matches \"{}\": ctrl-t to create it", self.branch.value().trim())
                    });
                };
                match c.remote_ref() {
                    Some(remote) => GitPlan::add_new(root, c.name(), remote, &path, self.copy_list()),
                    None => GitPlan::add_existing(root, c.name(), &path, self.copy_list()),
                }
            }
            Mode::New => {
                let name = self.branch.value().trim();
                if name.is_empty() {
                    return Err("type a name for the new branch".into());
                }
                if self.repo.is_checked_out(name) {
                    return Err(format!("{name} is checked out in another worktree"));
                }
                if self.locals.iter().any(|b| b == name) || self.names.iter().any(|b| b == name) {
                    return Err(format!("{name} already exists: ctrl-t to pick it"));
                }
                let base = self.base.value().trim();
                if base.is_empty() {
                    return Err("type what to branch from".into());
                }
                GitPlan::add_new(root, name, base, &path, self.copy_list())
            }
        };
        Ok((plan, path))
    }

    pub fn paste(&mut self, text: &str) {
        match self.focus {
            Field::Branch => {
                self.branch.paste(text);
                self.refilter();
                self.suggest_path();
            }
            Field::Base => self.base.paste(text),
            Field::Path => {
                self.path.paste(text);
                self.path_edited = true;
            }
            Field::Mode | Field::Copy | Field::Agent => {}
        }
    }

    pub fn handle_key(&mut self, key: &KeyEvent) -> DialogOutcome {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let picking = self.mode == Mode::Existing && self.focus == Field::Branch;
        match key.code {
            KeyCode::Esc => return DialogOutcome::Close,
            KeyCode::Char('t') if ctrl => self.toggle_mode(),
            KeyCode::Char('n') if ctrl && self.mode == Mode::Existing => self.move_selection(true),
            KeyCode::Char('p') if ctrl && self.mode == Mode::Existing => self.move_selection(false),
            KeyCode::Down if picking => self.move_selection(true),
            KeyCode::Up if picking => self.move_selection(false),
            KeyCode::Tab | KeyCode::Down => self.move_focus(true),
            KeyCode::BackTab | KeyCode::Up => self.move_focus(false),
            KeyCode::Char(' ') | KeyCode::Left | KeyCode::Right if self.focus == Field::Mode => self.toggle_mode(),
            KeyCode::Char(' ') if self.focus == Field::Copy => {
                self.copy = match self.copy {
                    CopyConfig::Copy => CopyConfig::Skip,
                    CopyConfig::Skip => CopyConfig::Copy,
                };
            }
            KeyCode::Char(' ') | KeyCode::Right if self.focus == Field::Agent => self.cycle_agent(true),
            KeyCode::Left if self.focus == Field::Agent => self.cycle_agent(false),
            KeyCode::Enter => {
                return match self.plan() {
                    Ok((plan, path)) => DialogOutcome::Run(AppCommand::CreateWorktree {
                        repo: self.repo.root().to_path_buf(),
                        plan,
                        path,
                        start: self.start,
                    }),
                    Err(_) => DialogOutcome::Stay,
                };
            }
            _ => match self.focus {
                Field::Branch => {
                    if self.branch.handle(key) {
                        self.refilter();
                        self.suggest_path();
                    }
                }
                Field::Base => {
                    self.base.handle(key);
                }
                Field::Path => {
                    if self.path.handle(key) {
                        self.path_edited = true;
                    }
                }
                Field::Mode | Field::Copy | Field::Agent => {}
            },
        }
        DialogOutcome::Stay
    }

    fn cycle_agent(&mut self, forward: bool) {
        let options = [None, Some(AgentKind::Claude), Some(AgentKind::Copilot)];
        let at = options.iter().position(|o| *o == self.start).unwrap_or(0);
        let n = options.len();
        self.start = options[if forward { (at + 1) % n } else { (at + n - 1) % n }];
    }

    pub fn draw(&self, f: &mut Frame, t: &Theme) {
        let area = centered(f.area(), 90, 30);
        let block = t.modal(format!("New worktree {} {}", glyphs::SEP, self.repo.name()), "ctrl-t existing / new", t.accent());
        let inner = block.inner(area);
        f.render_widget(Clear, area);
        f.render_widget(block, area);
        let w = inner.width as usize;
        let field_w = w.saturating_sub(LABEL_W + 10);

        let input = |label: &str, input: &TextInput, field: Field, right: &str| {
            let focused = self.focus == field;
            let mut spans = vec![Span::styled(format!("{label:<LABEL_W$}"), t.dimmed())];
            let mut line = input.line(t.text(), focused);
            let used = line.width();
            line.spans.push(Span::raw(" ".repeat(field_w.saturating_sub(used))));
            let bg = if focused { Style::new().bg(t.sel()) } else { Style::new().bg(t.bg()) };
            spans.extend(line.spans.into_iter().map(|s| s.patch_style(bg)));
            spans.push(Span::styled(format!(" {right}"), if focused { t.s(t.accent()) } else { t.dimmed() }));
            Line::from(spans)
        };
        let choice = |label: &str, field: Field, text: String, note: String| {
            let style = if self.focus == field { t.s(t.accent()) } else { t.text() };
            Line::from(vec![
                Span::styled(format!("{label:<LABEL_W$}"), t.dimmed()),
                Span::styled(text, style),
                Span::styled(format!("  {note}"), t.dimmed()),
            ])
        };
        let radio = |m: Mode, text: &str| {
            let on = self.mode == m;
            let style = match (on, self.focus == Field::Mode) {
                (true, true) => t.bold(t.accent()),
                (true, false) => t.bold(t.fg()),
                (false, _) => t.dimmed(),
            };
            vec![
                Span::styled(format!("{} ", if on { glyphs::RADIO_ON } else { glyphs::RADIO_OFF }), t.s(t.accent())),
                Span::styled(text.to_string(), style),
            ]
        };

        let mut mode_row = vec![Span::styled(format!("{:<LABEL_W$}", "checkout"), t.dimmed())];
        mode_row.extend(radio(Mode::Existing, "existing branch"));
        mode_row.push(Span::raw("   "));
        mode_row.extend(radio(Mode::New, "new branch"));
        let mut lines = vec![Line::from(mode_row), Line::raw("")];

        match self.mode {
            Mode::Existing => {
                let count = format!("{}/{}", self.matches.len(), self.candidates.len());
                lines.push(input("branch", &self.branch, Field::Branch, &count));
                if self.candidates.is_empty() {
                    lines.push(Line::from(Span::styled(
                        format!("{:LABEL_W$}every branch is checked out in some worktree", ""),
                        t.dimmed(),
                    )));
                }
                let end = (self.offset + LIST_ROWS).min(self.matches.len());
                for row in self.offset..end {
                    let c = &self.candidates[self.matches[row]];
                    let picked = row == self.selected;
                    let mut spans = vec![
                        Span::raw(" ".repeat(LABEL_W)),
                        Span::styled(format!("{} ", if picked { glyphs::POINTER } else { " " }), t.s(t.accent())),
                        Span::styled(c.name().to_string(), if picked { t.bold(t.branch()) } else { t.s(t.branch()) }),
                    ];
                    if let Some(r) = c.remote_ref() {
                        spans.push(Span::styled(format!("  from {r}"), t.dimmed()));
                    }
                    lines.push(Line::from(spans));
                }
            }
            Mode::New => {
                lines.push(input("branch", &self.branch, Field::Branch, "new"));
                lines.push(Line::raw(""));
                lines.push(input("from", &self.base, Field::Base, ""));
            }
        }

        let files: Vec<String> = CopyList::existing(self.repo.root(), &self.copy_candidates)
            .files()
            .iter()
            .map(|p| p.display().to_string())
            .collect();
        let copy_text = match self.copy {
            CopyConfig::Copy => format!("{} copy untracked config", glyphs::BOX_ON),
            CopyConfig::Skip => format!("{} copy untracked config", glyphs::BOX_OFF),
        };
        let agent_text = match self.start {
            None => "‹ don't start an agent ›".to_string(),
            Some(kind) => format!("‹ start {} ›", kind.title()),
        };
        lines.extend([
            Line::raw(""),
            input("path", &self.path, Field::Path, if self.path_edited { "edited" } else { "auto" }),
            Line::raw(""),
            choice("", Field::Copy, copy_text, if files.is_empty() { "none found".into() } else { files.join(", ") }),
            choice("then", Field::Agent, agent_text, String::new()),
            Line::from(Span::styled("─".repeat(w), t.s(t.border()))),
            Line::from(Span::styled("will run", t.dimmed())),
        ]);
        match self.plan() {
            Ok((plan, _)) => lines.extend(plan.display_lines().into_iter().map(|l| Line::from(Span::styled(l, t.s(t.accent()))))),
            Err(e) => lines.push(Line::from(Span::styled(e, t.s(t.err())))),
        }
        let footer_at = inner.height.saturating_sub(1) as usize;
        while lines.len() < footer_at {
            lines.push(Line::raw(""));
        }
        lines.truncate(footer_at);
        lines.push(t.hints(&[("tab", "next field"), ("space", "toggle"), (glyphs::ENTER, "create"), ("esc", "cancel")]));
        f.render_widget(Paragraph::new(lines), inner);
    }
}
