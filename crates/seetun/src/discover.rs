//! The Discover screen: searching the sources and moving through the gallery.

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use seetun_core::{library, local, Query, Source, Wallpaper};
use slint::{ComponentHandle, Model, ModelRc, VecModel};

use crate::gallery::{self, ROW};
use crate::{panel, pictures, say, shelf, App, AppWindow, Tile, Ui};

const CATEGORIES: [&str; 4] = ["anime", "games", "minimalist", "all"];

pub struct State {
    pub results: Vec<Wallpaper>,
    pub row: usize,
    pub col: usize,
    pub level: usize,
    /// Size of the gallery on screen.
    size: (f32, f32),
    pub category: usize,
    pub color: String,
    pub text: String,
    /// Looks for the amoled tag instead of a category: true black wallpapers.
    pub amoled: bool,
    page: u32,
    loading: bool,
    /// True when the sources have nothing more.
    exhausted: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            results: Vec::new(),
            row: 0,
            col: 1,
            level: 1,
            size: (1200.0, 740.0),
            category: 3, // All
            color: String::new(),
            text: String::new(),
            amoled: false,
            page: 0,
            loading: false,
            exhausted: false,
        }
    }
}

fn seed() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64 | 1)
}

/// A new order for the results, different every time.
fn shuffle(list: &mut [Wallpaper]) {
    let mut n = seed();
    for i in (1..list.len()).rev() {
        n ^= n << 13;
        n ^= n >> 7;
        n ^= n << 17;
        list.swap(i, (n % (i as u64 + 1)) as usize);
    }
}

/// The welcome screen.
pub(crate) fn start(app: &Arc<App>, window: &AppWindow) {
    window
        .global::<Ui>()
        .set_tiles(ModelRc::new(VecModel::<Tile>::default()));
    restart(app, window);
}

/// Throws the results away and searches again with the current choices.
pub(crate) fn restart(app: &Arc<App>, window: &AppWindow) {
    app.generation.fetch_add(1, Ordering::SeqCst);
    let (offline, shuffled) = {
        let prefs = app.prefs.lock().unwrap();
        (prefs.offline, prefs.shuffle)
    };
    {
        let mut state = app.discover.lock().unwrap();
        state.results.clear();
        state.row = 0;
        state.col = 1;
        state.loading = false;
        state.exhausted = offline;
        // Start on a different page when shuffling an empty search.
        let random_page = shuffled && state.text.is_empty();
        state.page = if random_page { (seed() / 1000 % 5) as u32 } else { 0 };
    }
    pictures::forget_web();
    let notice = if offline {
        "Offline mode is on. Your saved wallpapers are in the Library."
    } else {
        "Searching..."
    };
    window.global::<Ui>().set_notice(notice.into());
    render(app, window);
    fetch(app, window, 2);
}

