//! Loads the small images of the grid on a few background threads.

use std::collections::VecDeque;
use std::io::Cursor;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::thread;

use anyhow::Result;
use seetun_core::Wallpaper;
use slint::{Image, Model, Rgba8Pixel, SharedPixelBuffer, Weak};

use crate::{App, AppWindow};

/// How many images are downloaded at the same time.
const WORKERS: usize = 4;
/// Images larger than this on either side are refused.
const MAX_SIDE: u32 = 16_384;

pub type Pixels = SharedPixelBuffer<Rgba8Pixel>;

/// Turns a JPEG, PNG or WebP file into pixels the interface can draw.
pub fn decode(bytes: &[u8]) -> Result<Pixels> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    reader.limits(limits);
    let rgba = reader.decode()?.into_rgba8();
    Ok(Pixels::clone_from_slice(rgba.as_raw(), rgba.width(), rgba.height()))
}

/// Fills the tiles starting at `first` with the images of `wallpapers`.
pub(crate) fn load(app: Arc<App>, window: Weak<AppWindow>, wallpapers: Vec<Wallpaper>, first: usize, generation: u64) {
    let queue: Arc<Mutex<VecDeque<(usize, String)>>> = Arc::new(Mutex::new(
        wallpapers
            .into_iter()
            .enumerate()
            .map(|(i, w)| (first + i, w.preview_url))
            .collect(),
    ));
    for _ in 0..WORKERS {
        let (app, window, queue) = (app.clone(), window.clone(), queue.clone());
        thread::spawn(move || loop {
            // Stop as soon as the user starts another search.
            if app.generation.load(Ordering::SeqCst) != generation {
                break;
            }
            let Some((index, url)) = queue.lock().unwrap().pop_front() else {
                break;
            };
            // A thumbnail that fails to load stays black; the preview still works.
            let Ok(pixels) = app.http.get(&url, &[]).and_then(|bytes| decode(&bytes)) else {
                continue;
            };
            let app = app.clone();
            let _ = window.upgrade_in_event_loop(move |window| {
                if app.generation.load(Ordering::SeqCst) != generation {
                    return;
                }
                let tiles = window.get_tiles();
                if let Some(mut tile) = tiles.row_data(index) {
                    tile.picture = Image::from_rgba8(pixels);
                    tiles.set_row_data(index, tile);
                }
            });
        });
    }
}
