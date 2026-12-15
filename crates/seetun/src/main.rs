//! Seetun: connects the interface (ui/app.slint) with seetun-core.
//!
//! Network and file work runs on background threads. They send their results
//! back with `invoke_from_event_loop`, so the window never freezes.

// No console window in release builds on Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod platform;
mod settings;
mod thumbnails;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use anyhow::Result;
use seetun_core::http::Http;
use seetun_core::{library, source, Config, Query, Source, Wallpaper};
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, VecModel};

slint::include_modules!();

const AUTO: &str = "Auto";
const LOADING: &str = "Loading full image...";

/// Data shared between the window and the background threads.
struct App {
    http: Http,
    config: Mutex<Config>,
    config_path: PathBuf,
    sources: Vec<Source>,
    monitors: Vec<platform::Monitor>,
    results: Mutex<Vec<Wallpaper>>,
    /// Text, page and size of the search on screen.
    query: Mutex<Option<Query>>,
    /// Grows with every new search, so that late answers can be ignored.
    generation: AtomicU64,
    /// Which preview is open.
    selected: Mutex<Option<Wallpaper>>,
}

fn main() -> Result<()> {
    let config_dir = seetun_core::config::config_dir()?;
    let plugin_dir = config_dir.join("plugins");
    std::fs::create_dir_all(&plugin_dir)?;
    let config_path = config_dir.join("settings.toml");

    let mut problems = Vec::new();
    let config = match Config::load(&config_path) {
        Ok(config) => config,
        Err(error) => {
            problems.push(format!("{error:#}"));
            Config::default()
        }
    };
    // Write the file on first run so that users have something to edit.
    if !config_path.exists() {
        config.save(&config_path)?;
    }
    let (sources, plugin_problems) = source::load_all(&plugin_dir);
    problems.extend(plugin_problems);

    let window = AppWindow::new()?;
    settings::apply_theme(&window, &config.theme);

    let app = Arc::new(App {
        http: Http::default(),
        config: Mutex::new(config),
        config_path,
        sources,
        monitors: platform::monitors(),
        results: Mutex::default(),
        query: Mutex::default(),
        generation: AtomicU64::new(0),
        selected: Mutex::default(),
    });

    fill_lists(&window, &app);
    window.set_status(problems.join("  |  ").into());
    connect(&window, &app, config_dir);
    window.run()?;
    Ok(())
}

/// Puts the resolutions, monitors and sources into the window.
fn fill_lists(window: &AppWindow, app: &App) {
    let auto = match app.monitors.first() {
        Some(m) => format!("{AUTO} ({}x{})", m.width, m.height),
        None => format!("{AUTO} (1920x1080)"),
    };
    let resolutions: Vec<SharedString> = [auto.as_str(), "1920x1080", "2560x1440", "3440x1440", "3840x2160"]
        .iter()
        .map(|&s| s.into())
        .collect();
    window.set_resolutions(ModelRc::new(VecModel::from(resolutions)));
    window.set_resolution(auto.into());

    let mut monitors: Vec<SharedString> = vec!["All monitors".into()];
    monitors.extend(
        app.monitors
            .iter()
            .enumerate()
            .map(|(i, m)| format!("Monitor {} ({}x{})", i + 1, m.width, m.height).into()),
    );
    window.set_monitors(ModelRc::new(VecModel::from(monitors)));
    window.set_can_set_wallpaper(cfg!(windows));

    let config = app.config.lock().unwrap();
    let rows: Vec<SourceRow> = app
        .sources
        .iter()
        .map(|s| SourceRow {
            name: s.name.as_str().into(),
            description: s.description.as_str().into(),
            enabled: config.is_enabled(s),
        })
        .collect();
    window.set_sources(ModelRc::new(VecModel::from(rows)));
}

