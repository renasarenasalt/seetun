//! Applies the settings file to the window and saves choices made in the app.

use std::path::Path;

use anyhow::Result;
use seetun_core::{Config, Theme as ThemeSettings};
use slint::{Color, ComponentHandle};

use crate::{AppWindow, Theme};

/// Values that version 0.1.0 wrote on first run. They were never chosen by the
/// user, so they must not override the current design.
const OLD_DEFAULTS: [&str; 5] = ["#0e0e10", "#161618", "#f0eee9", "#97999b", "#f0eee9"];

pub fn apply_theme(window: &AppWindow, theme: &ThemeSettings) {
    let target = window.global::<Theme>();
    let chosen = |value: &str, old: usize| (value != OLD_DEFAULTS[old]).then(|| color(value)).flatten();
    if let Some(c) = chosen(&theme.background, 0) {
        target.set_dark_background(c);
    }
    if let Some(c) = chosen(&theme.panel, 1) {
        target.set_dark_panel(c);
    }
    if let Some(c) = chosen(&theme.text, 2) {
        target.set_dark_text(c);
    }
    if let Some(c) = chosen(&theme.muted, 3) {
        target.set_dark_muted(c);
    }
    if theme.radius > 0.0 && theme.radius != 14.0 {
        target.set_radius(theme.radius.min(40.0));
    }
}

/// The accent color the user wrote, if any.
pub fn accent(theme: &ThemeSettings) -> Option<Color> {
    (theme.accent != OLD_DEFAULTS[4])
        .then(|| color(&theme.accent))
        .flatten()
}

/// Reads "#rrggbb".
pub fn color(text: &str) -> Option<Color> {
    let [r, g, b] = seetun_core::source::rgb(text)?;
    Some(Color::from_rgb_u8(r, g, b))
}

/// Changes one source in the file, keeping whatever else the user edited while
/// the app was open.
pub fn save_source_choice(path: &Path, id: &str, enabled: bool) -> Result<()> {
    let mut config = Config::load(path)?;
    config.sources.insert(id.to_string(), enabled);
    config.save(path)
}

pub fn save_download_folder(path: &Path, folder: &str) -> Result<()> {
    let mut config = Config::load(path)?;
    config.download_dir = folder.to_string();
    config.save(path)
}
