//! Header, sidebar, settings, preview and credit card.

use std::path::Path;
use std::sync::Arc;
use std::thread;

use seetun_core::{library, local, Wallpaper};
use slint::{Color, ComponentHandle, Image, ModelRc, SharedString, VecModel};

use crate::{
    discover, pictures, platform, say, settings, shelf, update, App, AppWindow, Choice, Credit, Entry, SourceRow,
    Swatch, Ui,
};

#[derive(Default)]
pub struct State {
    /// Color wheel position and brightness.
    hue: f32,
    saturation: f32,
    lightness: f32,
    /// Color in use when the wheel was opened.
    before: String,
    /// What the preview shows, to ignore images that arrive late.
    preview: String,
    /// Release waiting to be installed.
    update: Option<String>,
    /// The wallpaper that was there before the last one Seetun set, for Undo.
    undo: Option<std::path::PathBuf>,
}

const RESOLUTIONS: [(&str, u32, u32); 3] = [("1080p", 1920, 1080), ("Ultrawide", 3440, 1440), ("4K", 3840, 2160)];
const MAX_COLORS: usize = 8;
const LOGOS: [&str; 4] = [
    "M12 2l10 10-10 10L2 12zM12 7l5 5-5 5-5-5z",
    "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM15.5 8.5C15 7.4 13.7 7 12 7c-2 0-3.3 1-3.3 2.4 0 3.4 6.8 1.7 6.8 5.1 0 1.5-1.4 2.5-3.5 2.5-1.8 0-3.1-.6-3.6-1.8",
    "M3 4h18v13H3zM3 14l5-4 5 5 3-3 5 4M9 21h6",
    "M20 14.5A8.5 8.5 0 1 1 9.5 4a7 7 0 0 0 10.5 10.5zM17 2l.9 2.1L20 5l-2.1.9L17 8l-.9-2.1L14 5l2.1-.9z",
];

/// The smallest image size to search for.
pub(crate) fn wanted_size(app: &App) -> (u32, u32) {
    let prefs = app.prefs.lock().unwrap();
    match prefs.resolution.checked_sub(1).and_then(|i| RESOLUTIONS.get(i)) {
        Some(&(_, width, height)) => (width, height),
        None => app
            .monitors
            .get(prefs.display.saturating_sub(1))
            .or(app.monitors.first())
            .map_or((1920, 1080), |m| (m.width, m.height)),
    }
}

pub(crate) fn show_resolutions(app: &App, window: &AppWindow) {
    let (auto, auto_note) = {
        let display = app.prefs.lock().unwrap().display;
        let (width, height) = app
            .monitors
            .get(display.saturating_sub(1))
            .or(app.monitors.first())
            .map_or((1920, 1080), |m| (m.width, m.height));
        (format!("Auto ({height}p)"), format!("{width} × {height}"))
    };
    let chosen = app.prefs.lock().unwrap().resolution;
    let labels: Vec<String> = std::iter::once(auto)
        .chain(RESOLUTIONS.iter().map(|r| r.0.to_string()))
        .collect();
    let ui = window.global::<Ui>();
    ui.set_resolution_label(labels[chosen.min(labels.len() - 1)].as_str().into());
    let choices: Vec<Choice> = labels
        .iter()
        .enumerate()
        .map(|(i, label)| Choice {
            label: label.as_str().into(),
            note: match i.checked_sub(1).and_then(|k| RESOLUTIONS.get(k)) {
                Some(&(_, width, height)) => format!("{width} × {height}").into(),
                None => auto_note.as_str().into(),
            },
            selected: i == chosen,
        })
        .collect();
    ui.set_resolutions(ModelRc::new(VecModel::from(choices)));
}

pub(crate) fn show_display(app: &App, window: &AppWindow) {
    let display = app.prefs.lock().unwrap().display.min(app.monitors.len());
    let label = if app.monitors.is_empty() {
        tr!("All displays")
    } else if display == 0 {
        tr!("All {} displays", app.monitors.len())
    } else {
        let m = &app.monitors[display - 1];
        tr!("Display {}: {} × {}", display, m.width, m.height)
    };
    window.global::<Ui>().set_display_label(label.into());
}

