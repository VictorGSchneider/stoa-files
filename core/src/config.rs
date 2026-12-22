//! Global settings: $XDG_CONFIG_HOME/stoa-files/config.toml.
use crate::view::ViewConfig;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Config {
    pub default_view: ViewConfig,
    pub phosphor: bool,
    pub terminal: Option<String>,
    /// The sidebar lists places only, without arrows to open their subfolders.
    pub flat_sidebar: bool,
    /// Sizes in kB/MB/GB (1000) instead of KiB/MiB/GiB (1024).
    pub si_units: bool,
}

pub fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        })
        .join("stoa-files")
}

pub fn state_dir() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state")
        })
        .join("stoa-files")
}

impl Config {
    /// Defaults when the file is missing or broken.
    pub fn load() -> Config {
        std::fs::read_to_string(config_dir().join("config.toml"))
            .ok()
            .and_then(|t| toml::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let dir = config_dir();
        std::fs::create_dir_all(&dir)?;
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        let tmp = dir.join("config.toml.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(tmp, dir.join("config.toml"))
    }
}
