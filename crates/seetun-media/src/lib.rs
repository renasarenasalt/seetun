//! What Seetun needs to know about a video before showing it: its size, how
//! long it lasts, and a small picture for the grid.

use std::path::Path;

use anyhow::{Context, Result};

#[cfg(windows)]
mod mf;
#[cfg(not(windows))]
mod other;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoInfo {
    pub width: u32,
    pub height: u32,
    pub duration_ms: u64,
}

/// An RGBA picture, `width * height * 4` bytes.
#[derive(Debug, Clone)]
pub struct Thumb {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

fn is_gif(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("gif"))
}

/// Size and duration of a video. A GIF reports its first frame's size and no duration.
pub fn probe(path: &Path) -> Result<VideoInfo> {
    if is_gif(path) {
        let first = first_gif_frame(path)?;
        return Ok(VideoInfo {
            width: first.width(),
            height: first.height(),
            duration_ms: 0,
        });
    }
    #[cfg(windows)]
    return mf::probe(path);
    #[cfg(not(windows))]
    return other::probe(path);
}

/// A picture of the video at about 10 percent of its length, at most `max_width` wide.
pub fn thumbnail(path: &Path, max_width: u32) -> Result<Thumb> {
    let picture = if is_gif(path) {
        first_gif_frame(path)?
    } else {
        #[cfg(windows)]
        let frame = mf::frame_at_tenth(path)?;
        #[cfg(not(windows))]
        let frame = other::frame_at_tenth(path)?;
        frame
    };
    Ok(scale(picture, max_width))
}

fn first_gif_frame(path: &Path) -> Result<image::RgbaImage> {
    let bytes = std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
    let picture =
        image::load_from_memory_with_format(&bytes, image::ImageFormat::Gif).context("this GIF cannot be read")?;
    Ok(picture.into_rgba8())
}

fn scale(picture: image::RgbaImage, max_width: u32) -> Thumb {
    let picture = if max_width > 0 && picture.width() > max_width {
        let height = (u64::from(picture.height()) * u64::from(max_width) / u64::from(picture.width())).max(1) as u32;
        image::imageops::resize(&picture, max_width, height, image::imageops::FilterType::Triangle)
    } else {
        picture
    };
    Thumb {
        width: picture.width(),
        height: picture.height(),
        rgba: picture.into_raw(),
    }
}
