use std::path::Path;
use std::sync::Mutex;
use std::sync::mpsc;
use std::thread;

use anyhow::{Context, Result};
use ratatui::crossterm::event::{self, DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste, EnableFocusChange, EnableMouseCapture};
use ratatui::crossterm::execute;

use super::{App, AppCommand, AppEvent, EventSender, Startup};
use crate::fleet::{LaunchContext, SessionStore};
use crate::notify::DesktopNotifier;
use crate::ipc::IpcServer;
use crate::shells::ShellCommand;
use crate::status::{HookFiles, StatusLine};
use crate::store::{Config, Paths, State};
use crate::style::{ColorDepth, Palette, Theme};

/// Wires everything together and runs the TUI until the user quits.
pub fn run(path: Option<&Path>) -> Result<()> {
    let paths = Paths::new()?;
    init_logging(&paths);
    let config = Config::load_or_create(&paths.config_file())?;
    let state = State::load(&paths.state_file());

    let (tx, rx) = mpsc::channel();
    let events = EventSender::new(tx);
    let ipc_events = events.clone();
    let server = IpcServer::start(move |message| ipc_events.send(AppEvent::Agent(message.agent(), message.into_message())))?;
    let exe = std::env::current_exe().context("locating the agents executable")?;
    let hooks = HookFiles::write(&paths.hooks_dir(), &exe, StatusLine::from_environment())?;
    let launch = LaunchContext::new(config.clone(), hooks, server.endpoint().clone(), SessionStore::from_environment(), exe);

    let palette = state.theme().and_then(Palette::by_id).unwrap_or(&Palette::DEFAULT);
    let theme = Theme::new(palette, ColorDepth::detect());
    let base_dir = std::env::current_dir().unwrap_or_default();
    let shell = ShellCommand::detect(config.terminal());
    let mut app = App::new(Startup::new(paths, config, state, theme, base_dir.clone(), shell), launch, events.clone(), DesktopNotifier);
    if let Some(path) = path {
        let dir = crate::git::resolve(&base_dir, path);
        app.run_command(AppCommand::AddRepo(dir));
    }

    let input_events = events;
    thread::Builder::new().name("input".into()).spawn(move || {
        while let Ok(event) = event::read() {
            input_events.send(AppEvent::Input(event));
        }
    })?;

    let mut terminal = ratatui::init();
    restore_modes_on_panic();
    execute!(std::io::stdout(), EnableFocusChange, EnableBracketedPaste, EnableMouseCapture)?;
    let result = app.run(&mut terminal, &rx);
    disable_modes();
    ratatui::restore();
    result
}

/// ratatui's panic hook restores raw mode and the screen, but not the modes this
/// app turns on; without this a crash leaves the shell capturing the mouse.
fn restore_modes_on_panic() {
    let ratatui_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        disable_modes();
        ratatui_hook(info);
    }));
}

fn disable_modes() {
    let _ = execute!(std::io::stdout(), DisableMouseCapture, DisableBracketedPaste, DisableFocusChange);
}

/// Logs go to a file: stdout belongs to the TUI.
fn init_logging(paths: &Paths) {
    let Ok(file) = std::fs::OpenOptions::new().create(true).append(true).open(paths.log_file()) else {
        return;
    };
    let _ = tracing_subscriber::fmt().with_writer(Mutex::new(file)).with_ansi(false).with_max_level(tracing::Level::INFO).try_init();
}
