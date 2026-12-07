#![forbid(unsafe_code)]

mod agents;
mod cli;
mod fleet;
mod git;
mod handoff_command;
mod hook_command;
mod ipc;
mod notify;
mod process;
mod shells;
mod status;
mod status_line_command;
mod store;
mod style;
mod terminal;
mod tui;
mod usage;

use clap::Parser;

use crate::cli::{Cli, Command};

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    match cli.command() {
        Some(Command::Hook { kind, event }) => {
            hook_command::forward(*kind, event);
            Ok(())
        }
        Some(Command::Statusline) => {
            status_line_command::forward();
            Ok(())
        }
        Some(Command::Handoff { file, name }) => handoff_command::run(file.as_deref(), name.as_deref()),
        None => tui::run(cli.path()),
    }
}
