//! The shared inbox of the Glass Pocket apps (Groma, Seetun and Cardomen), on this computer only:
//! `<data dir>/Glass Pocket/inbox/<app>`. An app hands a file to another by writing it there with
//! `<file>.json` beside it: {"from", "title", "link"}. Nothing goes over the network.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use directories::BaseDirs;
use seetun_core::local;
use slint::ComponentHandle;

use crate::{say, App, AppWindow};

/// The folder of the Library where what the other apps send is kept.
pub(crate) const FROM_APPS: &str = "De tus apps";

fn inbox(to: &str) -> Result<PathBuf> {
    let base = BaseDirs::new().context("no home folder found")?;
    Ok(base.data_dir().join("Glass Pocket").join("inbox").join(to))
}

/// Hands a picture to another app: written under another name first, so it never takes half a file.
pub(crate) fn give(to: &str, file: &Path, title: &str, link: &str) -> Result<()> {
    give_in(to, file, title, link, "")
}

/// X5: the same, as part of a whole folder; the other app keeps it in a folder of that name.
pub(crate) fn give_in(to: &str, file: &Path, title: &str, link: &str, folder: &str) -> Result<()> {
    let dir = inbox(to)?;
    std::fs::create_dir_all(&dir)?;
    let name = file.file_name().and_then(|n| n.to_str()).context("not a file")?;
    let target = dir.join(name);
    let part = dir.join(format!("{name}.part"));
    std::fs::copy(file, &part)?;
    let meta = serde_json::json!({ "from": "seetun", "title": title, "link": link, "folder": folder });
    std::fs::write(dir.join(format!("{name}.json")), meta.to_string())?;
    std::fs::rename(&part, &target)?;
    Ok(())
}

/// EN5: what Groma says is playing, if it changed in the last 15 minutes: the album, or else the artist.
pub(crate) fn listening() -> String {
    let Some(base) = BaseDirs::new() else {
        return String::new();
    };
    let Ok(text) = std::fs::read_to_string(base.data_dir().join("Glass Pocket").join("now-playing.json")) else {
        return String::new();
    };
    let Ok(now) = serde_json::from_str::<serde_json::Value>(&text) else {
        return String::new();
    };
    let at = now.get("at").and_then(|v| v.as_u64()).unwrap_or(0);
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    if secs.saturating_sub(at) > 15 * 60 {
        return String::new();
    }
    let pick = |k: &str| {
        now.get(k)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .chars()
            .take(60)
            .collect::<String>()
    };
    let album = pick("album");
    if album.is_empty() {
        pick("artist")
    } else {
        album
    }
}

/// Takes what the other apps left for Seetun into the Library, and says where it came from.
pub(crate) fn take(app: &Arc<App>, window: &AppWindow) {
    let (Ok(dir), Ok(root)) = (inbox("seetun"), app.library()) else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(&dir) else { return };
    let mut got = 0;
    let mut from = String::new();
    for entry in entries.flatten().take(40) {
        let path = entry.path();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        // EN6: a palette from Cardomen: Discover looks for wallpapers of its first color.
        if path.is_file() && ext == "colors" {
            let first = std::fs::read_to_string(&path)
                .ok()
                .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                .and_then(|v| {
                    v.get("colors")?
                        .as_array()?
                        .iter()
                        .find_map(|c| c.as_str().map(str::to_string))
                })
                .filter(|c| c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|d| d.is_ascii_hexdigit()));
            let _ = std::fs::remove_file(&path);
            let _ = std::fs::remove_file(PathBuf::from(format!("{}.json", path.display())));
            if let Some(color) = first {
                window.global::<crate::Ui>().invoke_go(0);
                crate::panel::use_color(app, window, color.to_ascii_lowercase());
                say(window, tr!("Looking for wallpapers with your Cardomen palette"));
            }
            continue;
        }
        if !path.is_file() || !matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp") {
            continue;
        }
        let meta = PathBuf::from(format!("{}.json", path.display()));
        if from.is_empty() {
            from = std::fs::read_to_string(&meta)
                .ok()
                .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                .and_then(|v| v.get("from").and_then(|f| f.as_str()).map(str::to_string))
                .unwrap_or_default();
        }
        if local::transfer(&path, &root.join(FROM_APPS), true).is_ok() {
            got += 1;
        }
        let _ = std::fs::remove_file(meta);
    }
    if got == 0 {
        return;
    }
    let name = match from.as_str() {
        "cardomen" => "Cardomen",
        "groma" => "Groma",
        _ => "otra app",
    };
    say(window, tr!("{} arrived from {} in your Library", got, name));
    crate::shelf::refresh(app, window);
}
