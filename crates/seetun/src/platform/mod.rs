//! Everything that differs between operating systems.
//!
//! To support a new system, add a module with the same functions and select it
//! below.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::{monitors, open_background_settings, pick_folder, set_slideshow, set_startup, set_wallpaper};

#[cfg(not(windows))]
mod unsupported;
#[cfg(not(windows))]
pub use unsupported::{monitors, open_background_settings, pick_folder, set_slideshow, set_startup, set_wallpaper};

use anyhow::Result;

/// Puts text on the clipboard.
pub fn copy_text(text: &str) -> Result<()> {
    arboard::Clipboard::new()?.set_text(text)?;
    Ok(())
}

/// A connected screen.
#[derive(Debug, Clone)]
pub struct Monitor {
    /// Identifier understood by the operating system.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub id: String,
    pub width: u32,
    pub height: u32,
}