/// Asks every enabled source for the next pages.
fn fetch(app: &Arc<App>, window: &AppWindow, pages: u32) {
    let generation = app.generation.load(Ordering::SeqCst);
    let (min_width, min_height) = panel::wanted_size(app);
    let queries: Vec<Query> = {
        let mut state = app.discover.lock().unwrap();
        if state.loading || state.exhausted {
            return;
        }
        state.loading = true;
        (0..pages)
            .map(|_| {
                state.page += 1;
                Query {
                    text: state.text.trim().to_string(),
                    page: state.page,
                    // Phone wallpapers are narrower than the screen, so no size limit.
                    min_width: if state.amoled { 0 } else { min_width },
                    min_height: if state.amoled { 0 } else { min_height },
                    category: if state.amoled {
                        "amoled"
                    } else {
                        CATEGORIES[state.category]
                    }
                    .into(),
                    color: state.color.clone(),
                }
            })
            .collect()
    };
    let shuffled = app.prefs.lock().unwrap().shuffle;
    let (app, weak) = (app.clone(), window.as_weak());
    thread::spawn(move || {
        let (chosen, keys): (Vec<&Source>, _) = {
            let config = app.config.lock().unwrap();
            // Only sources that know the amoled tag can answer an amoled search.
            let amoled = queries.first().is_some_and(|q| q.category == "amoled");
            (
                app.sources
                    .iter()
                    .filter(|s| config.is_enabled(s) && (!amoled || s.has_category("amoled")))
                    .collect(),
                config.keys.clone(),
            )
        };
        let mut found = Vec::new();
        let mut problems = Vec::new();
        let amoled = queries.first().is_some_and(|q| q.category == "amoled");
        let mut raw_empty = false;
        let search = |query: &Query, found: &mut Vec<Wallpaper>, problems: &mut Vec<String>| {
            for source in &chosen {
                match source.search(&app.http, query, keys.get(&source.id).map(String::as_str)) {
                    Ok(mut results) => found.append(&mut results),
                    Err(error) => problems.push(format!("{}: {error:#}", source.name)),
                }
            }
        };
        for query in &queries {
            search(query, &mut found, &mut problems);
            if !problems.is_empty() {
                break;
            }
        }
        if amoled && problems.is_empty() {
            // Only pictures that are really black stay. Pages are asked for
            // until there are enough of them, or the pages run out.
            raw_empty = found.is_empty();
            let mut kept = only_black(&app, found);
            let mut tries = 0;
            while kept.len() < 12 && tries < 6 && !raw_empty && problems.is_empty() {
                tries += 1;
                let mut query = queries[0].clone();
                query.page = {
                    let mut state = app.discover.lock().unwrap();
                    state.page += 1;
                    state.page
                };
                let mut more = Vec::new();
                search(&query, &mut more, &mut problems);
                raw_empty = more.is_empty();
                kept.append(&mut only_black(&app, more));
            }
            found = kept;
        }
        if chosen.is_empty() {
            problems.push("Turn on at least one source in Settings".into());
        }
        if shuffled {
            shuffle(&mut found);
        }
        let _ = weak.upgrade_in_event_loop(move |window| {
            if app.generation.load(Ordering::SeqCst) != generation {
                return; // a newer search replaced this one
            }
            let fresh: Vec<String> = {
                let mut state = app.discover.lock().unwrap();
                state.loading = false;
                // Pages can overlap while new images are being uploaded.
                found.retain(|w| !state.results.iter().any(|r| r.source_id == w.source_id && r.id == w.id));
                state.exhausted = if amoled { raw_empty } else { found.is_empty() };
                let keys = found.iter().map(|w| w.preview_url.clone()).collect();
                state.results.append(&mut found);
                keys
            };
            let empty = app.discover.lock().unwrap().results.is_empty();
            let problem = problems.join("  |  ");
            if empty {
                let notice = if problem.is_empty() {
                    "Nothing found. Try another word, color or resolution.".to_string()
                } else {
                    problem.clone()
                };
                window.global::<Ui>().set_notice(notice.into());
            }
            if !problem.is_empty() {
                say(&window, problem);
            }
            render(&app, &window);
            let wanted = {
                let app = app.clone();
                move || app.generation.load(Ordering::SeqCst) == generation
            };
            pictures::load(
                app.http.clone(),
                app.cache_dir.clone(),
                window.as_weak(),
                fresh,
                wanted,
                move |window, _| render_soon(&app, window),
            );
        });
    });
}

