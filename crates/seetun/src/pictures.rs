//! Loads images on background threads and keeps them for the interface.

use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

use anyhow::{Context, Result};
use seetun_core::http::Http;
use slint::{Color, Image, Rgba8Pixel, SharedPixelBuffer, Weak};

use crate::AppWindow;

/// How many images are loaded at the same time.
pub const WORKERS: usize = 8;
/// Images larger than this on either side are refused.
const MAX_SIDE: u32 = 16_384;
/// Width of the small version kept for the grid.
const SMALL: u32 = 560;

pub type Pixels = SharedPixelBuffer<Rgba8Pixel>;

/// A loaded picture with its dominant color and its shape.
#[derive(Clone)]
pub struct Picture {
    pub image: Image,
    pub color: Color,
    pub hex: String,
    pub ratio: f32,
}

thread_local! {
    // Only the interface thread may hold `Image`s.
    static CACHE: RefCell<HashMap<String, Picture>> = RefCell::default();
}

pub fn cached(key: &str) -> Option<Picture> {
    CACHE.with(|c| c.borrow().get(key).cloned())
}

/// Forgets pictures of web results, keeping those of files on disk.
pub fn forget_web() {
    CACHE.with(|c| c.borrow_mut().retain(|key, _| !key.starts_with("https://")));
}

pub fn forget(key: &str) {
    CACHE.with(|c| {
        c.borrow_mut().remove(key);
    });
}

/// Turns a JPEG, PNG or WebP file into pixels.
fn read(bytes: &[u8]) -> Result<image::RgbaImage> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    reader.limits(limits);
    Ok(reader.decode()?.into_rgba8())
}

pub fn decode(bytes: &[u8]) -> Result<Pixels> {
    let rgba = read(bytes)?;
    Ok(Pixels::clone_from_slice(rgba.as_raw(), rgba.width(), rgba.height()))
}

/// The most common color of an image, averaged inside its group of shades.
pub fn dominant(rgba: &image::RgbaImage) -> [u8; 3] {
    let mut bins: HashMap<[u8; 3], [u64; 4]> = HashMap::new();
    let step = (rgba.pixels().len() / 2000).max(1);
    for p in rgba.pixels().step_by(step).filter(|p| p[3] >= 128) {
        let bin = bins.entry([p[0] >> 5, p[1] >> 5, p[2] >> 5]).or_default();
        bin[0] += 1;
        for i in 0..3 {
            bin[i + 1] += u64::from(p[i]);
        }
    }
    let top = bins.into_iter().max_by_key(|(key, v)| (v[0], *key));
    top.map_or([0; 3], |(_, v)| [1, 2, 3].map(|i| (v[i] / v[0]) as u8))
}

struct Loaded {
    pixels: Pixels,
    color: [u8; 3],
    ratio: f32,
}

fn cache_file(folder: &Path, key: &str) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    folder.join(format!("{:016x}", hasher.finish()))
}

fn fetch(http: &Http, folder: &Path, key: &str) -> Result<Loaded> {
    let web = key.starts_with("https://");
    let bytes = if web {
        let file = cache_file(folder, key);
        match std::fs::read(&file) {
            Ok(bytes) => bytes,
            Err(_) => {
                let bytes = http.get(key, &[])?;
                // The cache only saves time, so a failure to write it is fine.
                let _ = std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&file, &bytes));
                bytes
            }
        }
    } else if seetun_core::local::is_live(Path::new(key)) {
        // A video or animation: its still frame stands for it.
        let thumb = seetun_media::thumbnail(Path::new(key), SMALL)?;
        return from_rgba(
            image::RgbaImage::from_raw(thumb.width, thumb.height, thumb.rgba).context("bad thumbnail")?,
        );
    } else {
        std::fs::read(key)?
    };
    let rgba = read(&bytes)?;
    from_rgba(rgba)
}

fn from_rgba(mut rgba: image::RgbaImage) -> Result<Loaded> {
    let ratio = rgba.width() as f32 / rgba.height().max(1) as f32;
    if rgba.width() > SMALL {
        let height = (SMALL * rgba.height() / rgba.width()).max(1);
        rgba = image::imageops::thumbnail(&rgba, SMALL, height);
    }
    Ok(Loaded {
        color: dominant(&rgba),
        pixels: Pixels::clone_from_slice(rgba.as_raw(), rgba.width(), rgba.height()),
        ratio,
    })
}

/// A color the user asks for, reduced to what is needed to recognize it in a picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wanted {
    Black,
    White,
    /// A gray with this brightness (0 to 1).
    Gray(f32),
    /// A shade of color with this hue in degrees.
    Hue(f32),
}

fn hsv(p: &[u8]) -> (f32, f32, f32) {
    let (r, g, b) = (
        f32::from(p[0]) / 255.0,
        f32::from(p[1]) / 255.0,
        f32::from(p[2]) / 255.0,
    );
    let max = r.max(g).max(b);
    let delta = max - r.min(g).min(b);
    let hue = if delta == 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / delta) % 6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    (hue.rem_euclid(360.0), if max == 0.0 { 0.0 } else { delta / max }, max)
}

impl Wanted {
    /// Reads "#rrggbb"; anything else asks for no color.
    pub fn parse(text: &str) -> Option<Self> {
        let hex = text.trim().trim_start_matches('#');
        if hex.len() != 6 {
            return None;
        }
        let n = u32::from_str_radix(hex, 16).ok()?;
        let rgb = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        let (hue, saturation, value) = hsv(&rgb);
        Some(if value < 0.14 {
            Self::Black
        } else if saturation < 0.15 {
            if value > 0.85 {
                Self::White
            } else {
                Self::Gray(value)
            }
        } else {
            Self::Hue(hue)
        })
    }

