use std::path::PathBuf;

use anyhow::{Context, Result};

/// Where the tool keeps its files: `config.toml` in the config directory
/// (`%APPDATA%\agents`), state, logs and generated hook files in the local data
/// directory (`%LOCALAPPDATA%\agents`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Paths {
    config_dir: PathBuf,
    data_dir: PathBuf,
}

impl Paths {
    /// The standard directories, or both in `AGENTS_HOME` when that is set (for
    /// trying things out without touching the real configuration).
    pub fn new() -> Result<Self> {
        let (config_dir, data_dir) = match std::env::var_os("AGENTS_HOME") {
            Some(home) => (PathBuf::from(&home), PathBuf::from(home)),
            None => (
                dirs::config_dir().context("no config directory on this system")?.join("agents"),
                dirs::data_local_dir().context("no data directory on this system")?.join("agents"),
            ),
        };
        std::fs::create_dir_all(&config_dir)?;
        std::fs::create_dir_all(&data_dir)?;
        Ok(Paths { config_dir, data_dir })
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.toml")
    }

    pub fn state_file(&self) -> PathBuf {
        self.data_dir.join("state.json")
    }

    pub fn log_file(&self) -> PathBuf {
        self.data_dir.join("agents.log")
    }

    pub fn hooks_dir(&self) -> PathBuf {
        self.data_dir.join("hooks")
    }
}
