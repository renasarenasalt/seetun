//! The wallpapers kept on disk, organized in folders.
//!
//! Folders are real folders under the library root, so they can also be used
//! from Explorer. Each image may have a `.credit.txt` file next to it, which
//! always moves and gets renamed together with the image.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

/// The folder that new downloads go to.
pub const DOWNLOADS: &str = "Downloads";
/// Copies of the wallpapers that have stars.
pub const FAVORITES: &str = "Favorites";

/// Inside the library root, the live wallpapers live in their own folder tree.
pub const LIVE_FOLDER: &str = "Live";

const LIVE_TYPES: [&str; 3] = ["mp4", "webm", "gif"];

/// Videos and animations that the live wallpaper player can show.
pub fn is_live(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| LIVE_TYPES.iter().any(|t| e.eq_ignore_ascii_case(t)))
}

/// The live wallpaper file names inside a folder.
pub fn live_files(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_file() && is_live(&e.path()))
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

const IMAGE_TYPES: [&str; 4] = ["jpg", "jpeg", "png", "webp"];

pub fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| IMAGE_TYPES.iter().any(|t| e.eq_ignore_ascii_case(t)))
}

/// Creates the two built-in folders. Files that older versions saved directly
/// in the root are moved into Downloads; only files with a credit file, which
/// is how Seetun's own downloads are told apart, are touched.
pub fn prepare(root: &Path) -> Result<()> {
    std::fs::create_dir_all(root.join(DOWNLOADS))?;
    std::fs::create_dir_all(root.join(FAVORITES))?;
    for name in images(root) {
        if root.join(&name).with_extension("credit.txt").exists() {
            transfer(&root.join(&name), &root.join(DOWNLOADS), true)?;
        }
    }
    Ok(())
}

/// Every folder of the library except Favorites, Downloads first.
pub fn folders(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n != FAVORITES && n != DOWNLOADS && n != LIVE_FOLDER && !n.starts_with('.'))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.insert(0, DOWNLOADS.to_string());
    names
}

/// The image file names inside a folder.
pub fn images(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_file() && is_image(&e.path()))
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

/// A name that does not exist yet in `folder`: "a.jpg", "a (2).jpg", ...
fn free_path(folder: &Path, name: &str) -> PathBuf {
    let base = Path::new(name);
    let stem = base.file_stem().and_then(|s| s.to_str()).unwrap_or("image");
    let extension = base.extension().and_then(|s| s.to_str()).unwrap_or("jpg");
    let mut path = folder.join(name);
    let mut n = 2;
    while path.exists() {
        path = folder.join(format!("{stem} ({n}).{extension}"));
        n += 1;
    }
    path
}

/// Moves or copies an image and its credit file into `folder`, without ever
/// replacing a file that is already there. Returns the new path.
pub fn transfer(from: &Path, folder: &Path, remove_original: bool) -> Result<PathBuf> {
    let name = from.file_name().and_then(|n| n.to_str()).context("not a file")?;
    std::fs::create_dir_all(folder)?;
    let to = free_path(folder, name);
    let credit = from.with_extension("credit.txt");
    place(from, &to, remove_original)?;
    if credit.exists() {
        place(&credit, &to.with_extension("credit.txt"), remove_original)?;
    }
    Ok(to)
}

fn place(from: &Path, to: &Path, remove_original: bool) -> Result<()> {
    // Renaming fails across drives, so fall back to copying.
    if remove_original && std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    std::fs::copy(from, to).with_context(|| format!("cannot copy {}", from.display()))?;
    if remove_original {
        std::fs::remove_file(from)?;
    }
    Ok(())
}

/// Deletes an image and its credit file.
pub fn delete(path: &Path) -> Result<()> {
    std::fs::remove_file(path)?;
    let credit = path.with_extension("credit.txt");
    if credit.exists() {
        std::fs::remove_file(credit)?;
    }
    Ok(())
}

/// Characters that Windows does not allow in file names are dropped.
pub fn clean_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .filter(|c| !c.is_control() && !"<>:\"/\\|?*".contains(*c))
        .take(100)
        .collect();
    clean.trim().trim_matches('.').trim().to_string()
}

/// Gives an image a new name, keeping its extension.
pub fn rename(path: &Path, new_name: &str) -> Result<PathBuf> {
    let clean = clean_name(new_name);
    if clean.is_empty() {
        bail!("that name cannot be used");
    }
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("jpg");
    let target = path.with_file_name(format!("{clean}.{extension}"));
    if target == path {
        return Ok(target);
    }
    if target.exists() || target.with_extension("credit.txt").exists() {
        bail!("there is already a file with that name");
    }
    std::fs::rename(path, &target)?;
    let credit = path.with_extension("credit.txt");
    if credit.exists() {
        std::fs::rename(credit, target.with_extension("credit.txt"))?;
    }
    Ok(target)
}

/// Gives a folder of the library a new name. Downloads and Favorites keep theirs.
pub fn rename_folder(root: &Path, old: &str, new_name: &str) -> Result<String> {
    let clean = clean_name(new_name);
    if old == DOWNLOADS || old == FAVORITES {
        bail!("{old} cannot be renamed");
    }
    if clean.is_empty() || clean.starts_with('.') || clean == DOWNLOADS || clean == FAVORITES {
        bail!("that name cannot be used");
    }
    if clean == old {
        return Ok(clean);
    }
    // Compare without case: Windows treats "Art" and "art" as the same folder.
    let taken = std::fs::read_dir(root)?
        .flatten()
        .any(|e| e.file_name().to_string_lossy().to_lowercase() == clean.to_lowercase() && e.file_name() != old);
    if taken {
        bail!("there is already a folder with that name");
    }
    std::fs::rename(root.join(old), root.join(&clean))?;
    Ok(clean)
}

/// Creates "New folder 1", "New folder 2", ... and returns its name.
pub fn new_folder(root: &Path) -> Result<String> {
    let mut n = 1;
    while root.join(format!("New folder {n}")).exists() {
        n += 1;
    }
    let name = format!("New folder {n}");
    std::fs::create_dir_all(root.join(&name))?;
    Ok(name)
}

/// What the `.credit.txt` file next to an image says.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Credit {
    pub source: String,
    pub author: String,
    pub license: String,
    pub page: String,
}

pub fn credit(image: &Path) -> Option<Credit> {
    let text = std::fs::read_to_string(image.with_extension("credit.txt")).ok()?;
    let mut credit = Credit::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once(": ") else {
            continue;
        };
        let value = value.trim().to_string();
        match key {
            "Source" => credit.source = value,
            "Author" => credit.author = value,
            "License" => credit.license = value,
            "Page" => credit.page = value,
            _ => {}
        }
    }
    Some(credit)
}

/// Moves what an earlier version kept in `<root>/Live` into the library itself, folder by
/// folder, and returns how many files moved. Files that already exist are left alone.
pub fn adopt_live_folder(root: &Path) -> usize {
    fn merge(from: &Path, to: &Path) -> usize {
        let mut moved = 0;
        let _ = std::fs::create_dir_all(to);
        for entry in std::fs::read_dir(from).into_iter().flatten().flatten() {
            let (source, target) = (entry.path(), to.join(entry.file_name()));
            if source.is_dir() {
                moved += merge(&source, &target);
            } else if !target.exists() && std::fs::rename(&source, &target).is_ok() {
                moved += 1;
            }
        }
        let _ = std::fs::remove_dir(from);
        moved
    }
    let old = root.join(LIVE_FOLDER);
    if old.is_dir() {
        merge(&old, root)
    } else {
        0
    }
}
