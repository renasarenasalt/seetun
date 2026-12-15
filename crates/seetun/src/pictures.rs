//! Loads images on background threads and keeps them for the interface.

use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

use anyhow::Result;
use seetun_core::http::Http;
use slint::{Color, Image, Rgba8Pixel, SharedPixelBuffer, Weak};

use crate::AppWindow;

/// How many images are loaded at the same time.
const WORKERS: usize = 4;
/// Images larger than this on either side are refused.
const MAX_SIDE: u32 = 16_384;
/// Width of the small version kept for the grid.
const SMALL: u32 = 720;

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
    } else {
        std::fs::read(key)?
    };
    let mut rgba = read(&bytes)?;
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
}
