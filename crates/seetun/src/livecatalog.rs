//! The Live Wallpapers screen: search video providers, download, apply.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use std::thread;

use seetun_core::local::DOWNLOADS;
use seetun_core::source::MediaKind;
use seetun_core::{library, Config, Query, Source, Wallpaper};
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::{display, pictures, say, App, AppWindow, Choice, LiveCard, Ui};

/// Smallest height wanted, in the order of the size buttons. 4K comes first so it is the default.
const SIZES: [(&str, u32); 4] = [("4K", 2160), ("1080p+", 1080), ("720p+", 720), ("Any size", 0)];
const CARD_WIDTH: f32 = 280.0;
/// Cards are pictures like Discover's, in the shape of a wide screen.
const CARD_RATIO: f32 = 0.5625;
const GAP: f32 = 12.0;

#[derive(Default)]
pub struct State {
    text: String,
    page: u32,
    results: Vec<Wallpaper>,
    /// 0 is every provider; n is the n-th video provider.
    provider: usize,
    size: usize,
    loading: bool,
    exhausted: bool,
    width: f32,
    /// Items being downloaded, as "source:id".
    busy: HashSet<String>,
    /// Grows with every new search, so that late answers are ignored.
    generation: u64,
    notice: String,
    /// Saved items, shown by the Favorites button.
    favorites: Vec<Wallpaper>,
    favorites_loaded: bool,
    show_favorites: bool,
}

fn favorites_path(app: &App) -> std::path::PathBuf {
    app.config_path.with_file_name("live-favorites.json")
}

fn load_favorites(app: &App) {
    let mut state = app.catalog.lock().unwrap();
    if state.favorites_loaded {
        return;
    }
    state.favorites_loaded = true;
    if let Ok(text) = std::fs::read_to_string(favorites_path(app)) {
        state.favorites = serde_json::from_str(&text).unwrap_or_default();
    }
}

fn save_favorites(app: &App) {
    let text = serde_json::to_string_pretty(&app.catalog.lock().unwrap().favorites).unwrap_or_default();
    let _ = std::fs::write(favorites_path(app), text);
}

fn key(w: &Wallpaper) -> String {
    format!("{}:{}", w.source_id, w.id)
}

/// The video providers that are switched on, or only the chosen one.
pub fn chosen_sources<'a>(sources: &'a [Source], config: &Config, provider: usize) -> Vec<&'a Source> {
    let all: Vec<&Source> = sources
        .iter()
        .filter(|s| s.kind == MediaKind::Video && config.is_enabled(s))
        .collect();
    match provider {
        0 => all,
        n => all.get(n - 1).copied().into_iter().collect(),
    }
}

