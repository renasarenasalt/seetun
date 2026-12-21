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

/// Largest video that is downloaded.
pub const MAX_VIDEO_BYTES: u64 = 500 * 1024 * 1024;

/// Downloads a live wallpaper into `folder` with its `.credit.txt`. A file that
/// is already there is not downloaded again.
pub fn download_video(http: &Http, wallpaper: &Wallpaper, folder: &Path) -> Result<PathBuf> {
    let stem = file_stem(wallpaper);
    for extension in ["mp4", "webm"] {
        let existing = folder.join(format!("{stem}.{extension}"));
        if existing.exists() {
            return Ok(existing);
        }
    }
    let guess = if wallpaper
        .video_url
        .to_ascii_lowercase()
        .split('?')
        .next()
        .unwrap_or("")
        .ends_with(".webm")
    {
        "webm"
    } else {
        "mp4"
    };
    let path = folder.join(format!("{stem}.{guess}"));
    http.download_to(&wallpaper.video_url, &path, MAX_VIDEO_BYTES)?;
    // Do not trust the address: check that the data really is a video.
    let mut head = [0u8; 12];
    let read = std::fs::File::open(&path).and_then(|mut f| std::io::Read::read(&mut f, &mut head));
    let Some(real) = read.ok().and_then(|n| video_extension_of(&head[..n])) else {
        let _ = std::fs::remove_file(&path);
        bail!("the downloaded file is not an MP4 or WebM video");
    };
    let path = if real == guess {
        path
    } else {
        let fixed = folder.join(format!("{stem}.{real}"));
        std::fs::rename(&path, &fixed)?;
        fixed
    };
    std::fs::write(path.with_extension("credit.txt"), credit_text(wallpaper))?;
    Ok(path)
}

/// `mp4` when bytes 4..8 are `ftyp`, `webm` for the Matroska header.
pub fn video_extension_of(head: &[u8]) -> Option<&'static str> {
    if head.len() >= 8 && &head[4..8] == b"ftyp" {
        Some("mp4")
    } else if head.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        Some("webm")
    } else {
        None
    }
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

pub fn file_stem(wallpaper: &Wallpaper) -> String {
    let clean = |s: &str| {
        s.chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .take(64)
            .collect::<String>()
    };
    format!("{}-{}", clean(&wallpaper.source_id), clean(&wallpaper.id))
}

/// A safe file name built from the source and result ids.
pub fn file_name(wallpaper: &Wallpaper) -> String {
    let url = wallpaper.image_url.to_ascii_lowercase();
    let extension = if url.ends_with(".png") {
        "png"
    } else if url.ends_with(".webp") {
        "webp"
    } else {
        "jpg"
    };
    format!("{}.{extension}", file_stem(wallpaper))
}

fn extension_of(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0xFF, 0xD8, 0xFF, ..] => Some("jpg"),
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("webp"),
        _ => None,
    }
}
