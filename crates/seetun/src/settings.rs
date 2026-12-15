//! Applies the settings file to the window and saves choices made in the app.

use std::path::Path;

use anyhow::Result;
use seetun_core::{Config, Theme as ThemeSettings};
use slint::{Color, ComponentHandle};

use crate::{AppWindow, Theme};

pub fn apply_theme(window: &AppWindow, theme: &ThemeSettings) {
    let target = window.global::<Theme>();
    // A color that cannot be read keeps the built-in value.
    if let Some(c) = color(&theme.background) {
        target.set_background(c);
    }
    if let Some(c) = color(&theme.panel) {
        target.set_panel(c);
    }
    if let Some(c) = color(&theme.text) {
        target.set_text(c);
    }
    if let Some(c) = color(&theme.muted) {
        target.set_muted(c);
    }
    if let Some(c) = color(&theme.accent) {
        target.set_accent(c);
    }
    target.set_radius(theme.radius.clamp(0.0, 40.0));
    target.set_tile_width(theme.tile_width.clamp(160.0, 640.0));
}

/// Reads "#rrggbb".
fn color(text: &str) -> Option<Color> {
    let hex = text.strip_prefix('#').filter(|h| h.len() == 6 && h.is_ascii())?;
    let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some(Color::from_rgb_u8(channel(0)?, channel(2)?, channel(4)?))
}

/// Changes one source in the file, keeping whatever else the user edited while
/// the app was open.
pub fn save_source_choice(path: &Path, id: &str, enabled: bool) -> Result<()> {
    let mut config = Config::load(path)?;
    config.sources.insert(id.to_string(), enabled);
    config.save(path)
}