fn show_swatches(app: &App, window: &AppWindow) {
    let color = app.discover.lock().unwrap().color.clone();
    let wheel = window.global::<Ui>().get_wheel_open();
    let swatch = |label: &str, fill: Color, selected: bool, removable: bool| Swatch {
        label: label.into(),
        fill,
        selected,
        removable,
    };
    let mut list = vec![
        swatch("Color wheel", Color::default(), wheel || color.is_empty(), false),
        swatch("Black", Color::from_rgb_u8(0, 0, 0), color == "#000000", false),
        swatch("White", Color::from_rgb_u8(255, 255, 255), color == "#ffffff", false),
    ];
    for pinned in &app.prefs.lock().unwrap().colors {
        let dot = settings::color(&pinned.dot).unwrap_or_default();
        list.push(swatch(&pinned.search, dot, color == pinned.search, true));
    }
    window.global::<Ui>().set_swatches(ModelRc::new(VecModel::from(list)));
}

fn hsl(hue: f32, saturation: f32, lightness: f32) -> [u8; 3] {
    let a = saturation * lightness.min(1.0 - lightness);
    [0.0, 8.0, 4.0].map(|n: f32| {
        let k = (n + hue / 30.0) % 12.0;
        ((lightness - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0).round() as u8
    })
}

/// Shows the wheel's current color and returns it as "#rrggbb".
fn show_wheel(app: &App, window: &AppWindow) -> String {
    let (hue, saturation, lightness) = {
        let state = app.panel.lock().unwrap();
        (state.hue, state.saturation, state.lightness)
    };
    let [r, g, b] = hsl(hue, saturation, lightness);
    let text = format!("#{r:02x}{g:02x}{b:02x}");
    let ui = window.global::<Ui>();
    ui.set_picked(Color::from_rgb_u8(r, g, b));
    ui.set_picked_text(text.to_uppercase().into());
    ui.set_lightness(lightness);
    ui.set_mark_x(0.5 + hue.to_radians().sin() * saturation / 2.0);
    ui.set_mark_y(0.5 - hue.to_radians().cos() * saturation / 2.0);
    let prefs = app.prefs.lock().unwrap();
    let taken = prefs.colors.iter().any(|c| c.search == text) || text == "#000000" || text == "#ffffff";
    ui.set_pin_note(
        if taken {
            "Pinned"
        } else if prefs.colors.len() >= MAX_COLORS {
            "Bar is full"
        } else {
            "Pin color"
        }
        .into(),
    );
    text
}

/// Filters the results by a color; an empty text removes the filter.
pub(crate) fn use_color(app: &Arc<App>, window: &AppWindow, color: String) {
    app.discover.lock().unwrap().color = color;
    window
        .global::<Ui>()
        .set_color_active(!app.discover.lock().unwrap().color.is_empty());
    show_swatches(app, window);
    discover::restart(app, window);
}

/// Closing the wheel keeps a color only if it was pinned.
fn close_wheel(app: &Arc<App>, window: &AppWindow) {
    if !window.global::<Ui>().get_wheel_open() {
        return;
    }
    window.global::<Ui>().set_wheel_open(false);
    let color = app.discover.lock().unwrap().color.clone();
    let kept = color.is_empty()
        || color == "#000000"
        || color == "#ffffff"
        || app.prefs.lock().unwrap().colors.iter().any(|c| c.search == color);
    if kept {
        show_swatches(app, window);
    } else {
        let before = app.panel.lock().unwrap().before.clone();
        use_color(app, window, before);
    }
}

/// With color sync on, the accent follows the selected wallpaper.
pub(crate) fn follow_color(app: &App, window: &AppWindow, selected: Option<&str>) {
    let ui = window.global::<Ui>();
    let chosen = settings::accent(&app.config.lock().unwrap().theme);
    let plain = chosen.unwrap_or(Color::from_rgb_u8(240, 238, 233));
    let synced = app.prefs.lock().unwrap().sync_color;
    let followed = synced.then(|| selected.and_then(pictures::cached)).flatten();
    let accent = followed
        .as_ref()
        .map_or(plain, |p| p.color.mix(&Color::from_rgb_u8(255, 255, 255), 0.55));
    // A plain accent follows the theme; one that is chosen or taken from the wallpaper does not.
    ui.set_accent_custom(chosen.is_some() || followed.is_some());
    ui.set_accent_base(accent);
}

fn show_sources(app: &App, window: &AppWindow) {
    let row = |id: &str, name: &str, about: &str, group: &str, enabled, available, url: &str| SourceRow {
        id: id.into(),
        name: name.into(),
        description: about.into(),
        group: group.into(),
        enabled,
        available,
        url: url.into(),
        removable: false,
    };
    let config = app.config.lock().unwrap();
    let all = app.sources();
    let find = |id: &str| all.iter().find(|s| s.id == id);
    let mut rows = Vec::new();
    let real = |id: &str, group: &str| {
        find(id).map(|s| {
            let about = format!("Built in · {}", s.description);
            row(&s.id, &s.name, &about, group, config.is_enabled(s), true, "")
        })
    };
    rows.extend(real("wallhaven", "BUILT IN"));
    rows.extend(real("motionbgs", ""));
    let plugins = all.iter().filter(|s| !seetun_core::source::is_bundled(&s.id));
    for (i, s) in plugins.enumerate() {
        let group = if i == 0 { "PLUGINS" } else { "" };
        let mut one = row(&s.id, &s.name, &s.description, group, config.is_enabled(s), true, "");
        // Built-in sources are turned off, never removed.
        one.removable = !seetun_core::source::is_bundled(&s.id);
        rows.push(one);
    }
    window.global::<Ui>().set_sources(ModelRc::new(VecModel::from(rows)));
}

/// Installs a plugin file dropped on the window and shows it in Settings.
pub(crate) fn install_plugin(app: &Arc<App>, window: &AppWindow, file: &std::path::Path) {
    let known: Vec<String> = app.sources().iter().map(|s| s.id.clone()).collect();
    let plugin_dir = app.config_dir.join("plugins");
    match seetun_core::source::install_plugin(&plugin_dir, file, &known) {
        Ok(source) => {
            let (all, _) = seetun_core::source::load_all(&plugin_dir);
            *app.sources.lock().unwrap() = Arc::new(all);
            say(
                window,
                tr!("Plugin installed: {}. Turn it on in Settings, Sources", source.name),
            );
            show_sources(app, window);
        }
        Err(error) => say(window, format!("{error:#}")),
    }
}

/// The folders where sources put what they download.
fn download_folders(app: &App) -> Vec<std::path::PathBuf> {
    let mut folders = Vec::new();
    if let Ok(root) = app.library() {
        folders.push(root.join(seetun_core::local::DOWNLOADS));
    }
    if let Ok(live) = app.config.lock().unwrap().live_dir() {
        folders.push(live.join(seetun_core::local::DOWNLOADS));
    }
    folders.sort();
    folders.dedup();
    folders
}

fn show_lists(app: &App, window: &AppWindow) {
    let (pins, pages): (Vec<SharedString>, Vec<SharedString>) = {
        let prefs = app.prefs.lock().unwrap();
        (
            prefs.pins.iter().map(Into::into).collect(),
            prefs.pages.iter().map(Into::into).collect(),
        )
    };
    let ui = window.global::<Ui>();
    ui.set_pins(ModelRc::new(VecModel::from(pins)));
    ui.set_pages(ModelRc::new(VecModel::from(pages)));
}

/// The Seetun icon, for the window and the taskbar.
fn brand_icon() -> Option<Image> {
    let decoded = image::load_from_memory(include_bytes!("../assets/icon.png"))
        .ok()?
        .into_rgba8();
    let buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
        decoded.as_raw(),
        decoded.width(),
        decoded.height(),
    );
    Some(Image::from_rgba8(buffer))
}

