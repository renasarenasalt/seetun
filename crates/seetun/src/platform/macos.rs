//! macOS, through `osascript` (System Events), `system_profiler` and a LaunchAgent.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use anyhow::{bail, Context, Result};

use super::Monitor;

fn run(program: &str, args: &[&str]) -> Result<String> {
    let output = Command::new(program)
        .args(args)
        .output()
        .with_context(|| format!("could not start {program}"))?;
    if !output.status.success() {
        bail!("{program} failed: {}", String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Screens and their size in pixels, from the "Resolution: 2560 x 1440" lines.
pub fn monitors() -> Vec<Monitor> {
    let Ok(text) = run("system_profiler", &["SPDisplaysDataType"]) else {
        return Vec::new();
    };
    parse_resolutions(&text)
}

fn parse_resolutions(text: &str) -> Vec<Monitor> {
    text.lines()
        .filter_map(|line| line.trim().strip_prefix("Resolution:"))
        .enumerate()
        .filter_map(|(index, rest)| {
            let mut numbers = rest.split_whitespace().filter_map(|word| word.parse::<u32>().ok());
            Some(Monitor {
                id: index.to_string(),
                width: numbers.next()?,
                height: numbers.next()?,
            })
        })
        .collect()
}

pub fn set_wallpaper(image: &Path, _monitor: Option<&Monitor>) -> Result<()> {
    let path = image.to_str().context("the file name is not valid text")?;
    // The path travels as an argument, never inside the script text.
    run(
        "osascript",
        &[
            "-e",
            "on run argv",
            "-e",
            "tell application \"System Events\" to tell every desktop to set picture to (item 1 of argv)",
            "-e",
            "end run",
            path,
        ],
    )?;
    Ok(())
}

/// The picture a screen shows now, asked to System Events. Screens are numbered
/// from 1 there, and our ids count from 0.
pub fn current_wallpaper(monitor: &Monitor) -> Option<PathBuf> {
    let desktop: usize = monitor.id.parse::<usize>().ok()? + 1;
    let script = format!("tell application \"System Events\" to get picture of desktop {desktop}");
    let answer = run("osascript", &["-e", &script]).ok()?;
    let path = PathBuf::from(answer.trim());
    (path.is_absolute() && path.exists()).then_some(path)
}

/// Uses a folder as the desktop picture folder, changing every half hour in
/// random order. The path travels as an argument, never inside the script text.
pub fn set_slideshow(folder: &Path) -> Result<()> {
    let path = folder.to_str().context("the folder name is not valid text")?;
    run(
        "osascript",
        &[
            "-e",
            "on run argv",
            "-e",
            "tell application \"System Events\" to tell every desktop",
            "-e",
            "set pictures folder to (POSIX file (item 1 of argv) as alias)",
            "-e",
            "set picture rotation to 1",
            "-e",
            "set change interval to 1800",
            "-e",
            "set random order to true",
            "-e",
            "end tell",
            "-e",
            "end run",
            path,
        ],
    )?;
    Ok(())
}

pub fn open_background_settings() -> Result<()> {
    run(
        "open",
        &["x-apple.systempreferences:com.apple.Wallpaper-Settings.extension"],
    )?;
    Ok(())
}

fn agent_file() -> Result<PathBuf> {
    let base = directories::BaseDirs::new().context("no home folder found")?;
    Ok(base.home_dir().join("Library/LaunchAgents/app.seetun.plist"))
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

pub fn set_startup(on: bool) -> Result<()> {
    let file = agent_file()?;
    if !on {
        let _ = std::fs::remove_file(&file);
        return Ok(());
    }
    let program = std::env::current_exe()?;
    let program = program.to_str().context("the program path is not valid text")?;
    std::fs::create_dir_all(file.parent().context("no folder")?)?;
    std::fs::write(
        file,
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>\n<key>Label</key><string>app.seetun</string>\n<key>ProgramArguments</key><array><string>{}</string></array>\n<key>RunAtLoad</key><true/>\n</dict></plist>\n",
            xml(program)
        ),
    )?;
    Ok(())
}

pub fn pick_folder() -> Option<PathBuf> {
    let answer = run("osascript", &["-e", "POSIX path of (choose folder)"]).ok()?;
    let path = answer.trim();
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// A lock on a file lives as long as the program. A second copy cannot take it.
pub fn already_running() -> bool {
    static LOCK: OnceLock<File> = OnceLock::new();
    let Some(base) = directories::BaseDirs::new() else {
        return false;
    };
    let folder = base.cache_dir().to_path_buf();
    let _ = std::fs::create_dir_all(&folder);
    let Ok(file) = File::create(folder.join("seetun.lock")) else {
        return false;
    };
    if file.try_lock().is_err() {
        return true;
    }
    let _ = LOCK.set(file);
    false
}

pub fn trim_memory() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_resolution_lines() {
        let text = "Graphics/Displays:\n    Apple M2:\n      Displays:\n        Color LCD:\n          Resolution: 2560 x 1664 Retina\n        DELL U2720Q:\n          Resolution: 3840 x 2160 (2160p/4K UHD 1)\n";
        let found = parse_resolutions(text);
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].width, found[0].height), (2560, 1664));
        assert_eq!((found[1].width, found[1].height), (3840, 2160));
    }
}
