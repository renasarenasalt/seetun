//! Everything that differs between operating systems.
//!
//! To support a new system, add a module with the same functions and select it
//! below.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::{
    already_running, monitors, open_background_settings, pick_folder, set_slideshow, set_startup, set_wallpaper,
    trim_memory,
};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use self::linux::{
    already_running, monitors, open_background_settings, pick_folder, set_slideshow, set_startup, set_wallpaper,
    trim_memory,
};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use self::macos::{
    already_running, monitors, open_background_settings, pick_folder, set_slideshow, set_startup, set_wallpaper,
    trim_memory,
};

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
mod unsupported;
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub use unsupported::{
    already_running, monitors, open_background_settings, pick_folder, set_slideshow, set_startup, set_wallpaper,
    trim_memory,
};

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
