//! Used on systems where the desktop functions are not written yet.

use std::path::{Path, PathBuf};

use anyhow::{bail, Result};

use super::Monitor;

const ONLY_WINDOWS: &str = "this is only supported on Windows for now";

pub fn monitors() -> Vec<Monitor> {
    Vec::new()
}

pub fn set_wallpaper(_image: &Path, _monitor: Option<&Monitor>) -> Result<()> {
    bail!("setting the wallpaper is only supported on Windows for now")
}

pub fn set_slideshow(_folder: &Path) -> Result<()> {
    bail!(ONLY_WINDOWS)
}

pub fn open_background_settings() -> Result<()> {
    bail!(ONLY_WINDOWS)
}

pub fn set_startup(_on: bool) -> Result<()> {
    bail!(ONLY_WINDOWS)
}

pub fn pick_folder() -> Option<PathBuf> {
    None
}

pub fn already_running() -> bool {
    false
}

pub fn trim_memory() {}
