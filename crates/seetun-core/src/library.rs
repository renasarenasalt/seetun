//! Saving wallpapers to disk together with their credit information.

use std::path::{Path, PathBuf};

use anyhow::{bail, Result};

use crate::http::Http;
use crate::source::Wallpaper;

/// Downloads a wallpaper into `folder` and writes a `.credit.txt` file next to
/// it. A file that is already there is not downloaded again.
pub fn download(http: &Http, wallpaper: &Wallpaper, folder: &Path) -> Result<PathBuf> {
    let path = folder.join(file_name(wallpaper));
    if !path.exists() {
        let bytes = http.get(&wallpaper.image_url, &[])?;
        save(wallpaper, &bytes, &path)?;
    }
    Ok(path)
}

/// Writes the image and its credit file.
pub fn save(wallpaper: &Wallpaper, bytes: &[u8], path: &Path) -> Result<()> {
    // Do not trust the address: check that the data really is an image.
    if extension_of(bytes).is_none() {
        bail!("the downloaded file is not a JPEG, PNG or WebP image");
    }
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    // Write under a temporary name, so a failure never leaves half an image.
    let partial = path.with_extension("part");
    std::fs::write(&partial, bytes)?;
    std::fs::rename(&partial, path)?;
    std::fs::write(path.with_extension("credit.txt"), credit_text(wallpaper))?;
    Ok(())
}

pub fn credit_text(wallpaper: &Wallpaper) -> String {
    let author = if wallpaper.author.is_empty() {
        "Not stated"
    } else {
        &wallpaper.author
    };
    format!(
        "Source: {}\nAuthor: {}\nLicense: {}\nPage: {}\n",
        wallpaper.source_name, author, wallpaper.license, wallpaper.page_url
    )
}

/// A safe file name built from the source and result ids.
pub fn file_name(wallpaper: &Wallpaper) -> String {
    let clean = |s: &str| {
        s.chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .take(64)
            .collect::<String>()
    };
    let url = wallpaper.image_url.to_ascii_lowercase();
    let extension = if url.ends_with(".png") {
        "png"
    } else if url.ends_with(".webp") {
        "webp"
    } else {
        "jpg"
    };
    format!("{}-{}.{extension}", clean(&wallpaper.source_id), clean(&wallpaper.id))
}

fn extension_of(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0xFF, 0xD8, 0xFF, ..] => Some("jpg"),
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("webp"),
        _ => None,
    }
}
