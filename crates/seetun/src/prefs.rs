//! Choices made inside the app, kept in `state.toml` next to `settings.toml`.
//! The app writes this file; edit `settings.toml` to customize by hand.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

/// A pinned color: what it searches for and how its dot is drawn.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pinned {
    pub search: String,
    pub dot: String,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub hello: String,
    pub quote: String,
    pub pins: Vec<String>,
    /// Stars by file name.
    pub ratings: BTreeMap<String, u8>,
    /// Order chosen by dragging, by folder name.
    pub order: BTreeMap<String, Vec<String>>,
    pub colors: Vec<Pinned>,
    pub shuffle: bool,
    pub startup: bool,
    pub offline: bool,
    pub auto_update: bool,
    pub sync_color: bool,
    pub manual_folder: bool,
    /// 0 is the Seetun mark; 1 to 4 are the alternative glyphs.
    #[serde(rename = "mark")]
    pub logo: usize,
    pub resolution: usize,
    /// How Discover lays the results out: 0 stack, 1 vertical, 2 feed, 3 list.
    pub view: usize,
    /// Screen changed by "set as wallpaper": 0 is all of them.
    pub display: usize,
    pub pages: Vec<String>,
    /// Version whose changes were already shown, so they show once.
    #[serde(default)]
    pub seen_version: String,
    /// The first-start welcome was shown. Files from older versions count as shown.
    #[serde(default = "yes")]
    pub welcomed: bool,
    /// macOS: how much glass shows through. 0 clear, 1 balanced, 2 frosted.
    pub glass: usize,
    /// 0 follows the system, 1 dark, 2 light.
    pub appearance: i32,
    /// "en" or "es"; empty follows the language of the system.
    pub language: String,
    /// Live wallpaper applied last, so the Display screen can bring it back.
    pub live_last: String,
    /// Order chosen by dragging in My Live, by folder name.
    pub live_order: BTreeMap<String, Vec<String>>,
    /// Stars of live wallpapers by file name.
    pub live_ratings: BTreeMap<String, u8>,
    /// Slideshow of live wallpapers: seconds between changes, and shuffle.
    pub live_interval: u64,
    pub live_shuffle: bool,
    /// Folder of My Live chosen as the playlist on the Display screen.
    pub live_playlist: String,
}

impl Default for Prefs {
    fn default() -> Self {
        let colors = [
            ("#8a2430", "#ff6b76"),
            ("#8a4a1f", "#ff9a5c"),
            ("#1f6b4a", "#4fe0a0"),
            ("#1f5f7a", "#4cc3ff"),
            ("#2d3f8a", "#8aa2ff"),
            ("#5b2f86", "#b992ff"),
        ];
        Self {
            hello: "Welcome".into(),
            quote: String::new(),
            pins: Vec::new(),
            ratings: BTreeMap::new(),
            order: BTreeMap::new(),
            colors: colors
                .iter()
                .map(|(search, dot)| Pinned {
                    search: search.to_string(),
                    dot: dot.to_string(),
                })
                .collect(),
            shuffle: false,
            startup: false,
            offline: false,
            auto_update: true,
            sync_color: false,
            manual_folder: false,
            logo: 0,
            resolution: 0,
            view: 0,
            display: 1,
            pages: Vec::new(),
            seen_version: String::new(),
            welcomed: true,
            glass: 1,
            appearance: 0,
            language: String::new(),
            live_last: String::new(),
            live_order: BTreeMap::new(),
            live_ratings: BTreeMap::new(),
            live_interval: 600,
            live_shuffle: false,
            live_playlist: String::new(),
        }
    }
}

impl Prefs {
    /// A missing or unreadable file gives the defaults.
    pub fn load(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).unwrap_or_default(),
            // First run: nothing changed from the user's point of view.
            Err(_) => Self {
                seen_version: env!("CARGO_PKG_VERSION").into(),
                welcomed: false,
                ..Self::default()
            },
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        std::fs::write(path, toml::to_string_pretty(self)?)?;
        Ok(())
    }
}