    /// Share of the picture that must have the color to count as that color,
    /// and the lower share accepted when too few pictures reach the first.
    pub fn thresholds(self) -> (f32, f32) {
        match self {
            Self::Black => (0.5, 0.3),
            Self::White | Self::Gray(_) => (0.4, 0.25),
            Self::Hue(_) => (0.18, 0.07),
        }
    }

    fn hit(self, p: &[u8]) -> bool {
        match self {
            Self::Black => p[0].max(p[1]).max(p[2]) < 28,
            Self::White => p[0].min(p[1]).min(p[2]) >= 200,
            Self::Gray(value) => {
                let (_, s, v) = hsv(p);
                s < 0.12 && (v - value).abs() < 0.15
            }
            Self::Hue(hue) => {
                let (h, s, v) = hsv(p);
                let apart = (h - hue).abs();
                s >= 0.3 && v >= 0.2 && apart.min(360.0 - apart) <= 25.0
            }
        }
    }
}

/// Share of the picture (0 to 1) that has the wanted color. The picture is kept
/// in the cache, so showing it afterwards is quick.
pub fn color_share(http: &Http, folder: &Path, key: &str, wanted: Wanted) -> Option<f32> {
    let loaded = fetch(http, folder, key).ok()?;
    let bytes = loaded.pixels.as_bytes();
    let (mut hits, mut total) = (0u32, 0u32);
    for pixel in bytes.windows(4).step_by(12) {
        total += 1;
        if wanted.hit(pixel) {
            hits += 1;
        }
    }
    (total > 0).then(|| hits as f32 / total as f32)
}

/// Loads each key (a web address or a file path) and calls `done` on the
/// interface thread as each one arrives. `wanted` lets old work stop early.
pub fn load(
    http: Http,
    folder: PathBuf,
    window: Weak<AppWindow>,
    keys: Vec<String>,
    wanted: impl Fn() -> bool + Send + Sync + Clone + 'static,
    done: impl Fn(&AppWindow, &str) + Send + Sync + Clone + 'static,
) {
    let queue = Arc::new(Mutex::new(VecDeque::from(keys)));
    for _ in 0..WORKERS {
        let (http, folder, window, queue) = (http.clone(), folder.clone(), window.clone(), queue.clone());
        let (wanted, done) = (wanted.clone(), done.clone());
        thread::spawn(move || loop {
            if !wanted() {
                break;
            }
            // A minimized window loads nothing; the work goes on when it is back.
            crate::when_visible();
            let Some(key) = queue.lock().unwrap().pop_front() else {
                break;
            };
            // An image that fails to load stays dark.
            let Ok(loaded) = fetch(&http, &folder, &key) else {
                continue;
            };
            let done = done.clone();
            let _ = window.upgrade_in_event_loop(move |window| {
                let [r, g, b] = loaded.color;
                let picture = Picture {
                    image: Image::from_rgba8(loaded.pixels),
                    color: Color::from_rgb_u8(r, g, b),
                    hex: format!("#{r:02X}{g:02X}{b:02X}"),
                    ratio: loaded.ratio,
                };
                CACHE.with(|c| c.borrow_mut().insert(key.clone(), picture));
                done(&window, &key);
            });
        });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_dominant_color_is_the_most_common_one() {
        let mut picture = image::RgbaImage::from_pixel(10, 10, image::Rgba([200, 30, 30, 255]));
        for x in 0..3 {
            picture.put_pixel(x, 0, image::Rgba([0, 0, 255, 255]));
        }
        assert_eq!(super::dominant(&picture), [200, 30, 30]);
    }

    #[test]
    fn wanted_colors_are_told_apart() {
        use super::Wanted;
        assert_eq!(Wanted::parse("#000000"), Some(Wanted::Black));
        assert_eq!(Wanted::parse("#ffffff"), Some(Wanted::White));
        assert!(matches!(Wanted::parse("#999999"), Some(Wanted::Gray(_))));
        assert!(matches!(Wanted::parse("#ffcc33"), Some(Wanted::Hue(h)) if (h - 45.0).abs() < 2.0));
        assert_eq!(Wanted::parse("nothing"), None);
        let yellow = Wanted::parse("#ffff00").unwrap();
        assert!(yellow.hit(&[240, 220, 20, 255]));
        assert!(!yellow.hit(&[20, 200, 40, 255]));
        assert!(!yellow.hit(&[120, 120, 120, 255]));
    }

    #[test]
    fn black_share_counts_the_nearly_black_part() {
        let mut picture = image::RgbaImage::from_pixel(100, 100, image::Rgba([2, 2, 2, 255]));
        for y in 0..30 {
            for x in 0..100 {
                picture.put_pixel(x, y, image::Rgba([220, 200, 40, 255]));
            }
        }
        let file = std::env::temp_dir().join(format!("seetun-black-{}.png", std::process::id()));
        picture.save(&file).unwrap();
        let http = seetun_core::http::Http::default();
        let share = super::color_share(
            &http,
            std::path::Path::new("."),
            file.to_str().unwrap(),
            super::Wanted::Black,
        )
        .unwrap();
        std::fs::remove_file(file).unwrap();
        assert!((share - 0.7).abs() < 0.05, "{share}");
    }
}
