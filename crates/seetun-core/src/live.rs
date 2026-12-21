//! Live wallpapers: the messages between Seetun and `seetun-live`, the settings
//! file of the player, playlists and the rules that pause playback.
//!
//! Nothing here depends on Windows, so all of it is covered by tests.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// Name of the pipe that `seetun-live` listens on.
pub const PIPE_NAME: &str = r"\\.\pipe\seetun-live";

/// Where `seetun-live` listens on Linux: a Unix socket in the runtime folder of the user.
pub fn socket_path() -> PathBuf {
    match std::env::var_os("XDG_RUNTIME_DIR") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir).join("seetun-live.sock"),
        _ => PathBuf::from(format!(
            "/tmp/seetun-live-{}.sock",
            std::env::var("USER").unwrap_or_default()
        )),
    }
}

/// What Seetun (or the tray menu) asks the player to do.
/// `monitor` is a monitor id; `None` means every monitor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    Status,
    Apply {
        monitor: Option<String>,
        file: PathBuf,
    },
    ApplyPlaylist {
        monitor: Option<String>,
        playlist: Playlist,
    },
    Pause,
    Resume,
    Next,
    SetFps {
        fps: u32,
    },
    Clear {
        monitor: Option<String>,
    },
    /// Plays a file in a small window on top, to see it before using it. Replaces any other preview.
    Preview {
        file: PathBuf,
    },
    ClosePreview,
    Quit,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Response {
    Ok,
    Status(Status),
    Error { message: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Status {
    pub pid: u32,
    pub paused: bool,
    pub fps: u32,
    pub monitors: Vec<MonitorStatus>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MonitorStatus {
    pub id: String,
    pub file: Option<PathBuf>,
    pub state: PlayState,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayState {
    Stopped,
    Playing,
    Paused(PauseReason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PauseReason {
    User,
    Locked,
    Fullscreen,
    Covered,
    Battery,
}

/// Files shown one after another, every `interval_secs`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Playlist {
    pub items: Vec<PathBuf>,
    pub shuffle: bool,
    pub interval_secs: u64,
}

impl Default for Playlist {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            shuffle: false,
            interval_secs: 600,
        }
    }
}

impl Playlist {
    /// Index of the item to show after `current`. Items for which `exists`
    /// is false are skipped; `None` when no item can be shown. With shuffle the
    /// choice depends on `seed` and never repeats `current` while another item
    /// exists.
    pub fn next_index(&self, current: Option<usize>, seed: u64, exists: &dyn Fn(&Path) -> bool) -> Option<usize> {
        let available: Vec<usize> = (0..self.items.len()).filter(|&i| exists(&self.items[i])).collect();
        if available.is_empty() {
            return None;
        }
        if self.shuffle {
            let others: Vec<usize> = available.iter().copied().filter(|&i| Some(i) != current).collect();
            let pool = if others.is_empty() { &available } else { &others };
            return Some(pool[(xorshift(seed) % pool.len() as u64) as usize]);
        }
        let start = current.map_or(0, |c| c + 1);
        (0..self.items.len())
            .map(|step| (start + step) % self.items.len())
            .find(|i| available.contains(i))
    }
}

/// A small, dependency free mixing function.
fn xorshift(seed: u64) -> u64 {
    let mut x = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    x
}

/// What is true about the computer right now.
#[derive(Debug, Clone, Copy, Default)]
pub struct Conditions {
    pub user_paused: bool,
    pub locked: bool,
    pub fullscreen_app: bool,
    pub maximized_window: bool,
    pub battery_saver: bool,
}

/// What a monitor shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Assignment {
    File(PathBuf),
    Playlist(Playlist),
}

/// `live.toml`: what the player restores when it starts, and its rules.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LiveSettings {
    pub fps: u32,
    pub pause_fullscreen: bool,
    pub pause_maximized: bool,
    pub pause_battery: bool,
    /// By monitor id.
    pub assignments: BTreeMap<String, Assignment>,
}

impl Default for LiveSettings {
    fn default() -> Self {
        Self {
            fps: 30,
            pause_fullscreen: true,
            pause_maximized: true,
            pause_battery: true,
            assignments: BTreeMap::new(),
        }
    }
}

impl LiveSettings {
    /// A missing file gives the defaults; a broken file is an error.
    pub fn load(path: &Path) -> Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).with_context(|| format!("error in {}", path.display())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error).with_context(|| format!("cannot read {}", path.display())),
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, toml::to_string_pretty(self)?)?;
        Ok(())
    }
}

/// Why playback should be paused, if it should. The first rule that applies wins.
pub fn decide(settings: &LiveSettings, c: &Conditions) -> Option<PauseReason> {
    if c.user_paused {
        Some(PauseReason::User)
    } else if c.locked {
        Some(PauseReason::Locked)
    } else if c.fullscreen_app && settings.pause_fullscreen {
        Some(PauseReason::Fullscreen)
    } else if c.maximized_window && settings.pause_maximized {
        Some(PauseReason::Covered)
    } else if c.battery_saver && settings.pause_battery {
        Some(PauseReason::Battery)
    } else {
        None
    }
}

/// One JSON line, ending in a newline.
pub fn encode<T: Serialize>(message: &T) -> String {
    let mut line = serde_json::to_string(message).expect("messages always serialize");
    line.push('\n');
    line
}

pub fn decode_request(line: &str) -> Result<Request> {
    serde_json::from_str(line.trim()).context("not a valid request")
}

pub fn decode_response(line: &str) -> Result<Response> {
    serde_json::from_str(line.trim()).context("not a valid response")
}
