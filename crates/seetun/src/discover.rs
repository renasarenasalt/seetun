//! The Discover screen: searching the sources and moving through the gallery.

use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use seetun_core::{library, local, Query, Source, Wallpaper};
use slint::{ComponentHandle, Model, ModelRc, VecModel};

use crate::gallery::{self, ROW};
use crate::pictures::Wanted;
use crate::{panel, pictures, say, shelf, App, AppWindow, Tile, Ui};

const CATEGORIES: [&str; 4] = ["anime", "games", "minimalist", "all"];

pub struct State {
    pub results: Vec<Wallpaper>,
    pub row: usize,
    pub col: usize,
    pub level: usize,
    /// Layout of the results: see `gallery::STACK` and the others.
    pub mode: usize,
    /// Feed and list: how far they are scrolled, the height of their content,
    /// the first wallpaper in view and one to bring into view on the next draw.
    pub scroll: f32,
    content: f32,
    top: usize,
    focus: Option<usize>,
    /// Columns of the feed.
    pub columns: usize,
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
            mode: gallery::STACK,
            scroll: 0.0,
            content: 0.0,
            top: 0,
            focus: None,
            columns: gallery::MAX_COLUMNS,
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
    let mode = app.prefs.lock().unwrap().view.min(gallery::MODES - 1);
    app.discover.lock().unwrap().mode = mode;
    window.global::<Ui>().set_mode(mode as i32);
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
        state.scroll = 0.0;
        state.focus = None;
        state.loading = false;
        window.global::<Ui>().set_searching(false);
        state.exhausted = offline;
        // Start on a different page when shuffling an empty search.
        let random_page = shuffled && state.text.is_empty();
        state.page = if random_page { (seed() / 1000 % 5) as u32 } else { 0 };
    }
    pictures::forget_web();
    let notice = if offline {
        tr!("Offline mode is on. Your saved wallpapers are in the Library.")
    } else {
        tr!("Searching...")
    };
    window.global::<Ui>().set_notice(notice.into());
    render(app, window);
    let level = app.discover.lock().unwrap().level;
    let mode = app.discover.lock().unwrap().mode;
    fetch(app, window, if level >= 2 || mode >= gallery::FEED { 3 } else { 2 });
}

/// Wallhaven allows 45 requests a minute; this stays a little under.
const PER_MINUTE: usize = 40;
/// Time between requests while the gallery is zoomed in, and zoomed out
/// (where several pages are asked for at once).
const GAP_CLOSE: Duration = Duration::from_millis(500);
const GAP_FAR: Duration = Duration::from_millis(1500);

/// How long the next request has to wait: `gap` after the last one, and never
/// more than [`PER_MINUTE`] in the last minute.
fn delay(history: &VecDeque<Instant>, now: Instant, gap: Duration) -> Duration {
    let after_last = history
        .back()
        .map_or(Duration::ZERO, |&at| (at + gap).saturating_duration_since(now));
    let minute = Duration::from_secs(60);
    let under_limit = if history.len() >= PER_MINUTE {
        (history[history.len() - PER_MINUTE] + minute).saturating_duration_since(now)
    } else {
        Duration::ZERO
    };
    after_last.max(under_limit)
}

/// Sources limit how often they can be asked. Every request waits here until
/// it is its turn.
fn wait_turn(gap: Duration) {
    static HISTORY: Mutex<VecDeque<Instant>> = Mutex::new(VecDeque::new());
    let mut history = HISTORY.lock().unwrap();
    let wait = delay(&history, Instant::now(), gap);
    if !wait.is_zero() {
        thread::sleep(wait);
    }
    let now = Instant::now();
    history.push_back(now);
    while history
        .front()
        .is_some_and(|&at| now.duration_since(at) > Duration::from_secs(60))
    {
        history.pop_front();
    }
}

