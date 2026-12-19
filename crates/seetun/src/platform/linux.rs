//! Linux: GNOME, KDE Plasma, XFCE, Cinnamon, MATE, and window managers with
//! `swww` or `feh`. Everything goes through the tools those desktops ship.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use anyhow::{bail, Context, Result};

use super::Monitor;

/// True if a program of that name can be started.
fn has(program: &str) -> bool {
    Command::new(program)
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok()
}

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

/// Lowercase desktop names, such as `["ubuntu", "gnome"]`.
fn desktops() -> Vec<String> {
    std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_lowercase()
        .split(':')
        .map(str::to_string)
        .collect()
}

fn is(names: &[&str]) -> bool {
    desktops().iter().any(|d| names.contains(&d.as_str()))
}

/// Screens and their size, read from `xrandr` (X11 and XWayland).
pub fn monitors() -> Vec<Monitor> {
    let Ok(text) = run("xrandr", &["--query"]) else {
        return Vec::new();
    };
    parse_xrandr(&text)
}

fn parse_xrandr(text: &str) -> Vec<Monitor> {
    text.lines()
        .filter(|line| line.contains(" connected"))
        .filter_map(|line| {
            let name = line.split_whitespace().next()?;
            // "1920x1080+0+0" is the first word that has that shape.
            let size = line
                .split_whitespace()
                .find(|word| word.contains('x') && word.contains('+'))?;
            let (width, rest) = size.split_once('x')?;
            let height = rest.split('+').next()?;
            Some(Monitor {
                id: name.to_string(),
                width: width.parse().ok()?,
                height: height.parse().ok()?,
            })
        })
        .collect()
}

pub fn set_wallpaper(image: &Path, _monitor: Option<&Monitor>) -> Result<()> {
    let path = image.to_str().context("the file name is not valid text")?;
    let uri = format!("file://{path}");
    if is(&["gnome", "ubuntu", "unity", "budgie", "pop", "zorin"]) {
        run(
            "gsettings",
            &["set", "org.gnome.desktop.background", "picture-options", "zoom"],
        )?;
        run(
            "gsettings",
            &["set", "org.gnome.desktop.background", "picture-uri", &uri],
        )?;
        // GNOME 42 and later use another key with the dark style.
        let _ = run(
            "gsettings",
            &["set", "org.gnome.desktop.background", "picture-uri-dark", &uri],
        );
        return Ok(());
    }
    if is(&["x-cinnamon", "cinnamon"]) {
        run(
            "gsettings",
            &["set", "org.cinnamon.desktop.background", "picture-uri", &uri],
        )?;
        return Ok(());
    }
    if is(&["mate"]) {
        run("gsettings", &["set", "org.mate.background", "picture-filename", path])?;
        return Ok(());
    }
    if is(&["kde"]) && has("plasma-apply-wallpaperimage") {
        run("plasma-apply-wallpaperimage", &[path])?;
        return Ok(());
    }
    if is(&["xfce"]) && has("xfconf-query") {
        let list = run("xfconf-query", &["-c", "xfce4-desktop", "-l"])?;
        let mut done = false;
        for property in list.lines().filter(|l| l.ends_with("/last-image")) {
            run("xfconf-query", &["-c", "xfce4-desktop", "-p", property, "-s", path])?;
            done = true;
        }
        if done {
            return Ok(());
        }
    }
    // Window managers: whichever setter is installed.
    if has("swww") {
        run("swww", &["img", path])?;
        return Ok(());
    }
    if has("feh") {
        run("feh", &["--bg-fill", path])?;
        return Ok(());
    }
    if has("gsettings") {
        run(
            "gsettings",
            &["set", "org.gnome.desktop.background", "picture-uri", &uri],
        )?;
        return Ok(());
    }
    bail!("this desktop is not supported yet: install feh or swww to set the wallpaper")
}

pub fn set_slideshow(_folder: &Path) -> Result<()> {
    bail!("slideshows are not available on Linux: Seetun sets one wallpaper at a time")
}

pub fn open_background_settings() -> Result<()> {
    let tries: [(&str, &[&str]); 4] = [
        ("gnome-control-center", &["background"]),
        ("systemsettings", &["kcm_wallpaper"]),
        ("xfdesktop-settings", &[]),
        ("cinnamon-settings", &["backgrounds"]),
    ];
    for (program, args) in tries {
        if Command::new(program)
            .args(args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok()
        {
            return Ok(());
        }
    }
    bail!("no settings program for the desktop background was found")
}

fn autostart_file() -> Result<PathBuf> {
    let base = directories::BaseDirs::new().context("no home folder found")?;
    Ok(base.config_dir().join("autostart").join("seetun.desktop"))
}

pub fn set_startup(on: bool) -> Result<()> {
    let file = autostart_file()?;
    if !on {
        let _ = std::fs::remove_file(&file);
        return Ok(());
    }
    let program = std::env::current_exe()?;
    let program = program.to_str().context("the program path is not valid text")?;
    std::fs::create_dir_all(file.parent().context("no folder")?)?;
    // A space or quote in the path is escaped as the format requires.
    let exec = format!("\"{}\"", program.replace('\\', "\\\\").replace('"', "\\\""));
    std::fs::write(
        file,
        format!("[Desktop Entry]\nType=Application\nName=Seetun\nExec={exec}\nX-GNOME-Autostart-enabled=true\n"),
    )?;
    Ok(())
}

pub fn pick_folder() -> Option<PathBuf> {
    let answer = if has("zenity") {
        run(
            "zenity",
            &["--file-selection", "--directory", "--title=Choose a folder"],
        )
        .ok()?
    } else if has("kdialog") {
        run("kdialog", &["--getexistingdirectory", "."]).ok()?
    } else {
        return None;
    };
    let path = answer.trim();
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// A lock on a file lives as long as the program. A second copy cannot take it.
pub fn already_running() -> bool {
    static LOCK: OnceLock<File> = OnceLock::new();
    let Some(base) = directories::BaseDirs::new() else {
        return false;
    };
    let folder = base.runtime_dir().unwrap_or_else(|| base.cache_dir()).to_path_buf();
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
    fn reads_the_screens_from_xrandr() {
        let text = "Screen 0: minimum 320 x 200\nDP-1 connected primary 2560x1440+0+0 (normal) 597mm x 336mm\n   2560x1440 59.95*+\nHDMI-1 disconnected (normal)\neDP-1 connected 1920x1080+2560+0 (normal) 344mm x 193mm\n";
        let found = parse_xrandr(text);
        assert_eq!(found.len(), 2);
        assert_eq!(
            (found[0].id.as_str(), found[0].width, found[0].height),
            ("DP-1", 2560, 1440)
        );
        assert_eq!((found[1].width, found[1].height), (1920, 1080));
    }
}
