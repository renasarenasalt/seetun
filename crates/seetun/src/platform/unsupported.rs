//! Used on systems that have no module of their own.

use std::path::{Path, PathBuf};

use anyhow::{bail, Result};

use super::Monitor;

const SORRY: &str = "this is not supported on this system yet";

pub fn monitors() -> Vec<Monitor> {
    Vec::new()
}

pub fn set_wallpaper(_image: &Path, _monitor: Option<&Monitor>) -> Result<()> {
    bail!(SORRY)
}

pub fn set_slideshow(_folder: &Path) -> Result<()> {
    bail!(SORRY)
}

pub fn open_background_settings() -> Result<()> {
    bail!(SORRY)
}

pub fn set_startup(_on: bool) -> Result<()> {
    bail!(SORRY)
}

pub fn pick_folder() -> Option<PathBuf> {
    None
}

pub fn already_running() -> bool {
    false
}

pub fn trim_memory() {}