fn mmss(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// One line under a card: size of the picture, length, file size and author.
pub fn tile_caption(w: &Wallpaper) -> String {
    let mut parts = Vec::new();
    if w.width > 0 && w.height > 0 {
        parts.push(format!("{}x{}", w.width, w.height));
    }
    if w.duration_secs > 0 {
        parts.push(mmss(w.duration_secs));
    }
    if w.size_bytes > 0 {
        parts.push(format!("{} MB", w.size_bytes / 1_000_000));
    }
    if !w.author.is_empty() {
        parts.push(w.author.clone());
    }
    parts.push(w.source_name.clone());
    parts.join("  ·  ")
}

/// True when the video is already in the downloads folder of My Live.
pub fn is_downloaded(folder: &Path, w: &Wallpaper) -> bool {
    let stem = library::file_stem(w);
    ["mp4", "webm"]
        .iter()
        .any(|e| folder.join(format!("{stem}.{e}")).exists())
}

fn downloads(app: &App) -> Option<std::path::PathBuf> {
    app.config.lock().unwrap().live_dir().ok().map(|d| d.join(DOWNLOADS))
}

fn render(app: &App, window: &AppWindow) {
    let ui = window.global::<Ui>();
    let folder = downloads(app);
    let state = app.catalog.lock().unwrap();
    let width = state.width.max(300.0);
    let columns = (((width + GAP) / (CARD_WIDTH + GAP)).floor() as usize).max(1);
    let card_w = (width - GAP * (columns as f32 - 1.0)) / columns as f32;
    let card_h = (card_w * CARD_RATIO).round();
    let cards: Vec<LiveCard> = state
        .results
        .iter()
        .enumerate()
        .map(|(i, w)| LiveCard {
            picture: pictures::cached(&w.preview_url).map(|p| p.image).unwrap_or_default(),
            x: (i % columns) as f32 * (card_w + GAP),
            y: (i / columns) as f32 * (card_h + GAP),
            w: card_w,
            h: card_h,
            title: if w.id.is_empty() {
                w.source_name.clone()
            } else {
                w.id.clone()
            }
            .into(),
            caption: tile_caption(w).into(),
            downloaded: folder.as_deref().is_some_and(|f| is_downloaded(f, w)),
            busy: state.busy.contains(&key(w)),
            page: w.page_url.clone().into(),
            favorite: state.favorites.iter().any(|f| key(f) == key(w)),
        })
        .collect();
    let rows = state.results.len().div_ceil(columns);
    ui.set_catalog_height((rows as f32 * (card_h + GAP)).max(0.0));
    ui.set_catalog_cards(ModelRc::new(VecModel::from(cards)));
    ui.set_catalog_notice(state.notice.clone().into());
    ui.set_catalog_loading(state.loading);
    ui.set_catalog_favorites_on(state.show_favorites);

    let config = app.config.lock().unwrap();
    let all = app.sources();
    let videos: Vec<&Source> = all
        .iter()
        .filter(|s| s.kind == MediaKind::Video && config.is_enabled(s))
        .collect();
    let mut providers = vec![Choice {
        label: tr!("All").into(),
        note: Default::default(),
        selected: state.provider == 0,
    }];
    providers.extend(videos.iter().enumerate().map(|(i, s)| Choice {
        label: s.name.clone().into(),
        note: Default::default(),
        selected: state.provider == i + 1,
    }));
    ui.set_catalog_providers(ModelRc::new(VecModel::from(providers)));
    let sizes: Vec<Choice> = SIZES
        .iter()
        .enumerate()
        .map(|(i, (label, _))| Choice {
            label: (*label).into(),
            note: Default::default(),
            selected: state.size == i,
        })
        .collect();
    ui.set_catalog_sizes(ModelRc::new(VecModel::from(sizes)));
}

/// Asks the chosen providers for the next page.
fn fetch(app: &Arc<App>, window: &AppWindow, fresh: bool) {
    let (query, min_height, generation) = {
        let mut state = app.catalog.lock().unwrap();
        if fresh {
            state.show_favorites = false;
            state.results.clear();
            state.page = 0;
            state.exhausted = false;
            state.loading = false;
            state.generation += 1;
            state.notice.clear();
        }
        if state.show_favorites || state.loading || state.exhausted || !crate::visible() {
            return;
        }
        state.loading = true;
        state.page += 1;
        (
            Query {
                text: state.text.trim().to_string(),
                page: state.page,
                ..Query::default()
            },
            SIZES[state.size].1,
            state.generation,
        )
    };
    render(app, window);
    let (app, weak) = (app.clone(), window.as_weak());
    thread::spawn(move || {
        let (sources, keys) = {
            let config = app.config.lock().unwrap();
            let provider = app.catalog.lock().unwrap().provider;
            let chosen: Vec<Source> = chosen_sources(&app.sources(), &config, provider)
                .into_iter()
                .cloned()
                .collect();
            (chosen, config.keys.clone())
        };
        let (mut found, mut problems) = (Vec::new(), Vec::new());
        for source in &sources {
            match source.search(&app.http, &query, keys.get(&source.id).map(String::as_str)) {
                Ok(mut results) => found.append(&mut results),
                Err(error) => problems.push(format!("{}: {error:#}", source.name)),
            }
        }
        if sources.is_empty() {
            problems.push("Turn on a video provider in Settings".into());
        }
        found.retain(|w| min_height == 0 || w.height == 0 || w.height >= min_height);
        let exhausted = found.is_empty();
        let posters: Vec<String> = found.iter().map(|w| w.preview_url.clone()).collect();
        let _ = weak.upgrade_in_event_loop(move |window| {
            let again = app.clone();
            {
                let mut state = app.catalog.lock().unwrap();
                if state.generation != generation {
                    return;
                }
                state.loading = false;
                state.exhausted = exhausted;
                let seen: Vec<String> = state.results.iter().map(key).collect();
                found.retain(|w| !seen.contains(&key(w)));
                state.results.append(&mut found);
                state.notice = if state.results.is_empty() {
                    if problems.is_empty() {
                        "Nothing found. Try another word.".into()
                    } else {
                        problems.join("  |  ")
                    }
                } else {
                    problems.join("  |  ")
                };
            }
            render(&app, &window);
            let missing: Vec<String> = posters.into_iter().filter(|k| pictures::cached(k).is_none()).collect();
            pictures::load(
                app.http.clone(),
                app.cache_dir.clone(),
                window.as_weak(),
                missing,
                move || true,
                move |window, _| render(&again, window),
            );
        });
    });
}

/// Shows the saved items instead of a search.
fn show_favorites(app: &Arc<App>, window: &AppWindow) {
    load_favorites(app);
    let posters: Vec<String> = {
        let mut state = app.catalog.lock().unwrap();
        state.generation += 1;
        state.show_favorites = true;
        state.loading = false;
        state.results = state.favorites.clone();
        state.notice = if state.results.is_empty() {
            "No favorites yet. Use the star on a card to keep one here.".into()
        } else {
            String::new()
        };
        state.results.iter().map(|w| w.preview_url.clone()).collect()
    };
    window.global::<Ui>().set_query_shown("".into());
    render(app, window);
    let again = app.clone();
    let missing: Vec<String> = posters.into_iter().filter(|k| pictures::cached(k).is_none()).collect();
    pictures::load(
        app.http.clone(),
        app.cache_dir.clone(),
        window.as_weak(),
        missing,
        move || true,
        move |window, _| render(&again, window),
    );
}

fn download(app: &Arc<App>, window: &AppWindow, index: i32, then_apply: bool) {
    let Some(item) = usize::try_from(index)
        .ok()
        .and_then(|i| app.catalog.lock().unwrap().results.get(i).cloned())
    else {
        return;
    };
    let Some(folder) = downloads(app) else { return };
    if !app.catalog.lock().unwrap().busy.insert(key(&item)) {
        return;
    }
    say(window, tr!("Downloading {} ...", item.id));
    render(app, window);
    let (app, weak) = (app.clone(), window.as_weak());
    thread::spawn(move || {
        let result = std::fs::create_dir_all(&folder)
            .map_err(Into::into)
            .and_then(|()| library::download_video(&app.http, &item, &folder));
        let _ = weak.upgrade_in_event_loop(move |window| {
            app.catalog.lock().unwrap().busy.remove(&key(&item));
            match result {
                Ok(path) => {
                    say(
                        &window,
                        tr!(
                            "Saved to your library: {}",
                            path.file_name().and_then(|n| n.to_str()).unwrap_or_default()
                        ),
                    );
                    if then_apply {
                        display::apply_live(&app, &window, &path);
                    }
                }
                Err(error) => say(&window, format!("{error:#}")),
            }
            render(&app, &window);
        });
    });
}

/// The search that a category button sends. Sources answer one word best.
pub fn category_query(name: &str) -> &'static str {
    match name {
        "Anime" => "anime",
        "Gaming" => "video_game",
        "Minimalist" => "minimalist",
        "Nature" => "nature",
        "Space" => "space",
        "Cyberpunk" => "cyberpunk",
        "Abstract" => "abstract",
        "Pixel Art" => "pixel_art",
        _ => "",
    }
}

