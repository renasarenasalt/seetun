//! User settings, stored as TOML so they can be edited by hand.
//! See `docs/CUSTOMIZING.md`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use directories::{ProjectDirs, UserDirs};
use serde::{Deserialize, Serialize};

use crate::source::Source;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Where downloads are saved. Empty means `Pictures/Seetun`.
    pub download_dir: String,
    /// Sources switched on or off by the user, by id.
    pub sources: BTreeMap<String, bool>,
    /// API keys, by source id.
    pub keys: BTreeMap<String, String>,
    pub theme: Theme,
}

/// Colors and shapes of the interface. Colors are written as `#rrggbb`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub background: String,
    pub panel: String,
    pub text: String,
    pub muted: String,
    pub accent: String,
    /// Corner radius of tiles and panels, in pixels.
    pub radius: f32,
    /// Preferred width of a tile in the grid, in pixels.
    pub tile_width: f32,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            background: "#0e0e10".into(),
            panel: "#161618".into(),
            text: "#f0eee9".into(),
            muted: "#97999b".into(),
            accent: "#f0eee9".into(),
            radius: 14.0,
            tile_width: 280.0,
        }
    }
}

/// Folder that holds `settings.toml` and the `plugins` folder.
pub fn config_dir() -> Result<PathBuf> {
    let dirs = ProjectDirs::from("", "", "Seetun").context("no home folder found")?;
    Ok(dirs.config_dir().to_path_buf())
}

impl Config {
    /// Reads the settings. A missing file gives the defaults; a broken file is
    /// an error, so that it is never overwritten by accident.
    pub fn load(path: &Path) -> Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).with_context(|| format!("error in {}", path.display())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error).with_context(|| format!("cannot read {}", path.display())),
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, toml::to_string_pretty(self)?)?;
        Ok(())
    }

    pub fn is_enabled(&self, source: &Source) -> bool {
        self.sources
            .get(&source.id)
            .copied()
            .unwrap_or(source.enabled_by_default)
    }

    pub fn download_dir(&self) -> Result<PathBuf> {
        if !self.download_dir.is_empty() {
            return Ok(PathBuf::from(&self.download_dir));
        }
        let dirs = UserDirs::new().context("no home folder found")?;
        let pictures = dirs
            .picture_dir()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| dirs.home_dir().join("Pictures"));
        Ok(pictures.join("Seetun"))
    }
}