/// Asks every enabled source for the next pages.
fn fetch(app: &Arc<App>, window: &AppWindow, pages: u32) {
    let generation = app.generation.load(Ordering::SeqCst);
    let (min_width, min_height) = panel::wanted_size(app);
    let (queries, wanted, amoled): (Vec<Query>, Option<Wanted>, bool) = {
        let mut state = app.discover.lock().unwrap();
        if state.loading || state.exhausted || !crate::visible() {
            return;
        }
        state.loading = true;
        window.global::<Ui>().set_searching(true);
        let amoled = state.amoled;
        let wanted = if amoled {
            Some(Wanted::Black)
        } else {
            Wanted::parse(&state.color)
        };
        let queries = (0..pages)
            .map(|_| {
                state.page += 1;
                Query {
                    text: state.text.trim().to_string(),
                    page: state.page,
                    // Phone wallpapers are narrower than the screen, so no size limit.
                    min_width: if amoled { 0 } else { min_width },
                    min_height: if amoled { 0 } else { min_height },
                    category: if amoled { "amoled" } else { CATEGORIES[state.category] }.into(),
                    color: state.color.clone(),
                }
            })
            .collect();
        (queries, wanted, amoled)
    };
    let shuffled = app.prefs.lock().unwrap().shuffle;
    // Zoomed in, the next pages are needed soon and only a few are asked for.
    let gap = if app.discover.lock().unwrap().level <= 1 {
        GAP_CLOSE
    } else {
        GAP_FAR
    };
    let (app, weak) = (app.clone(), window.as_weak());
    thread::spawn(move || {
        let all = app.sources();
        let (chosen, keys): (Vec<&Source>, _) = {
            let config = app.config.lock().unwrap();
            // Only sources that know the amoled tag can answer an amoled search.
            (
                all.iter()
                    .filter(|s| {
                        s.kind == seetun_core::source::MediaKind::Image
                            && config.is_enabled(s)
                            && (!amoled || s.has_category("amoled"))
                    })
                    .collect(),
                config.keys.clone(),
            )
        };
        let (chosen, keys, app_ref) = (&chosen, &keys, &app);
        // Pages are asked for at the same time.
        let search_all = |queries: &[Query]| -> (Vec<Wallpaper>, Vec<String>) {
            thread::scope(|scope| {
                let jobs: Vec<_> = queries
                    .iter()
                    .map(|query| {
                        scope.spawn(move || {
                            let (mut found, mut problems) = (Vec::new(), Vec::new());
                            for source in chosen {
                                let key = keys.get(&source.id).map(String::as_str);
                                let mut tries = 0;
                                loop {
                                    wait_turn(gap);
                                    match source.search(&app_ref.http, query, key) {
                                        Ok(mut results) => found.append(&mut results),
                                        // "Too many requests": wait and ask again.
                                        Err(error) if tries < 2 && format!("{error:#}").contains("429") => {
                                            tries += 1;
                                            thread::sleep(Duration::from_secs(4));
                                            continue;
                                        }
                                        Err(error) => problems.push(format!("{}: {error:#}", source.name)),
                                    }
                                    break;
                                }
                            }
                            (found, problems)
                        })
                    })
                    .collect();
                let (mut all, mut bad) = (Vec::new(), Vec::new());
                for job in jobs {
                    let (found, problems) = job.join().unwrap_or_default();
                    all.extend(found);
                    bad.extend(problems);
                }
                (all, bad)
            })
        };
        // Hands results to the interface. Only the last call ends the search.
        let deliver = |mut batch: Vec<Wallpaper>, mut problems: Vec<String>, last: bool, exhausted: bool| {
            if chosen.is_empty() && last {
                problems.push("Turn on at least one source in Settings".into());
            }
            let app = app.clone();
            let _ = weak.upgrade_in_event_loop(move |window| {
                if app.generation.load(Ordering::SeqCst) != generation {
                    return; // a newer search replaced this one
                }
                let fresh: Vec<String> = {
                    let mut state = app.discover.lock().unwrap();
                    if last {
                        window.global::<Ui>().set_searching(false);
                        state.loading = false;
                        state.exhausted = exhausted;
                    }
                    // Pages can overlap while new images are being uploaded.
                    batch.retain(|w| !state.results.iter().any(|r| r.source_id == w.source_id && r.id == w.id));
                    let keys = batch.iter().map(|w| w.preview_url.clone()).collect();
                    state.results.append(&mut batch);
                    keys
                };
                let empty = app.discover.lock().unwrap().results.is_empty();
                let problem = problems.join("  |  ");
                if empty && last {
                    let notice = if problem.is_empty() {
                        tr!("Nothing found. Try another word, color or resolution.")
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
        };

        let (mut raw, mut problems) = search_all(&queries);
        let Some(wanted) = wanted.filter(|_| problems.is_empty()) else {
            if shuffled {
                shuffle(&mut raw);
            }
            let exhausted = raw.is_empty();
            deliver(raw, problems, true, exhausted);
            return;
        };

        // A color or amoled search: only pictures that really have the color
        // stay, best first. More pages are asked for until there are enough,
        // and each group is shown as soon as it is ready.
        let (strict, loose) = if amoled {
            (wanted.thresholds().0, wanted.thresholds().0)
        } else {
            wanted.thresholds()
        };
        let mut exhausted = raw.is_empty();
        let (mut kept, mut spare, mut tries) = (0usize, Vec::new(), 0);
        loop {
            let (mut good, rest): (Vec<_>, Vec<_>) = by_color(&app, std::mem::take(&mut raw), wanted)
                .into_iter()
                .partition(|(_, share)| *share >= strict);
            spare.extend(rest.into_iter().filter(|(_, share)| *share >= loose));
            good.sort_by(|a, b| b.1.total_cmp(&a.1));
            kept += good.len();
            let more = kept < 12 && tries < 8 && !exhausted && problems.is_empty();
            if !good.is_empty() {
                deliver(good.into_iter().map(|(w, _)| w).collect(), Vec::new(), false, false);
            }
            if !more || app.generation.load(Ordering::SeqCst) != generation {
                break;
            }
            tries += 1;
            let next: Vec<Query> = {
                let mut state = app.discover.lock().unwrap();
                (0..2)
                    .map(|_| {
                        state.page += 1;
                        Query {
                            page: state.page,
                            ..queries[0].clone()
                        }
                    })
                    .collect()
            };
            let (more, bad) = search_all(&next);
            problems.extend(bad);
            exhausted = more.is_empty();
            raw = more;
        }
        // Too few matched well: the closest ones fill the gap.
        if kept < 12 && !spare.is_empty() {
            spare.sort_by(|a, b| b.1.total_cmp(&a.1));
            spare.truncate(12 - kept);
            deliver(spare.into_iter().map(|(w, _)| w).collect(), Vec::new(), false, false);
        }
        deliver(Vec::new(), problems, true, exhausted);
    });
}

/// How much of each picture has the color, for the pictures that could be read.
/// Pictures are checked several at a time.
fn by_color(app: &App, found: Vec<Wallpaper>, wanted: Wanted) -> Vec<(Wallpaper, f32)> {
    let size = found.len().div_ceil(pictures::WORKERS).max(1);
    let mut scored = Vec::new();
    thread::scope(|scope| {
        let jobs: Vec<_> = found
            .chunks(size)
            .map(|chunk| {
                scope.spawn(move || {
                    chunk
                        .iter()
                        .filter_map(|w| {
                            pictures::color_share(&app.http, &app.cache_dir, &w.preview_url, wanted)
                                .map(|share| (w.clone(), share))
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        for job in jobs {
            scored.extend(job.join().unwrap_or_default());
        }
    });
    scored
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
        let mut state = app.discover.lock().unwrap();
        let ratios: Vec<f32> = state.results.iter().map(shape).collect();
        let (width, height) = state.size;
        let count = state.results.len();
        let chosen = state.row * ROW + state.col;
        let mode = state.mode;
        let places = match mode {
            gallery::VERTICAL => gallery::vertical(&ratios, chosen, width, height),
            gallery::FEED | gallery::LIST => {
                let focus = state.focus.take();
                let flow = if mode == gallery::FEED {
                    gallery::feed(&ratios, state.columns, state.scroll, focus, width, height)
                } else {
                    gallery::list(count, state.scroll, focus, width, height)
                };
                state.scroll = flow.scroll;
                state.content = flow.content;
                state.top = flow.top;
                flow.places
            }
            _ => gallery::layout(&ratios, state.level, state.row, state.col, width, height),
        };
        let tiles: Vec<Tile> = state
            .results
            .iter()
            .zip(places)
            .enumerate()
            .map(|(i, (wallpaper, place))| {
                let picture = pictures::cached(&wallpaper.preview_url);
                let size = if wallpaper.width > 0 && wallpaper.height > 0 {
                    format!("{} \u{d7} {}", wallpaper.width, wallpaper.height)
                } else {
                    "Size unknown".to_string()
                };
                let meta = if wallpaper.author.is_empty() {
                    wallpaper.source_name.clone()
                } else {
                    format!("{} \u{b7} {}", wallpaper.source_name, wallpaper.author)
                };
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
                    selected: i == chosen && mode == gallery::STACK && state.level > 0,
                    title: size.into(),
                    meta: meta.into(),
                }
            })
            .collect();
        let in_row = count.saturating_sub(state.row * ROW).min(ROW);
        let moves = match mode {
            gallery::VERTICAL => (chosen > 0, chosen + 1 < count, false, false, chosen == 0),
            gallery::FEED | gallery::LIST => (false, false, false, false, state.scroll < 110.0),
            _ => (
                state.row > 0,
                state.row + 1 < gallery::rows(count),
                state.col > 0,
                state.col + 1 < in_row,
                state.row == 0,
            ),
        };
        let moves = (moves, state.level as i32, mode as i32, state.scroll);
        let selected = (mode < gallery::FEED)
            .then(|| state.results.get(chosen).map(|w| w.preview_url.clone()))
            .flatten();
        (tiles, moves, selected)
    };
    let (arrows, level, mode, scroll) = moves;
    ui.set_can_up(arrows.0);
    ui.set_can_down(arrows.1);
    ui.set_can_left(arrows.2);
    ui.set_can_right(arrows.3);
    ui.set_at_top(arrows.4);
    ui.set_level(level);
    ui.set_mode(mode);
    ui.set_scroll_y(scroll);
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

/// Asks for more results when the end of what is loaded is close to the view.
/// Zoomed out, more rows are in view, so more is asked for at once.
fn more_if_needed(app: &Arc<App>, window: &AppWindow) {
    let (near_end, pages) = {
        let state = app.discover.lock().unwrap();
        match state.mode {
            gallery::STACK => {
                let visible = gallery::visible_rows(state.level);
                (
                    state.row + visible + 2 >= gallery::rows(state.results.len()),
                    state.level.max(1) as u32,
                )
            }
            gallery::VERTICAL => (state.row + 3 >= gallery::rows(state.results.len()), 2),
            // Feed and list: less than three screens left to scroll.
            _ => (state.scroll + 3.0 * state.size.1 >= state.content, 2),
        }
    };
    if near_end {
        fetch(app, window, pages);
    }
}

/// Scrolls the feed or the list.
fn scroll_by(app: &Arc<App>, window: &AppWindow, by: f32) {
    {
        let mut state = app.discover.lock().unwrap();
        state.scroll = (state.scroll + by).max(0.0);
    }
    render(app, window);
    more_if_needed(app, window);
}

/// Moves the selection, asking for more results when the end gets close.
fn go_to(app: &Arc<App>, window: &AppWindow, row: usize, col: usize) {
    {
        let mut state = app.discover.lock().unwrap();
        let (row, col) = gallery::clamp(row, col, state.results.len());
        state.row = row;
        state.col = col;
    }
    render(app, window);
    more_if_needed(app, window);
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
    say(window, tr!("Downloading..."));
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
        // On the Live Wallpapers screen the bar at the top is its search too.
        if window.global::<Ui>().get_view() == 4 {
            return crate::livecatalog::search(app, window, text);
        }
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
        let mode = app.discover.lock().unwrap().mode;
        match mode {
            gallery::FEED | gallery::LIST => {
                let by = if mode == gallery::FEED {
                    280.0
                } else {
                    gallery::LIST_ROW * 2.0
                };
                scroll_by(app, window, rows as f32 * by);
            }
            gallery::VERTICAL => {
                // One line of wallpapers: next and previous, whichever way it is asked.
                let (row, col) = {
                    let state = app.discover.lock().unwrap();
                    let at = (state.row * ROW + state.col).saturating_add_signed((rows + cols) as isize);
                    (at / ROW, at % ROW)
                };
                go_to(app, window, row, col);
            }
            _ => {
                let (row, col) = {
                    let state = app.discover.lock().unwrap();
                    (
                        state.row.saturating_add_signed(rows as isize),
                        state.col.saturating_add_signed(cols as isize),
                    )
                };
                go_to(app, window, row, col);
            }
        }
    });

    on!(on_scroll_by, |app, window, by| {
        scroll_by(app, window, by);
    });

    on!(on_zoom, |app, window, by| {
        {
            let mut state = app.discover.lock().unwrap();
            match state.mode {
                // Zooming out puts more columns side by side.
                gallery::FEED => {
                    state.columns = state
                        .columns
                        .saturating_add_signed(by as isize)
                        .clamp(1, gallery::MAX_COLUMNS);
                }
                gallery::STACK => {
                    state.level = state.level.saturating_add_signed(by as isize).min(gallery::MAX_LEVEL);
                }
                _ => {}
            }
        }
        render(app, window);
        more_if_needed(app, window);
    });

    on!(on_set_mode, |app, window, mode| {
        let mode = (mode as usize).min(gallery::MODES - 1);
        {
            let mut state = app.discover.lock().unwrap();
            let before = state.mode;
            if before == mode {
                return;
            }
            let scrolls = |m: usize| m >= gallery::FEED;
            if scrolls(before) && !scrolls(mode) {
                // Back to a view with a selection: the wallpaper at the top.
                let top = state.top.min(state.results.len().saturating_sub(1));
                state.row = top / ROW;
                state.col = top % ROW;
            }
            if scrolls(mode) {
                // Scroll to the selected wallpaper.
                state.focus = Some(state.row * ROW + state.col);
            }
            if mode == gallery::STACK && state.level == 0 {
                state.level = 1;
            }
            state.mode = mode;
        }
        app.remember(window, |prefs| prefs.view = mode);
        render(app, window);
        more_if_needed(app, window);
    });

    // A click selects; a click on the selected one shows it large.
    on!(on_pick_tile, |app, window, index| {
        let index = index as usize;
        let (row, col) = (index / ROW, index % ROW);
        let preview = {
            let mut state = app.discover.lock().unwrap();
            match state.mode {
                gallery::STACK => {
                    if (state.row, state.col) == (row, col) {
                        state.level = 0;
                    } else if state.level > 1 {
                        state.level = 1;
                    }
                    false
                }
                gallery::VERTICAL => (state.row, state.col) == (row, col),
                // Nothing to select here: a click opens the picture.
                _ => true,
            }
        };
        if preview {
            if let Some(wallpaper) = result(app, index as i32) {
                panel::preview(
                    app,
                    window,
                    &wallpaper.preview_url,
                    &wallpaper.image_url,
                    Some(wallpaper.clone()),
                );
            }
        } else {
            go_to(app, window, row, col);
        }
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

    on!(on_send_to_cardomen, |app, window, index| {
        if let Some(wallpaper) = result(app, index) {
            let (title, link) = (wallpaper.author.clone(), wallpaper.page_url.clone());
            download(app, window, wallpaper, move |_, window, path| match crate::inbox::give(
                "cardomen", &path, &title, &link,
            ) {
                Ok(()) => say(window, tr!("Sent to Cardomen: it falls onto the canvas in view")),
                Err(error) => say(window, tr!("Could not send it to Cardomen: {}", format!("{error:#}"))),
            });
        }
    });

    on!(on_download_tile, |app, window, index| {
        if let Some(wallpaper) = result(app, index) {
            download(app, window, wallpaper, |_, window, path| {
                say(window, tr!("Saved: {}", path.display()));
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

#[cfg(test)]
mod pacing_tests {
    use super::*;

    #[test]
    fn requests_keep_their_gap_and_stay_under_the_minute_limit() {
        let start = Instant::now();
        let mut history = VecDeque::new();
        // Nothing asked yet: no wait.
        assert_eq!(delay(&history, start, GAP_FAR), Duration::ZERO);
        history.push_back(start);
        // Zoomed in the gap is short, zoomed out it is long.
        assert_eq!(delay(&history, start, GAP_CLOSE), GAP_CLOSE);
        assert_eq!(delay(&history, start, GAP_FAR), GAP_FAR);
        assert_eq!(delay(&history, start + GAP_CLOSE, GAP_CLOSE), Duration::ZERO);
        // A full minute of fast requests makes the next one wait for the oldest to expire.
        let mut busy: VecDeque<Instant> = (0..PER_MINUTE as u64)
            .map(|n| start + Duration::from_millis(500 * n))
            .collect();
        let now = start + Duration::from_millis(500 * PER_MINUTE as u64);
        assert_eq!(
            delay(&busy, now, GAP_CLOSE),
            Duration::from_secs(60) - Duration::from_millis(500 * PER_MINUTE as u64)
        );
        busy.pop_front();
        assert_eq!(delay(&busy, now, GAP_CLOSE), Duration::ZERO);
    }
}