fn show_logo(app: &App, window: &AppWindow) {
    let logo = app.prefs.lock().unwrap().logo.min(LOGOS.len());
    window.global::<Ui>().set_logo(logo as i32);
    if logo == 0 {
        if let Some(icon) = brand_icon() {
            window.set_app_icon(icon);
        }
        return;
    }
    let svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='64' height='64' viewBox='0 0 24 24' fill='none' \
         stroke='#f0eee9' stroke-width='1.9' stroke-linejoin='round'><path d='{}'/></svg>",
        LOGOS[logo - 1]
    );
    if let Ok(icon) = Image::load_from_svg_data(svg.as_bytes()) {
        window.set_app_icon(icon);
    }
}

pub(crate) fn set_wallpaper(app: &App, window: &AppWindow, path: &Path) {
    let display = app.prefs.lock().unwrap().display;
    let monitor = display.checked_sub(1).and_then(|i| app.monitors.get(i));
    // What was on the monitor before, so the note can offer to put it back.
    let before = monitor.or(app.monitors.first()).and_then(platform::current_wallpaper);
    match platform::set_wallpaper(path, monitor) {
        Ok(()) => {
            say(window, tr!("Wallpaper set: {}", path.display()));
            let can_undo = before.as_deref().is_some_and(|b| b != path && b.exists());
            app.panel.lock().unwrap().undo = if can_undo { before } else { None };
            window.global::<Ui>().set_undo_ready(can_undo);
        }
        Err(error) => say(window, format!("{error:#}")),
    }
}

