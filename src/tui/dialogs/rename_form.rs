use std::path::{Path, PathBuf};

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};

use super::popup::centered;
use super::{DialogOutcome, TextInput};
use crate::agents::AgentId;
use crate::git::{GitPlan, Repo, same_path, slug};
use crate::style::{Theme, glyphs};
use crate::tui::AppCommand;

/// What is being renamed.
#[derive(Debug, Clone)]
enum Target {
    Agent(AgentId),
    /// A linked worktree: its folder moves to `<repo>.wt\<name>`, and its branch
    /// may be renamed to the same name.
    Worktree { repo: Repo, path: PathBuf, branch: Option<String> },
}

/// Whether renaming a worktree renames its branch too.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum BranchRename {
    #[default]
    Rename,
    Keep,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Field {
    #[default]
    Name,
    Branch,
}

/// Renames an agent, or a worktree (folder and branch, shown as "will run").
#[derive(Debug, Clone)]
pub struct RenameForm {
    target: Target,
    input: TextInput,
    branch_rename: BranchRename,
    focus: Field,
}

impl RenameForm {
    pub fn agent(agent: AgentId, current: &str) -> Self {
        RenameForm { target: Target::Agent(agent), input: TextInput::new(current), branch_rename: BranchRename::Keep, focus: Field::Name }
    }

    pub fn worktree(repo: Repo, path: &Path, branch: Option<String>) -> Self {
        let current = branch.clone().unwrap_or_else(|| path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
        RenameForm {
            target: Target::Worktree { repo, path: path.to_path_buf(), branch },
            input: TextInput::new(current),
            branch_rename: BranchRename::Rename,
            focus: Field::Name,
        }
    }

    /// The new folder for a worktree rename: unchanged when the slug matches.
    fn new_path(repo: &Repo, path: &Path, name: &str) -> PathBuf {
        let wanted = repo.worktree_base().join(slug(name));
        if same_path(&wanted, path) { path.to_path_buf() } else { repo.suggest_worktree_path(name) }
    }

    fn command(&self) -> Result<AppCommand, String> {
        let name = self.input.value().trim();
        if name.is_empty() {
            return Err("type a name".into());
        }
        match &self.target {
            Target::Agent(agent) => Ok(AppCommand::RenameAgent { agent: *agent, name: name.to_string() }),
            Target::Worktree { repo, path, branch } => {
                let to = Self::new_path(repo, path, name);
                let branch_change = match (self.branch_rename, branch) {
                    (BranchRename::Rename, Some(old)) if old != name => {
                        if repo.is_checked_out(name) {
                            return Err(format!("branch {name} is checked out elsewhere"));
                        }
                        Some((old.as_str(), name))
                    }
                    _ => None,
                };
                if same_path(&to, path) && branch_change.is_none() {
                    return Err("nothing changes".into());
                }
                let plan = GitPlan::rename(repo.root(), path, &to, branch_change);
                Ok(AppCommand::MoveWorktree { repo: repo.root().to_path_buf(), plan, from: path.clone(), to })
            }
        }
    }

    pub fn paste(&mut self, text: &str) {
        if self.focus == Field::Name {
            self.input.paste(text);
        }
    }

    pub fn handle_key(&mut self, key: &KeyEvent) -> DialogOutcome {
        let has_branch_field = matches!(&self.target, Target::Worktree { branch: Some(_), .. });
        match key.code {
            KeyCode::Esc => DialogOutcome::Close,
            KeyCode::Enter => self.command().map_or(DialogOutcome::Stay, DialogOutcome::Run),
            KeyCode::Tab | KeyCode::BackTab | KeyCode::Down | KeyCode::Up if has_branch_field => {
                self.focus = match self.focus {
                    Field::Name => Field::Branch,
                    Field::Branch => Field::Name,
                };
                DialogOutcome::Stay
            }
            KeyCode::Char(' ') if self.focus == Field::Branch => {
                self.branch_rename = match self.branch_rename {
                    BranchRename::Rename => BranchRename::Keep,
                    BranchRename::Keep => BranchRename::Rename,
                };
                DialogOutcome::Stay
            }
            _ => {
                if self.focus == Field::Name {
                    self.input.handle(key);
                }
                DialogOutcome::Stay
            }
        }
    }

    pub fn draw(&self, f: &mut Frame, t: &Theme) {
        let (title, height) = match &self.target {
            Target::Agent(_) => ("Rename agent", 7),
            Target::Worktree { .. } => ("Rename worktree", 13),
        };
        let area = centered(f.area(), 80, height);
        let block = t.modal(title, "esc cancel", t.accent());
        let inner = block.inner(area);
        f.render_widget(Clear, area);
        f.render_widget(block, area);
        let w = inner.width as usize;

        let focused = self.focus == Field::Name;
        let mut name_line = vec![Span::styled("name  ", t.dimmed())];
        let mut field = self.input.line(t.text(), focused);
        field.spans.push(Span::raw(" ".repeat(w.saturating_sub(6 + field.width()))));
        let bg = if focused { t.sel() } else { t.bg() };
        name_line.extend(field.spans.into_iter().map(|s| s.patch_style(Style::new().bg(bg))));
        let mut lines = vec![Line::raw(""), Line::from(name_line), Line::raw("")];

        if let Target::Worktree { branch: Some(branch), .. } = &self.target {
            let mark = match self.branch_rename {
                BranchRename::Rename => glyphs::BOX_ON,
                BranchRename::Keep => glyphs::BOX_OFF,
            };
            let style = if self.focus == Field::Branch { t.s(t.accent()) } else { t.text() };
            lines.push(Line::from(vec![
                Span::raw("      "),
                Span::styled(format!("{mark} rename branch {branch} too"), style),
                Span::styled("  uncheck when it is already pushed", t.dimmed()),
            ]));
            lines.push(Line::from(Span::styled("─".repeat(w), t.s(t.border()))));
            lines.push(Line::from(Span::styled("will run", t.dimmed())));
        }
        if let Target::Worktree { .. } = &self.target {
            match self.command() {
                Ok(AppCommand::MoveWorktree { plan, .. }) => {
                    lines.extend(plan.display_lines().into_iter().map(|l| Line::from(Span::styled(l, t.s(t.accent())))));
                }
                Ok(_) => {}
                Err(e) => lines.push(Line::from(Span::styled(e, t.s(t.err())))),
            }
        }
        let footer_at = inner.height.saturating_sub(1) as usize;
        while lines.len() < footer_at {
            lines.push(Line::raw(""));
        }
        lines.truncate(footer_at);
        lines.push(t.hints(&[(glyphs::ENTER, "rename"), ("esc", "cancel")]));
        f.render_widget(Paragraph::new(lines), inner);
    }
}
