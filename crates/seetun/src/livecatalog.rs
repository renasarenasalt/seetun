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

/// Smallest height wanted, in the order of the size buttons.
const SIZES: [(&str, u32); 4] = [("Any size", 0), ("720p+", 720), ("1080p+", 1080), ("4K", 2160)];
const CARD_WIDTH: f32 = 280.0;
const CARD_HEIGHT: f32 = 230.0;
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
    ["mp4", "webm"].iter().any(|e| folder.join(format!("{stem}.{e}")).exists())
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
    let cards: Vec<LiveCard> = state
        .results
        .iter()
        .enumerate()
        .map(|(i, w)| LiveCard {
            picture: pictures::cached(&w.preview_url).map(|p| p.image).unwrap_or_default(),
            x: (i % columns) as f32 * (card_w + GAP),
            y: (i / columns) as f32 * (CARD_HEIGHT + GAP),
            w: card_w,
            h: CARD_HEIGHT,
            title: if w.id.is_empty() { w.source_name.clone() } else { w.id.clone() }.into(),
            caption: tile_caption(w).into(),
            downloaded: folder.as_deref().is_some_and(|f| is_downloaded(f, w)),
            busy: state.busy.contains(&key(w)),
        })
        .collect();
    let rows = state.results.len().div_ceil(columns);
    ui.set_catalog_height((rows as f32 * (CARD_HEIGHT + GAP)).max(0.0));
    ui.set_catalog_cards(ModelRc::new(VecModel::from(cards)));
    ui.set_catalog_notice(state.notice.clone().into());
    ui.set_catalog_loading(state.loading);

    let config = app.config.lock().unwrap();
    let videos: Vec<&Source> = app
        .sources
        .iter()
        .filter(|s| s.kind == MediaKind::Video && config.is_enabled(s))
        .collect();
    let mut providers = vec![Choice { label: "All".into(), note: Default::default(), selected: state.provider == 0 }];
    providers.extend(videos.iter().enumerate().map(|(i, s)| Choice {
        label: s.name.clone().into(),
        note: Default::default(),
        selected: state.provider == i + 1,
    }));
    ui.set_catalog_providers(ModelRc::new(VecModel::from(providers)));
    let sizes: Vec<Choice> = SIZES
        .iter()
        .enumerate()
        .map(|(i, (label, _))| Choice { label: (*label).into(), note: Default::default(), selected: state.size == i })
        .collect();
    ui.set_catalog_sizes(ModelRc::new(VecModel::from(sizes)));
}

/// Asks the chosen providers for the next page.
fn fetch(app: &Arc<App>, window: &AppWindow, fresh: bool) {
    let (query, min_height, generation) = {
        let mut state = app.catalog.lock().unwrap();
        if fresh {
            state.results.clear();
            state.page = 0;
            state.exhausted = false;
            state.loading = false;
            state.generation += 1;
            state.notice.clear();
        }
        if state.loading || state.exhausted || !crate::visible() {
            return;
        }
        state.loading = true;
        state.page += 1;
        (
            Query { text: state.text.trim().to_string(), page: state.page, ..Query::default() },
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
            let chosen: Vec<Source> = chosen_sources(&app.sources, &config, provider).into_iter().cloned().collect();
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
                    if problems.is_empty() { "Nothing found. Try another word.".into() } else { problems.join("  |  ") }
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

fn download(app: &Arc<App>, window: &AppWindow, index: i32, then_apply: bool) {
    let Some(item) = usize::try_from(index).ok().and_then(|i| app.catalog.lock().unwrap().results.get(i).cloned()) else {
        return;
    };
    let Some(folder) = downloads(app) else { return };
    if !app.catalog.lock().unwrap().busy.insert(key(&item)) {
        return;
    }
    say(window, format!("Downloading {} ...", item.id));
    render(app, window);
    let (app, weak) = (app.clone(), window.as_weak());
    thread::spawn(move || {
        let result = std::fs::create_dir_all(&folder).map_err(Into::into).and_then(|()| library::download_video(&app.http, &item, &folder));
        let _ = weak.upgrade_in_event_loop(move |window| {
            app.catalog.lock().unwrap().busy.remove(&key(&item));
            match result {
                Ok(path) => {
                    say(&window, format!("Saved to My Live: {}", path.file_name().and_then(|n| n.to_str()).unwrap_or_default()));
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

pub(crate) fn open(app: &Arc<App>, window: &AppWindow) {
    render(app, window);
    if app.catalog.lock().unwrap().results.is_empty() {
        fetch(app, window, true);
    }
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
        app.catalog.lock().unwrap().text = text.to_string();
        fetch(app, window, true);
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
            source_id: "nasa-video".into(),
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
        assert!(text.contains("1920x1080") && text.contains("1:15") && text.contains("42 MB") && text.contains("NASA"), "{text}");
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
        assert!(chosen.iter().any(|s| s.id == "nasa-video"));
        // Pixabay is off until the user turns it on.
        assert!(!chosen.iter().any(|s| s.id == "pixabay-video"));
    }
}