/// Gives every action of the window its behavior.
fn connect(window: &AppWindow, app: &Arc<App>, config_dir: PathBuf) {
    let weak = window.as_weak();

    window.on_search({
        let (app, weak) = (app.clone(), weak.clone());
        move |text| {
            let window = weak.unwrap();
            let (min_width, min_height) = parse_size(&window.get_resolution());
            let query = Query {
                text: text.trim().into(),
                page: 1,
                min_width,
                min_height,
            };
            if query.text.is_empty() {
                return;
            }
            *app.query.lock().unwrap() = Some(query.clone());
            app.results.lock().unwrap().clear();
            window.set_tiles(ModelRc::new(VecModel::<Tile>::default()));
            window.set_can_load_more(false);
            let generation = app.generation.fetch_add(1, Ordering::SeqCst) + 1;
            run_search(&app, &window, query, generation);
        }
    });

    window.on_load_more({
        let (app, weak) = (app.clone(), weak.clone());
        move || {
            let next = app.query.lock().unwrap().as_mut().map(|q| {
                q.page += 1;
                q.clone()
            });
            if let Some(query) = next {
                run_search(&app, &weak.unwrap(), query, app.generation.load(Ordering::SeqCst));
            }
        }
    });

    window.on_open_preview({
        let (app, weak) = (app.clone(), weak.clone());
        move |index| {
            let window = weak.unwrap();
            let Some(wallpaper) = app.results.lock().unwrap().get(index as usize).cloned() else {
                return;
            };
            // Show the small image at once, then replace it with the large one.
            if let Some(tile) = window.get_tiles().row_data(index as usize) {
                window.set_preview_picture(tile.picture);
            }
            let author = if wallpaper.author.is_empty() {
                "not stated"
            } else {
                &wallpaper.author
            };
            window.set_preview_credit(
                format!(
                    "{}  |  {}x{}  |  Author: {author}  |  License: {}",
                    wallpaper.source_name, wallpaper.width, wallpaper.height, wallpaper.license
                )
                .into(),
            );
            *app.selected.lock().unwrap() = Some(wallpaper.clone());
            window.set_status(LOADING.into());
            window.set_preview_open(true);
            load_full_preview(&app, &window, wallpaper);
        }
    });

    window.on_close_preview({
        let (app, weak) = (app.clone(), weak.clone());
        move || {
            *app.selected.lock().unwrap() = None;
            let window = weak.unwrap();
            window.set_preview_open(false);
            window.set_preview_picture(Image::default());
            window.set_status(SharedString::default());
        }
    });

    window.on_download({
        let (app, weak) = (app.clone(), weak.clone());
        move || save_selected(&app, &weak.unwrap(), false)
    });
    window.on_set_wallpaper({
        let (app, weak) = (app.clone(), weak.clone());
        move || save_selected(&app, &weak.unwrap(), true)
    });

    window.on_open_page({
        let app = app.clone();
        move || {
            if let Some(wallpaper) = app.selected.lock().unwrap().as_ref() {
                // seetun-core only accepts https page addresses.
                let _ = open::that_detached(&wallpaper.page_url);
            }
        }
    });

    window.on_toggle_source({
        let (app, weak) = (app.clone(), weak.clone());
        move |index, enabled| {
            let Some(source) = app.sources.get(index as usize) else {
                return;
            };
            let mut config = app.config.lock().unwrap();
            config.sources.insert(source.id.clone(), enabled);
            if let Err(error) = settings::save_source_choice(&app.config_path, &source.id, enabled) {
                weak.unwrap().set_status(format!("{error:#}").into());
            }
        }
    });

    window.on_open_settings_folder(move || {
        let _ = open::that_detached(&config_dir);
    });
}

/// "Auto (2560x1440)" or "3840x2160" becomes a pair of numbers.
fn parse_size(text: &str) -> (u32, u32) {
    let digits: Vec<u32> = text
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|part| part.parse().ok())
        .collect();
    match digits[..] {
        [width, height] => (width, height),
        _ => (1920, 1080),
    }
}

