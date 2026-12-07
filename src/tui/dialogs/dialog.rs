use ratatui::Frame;
use ratatui::crossterm::event::KeyEvent;

use super::{Confirm, DialogOutcome, DirPicker, Help, KindPicker, PlacementPicker, RenameForm, SwitcherDialog, ThemePicker, WorktreeForm};
use crate::style::Theme;

/// The dialog currently open over the screen.
#[derive(Debug, Clone)]
pub enum Dialog {
    DirPicker(DirPicker),
    Switcher(Box<SwitcherDialog>),
    KindPicker(KindPicker),
    WorktreeForm(Box<WorktreeForm>),
    Rename(RenameForm),
    Confirm(Confirm),
    Theme(ThemePicker),
    Placement(PlacementPicker),
    Help(Help),
}

impl Dialog {
    pub fn handle_key(&mut self, key: &KeyEvent) -> DialogOutcome {
        match self {
            Dialog::DirPicker(d) => d.handle_key(key),
            Dialog::Switcher(d) => d.handle_key(key),
            Dialog::KindPicker(d) => d.handle_key(key),
            Dialog::WorktreeForm(d) => d.handle_key(key),
            Dialog::Rename(d) => d.handle_key(key),
            Dialog::Confirm(d) => d.handle_key(key),
            Dialog::Theme(d) => d.handle_key(key),
            Dialog::Placement(d) => d.handle_key(key),
            Dialog::Help(d) => d.handle_key(),
        }
    }

    /// Pasted text goes into the focused text field, if the dialog has one.
    pub fn paste(&mut self, text: &str) {
        match self {
            Dialog::DirPicker(d) => d.paste(text),
            Dialog::Switcher(d) => d.paste(text),
            Dialog::WorktreeForm(d) => d.paste(text),
            Dialog::Rename(d) => d.paste(text),
            Dialog::KindPicker(_) | Dialog::Confirm(_) | Dialog::Theme(_) | Dialog::Placement(_) | Dialog::Help(_) => {}
        }
    }

    pub fn draw(&mut self, f: &mut Frame, t: &Theme) {
        match self {
            Dialog::DirPicker(d) => d.draw(f, t),
            Dialog::Switcher(d) => d.draw(f, t),
            Dialog::KindPicker(d) => d.draw(f, t),
            Dialog::WorktreeForm(d) => d.draw(f, t),
            Dialog::Rename(d) => d.draw(f, t),
            Dialog::Confirm(d) => d.draw(f, t),
            Dialog::Theme(d) => d.draw(f, t),
            Dialog::Placement(d) => d.draw(f, t),
            Dialog::Help(d) => d.draw(f, t),
        }
    }
}