/// Keeps the wallpapers whose picture is mostly black: the ones that suit an
/// AMOLED screen. Pictures are checked several at a time.
fn only_black(app: &App, found: Vec<Wallpaper>) -> Vec<Wallpaper> {
    const WORKERS: usize = 6;
    const MIN_BLACK: f32 = 0.5;
    let size = found.len().div_ceil(WORKERS).max(1);
    let mut kept: Vec<Wallpaper> = Vec::new();
    thread::scope(|scope| {
        let jobs: Vec<_> = found
            .chunks(size)
            .map(|chunk| {
                scope.spawn(move || {
                    chunk
                        .iter()
                        .filter(|w| {
                            pictures::black_share(&app.http, &app.cache_dir, &w.preview_url)
                                .is_some_and(|share| share >= MIN_BLACK)
                        })
                        .cloned()
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        for job in jobs {
            kept.extend(job.join().unwrap_or_default());
        }
    });
    kept
}

fn shape(wallpaper: &Wallpaper) -> f32 {
    if wallpaper.width > 0 && wallpaper.height > 0 {
        wallpaper.width as f32 / wallpaper.height as f32
    } else {
        pictures::cached(&wallpaper.preview_url).map_or(gallery::DEFAULT_RATIO, |p| p.ratio)
    }
    .clamp(0.4, 4.0)
}

/// Pictures arrive one by one. Placing everything for each of them would block
/// the window, so the pictures that arrive within a moment share one placing.
fn render_soon(app: &Arc<App>, window: &AppWindow) {
    static PENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if PENDING.swap(true, Ordering::SeqCst) {
        return;
    }
    let (app, weak) = (app.clone(), window.as_weak());
    slint::Timer::single_shot(std::time::Duration::from_millis(120), move || {
        PENDING.store(false, Ordering::SeqCst);
        if let Some(window) = weak.upgrade() {
            render(&app, &window);
        }
    });
}

/// Puts every result in its place.
pub(crate) fn render(app: &App, window: &AppWindow) {
    let ratings = app.prefs.lock().unwrap().ratings.clone();
    let ui = window.global::<Ui>();
    let (tiles, moves, selected) = {
        let state = app.discover.lock().unwrap();
        let ratios: Vec<f32> = state.results.iter().map(shape).collect();
        let places = gallery::layout(&ratios, state.level, state.row, state.col, state.size.0, state.size.1);
        let tiles: Vec<Tile> = state
            .results
            .iter()
            .zip(places)
            .enumerate()
            .map(|(i, (wallpaper, place))| {
                let picture = pictures::cached(&wallpaper.preview_url);
                Tile {
                    picture: picture.as_ref().map(|p| p.image.clone()).unwrap_or_default(),
                    x: place.x,
                    y: place.y,
                    w: place.w,
                    h: place.h,
                    opacity: place.opacity,
                    reachable: place.opacity > 0.0,
                    hex: picture.as_ref().map(|p| p.hex.as_str().into()).unwrap_or_default(),
                    dot: picture.as_ref().map(|p| p.color).unwrap_or_default(),
                    stars: ratings.get(&library::file_name(wallpaper)).copied().unwrap_or(0).into(),
                    selected: i == state.row * ROW + state.col && state.level > 0,
                }
            })
            .collect();
        let count = state.results.len();
        let in_row = count.saturating_sub(state.row * ROW).min(ROW);
        let moves = (
            state.row > 0,
            state.row + 1 < gallery::rows(count),
            state.col > 0,
            state.col + 1 < in_row,
            state.row == 0,
            state.level as i32,
        );
        let selected = state
            .results
            .get(state.row * ROW + state.col)
            .map(|w| w.preview_url.clone());
        (tiles, moves, selected)
    };
    ui.set_can_up(moves.0);
    ui.set_can_down(moves.1);
    ui.set_can_left(moves.2);
    ui.set_can_right(moves.3);
    ui.set_at_top(moves.4);
    ui.set_level(moves.5);
    panel::follow_color(app, window, selected.as_deref());

    let current = ui.get_tiles();
    let Some(model) = current.as_any().downcast_ref::<VecModel<Tile>>() else {
        return;
    };
    // Change rows in place, so that the wallpapers slide instead of jumping.
    while model.row_count() > tiles.len() {
        model.remove(model.row_count() - 1);
    }
    for (i, tile) in tiles.into_iter().enumerate() {
        if i >= model.row_count() {
            model.push(tile);
        } else if model.row_data(i).as_ref() != Some(&tile) {
            model.set_row_data(i, tile);
        }
    }
}

/// Moves the selection, asking for more results when the end gets close.
fn go_to(app: &Arc<App>, window: &AppWindow, row: usize, col: usize) {
    let near_end = {
        let mut state = app.discover.lock().unwrap();
        let (row, col) = gallery::clamp(row, col, state.results.len());
        state.row = row;
        state.col = col;
        row + 4 >= gallery::rows(state.results.len())
    };
    render(app, window);
    if near_end {
        fetch(app, window, 1);
    }
}

fn result(app: &App, index: i32) -> Option<Wallpaper> {
    app.discover.lock().unwrap().results.get(index as usize).cloned()
}

/// Downloads in the background, then does something with the file.
fn download(
    app: &Arc<App>,
    window: &AppWindow,
    wallpaper: Wallpaper,
    then: impl FnOnce(&Arc<App>, &AppWindow, std::path::PathBuf) + Send + 'static,
) {
    say(window, "Downloading...");
    let (app, weak) = (app.clone(), window.as_weak());
    thread::spawn(move || {
        let saved = app
            .library()
            .and_then(|root| library::download(&app.http, &wallpaper, &root.join(local::DOWNLOADS)));
        let _ = weak.upgrade_in_event_loop(move |window| match saved {
            Ok(path) => then(&app, &window, path),
            Err(error) => say(&window, format!("{error:#}")),
        });
    });
}

pub(crate) fn connect(window: &AppWindow, app: &Arc<App>) {
    let ui = window.global::<Ui>();

    // Gives a callback the application and the window.
    macro_rules! on {
        ($setter:ident, |$app:ident, $window:ident $(, $arg:ident)*| $body:block) => {{
            let (app, weak) = (app.clone(), window.as_weak());
            ui.$setter(move |$($arg),*| {
                let ($app, $window) = (&app, &weak.unwrap());
                $body
            });
        }};
    }

    on!(on_search, |app, window, text| {
        let text = text.trim().to_string();
        app.discover.lock().unwrap().text = text.clone();
        window.global::<Ui>().set_query_shown(text.into());
        window.global::<Ui>().set_view(0);
        restart(app, window);
    });

    on!(on_pick_category, |app, window, category| {
        app.discover.lock().unwrap().category = (category as usize).min(CATEGORIES.len() - 1);
        window.global::<Ui>().set_category(category);
        restart(app, window);
    });

    on!(on_gallery_size, |app, window, width, height| {
        if width > 0.0 && height > 0.0 {
            app.discover.lock().unwrap().size = (width, height);
            render(app, window);
        }
    });

    on!(on_step, |app, window, rows, cols| {
        let (row, col) = {
            let state = app.discover.lock().unwrap();
            (
                state.row.saturating_add_signed(rows as isize),
                state.col.saturating_add_signed(cols as isize),
            )
        };
        go_to(app, window, row, col);
    });

    on!(on_zoom, |app, window, by| {
        {
            let mut state = app.discover.lock().unwrap();
            state.level = state.level.saturating_add_signed(by as isize).min(gallery::MAX_LEVEL);
        }
        render(app, window);
    });

    // A click selects; a click on the selected one shows it large.
    on!(on_pick_tile, |app, window, index| {
        let index = index as usize;
        let (row, col) = (index / ROW, index % ROW);
        {
            let mut state = app.discover.lock().unwrap();
            if (state.row, state.col) == (row, col) {
                state.level = 0;
            } else if state.level > 1 {
                state.level = 1;
            }
        }
        go_to(app, window, row, col);
    });

    on!(on_rate, |app, window, index, stars| {
        let Some(wallpaper) = result(app, index) else {
            return;
        };
        let name = library::file_name(&wallpaper);
        let same = app.prefs.lock().unwrap().ratings.get(&name) == Some(&(stars as u8));
        if same {
            shelf::unrate(app, window, &name);
            render(app, window);
        } else {
            // A rated wallpaper is kept: it is saved and copied to Favorites.
            download(app, window, wallpaper, move |app, window, path| {
                shelf::rate(app, window, &path, stars as u8);
                render(app, window);
            });
        }
    });

    on!(on_download_tile, |app, window, index| {
        if let Some(wallpaper) = result(app, index) {
            download(app, window, wallpaper, |_, window, path| {
                say(window, format!("Saved: {}", path.display()));
            });
        }
    });

    on!(on_apply_tile, |app, window, index| {
        if let Some(wallpaper) = result(app, index) {
            download(app, window, wallpaper, |app, window, path| {
                panel::set_wallpaper(app, window, &path);
            });
        }
    });

    on!(on_preview_tile, |app, window, index| {
        if let Some(wallpaper) = result(app, index) {
            panel::preview(
                app,
                window,
                &wallpaper.preview_url,
                &wallpaper.image_url,
                Some(wallpaper.clone()),
            );
        }
    });

    on!(on_credit_tile, |app, window, index| {
        if let Some(wallpaper) = result(app, index) {
            panel::credit_for_result(window, &wallpaper);
        }
    });
}