/// Searches the catalog; the search bar at the top shows the words.
pub(crate) fn search(app: &Arc<App>, window: &AppWindow, text: String) {
    let ui = window.global::<Ui>();
    ui.set_query_shown(text.clone().into());
    // Words typed or picked by hand are no longer the category.
    if category_query(&ui.get_category_picked()) != text {
        ui.set_category_picked("".into());
    }
    app.catalog.lock().unwrap().text = text;
    fetch(app, window, true);
}

pub(crate) fn open(app: &Arc<App>, window: &AppWindow) {
    load_favorites(app);
    // Landscape loops are the best wallpapers, so the first page is "scenery".
    if app.catalog.lock().unwrap().text.is_empty() {
        app.catalog.lock().unwrap().text = "scenery".into();
    }
    let shown = app.catalog.lock().unwrap().text.clone();
    window.global::<Ui>().set_query_shown(shown.into());
    render(app, window);
    if app.catalog.lock().unwrap().results.is_empty() {
        fetch(app, window, true);
    }
}

/// Videos bigger than this are not fetched just to be looked at.
const PREVIEW_LIMIT: u64 = 120_000_000;
/// How many previewed files are kept in the cache.
const PREVIEW_KEEP: usize = 6;

/// Keeps the newest files of the preview cache and removes the rest.
pub fn prune_previews(folder: &Path, keep: usize) {
    let mut files: Vec<(std::time::SystemTime, std::path::PathBuf)> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_file())
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    // A video and its credit file count as one.
    let mut seen = 0;
    for (_, path) in files {
        if path.extension().is_some_and(|e| e == "txt") {
            continue;
        }
        seen += 1;
        if seen > keep {
            let _ = std::fs::remove_file(path.with_extension("credit.txt"));
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Plays the item in the preview window: from My Live when it is there, else from the cache.
fn preview(app: &Arc<App>, window: &AppWindow, index: i32) {
    let Some(item) = usize::try_from(index)
        .ok()
        .and_then(|i| app.catalog.lock().unwrap().results.get(i).cloned())
    else {
        return;
    };
    if item.size_bytes > PREVIEW_LIMIT {
        return say(window, tr!("This video is too big to preview; download it instead"));
    }
    let stem = library::file_stem(&item);
    if let Some(folder) = downloads(app) {
        for ext in ["mp4", "webm"] {
            let file = folder.join(format!("{stem}.{ext}"));
            if file.exists() {
                return display::preview_file(window, &file);
            }
        }
    }
    if !app.catalog.lock().unwrap().busy.insert(key(&item)) {
        return;
    }
    say(window, tr!("Loading the preview..."));
    render(app, window);
    let (app, weak) = (app.clone(), window.as_weak());
    thread::spawn(move || {
        let folder = app.cache_dir.join("live-preview");
        let result = std::fs::create_dir_all(&folder)
            .map_err(Into::into)
            .and_then(|()| library::download_video(&app.http, &item, &folder));
        let _ = weak.upgrade_in_event_loop(move |window| {
            app.catalog.lock().unwrap().busy.remove(&key(&item));
            match result {
                Ok(path) => {
                    display::preview_file(&window, &path);
                    prune_previews(&folder, PREVIEW_KEEP);
                }
                Err(error) => say(&window, format!("{error:#}")),
            }
            render(&app, &window);
        });
    });
}

pub(crate) fn connect(window: &AppWindow, app: &Arc<App>) {
    let ui = window.global::<Ui>();
    macro_rules! on {
        ($setter:ident, |$app:ident, $window:ident $(, $arg:ident)*| $body:block) => {{
            let (app, weak) = (app.clone(), window.as_weak());
            ui.$setter(move |$($arg),*| {
                let ($app, $window) = (&app, &weak.unwrap());
                $body
            });
        }};
    }
    on!(on_catalog_search, |app, window, text| {
        search(app, window, text.to_string());
    });
    on!(on_catalog_category, |app, window, name| {
        window.global::<Ui>().set_category_picked(name.clone());
        search(app, window, category_query(&name).to_string());
    });
    // The credit: who made it, under which license, and the page it came from.
    on!(on_catalog_credit, |app, window, index| {
        let Some(item) = usize::try_from(index)
            .ok()
            .and_then(|i| app.catalog.lock().unwrap().results.get(i).cloned())
        else {
            return;
        };
        let author = if item.author.is_empty() {
            "author not stated"
        } else {
            item.author.as_str()
        };
        say(window, format!("{} · {} · {}", item.source_name, author, item.license));
        if item.page_url.starts_with("https://") {
            let _ = open::that_detached(&item.page_url);
        }
    });
    on!(on_catalog_show_favorites, |app, window| {
        show_favorites(app, window);
    });
    on!(on_catalog_favorite, |app, window, index| {
        load_favorites(app);
        let Some(item) = usize::try_from(index)
            .ok()
            .and_then(|i| app.catalog.lock().unwrap().results.get(i).cloned())
        else {
            return;
        };
        {
            let mut state = app.catalog.lock().unwrap();
            if let Some(at) = state.favorites.iter().position(|f| key(f) == key(&item)) {
                state.favorites.remove(at);
                if state.show_favorites {
                    state.results.retain(|w| key(w) != key(&item));
                }
            } else {
                state.favorites.push(item);
            }
        }
        save_favorites(app);
        render(app, window);
    });
    on!(on_catalog_preview, |app, window, index| {
        preview(app, window, index);
    });
    on!(on_catalog_more, |app, window| {
        fetch(app, window, false);
    });
    on!(on_catalog_width, |app, window, width| {
        app.catalog.lock().unwrap().width = width;
        render(app, window);
    });
    on!(on_catalog_download, |app, window, index| {
        download(app, window, index, false);
    });
    on!(on_catalog_apply, |app, window, index| {
        download(app, window, index, true);
    });
    on!(on_catalog_pick_provider, |app, window, index| {
        app.catalog.lock().unwrap().provider = index as usize;
        fetch(app, window, true);
    });
    on!(on_catalog_pick_size, |app, window, index| {
        app.catalog.lock().unwrap().size = (index as usize).min(SIZES.len() - 1);
        fetch(app, window, true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(id: &str) -> Wallpaper {
        Wallpaper {
            id: id.into(),
            source_id: "motionbgs".into(),
            source_name: "NASA".into(),
            width: 1920,
            height: 1080,
            duration_secs: 75,
            size_bytes: 42_000_000,
            author: "NASA".into(),
            kind: MediaKind::Video,
            ..Wallpaper::default()
        }
    }

    #[test]
    fn tile_text_includes_resolution_size_and_author() {
        let text = tile_caption(&video("a"));
        assert!(
            text.contains("1920x1080") && text.contains("1:15") && text.contains("42 MB") && text.contains("NASA"),
            "{text}"
        );
    }

    #[test]
    fn old_previews_are_pruned_but_the_newest_stay() {
        let folder = std::env::temp_dir().join(format!("seetun-prune-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for i in 0..4 {
            std::fs::write(folder.join(format!("v{i}.mp4")), b"x").unwrap();
            std::fs::write(folder.join(format!("v{i}.credit.txt")), b"c").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        prune_previews(&folder, 2);
        let mut left: Vec<String> = std::fs::read_dir(&folder)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left, ["v2.credit.txt", "v2.mp4", "v3.credit.txt", "v3.mp4"]);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn favorites_survive_being_written_and_read() {
        let list = vec![video("a"), video("b")];
        let text = serde_json::to_string(&list).unwrap();
        let back: Vec<Wallpaper> = serde_json::from_str(&text).unwrap();
        assert_eq!(back, list);
        // A file from a later version with fewer fields still loads.
        let partial: Vec<Wallpaper> = serde_json::from_str(r#"[{"id":"x","source_id":"s"}]"#).unwrap();
        assert_eq!(partial[0].id, "x");
    }

    #[test]
    fn already_downloaded_items_are_detected() {
        let folder = std::env::temp_dir().join(format!("seetun-catalog-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let item = video("clip1");
        assert!(!is_downloaded(&folder, &item));
        std::fs::write(folder.join(format!("{}.mp4", library::file_stem(&item))), b"x").unwrap();
        assert!(is_downloaded(&folder, &item));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn query_uses_only_enabled_video_sources() {
        let config = Config::default();
        let (sources, _) = seetun_core::source::load_all(Path::new("this-folder-does-not-exist"));
        let chosen = chosen_sources(&sources, &config, 0);
        assert!(!chosen.is_empty());
        assert!(chosen.iter().all(|s| s.kind == MediaKind::Video));
        assert!(chosen.iter().any(|s| s.id == "motionbgs"));
    }
}
