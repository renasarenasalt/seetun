//! Used on systems where setting the wallpaper is not written yet.

use std::path::Path;

use anyhow::{bail, Result};

use super::Monitor;

pub fn monitors() -> Vec<Monitor> {
    Vec::new()
}

pub fn set_wallpaper(_image: &Path, _monitor: Option<&Monitor>) -> Result<()> {
    bail!("setting the wallpaper is only supported on Windows for now")
}