/// Puts back the wallpaper that was there before the last one Seetun set.
fn undo_wallpaper(app: &App, window: &AppWindow) {
    let Some(before) = app.panel.lock().unwrap().undo.take() else {
        return;
    };
    window.global::<Ui>().set_undo_ready(false);
    let display = app.prefs.lock().unwrap().display;
    let monitor = display.checked_sub(1).and_then(|i| app.monitors.get(i));
    match platform::set_wallpaper(&before, monitor) {
        Ok(()) => say(window, tr!("Wallpaper put back: {}", before.display())),
        Err(error) => say(window, format!("{error:#}")),
    }
}

/// Shows `full` large; `small` is what is already loaded.
pub(crate) fn preview(app: &Arc<App>, window: &AppWindow, small: &str, full: &str, _of: Option<Wallpaper>) {
    let ui = window.global::<Ui>();
    ui.set_preview_picture(pictures::cached(small).map(|p| p.image).unwrap_or_default());
    app.panel.lock().unwrap().preview = full.to_string();
    say(window, tr!("Loading full image..."));
    ui.set_preview_open(true);
    let (app, weak, full) = (app.clone(), window.as_weak(), full.to_string());
    thread::spawn(move || {
        let bytes = if full.starts_with("https://") {
            app.http.get(&full, &[])
        } else {
            std::fs::read(&full).map_err(Into::into)
        };
        let pixels = bytes.and_then(|b| pictures::decode(&b));
        let _ = weak.upgrade_in_event_loop(move |window| {
            // The user may have closed this preview or opened another one.
            if app.panel.lock().unwrap().preview != full {
                return;
            }
            match pixels {
                Ok(pixels) => {
                    window.global::<Ui>().set_preview_picture(Image::from_rgba8(pixels));
                    say(&window, "");
                }
                Err(error) => say(&window, format!("{error:#}")),
            }
        });
    });
}

fn show_credit(window: &AppWindow, name: String, credit: local::Credit, note: &str) {
    let or = |value: String, other: &str| if value.is_empty() { other.to_string() } else { value };
    let ui = window.global::<Ui>();
    ui.set_credit(Credit {
        name: name.into(),
        source: or(credit.source, "Added by you").into(),
        author: or(credit.author, "Not known").into(),
        license: or(credit.license, "Not known").into(),
        note: note.into(),
        url: if credit.page.starts_with("https://") {
            credit.page.into()
        } else {
            SharedString::new()
        },
    });
    ui.set_credit_open(true);
}

pub(crate) fn credit_for_result(window: &AppWindow, wallpaper: &Wallpaper) {
    let credit = local::Credit {
        source: wallpaper.source_name.clone(),
        author: if wallpaper.author.is_empty() {
            "Not stated".into()
        } else {
            wallpaper.author.clone()
        },
        license: wallpaper.license.clone(),
        page: wallpaper.page_url.clone(),
    };
    let note = "These details are saved next to the file when you download it.";
    show_credit(window, library::file_name(wallpaper), credit, note);
}

pub(crate) fn credit_for_file(window: &AppWindow, path: &Path) {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_string();
    let credit = local::credit(path);
    let note = if credit.is_some() {
        "From the credit file next to the image."
    } else {
        "Files you add carry no credit information."
    };
    show_credit(window, name, credit.unwrap_or_default(), note);
}

/// Looks for a newer version and, if allowed, installs it.
fn check(app: &Arc<App>, window: &AppWindow, quiet: bool) {
    let install = app.prefs.lock().unwrap().auto_update && update::asset().is_some();
    if !quiet {
        say(window, tr!("Checking for updates..."));
    }
    let (app, weak) = (app.clone(), window.as_weak());
    thread::spawn(move || {
        let outcome = update::newer(&app.http).and_then(|tag| {
            if let Some(tag) = tag.as_deref().filter(|_| install) {
                update::install(&app.http, tag)?;
            }
            Ok(tag)
        });
        let _ = weak.upgrade_in_event_loop(move |window| {
            let message = match outcome {
                Ok(None) if quiet => return,
                Ok(None) => tr!("You have the latest version"),
                Ok(Some(tag)) if install => {
                    app.panel.lock().unwrap().update = Some(tag.clone());
                    window.global::<Ui>().set_update_ready(true);
                    // SR21: one line in the glass notice; it installs when you close Seetun.
                    tr!("Seetun {} is ready: it starts when you open it again", tag)
                }
                Ok(Some(tag)) => tr!("Seetun {} is ready on GitHub", tag),
                Err(_) if quiet => return,
                Err(error) => format!("{error:#}"),
            };
            say(&window, message);
        });
    });
}

pub(crate) fn check_at_start(app: &Arc<App>, window: &AppWindow) {
    let allowed = {
        let prefs = app.prefs.lock().unwrap();
        prefs.auto_update && !prefs.offline
    };
    if allowed {
        check(app, window, true);
    }
}

