//! Everything that differs between operating systems.
//!
//! To support a new system, add a module with the same functions and select it
//! below.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::{
    current_wallpaper, set_live_startup, already_running, monitors, open_background_settings, pick_folder, set_slideshow, set_startup, set_wallpaper,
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
pub mod macos_window;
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

/// How the interface names things on this system.
pub struct Names {
    /// The system, as in "Set as Windows wallpaper folder".
    pub os: &'static str,
    /// The file manager.
    pub files: &'static str,
    /// Settings title for opening the app at login.
    pub startup: &'static str,
    /// Whether a folder can be set as the wallpaper slideshow by Seetun.
    pub slideshow: bool,
    /// The button that opens the system's wallpaper settings.
    pub settings: &'static str,
    /// What to do there to use the Library folder.
    pub settings_hint: &'static str,
}

#[cfg(windows)]
pub const NAMES: Names = Names {
    os: "Windows",
    files: "Explorer",
    startup: "Start with Windows",
    slideshow: true,
    settings: "Open Windows background settings",
    settings_hint: "Choose Slideshow, then browse to this folder",
};
#[cfg(target_os = "macos")]
pub const NAMES: Names = Names {
    os: "macOS",
    files: "Finder",
    startup: "Open at login",
    slideshow: true,
    settings: "Open Wallpaper settings",
    settings_hint: "Choose Add Folder, then pick this folder",
};
#[cfg(not(any(windows, target_os = "macos")))]
pub const NAMES: Names = Names {
    os: "Linux",
    files: "the file manager",
    startup: "Open at login",
    slideshow: false,
    settings: "Open background settings",
    settings_hint: "Pick this folder as the wallpaper source",
};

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

/// The picture a monitor shows now. Only known on Windows.
#[cfg(not(windows))]
pub fn current_wallpaper(_monitor: &Monitor) -> Option<std::path::PathBuf> {
    None
}

/// Only Windows has a live wallpaper player so far.
#[cfg(not(windows))]
pub fn set_live_startup(_on: bool) -> Result<()> {
    Ok(())
}