/// Asks every enabled source and appends what they return.
fn run_search(app: &Arc<App>, window: &AppWindow, query: Query, generation: u64) {
    window.set_busy(true);
    window.set_status("Searching...".into());
    let (app, weak) = (app.clone(), window.as_weak());
    thread::spawn(move || {
        let (chosen, keys): (Vec<&Source>, _) = {
            let config = app.config.lock().unwrap();
            (
                app.sources.iter().filter(|s| config.is_enabled(s)).collect(),
                config.keys.clone(),
            )
        };
        let mut found = Vec::new();
        let mut problems = Vec::new();
        for source in &chosen {
            match source.search(&app.http, &query, keys.get(&source.id).map(String::as_str)) {
                Ok(mut results) => found.append(&mut results),
                Err(error) => problems.push(format!("{}: {error:#}", source.name)),
            }
        }
        if chosen.is_empty() {
            problems.push("Turn on at least one source".into());
        }
        let _ = weak.upgrade_in_event_loop(move |window| {
            if app.generation.load(Ordering::SeqCst) != generation {
                return; // a newer search replaced this one
            }
            let first = {
                let mut results = app.results.lock().unwrap();
                let first = results.len();
                results.extend(found.iter().cloned());
                first
            };
            let tiles = window.get_tiles();
            let Some(model) = tiles.as_any().downcast_ref::<VecModel<Tile>>() else {
                return;
            };
            for wallpaper in &found {
                model.push(Tile {
                    picture: Image::default(),
                    label: format!("{}  {}x{}", wallpaper.source_name, wallpaper.width, wallpaper.height).into(),
                });
            }
            window.set_busy(false);
            window.set_can_load_more(!found.is_empty());
            let mut status = format!("{} results", model.row_count());
            for problem in problems {
                status = format!("{status}  |  {problem}");
            }
            window.set_status(status.into());
            thumbnails::load(app.clone(), window.as_weak(), found, first, generation);
        });
    });
}

fn load_full_preview(app: &Arc<App>, window: &AppWindow, wallpaper: Wallpaper) {
    let (app, weak) = (app.clone(), window.as_weak());
    thread::spawn(move || {
        let pixels = app
            .http
            .get(&wallpaper.image_url, &[])
            .and_then(|bytes| thumbnails::decode(&bytes));
        let _ = weak.upgrade_in_event_loop(move |window| {
            // The user may have closed this preview or opened another one.
            if app.selected.lock().unwrap().as_ref() != Some(&wallpaper) {
                return;
            }
            match pixels {
                Ok(pixels) => {
                    window.set_preview_picture(Image::from_rgba8(pixels));
                    // Keep a newer message, such as "Saved: ...".
                    if window.get_status() == LOADING {
                        window.set_status(SharedString::default());
                    }
                }
                Err(error) => window.set_status(format!("{error:#}").into()),
            }
        });
    });
}

/// Downloads the previewed wallpaper and, if asked, puts it on the desktop.
fn save_selected(app: &Arc<App>, window: &AppWindow, apply: bool) {
    let Some(wallpaper) = app.selected.lock().unwrap().clone() else {
        return;
    };
    let monitor = match window.get_monitor_index() {
        0 => None,
        n => app.monitors.get(n as usize - 1).cloned(),
    };
    window.set_status("Downloading...".into());
    let (app, weak) = (app.clone(), window.as_weak());
    thread::spawn(move || {
        let folder = app.config.lock().unwrap().download_dir();
        let outcome = folder
            .and_then(|folder| library::download(&app.http, &wallpaper, &folder))
            .and_then(|path| {
                if apply {
                    platform::set_wallpaper(&path, monitor.as_ref())?;
                    Ok(format!("Wallpaper set: {}", path.display()))
                } else {
                    Ok(format!("Saved: {}", path.display()))
                }
            });
        let _ = weak.upgrade_in_event_loop(move |window| {
            window.set_status(outcome.unwrap_or_else(|error| format!("{error:#}")).into());
        });
    });
}
