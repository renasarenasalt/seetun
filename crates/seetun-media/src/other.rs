use std::path::Path;

use anyhow::{bail, Result};

use crate::VideoInfo;

pub fn probe(_: &Path) -> Result<VideoInfo> {
    bail!("video info is not available on this system")
}

pub fn frame_at_tenth(_: &Path) -> Result<image::RgbaImage> {
    bail!("video info is not available on this system")
}