/// Fills the changelog, and opens the card once after an update.
fn show_changelog(app: &Arc<App>, window: &AppWindow) {
    let ui = window.global::<Ui>();
    let entries: Vec<Entry> = crate::changelog::releases()
        .into_iter()
        .map(|release| Entry {
            version: release.version.into(),
            date: release.date.into(),
            items: ModelRc::new(VecModel::from(
                release.items.into_iter().map(SharedString::from).collect::<Vec<_>>(),
            )),
        })
        .collect();
    ui.set_changelog(ModelRc::new(VecModel::from(entries)));
    let current = env!("CARGO_PKG_VERSION");
    let (welcome, seen) = {
        let prefs = app.prefs.lock().unwrap();
        (!prefs.welcomed, prefs.seen_version == current)
    };
    if welcome {
        ui.set_welcome_open(true);
    }
    let news = !seen && crate::changelog::of(current).is_some();
    if news {
        ui.set_whats_new_open(true);
        // Marked as seen now, so it never shows twice.
        app.remember(window, |prefs| prefs.seen_version = current.to_string());
    }
}

pub(crate) fn connect(window: &AppWindow, app: &Arc<App>) {
    let ui = window.global::<Ui>();
    {
        let prefs = app.prefs.lock().unwrap().clone();
        ui.set_hello(prefs.hello.into());
        ui.set_quote(prefs.quote.into());
        ui.set_shuffle(prefs.shuffle);
        ui.set_startup(prefs.startup);
        ui.set_offline(prefs.offline);
        ui.set_auto_update(prefs.auto_update);
        ui.set_sync_on(prefs.sync_color);
        ui.set_manual_mode(prefs.manual_folder);
    }
    ui.set_version(env!("CARGO_PKG_VERSION").into());
    ui.set_glass_level(app.prefs.lock().unwrap().glass.min(2) as i32);
    window
        .global::<crate::Theme>()
        .set_appearance(app.prefs.lock().unwrap().appearance.clamp(0, 2));
    let language = crate::i18n::resolve(&app.prefs.lock().unwrap().language);
    let _ = crate::i18n::use_language(language);
    ui.set_language(language.into());
    ui.set_os_name(platform::NAMES.os.into());
    ui.set_files_app(platform::NAMES.files.into());
    ui.set_startup_title(platform::NAMES.startup.into());
    ui.set_slideshow(platform::NAMES.slideshow);
    ui.set_slideshow_minutes(platform::slideshow_minutes() as i32);
    ui.set_settings_label(platform::NAMES.settings.into());
    show_changelog(app, window);
    if let Ok(folder) = app.config.lock().unwrap().download_dir() {
        ui.set_download_folder(folder.display().to_string().into());
    }
    app.panel.lock().unwrap().lightness = 0.55;
    app.panel.lock().unwrap().saturation = 0.78;
    app.panel.lock().unwrap().hue = 216.0;
    show_resolutions(app, window);
    show_display(app, window);
    show_swatches(app, window);
    show_wheel(app, window);
    show_sources(app, window);
    show_lists(app, window);
    show_logo(app, window);
    follow_color(app, window, None);

    macro_rules! on {
        ($setter:ident, |$app:ident, $window:ident $(, $arg:ident)*| $body:block) => {{
            let (app, weak) = (app.clone(), window.as_weak());
            ui.$setter(move |$($arg),*| {
                let ($app, $window) = (&app, &weak.unwrap());
                $body
            });
        }};
    }

    on!(on_undo_wallpaper, |app, window| {
        undo_wallpaper(app, window);
    });

    on!(on_finish_welcome, |app, window| {
        window.global::<Ui>().set_welcome_open(false);
        app.remember(window, |prefs| prefs.welcomed = true);
    });

    on!(on_dismiss_whats_new, |_app, window| {
        window.global::<Ui>().set_whats_new_open(false);
    });

    on!(on_go, |app, window, view| {
        close_wheel(app, window);
        let before = window.global::<Ui>().get_view();
        window.global::<Ui>().set_view(view);
        say(window, "");
        // My Live and the Library are separate folder trees: start at the first folder.
        if (view == 6 || view == 1) && before == 6 || view == 6 && before != 6 {
            shelf::reset_folder(app);
        }
        match view {
            0 => discover::render(app, window),
            1 | 2 => shelf::refresh(app, window),
            6 => shelf::refresh(app, window),
            4 => crate::livecatalog::open(app, window),
            5 => crate::display::refresh(app, window),
            _ => {}
        }
    });

    on!(on_cycle_display, |app, window| {
        let count = app.monitors.len();
        app.remember(window, |prefs| prefs.display = (prefs.display + 1) % (count + 1));
        show_display(app, window);
        show_resolutions(app, window);
    });

    // Clicking the pin that is open again goes back to the general search.
    on!(on_open_pin, |app, window, name| {
        let open = app.discover.lock().unwrap().text == name.as_str();
        window.global::<Ui>().invoke_search(if open { "".into() } else { name });
    });

    on!(on_remove_pin, |app, window, name| {
        app.remember(window, |prefs| prefs.pins.retain(|p| *p != name.as_str()));
        show_lists(app, window);
    });

    // Pinning twice removes the pin; five are kept.
    on!(on_pin_search, |app, window, text| {
        let text = text.trim().to_string();
        if text.is_empty() {
            return;
        }
        app.remember(window, |prefs| {
            if prefs.pins.contains(&text) {
                prefs.pins.retain(|p| *p != text);
            } else {
                prefs.pins.push(text);
                let extra = prefs.pins.len().saturating_sub(5);
                prefs.pins.drain(..extra);
            }
        });
        show_lists(app, window);
    });

    on!(on_pick_swatch, |app, window, index| {
        let current = app.discover.lock().unwrap().color.clone();
        let color = match index {
            0 => {
                if window.global::<Ui>().get_wheel_open() {
                    close_wheel(app, window);
                } else {
                    app.panel.lock().unwrap().before = current.clone();
                    window.global::<Ui>().set_wheel_open(true);
                    show_wheel(app, window);
                    show_swatches(app, window);
                    // The wheel shows wallpapers of every color together again.
                    if !current.is_empty() {
                        use_color(app, window, String::new());
                    }
                }
                return;
            }
            1 => "#000000".to_string(),
            2 => "#ffffff".to_string(),
            n => match app.prefs.lock().unwrap().colors.get(n as usize - 3) {
                Some(c) => c.search.clone(),
                None => return,
            },
        };
        // Picking the selected color again removes the filter.
        let color = if color == current { String::new() } else { color };
        use_color(app, window, color);
    });

    on!(on_remove_swatch, |app, window, index| {
        let Some(n) = (index as usize).checked_sub(3) else {
            return;
        };
        let removed = app.prefs.lock().unwrap().colors.get(n).map(|c| c.search.clone());
        let Some(removed) = removed else {
            return;
        };
        app.remember(window, |prefs| prefs.colors.retain(|c| c.search != removed));
        show_wheel(app, window);
        if app.discover.lock().unwrap().color == removed {
            use_color(app, window, String::new());
        } else {
            show_swatches(app, window);
        }
    });

    // Moving on the wheel only previews the color; the search runs on release
    // of a choice, which keeps the sources from being flooded.
    on!(on_pick_hue, |app, window, x, y| {
        {
            let mut state = app.panel.lock().unwrap();
            state.hue = (x.atan2(-y).to_degrees() + 360.0) % 360.0;
            state.saturation = x.hypot(y).min(1.0);
        }
        show_wheel(app, window);
    });

    on!(on_pick_lightness, |app, window, lightness| {
        app.panel.lock().unwrap().lightness = lightness.clamp(0.12, 0.88);
        show_wheel(app, window);
    });

    on!(on_pin_color, |app, window| {
        let color = show_wheel(app, window);
        app.remember(window, |prefs| {
            let known = prefs.colors.iter().any(|c| c.search == color) || color == "#000000" || color == "#ffffff";
            if !known && prefs.colors.len() < MAX_COLORS {
                prefs.colors.push(crate::prefs::Pinned {
                    search: color.clone(),
                    dot: color.clone(),
                });
            }
        });
        show_wheel(app, window);
        use_color(app, window, color);
    });

    on!(on_close_wheel, |app, window| {
        close_wheel(app, window);
    });

    on!(on_toggle_sync, |app, window| {
        app.remember(window, |prefs| prefs.sync_color = !prefs.sync_color);
        window.global::<Ui>().set_sync_on(app.prefs.lock().unwrap().sync_color);
        discover::render(app, window);
    });

    on!(on_toggle_amoled, |app, window| {
        let on = {
            let mut state = app.discover.lock().unwrap();
            state.amoled = !state.amoled;
            state.amoled
        };
        window.global::<Ui>().set_amoled_on(on);
        discover::restart(app, window);
    });

    on!(on_pick_resolution, |app, window, index| {
        app.remember(window, |prefs| prefs.resolution = index as usize);
        show_resolutions(app, window);
        discover::restart(app, window);
    });

    on!(on_copy_color, |app, window, hex| {
        let _ = app;
        copy(window, &hex);
    });
    on!(on_copy_file_color, |app, window, hex| {
        let _ = app;
        copy(window, &hex);
    });

    on!(on_save_hello, |app, window, hello, quote| {
        let hello = if hello.trim().is_empty() {
            "Welcome".to_string()
        } else {
            hello.trim().chars().take(40).collect()
        };
        let quote: String = quote.trim().chars().take(90).collect();
        window.global::<Ui>().set_hello(hello.as_str().into());
        window.global::<Ui>().set_quote(quote.as_str().into());
        app.remember(window, |prefs| {
            prefs.hello = hello;
            prefs.quote = quote;
        });
    });

    on!(on_set_shuffle, |app, window, on| {
        app.remember(window, |prefs| prefs.shuffle = on);
        window.global::<Ui>().set_shuffle(on);
        discover::restart(app, window);
    });
    on!(on_set_language, |app, window, code| {
        let code = crate::i18n::resolve(&code);
        app.remember(window, |prefs| prefs.language = code.to_string());
        let _ = crate::i18n::use_language(code);
        window.global::<Ui>().set_language(code.into());
        // Lists built by Rust (folder names, hints, titles) are drawn again in the new language.
        shelf::refresh(app, window);
    });
    on!(on_set_appearance, |app, window, mode| {
        let mode = mode.clamp(0, 2);
        app.remember(window, |prefs| prefs.appearance = mode);
        window.global::<crate::Theme>().set_appearance(mode);
    });
    on!(on_set_glass_level, |app, window, level| {
        let level = level.clamp(0, 2);
        app.remember(window, |prefs| prefs.glass = level as usize);
        window.global::<Ui>().set_glass_level(level);
    });
    on!(on_shuffle_now, |app, window| {
        app.remember(window, |prefs| prefs.shuffle = true);
        window.global::<Ui>().set_shuffle(true);
        discover::restart(app, window);
        say(window, tr!("Welcome screen shuffled"));
    });
    on!(on_set_startup, |app, window, on| {
        match platform::set_startup(on) {
            Ok(()) => {
                // The player comes back with Windows only when it has something to play.
                let playing = seetun_core::live::LiveSettings::load(&app.config_path.with_file_name("live.toml"))
                    .is_ok_and(|s| !s.assignments.is_empty());
                let _ = platform::set_live_startup(on && playing);
                app.remember(window, |prefs| prefs.startup = on);
                window.global::<Ui>().set_startup(on);
            }
            Err(error) => {
                window.global::<Ui>().set_startup(!on);
                window.global::<Ui>().set_startup(app.prefs.lock().unwrap().startup);
                say(window, format!("{error:#}"));
            }
        }
    });
    on!(on_set_offline, |app, window, on| {
        app.remember(window, |prefs| prefs.offline = on);
        window.global::<Ui>().set_offline(on);
        discover::restart(app, window);
    });
    on!(on_set_auto_update, |app, window, on| {
        app.remember(window, |prefs| prefs.auto_update = on);
        window.global::<Ui>().set_auto_update(on);
    });

    on!(on_toggle_source, |app, window, id, enabled| {
        let id = id.to_string();
        app.config.lock().unwrap().sources.insert(id.clone(), enabled);
        if let Err(error) = settings::save_source_choice(&app.config_path, &id, enabled) {
            say(window, format!("{error:#}"));
        }
        show_sources(app, window);
        discover::restart(app, window);
    });

    // Removing a plugin asks first what to do with what it downloaded.
    on!(on_remove_source, |app, window, id| {
        let bytes: u64 = download_folders(app)
            .iter()
            .flat_map(|f| seetun_core::source::downloads_of(f, &id))
            .map(|(_, size)| size)
            .sum();
        let note = if bytes == 0 {
            tr!("It has no downloads on this computer.")
        } else {
            tr!("{} MB of downloads came from it.", bytes.div_ceil(1_000_000))
        };
        let ui = window.global::<Ui>();
        ui.set_removing_note(note.into());
        ui.set_removing_source(id);
    });
    on!(on_cancel_remove_source, |app, window| {
        let _ = app;
        window.global::<Ui>().set_removing_source("".into());
    });
    on!(on_confirm_remove_source, |app, window, delete| {
        let id = window.global::<Ui>().get_removing_source().to_string();
        window.global::<Ui>().set_removing_source("".into());
        let plugin_dir = app.config_dir.join("plugins");
        if let Err(error) = seetun_core::source::remove_plugin(&plugin_dir, &id) {
            return say(window, format!("{error:#}"));
        }
        let mut removed = 0;
        if delete {
            for folder in download_folders(app) {
                for (path, _) in seetun_core::source::downloads_of(&folder, &id) {
                    removed += std::fs::remove_file(path).is_ok() as usize;
                }
            }
        }
        let (all, _) = seetun_core::source::load_all(&plugin_dir);
        *app.sources.lock().unwrap() = Arc::new(all);
        say(
            window,
            if delete {
                tr!("Plugin removed with {} downloads", removed)
            } else {
                tr!("Plugin removed. Its downloads were kept")
            },
        );
        show_sources(app, window);
        discover::restart(app, window);
    });

    on!(on_open_link, |app, window, url| {
        let _ = (app, window);
        if url.starts_with("https://") {
            let _ = open::that_detached(url.as_str());
        }
    });

    on!(on_add_page, |app, window, url| {
        let url = url.trim().to_string();
        let host = url
            .strip_prefix("https://")
            .and_then(|rest| rest.split(['/', '?', '#']).next())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let refused = ["4kwallpapers.com", "hdqwalls.com"]
            .iter()
            .any(|d| host == *d || host.ends_with(&format!(".{d}")))
            || host.split('.').any(|part| part == "pinterest");
        if !host.contains('.') {
            return say(window, tr!("Enter a full address that starts with https://"));
        }
        if refused {
            return say(
                window,
                tr!("That site doesn't allow apps. Open it in your browser and drag the file in."),
            );
        }
        say(window, tr!("Looking at that address..."));
        // A plugin file, or a WordPress site, becomes a source; anything else is explained.
        let (app, weak) = (app.clone(), window.as_weak());
        std::thread::spawn(move || {
            let found = seetun_core::link::plugin_from_link(&app.http, &url);
            let _ = weak.upgrade_in_event_loop(move |window| {
                let known: Vec<String> = app.sources().iter().map(|s| s.id.clone()).collect();
                let plugin_dir = app.config_dir.join("plugins");
                let installed =
                    found.and_then(|text| seetun_core::source::install_plugin_text(&plugin_dir, text, &known));
                match installed {
                    Ok(source) => {
                        let (all, _) = seetun_core::source::load_all(&plugin_dir);
                        *app.sources.lock().unwrap() = Arc::new(all);
                        say(
                            &window,
                            tr!("Added {}. It is on: search to see what it has", source.name),
                        );
                        show_sources(&app, &window);
                    }
                    Err(error) => say(&window, format!("{error:#}")),
                }
            });
        });
    });

    on!(on_remove_page, |app, window, index| {
        app.remember(window, |prefs| {
            if (index as usize) < prefs.pages.len() {
                prefs.pages.remove(index as usize);
            }
        });
        show_lists(app, window);
    });

    on!(on_open_plugins, |app, window| {
        let _ = open::that_detached(app.config_dir.join("plugins"));
        say(window, tr!("Put the plugin file in this folder, then restart Seetun"));
    });

    on!(on_clear_cache, |app, window| {
        match std::fs::remove_dir_all(&app.cache_dir) {
            Ok(()) => say(window, tr!("Cache cleared")),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                say(window, tr!("The cache is already empty"))
            }
            Err(error) => say(window, error.to_string()),
        }
    });

    on!(on_pick_logo, |app, window, logo| {
        app.remember(window, |prefs| prefs.logo = logo as usize);
        show_logo(app, window);
    });

    on!(on_check_update, |app, window| {
        if app.panel.lock().unwrap().update.is_some() {
            if let Ok(program) = std::env::current_exe() {
                if std::process::Command::new(program).spawn().is_ok() {
                    let _ = slint::quit_event_loop();
                    return;
                }
            }
        }
        check(app, window, false);
    });

    on!(on_close_preview, |app, window| {
        app.panel.lock().unwrap().preview.clear();
        window.global::<Ui>().set_preview_open(false);
        window.global::<Ui>().set_preview_picture(Image::default());
        say(window, "");
    });

    on!(on_preview_credit, |app, window| {
        let shown = app.panel.lock().unwrap().preview.clone();
        let result = app
            .discover
            .lock()
            .unwrap()
            .results
            .iter()
            .find(|w| w.image_url == shown)
            .cloned();
        match result {
            Some(wallpaper) => credit_for_result(window, &wallpaper),
            None => credit_for_file(window, Path::new(&shown)),
        }
    });

    on!(on_close_credit, |app, window| {
        let _ = app;
        window.global::<Ui>().set_credit_open(false);
    });
}

fn copy(window: &AppWindow, hex: &str) {
    match platform::copy_text(hex) {
        Ok(()) => say(window, tr!("Copied {}", hex)),
        Err(_) => say(window, tr!("Could not copy {}", hex)),
    }
}
