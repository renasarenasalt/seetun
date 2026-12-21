//! The parts of Seetun that do not depend on a user interface.
//!
//! - [`source`]: wallpaper sources, described by small TOML plugin files
//! - [`config`]: user settings
//! - [`library`]: downloading wallpapers and keeping their credit information
//! - [`live`]: live wallpaper messages, settings, playlists and pause rules
//! - [`local`]: the folders of wallpapers kept on disk
//! - [`http`]: the single place where network requests are made

pub mod config;
pub mod http;
pub mod library;
pub mod link;
pub mod live;
pub mod local;
pub mod lw4f;
pub mod motionbgs;
pub mod source;

pub use config::{Config, Theme};
pub use source::{Query, Source, Wallpaper};
pub mod wordpress;
