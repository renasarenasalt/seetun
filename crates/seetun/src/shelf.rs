//! The Library and Favorites screens: the wallpapers kept on disk.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use anyhow::Result;
use seetun_core::local::{self, DOWNLOADS, FAVORITES};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::prefs::Prefs;
use crate::{gallery, panel, pictures, platform, say, settings, App, AppWindow, Choice, FileTile, Folder, Ui};

const SORTS: [&str; 4] = ["My order", "Name", "Newest", "Stars"];
/// Rating filters in the order of the menu: any, then 5 down to 1.
const FILTERS: [u8; 6] = [0, 5, 4, 3, 2, 1];
/// Where the folder rows are in the window, to drop a file on one of them.
const FOLDERS_LEFT: f32 = 68.0;
const FOLDERS_TOP: f32 = 56.0 + 14.0 + 24.0;
const FOLDER_STEP: f32 = 52.0;
/// Between the last row of the pictures and the first of the videos: "New folder" and the heading.
const SECTION_GAP: f32 = 74.0;

#[derive(Default)]
pub struct State {
    /// Open folder in the Library.
    folder: usize,
    sort: usize,
    filter: usize,
    /// Files of the open folder, in the fixed order of the cards on screen.
    files: Vec<PathBuf>,
    width: f32,
    moved: Option<Instant>,
    /// SR17: the files marked with Ctrl and a click.
    chosen: std::collections::HashSet<PathBuf>,
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_string()
}

/// True on the My Live screen, which has the same layout with videos in it.
pub(crate) fn live(window: &AppWindow) -> bool {
    window.global::<Ui>().get_view() == 6
}

/// The root folder of what is on screen: the library, or the live wallpapers.
pub(crate) fn root_of(app: &App, window: &AppWindow) -> Result<PathBuf> {
    if live(window) {
        live_root(app)
    } else {
        app.library()
    }
}

/// The folder of the videos of the Library.
fn live_root(app: &App) -> Result<PathBuf> {
    let root = app.config.lock().unwrap().live_dir()?;
    std::fs::create_dir_all(root.join(DOWNLOADS))?;
    Ok(root)
}

/// The rows of one list of folders; `open` is the index of the open one, if it is in this list.
fn folder_rows(root: Result<PathBuf>, videos: bool, open: Option<usize>) -> Vec<Folder> {
    let Ok(root) = root else { return Vec::new() };
    local::folders(&root)
        .into_iter()
        .enumerate()
        .map(|(i, name)| {
            let inside = root.join(&name);
            let count = if videos {
                local::live_files(&inside).len()
            } else {
                local::images(&inside).len()
            };
            Folder {
                count: count as i32,
                open: open == Some(i),
                name: name.into(),
            }
        })
        .collect()
}

/// The files of a folder that this screen shows.
fn listing(window: &AppWindow, folder: &Path) -> Vec<String> {
    if live(window) {
        local::live_files(folder)
    } else {
        local::images(folder)
    }
}

fn orders(prefs: &mut Prefs, live: bool) -> &mut BTreeMap<String, Vec<String>> {
    if live {
        &mut prefs.live_order
    } else {
        &mut prefs.order
    }
}

fn stars_of(prefs: &Prefs, live: bool) -> &BTreeMap<String, u8> {
    if live {
        &prefs.live_ratings
    } else {
        &prefs.ratings
    }
}

fn favorites(app: &App, window: &AppWindow) -> bool {
    let _ = app;
    window.global::<Ui>().get_view() == 2
}

/// The name of the folder on screen.
fn open_folder(app: &App, window: &AppWindow, root: &Path) -> String {
    if favorites(app, window) {
        return FAVORITES.into();
    }
    let folders = local::folders(root);
    let index = app.shelf.lock().unwrap().folder;
    folders.get(index).cloned().unwrap_or_else(|| DOWNLOADS.into())
}

/// MS6: the names of a path, the drive or root first ("C:", "Users", ... "Downloads").
fn crumbs(path: &Path) -> Vec<SharedString> {
    path.components()
        .filter_map(|c| match c {
            std::path::Component::Prefix(p) => Some(p.as_os_str().to_string_lossy().into_owned()),
            std::path::Component::Normal(n) => Some(n.to_string_lossy().into_owned()),
            _ => None,
        })
        .map(SharedString::from)
        .collect()
}

/// Goes back to the first folder when the screen changes between trees.
pub(crate) fn reset_folder(app: &App) {
    let mut state = app.shelf.lock().unwrap();
    state.folder = 0;
    state.sort = 0;
}

/// Reads the folder again and shows it.
/// Shows in its corner how many files the Pocket folder of the Library keeps.
pub(crate) fn show_pocket(app: &App, window: &AppWindow) {
    let count = app
        .library()
        .ok()
        .and_then(|root| std::fs::read_dir(root.join(POCKET)).ok())
        .map_or(0, |dir| {
            dir.flatten()
                .filter(|e| e.path().is_file() && !e.file_name().to_string_lossy().ends_with(".credit.txt"))
                .count()
        });
    window.global::<Ui>().set_pocket_count(count as i32);
}

pub(crate) fn refresh(app: &Arc<App>, window: &AppWindow) {
    show_pocket(app, window);
    let root = match root_of(app, window) {
        Ok(root) => root,
        Err(error) => return say(window, format!("{error:#}")),
    };
    let name = open_folder(app, window, &root);
    let folder = root.join(&name);
    let files: Vec<PathBuf> = listing(window, &folder).iter().map(|f| folder.join(f)).collect();
    app.shelf.lock().unwrap().files = files.clone();

    let ui = window.global::<Ui>();
    let open = app.shelf.lock().unwrap().folder;
    let view = ui.get_view();
    let pictures = folder_rows(app.library(), false, (view == 1).then_some(open));
    let videos = folder_rows(live_root(app), true, (view == 6).then_some(open));
    ui.set_folders(ModelRc::new(VecModel::from(pictures)));
    ui.set_live_folders(ModelRc::new(VecModel::from(videos)));
    let filter = FILTERS[app.shelf.lock().unwrap().filter];
    ui.set_title(match (favorites(app, window), filter) {
        (true, 0) => FAVORITES.into(),
        (true, stars) => tr!("{}-star favorites", stars).into(),
        _ => name.into(),
    });
    ui.set_folder_path(folder.display().to_string().into());
    ui.set_folder_crumbs(ModelRc::new(VecModel::from(crumbs(&folder))));
    ui.set_hint(if live(window) {
        tr!("Drop videos here to add them. Drag to change the order, or drop onto a folder to move one.").into()
    } else if favorites(app, window) {
        tr!("Drag to change the order. Click a star again to remove it.").into()
    } else {
        tr!("Drag to change the order, or drop onto a folder in the Folders list to move it.").into()
    });
    ui.set_renaming(-1);
    ui.set_deleting(-1);
    ui.set_files(ModelRc::new(VecModel::<FileTile>::default()));
    render(app, window);

    let missing: Vec<String> = files
        .iter()
        .map(|p| p.display().to_string())
        .filter(|key| pictures::cached(key).is_none())
        .collect();
    let app = app.clone();
    pictures::load(
        app.http.clone(),
        app.cache_dir.clone(),
        window.as_weak(),
        missing,
        || true,
        move |window, _| render(&app, window),
    );
}

/// Indexes of the files to show, in the order to show them.
fn ordered(app: &App, window: &AppWindow) -> Vec<usize> {
    let root = root_of(app, window).unwrap_or_default();
    let folder = open_folder(app, window, &root);
    let is_live = live(window);
    let mut prefs = app.prefs.lock().unwrap();
    let state = app.shelf.lock().unwrap();
    let names: Vec<String> = state.files.iter().map(|p| name_of(p)).collect();
    let ratings = stars_of(&prefs, is_live).clone();
    let stars = |i: usize| ratings.get(&names[i]).copied().unwrap_or(0);
    let mut list: Vec<usize> = (0..names.len()).collect();
    match state.sort {
        1 => list.sort_by_key(|&i| names[i].to_lowercase()),
        2 => list.sort_by_key(|&i| {
            Reverse(
                std::fs::metadata(&state.files[i])
                    .and_then(|m| m.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH),
            )
        }),
        3 => list.sort_by_key(|&i| Reverse(stars(i))),
        _ => {
            if let Some(order) = orders(&mut prefs, is_live).get(&folder) {
                // Files that were never dragged go last.
                list.sort_by_key(|&i| order.iter().position(|n| *n == names[i]).unwrap_or(usize::MAX));
            }
        }
    }
    let filter = FILTERS[state.filter];
    list.retain(|&i| filter == 0 || stars(i) == filter);
    list
}

/// Puts every file in its place.
pub(crate) fn render(app: &App, window: &AppWindow) {
    let ui = window.global::<Ui>();
    if ![1, 2, 6].contains(&ui.get_view()) {
        return;
    }
    let order = ordered(app, window);
    let ratings = stars_of(&app.prefs.lock().unwrap(), live(window)).clone();
    let (files, sort, filter, width) = {
        let state = app.shelf.lock().unwrap();
        (state.files.clone(), state.sort, state.filter, state.width.max(300.0))
    };
    let chosen = {
        let mut state = app.shelf.lock().unwrap();
        // A file that left the folder is no longer chosen.
        let here: std::collections::HashSet<&PathBuf> = files.iter().collect();
        state.chosen.retain(|p| here.contains(p));
        state.chosen.clone()
    };
    ui.set_chosen_count(chosen.len() as i32);
    if chosen.is_empty() {
        ui.set_chosen_asking(false);
    }
    let pictures: Vec<Option<pictures::Picture>> = files
        .iter()
        .map(|p| pictures::cached(&p.display().to_string()))
        .collect();
    let ratios: Vec<f32> = pictures
        .iter()
        .map(|p| p.as_ref().map_or(gallery::DEFAULT_RATIO, |p| p.ratio).clamp(0.4, 4.0))
        .collect();
    let (places, height) = gallery::shelf(&ratios, &order, width);
    let tiles: Vec<FileTile> = files
        .iter()
        .zip(places)
        .zip(&pictures)
        .map(|((path, place), picture)| {
            let name = name_of(path);
            FileTile {
                picture: picture.as_ref().map(|p| p.image.clone()).unwrap_or_default(),
                x: place.x,
                y: place.y,
                w: place.w,
                h: place.h,
                hex: picture.as_ref().map(|p| p.hex.as_str().into()).unwrap_or_default(),
                dot: picture.as_ref().map(|p| p.color).unwrap_or_default(),
                stars: ratings.get(&name).copied().unwrap_or(0).into(),
                name: path.file_stem().and_then(|s| s.to_str()).unwrap_or_default().into(),
                chosen: chosen.contains(path),
            }
        })
        .collect();
    ui.set_grid_height(height);

    let current = ui.get_files();
    if let Some(model) = current.as_any().downcast_ref::<VecModel<FileTile>>() {
        if model.row_count() != tiles.len() {
            model.set_vec(tiles);
        } else {
            for (i, tile) in tiles.into_iter().enumerate() {
                if model.row_data(i).as_ref() != Some(&tile) {
                    model.set_row_data(i, tile);
                }
            }
        }
    }

    let sorts: Vec<Choice> = SORTS
        .iter()
        .enumerate()
        .map(|(i, label)| Choice {
            label: (*label).into(),
            note: Default::default(),
            selected: i == sort,
        })
        .collect();
    ui.set_sorts(ModelRc::new(VecModel::from(sorts)));
    let filters: Vec<Choice> = FILTERS
        .iter()
        .enumerate()
        .map(|(i, &stars)| {
            let count = files
                .iter()
                .filter(|p| stars == 0 || ratings.get(&name_of(p)) == Some(&stars))
                .count();
            Choice {
                label: match stars {
                    0 => "Any rating".into(),
                    1 => "1 star".into(),
                    n => format!("{n} stars").into(),
                },
                note: count.to_string().into(),
                selected: i == filter,
            }
        })
        .collect();
    ui.set_rating_filters(ModelRc::new(VecModel::from(filters)));
}

/// Every place where a file with this name is kept, outside Favorites.
fn originals(root: &Path, name: &str) -> Vec<PathBuf> {
    local::folders(root)
        .into_iter()
        .map(|folder| root.join(folder).join(name))
        .filter(|path| path.exists())
        .collect()
}

/// Gives a file its stars and keeps a copy of it in Favorites.
pub(crate) fn rate(app: &App, window: &AppWindow, path: &Path, stars: u8) {
    let name = name_of(path);
    let copied = app.library().and_then(|root| {
        let folder = root.join(FAVORITES);
        if !folder.join(&name).exists() {
            local::transfer(path, &folder, false)?;
        }
        Ok(())
    });
    match copied {
        Ok(()) => app.remember(window, |prefs| {
            prefs.ratings.insert(name, stars);
        }),
        Err(error) => say(window, format!("{error:#}")),
    }
}

/// Removes the stars and the copy in Favorites. The only copy of a file is
/// never deleted: it goes back to Downloads instead.
pub(crate) fn unrate(app: &App, window: &AppWindow, name: &str) {
    let removed = app.library().and_then(|root| -> Result<()> {
        let copy = root.join(FAVORITES).join(name);
        if !copy.exists() {
            return Ok(());
        }
        if originals(&root, name).is_empty() {
            local::transfer(&copy, &root.join(DOWNLOADS), true)?;
        } else {
            std::fs::remove_file(&copy)?;
            let _ = std::fs::remove_file(copy.with_extension("credit.txt"));
        }
        Ok(())
    });
    match removed {
        Ok(()) => app.remember(window, |prefs| {
            prefs.ratings.remove(name);
        }),
        Err(error) => say(window, format!("{error:#}")),
    }
}

/// Deletes a downloaded image, its credit file and its copy in Favorites.
fn delete_everywhere(app: &App, path: &Path, name: &str) -> Result<()> {
    local::delete(path)?;
    let root = app.library()?;
    let copy = root.join(FAVORITES).join(name);
    if copy != path && copy.exists() {
        local::delete(&copy)?;
    }
    Ok(())
}

/// Moves an image dropped on the window into Downloads.
pub(crate) fn import(app: &Arc<App>, window: &AppWindow, path: &Path) {
    if local::is_live(path) {
        return import_live(app, window, path);
    }
    if !local::is_image(path) {
        return say(window, tr!("Not an image: {}", name_of(path)));
    }
    let moved = app.library().and_then(|root| {
        let folder = root.join(DOWNLOADS);
        if path.parent() == Some(folder.as_path()) {
            return Ok(());
        }
        local::transfer(path, &folder, true).map(|_| ())
    });
    match moved {
        Ok(()) => say(window, tr!("Moved to Downloads: {}", name_of(path))),
        Err(error) => say(window, format!("{error:#}")),
    }
    if window.global::<Ui>().get_view() == 1 {
        refresh(app, window);
    }
}

/// Copies a video or animation into the open folder of My Live, leaving the original alone.
fn import_live(app: &Arc<App>, window: &AppWindow, path: &Path) {
    let copied = app.config.lock().unwrap().live_dir().and_then(|root| {
        let folder = if live(window) {
            root.join(open_folder(app, window, &root))
        } else {
            root.join(DOWNLOADS)
        };
        local::transfer(path, &folder, false)
    });
    match copied {
        Ok(_) => say(window, tr!("Added to My Live: {}", name_of(path))),
        Err(error) => say(window, format!("{error:#}")),
    }
    if live(window) {
        refresh(app, window);
    }
}

fn file(app: &App, index: i32) -> Option<PathBuf> {
    app.shelf.lock().unwrap().files.get(index as usize).cloned()
}

/// Saves the order on screen after moving one file next to another.
/// The folder of the Library where the Pocket keeps what you drop on it.
const POCKET: &str = "Pocket";

/// True when the pointer is on the Pocket, the circle at the bottom right of the window.
fn over_pocket(window: &AppWindow, x: f32, y: f32) -> bool {
    let size = window.window().size().to_logical(window.window().scale_factor());
    let (cx, cy) = (size.width - 24.0 - 32.0, size.height - 24.0 - 32.0);
    (x - cx).hypot(y - cy) < 56.0
}

fn reorder(app: &Arc<App>, window: &AppWindow, index: usize, x: f32, y: f32) {
    let now = Instant::now();
    let recent = app
        .shelf
        .lock()
        .unwrap()
        .moved
        .is_some_and(|t| now - t < Duration::from_millis(300));
    if recent {
        return;
    }
    let tiles = window.global::<Ui>().get_files();
    let target = (0..tiles.row_count()).find(|&i| {
        tiles
            .row_data(i)
            .is_some_and(|t| i != index && t.w > 0.0 && x >= t.x && x < t.x + t.w && y >= t.y && y < t.y + t.h)
    });
    let Some(target) = target else {
        return;
    };
    let mut list = ordered(app, window);
    let (Some(from), Some(to)) = (
        list.iter().position(|&i| i == index),
        list.iter().position(|&i| i == target),
    ) else {
        return;
    };
    let moving = list.remove(from);
    list.insert(to, moving);
    let root = root_of(app, window).unwrap_or_default();
    let folder = open_folder(app, window, &root);
    let is_live = live(window);
    let names: Vec<String> = {
        let mut state = app.shelf.lock().unwrap();
        state.sort = 0;
        state.moved = Some(now);
        list.iter().map(|&i| name_of(&state.files[i])).collect()
    };
    app.remember(window, |prefs| {
        orders(prefs, is_live).insert(folder, names);
    });
    render(app, window);
}

/// Shows a folder of the pictures (view 1) or of the videos (view 6).
fn open_in(app: &Arc<App>, window: &AppWindow, view: i32, index: usize) {
    let ui = window.global::<Ui>();
    ui.set_view(view);
    ui.set_renaming_folder(-1);
    {
        let mut state = app.shelf.lock().unwrap();
        state.folder = index;
        state.sort = 0;
    }
    say(window, "");
    refresh(app, window);
}

/// Makes a folder in the tree on screen and opens it.
fn make_folder(app: &Arc<App>, window: &AppWindow) {
    let made = root_of(app, window).and_then(|root| {
        let name = local::new_folder(&root)?;
        Ok(local::folders(&root).iter().position(|f| *f == name).unwrap_or(0))
    });
    match made {
        Ok(index) => app.shelf.lock().unwrap().folder = index,
        Err(error) => say(window, format!("{error:#}")),
    }
    refresh(app, window);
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

    // The Library has two lists of folders: a folder of either one opens its own kind.
    on!(on_open_folder, |app, window, index| {
        open_in(app, window, 1, index as usize);
    });

    on!(on_open_live_folder, |app, window, index| {
        open_in(app, window, 6, index as usize);
    });

    on!(on_new_folder, |app, window| {
        window.global::<Ui>().set_view(1);
        make_folder(app, window);
    });

    on!(on_new_live_folder, |app, window| {
        window.global::<Ui>().set_view(6);
        make_folder(app, window);
    });

    on!(on_pick_sort, |app, window, sort| {
        app.shelf.lock().unwrap().sort = (sort as usize).min(SORTS.len() - 1);
        render(app, window);
    });

    on!(on_pick_rating, |app, window, filter| {
        app.shelf.lock().unwrap().filter = (filter as usize).min(FILTERS.len() - 1);
        refresh(app, window);
    });

    on!(on_grid_width, |app, window, width| {
        app.shelf.lock().unwrap().width = width;
        render(app, window);
    });

    on!(on_preview_file, |app, window, index| {
        if let Some(path) = file(app, index) {
            let key = path.display().to_string();
            if live(window) {
                // A video plays in the preview window of the player.
                crate::display::preview_file(window, &path);
            } else {
                panel::preview(app, window, &key, &key, None);
            }
        }
    });

    on!(on_credit_file, |app, window, index| {
        if let Some(path) = file(app, index) {
            panel::credit_for_file(window, &path);
        }
    });

    on!(on_apply_file, |app, window, index| {
        if let Some(path) = file(app, index) {
            if live(window) {
                crate::display::apply_live(app, window, &path);
            } else {
                panel::set_wallpaper(app, window, &path);
            }
        }
    });

    on!(on_rate_file, |app, window, index, stars| {
        if let Some(path) = file(app, index) {
            let name = name_of(&path);
            if live(window) {
                // Live wallpapers keep their stars only; there are no copies.
                let same = app.prefs.lock().unwrap().live_ratings.get(&name) == Some(&(stars as u8));
                app.remember(window, |prefs| {
                    if same {
                        prefs.live_ratings.remove(&name);
                    } else {
                        prefs.live_ratings.insert(name.clone(), stars as u8);
                    }
                });
                render(app, window);
                return;
            }
            if app.prefs.lock().unwrap().ratings.get(&name) == Some(&(stars as u8)) {
                unrate(app, window, &name);
            } else {
                rate(app, window, &path, stars as u8);
            }
            // The Favorites screen may have gained or lost this file.
            if favorites(app, window) {
                refresh(app, window);
            } else {
                render(app, window);
            }
        }
    });

    on!(on_choose_file, |app, window, index| {
        if let Some(path) = file(app, index) {
            let mut state = app.shelf.lock().unwrap();
            if !state.chosen.remove(&path) {
                state.chosen.insert(path);
            }
        }
        render(app, window);
    });

    on!(on_choose_all, |app, window| {
        {
            let mut state = app.shelf.lock().unwrap();
            let all: Vec<PathBuf> = state.files.clone();
            state.chosen.extend(all);
        }
        render(app, window);
    });

    // X5: the chosen files go to Cardomen as one folder, named like the one they are in.
    on!(on_chosen_to_cardomen, |app, window| {
        let chosen: Vec<PathBuf> = app.shelf.lock().unwrap().chosen.drain().collect();
        let folder = root_of(app, window)
            .map(|root| open_folder(app, window, &root))
            .unwrap_or_default();
        let mut sent = 0;
        for path in &chosen {
            let title = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
            match crate::inbox::give_in("cardomen", path, title, "", &folder) {
                Ok(()) => sent += 1,
                Err(error) => say(window, format!("{error:#}")),
            }
        }
        if sent > 0 {
            say(window, tr!("Sent to Cardomen: {}", sent));
        }
        render(app, window);
    });

    on!(on_chosen_clear, |app, window| {
        let ui = window.global::<Ui>();
        if ui.get_chosen_asking() {
            ui.set_chosen_asking(false);
            return;
        }
        app.shelf.lock().unwrap().chosen.clear();
        render(app, window);
    });

    on!(on_chosen_to_pocket, |app, window| {
        let chosen: Vec<PathBuf> = app.shelf.lock().unwrap().chosen.drain().collect();
        let Ok(root) = root_of(app, window) else {
            return;
        };
        let _ = std::fs::create_dir_all(root.join(POCKET));
        let mut saved = 0;
        for path in &chosen {
            match local::transfer(path, &root.join(POCKET), false) {
                Ok(_) => saved += 1,
                Err(error) => say(window, format!("{error:#}")),
            }
        }
        if saved > 0 {
            say(window, tr!("Saved in the Pocket: {}", saved));
        }
        refresh(app, window);
    });

    // The first press asks in the capsule itself; the second deletes them all.
    on!(on_chosen_delete, |app, window, sure| {
        let ui = window.global::<Ui>();
        if !sure {
            ui.set_chosen_asking(true);
            return;
        }
        ui.set_chosen_asking(false);
        let chosen: Vec<PathBuf> = app.shelf.lock().unwrap().chosen.drain().collect();
        let is_live = live(window);
        let mut gone = 0;
        for path in &chosen {
            let name = name_of(path);
            let deleted = if is_live {
                local::delete(path)
            } else {
                delete_everywhere(app, path, &name)
            };
            match deleted {
                Ok(()) => {
                    gone += 1;
                    pictures::forget(&path.display().to_string());
                    app.remember(window, |prefs| {
                        if is_live {
                            prefs.live_ratings.remove(&name);
                        } else {
                            prefs.ratings.remove(&name);
                        }
                        for order in orders(prefs, is_live).values_mut() {
                            order.retain(|n| *n != name);
                        }
                    });
                }
                Err(error) => say(window, format!("{error:#}")),
            }
        }
        if gone > 0 {
            say(window, tr!("Deleted: {}", gone));
        }
        refresh(app, window);
    });

    on!(on_start_delete, |app, window, index| {
        let _ = app;
        window.global::<Ui>().set_deleting(index);
    });

    on!(on_cancel_delete, |app, window| {
        let _ = app;
        window.global::<Ui>().set_deleting(-1);
    });

    on!(on_confirm_delete, |app, window| {
        let index = window.global::<Ui>().get_deleting();
        window.global::<Ui>().set_deleting(-1);
        let Some(path) = file(app, index) else {
            return;
        };
        let name = name_of(&path);
        let is_live = live(window);
        let deleted = if is_live {
            local::delete(&path)
        } else {
            delete_everywhere(app, &path, &name)
        };
        match deleted {
            Ok(()) => {
                pictures::forget(&path.display().to_string());
                app.remember(window, |prefs| {
                    if is_live {
                        prefs.live_ratings.remove(&name);
                    } else {
                        prefs.ratings.remove(&name);
                    }
                    for order in orders(prefs, is_live).values_mut() {
                        order.retain(|n| *n != name);
                    }
                });
                say(window, tr!("Deleted: {}", name));
            }
            Err(error) => say(window, format!("{error:#}")),
        }
        refresh(app, window);
    });

    on!(on_start_rename, |app, window, index| {
        let _ = app;
        window.global::<Ui>().set_renaming(index);
    });

    on!(on_start_rename_folder, |app, window, index| {
        let _ = app;
        window.global::<Ui>().set_renaming_folder(index);
    });

    on!(on_cancel_rename_folder, |app, window| {
        let _ = app;
        window.global::<Ui>().set_renaming_folder(-1);
    });

    on!(on_finish_rename_folder, |app, window, new_name| {
        let index = window.global::<Ui>().get_renaming_folder();
        window.global::<Ui>().set_renaming_folder(-1);
        let Ok(root) = root_of(app, window) else {
            return;
        };
        let is_live = live(window);
        let Some(old) = usize::try_from(index)
            .ok()
            .and_then(|i| local::folders(&root).get(i).cloned())
        else {
            return;
        };
        match local::rename_folder(&root, &old, &new_name) {
            Ok(new) => {
                // Keep the dragged order under the new name.
                app.remember(window, |prefs| {
                    let orders = orders(prefs, is_live);
                    if let Some(order) = orders.remove(&old) {
                        orders.insert(new.clone(), order);
                    }
                });
                if let Some(i) = local::folders(&root).iter().position(|f| *f == new) {
                    app.shelf.lock().unwrap().folder = i;
                }
            }
            Err(error) => say(window, format!("{error:#}")),
        }
        refresh(app, window);
    });

    on!(on_cancel_rename, |app, window| {
        let _ = app;
        window.global::<Ui>().set_renaming(-1);
    });

    on!(on_finish_rename, |app, window, new_name| {
        let index = window.global::<Ui>().get_renaming();
        window.global::<Ui>().set_renaming(-1);
        let Some(path) = file(app, index) else {
            return;
        };
        let old = name_of(&path);
        match local::rename(&path, &new_name) {
            Ok(renamed) => {
                let new = name_of(&renamed);
                let is_live = live(window);
                pictures::forget(&path.display().to_string());
                // Keep the Favorites copy and the stars under the new name.
                if let (false, Ok(root)) = (is_live, app.library()) {
                    let copy = root.join(FAVORITES).join(&old);
                    if copy.exists() && copy != path {
                        let _ = local::rename(&copy, &new_name);
                    }
                }
                app.remember(window, |prefs| {
                    let ratings = if is_live {
                        &mut prefs.live_ratings
                    } else {
                        &mut prefs.ratings
                    };
                    if let Some(stars) = ratings.remove(&old) {
                        ratings.insert(new.clone(), stars);
                    }
                    for order in orders(prefs, is_live).values_mut() {
                        for name in order.iter_mut().filter(|n| **n == old) {
                            name.clone_from(&new);
                        }
                    }
                });
            }
            Err(error) => say(window, format!("{error:#}")),
        }
        refresh(app, window);
    });

    // A click on the Pocket opens its folder in the Library.
    on!(on_open_pocket, |app, window| {
        if let Ok(root) = app.library() {
            let _ = std::fs::create_dir_all(root.join(POCKET));
            let index = local::folders(&root).iter().position(|f| f == POCKET).unwrap_or(0);
            open_in(app, window, 1, index);
        }
    });

    on!(on_drag_file, |app, window, index, x, y| {
        let ui = window.global::<Ui>();
        ui.set_pocket_shown(true);
        ui.set_pocket_over(over_pocket(window, x, y));
        reorder(app, window, index as usize, x, y);
    });

    // Dropping on a folder moves the file there.
    on!(on_drop_file, |app, window, index, x, y| {
        let ui = window.global::<Ui>();
        ui.set_pocket_shown(false);
        ui.set_pocket_over(false);
        if over_pocket(window, x, y) {
            let (Some(path), Ok(root)) = (file(app, index), root_of(app, window)) else {
                return;
            };
            match local::transfer(&path, &root.join(POCKET), false) {
                Ok(_) => say(window, tr!("Saved in the Pocket")),
                Err(error) => say(window, format!("{error:#}")),
            }
            refresh(app, window);
            return;
        }
        let view = window.global::<Ui>().get_view();
        if ![1, 6].contains(&view) || !(FOLDERS_LEFT..FOLDERS_LEFT + 220.0).contains(&x) || y < FOLDERS_TOP {
            return;
        }
        // The videos come after the pictures: their rows, the button and the heading.
        let above = if view == 6 {
            let pictures = app.library().map(|root| local::folders(&root).len()).unwrap_or(0);
            pictures as f32 * FOLDER_STEP + SECTION_GAP
        } else {
            0.0
        };
        if y < FOLDERS_TOP + above {
            return;
        }
        let target = ((y - FOLDERS_TOP - above) / FOLDER_STEP) as usize;
        let (Some(path), Ok(root)) = (file(app, index), root_of(app, window)) else {
            return;
        };
        if let Some(folder) = local::folders(&root).get(target) {
            if path.parent() != Some(root.join(folder).as_path()) {
                match local::transfer(&path, &root.join(folder), true) {
                    Ok(_) => say(window, tr!("Moved to {}", folder)),
                    Err(error) => say(window, format!("{error:#}")),
                }
                refresh(app, window);
            }
        }
    });

    on!(on_set_manual, |app, window, manual| {
        app.remember(window, |prefs| prefs.manual_folder = manual);
        window.global::<Ui>().set_manual_mode(manual);
        // The system's own slideshow takes over, so ours steps aside.
        if manual {
            platform::stop_slideshow();
        }
        say(window, "");
    });

    on!(on_set_slideshow_minutes, |_app, window, minutes| {
        match platform::set_slideshow_minutes(minutes as u64) {
            Ok(()) => window.global::<Ui>().set_slideshow_minutes(minutes),
            Err(error) => say(window, format!("{error:#}")),
        }
    });

    on!(on_open_wallpaper_settings, |_app, window| {
        match platform::open_background_settings() {
            Ok(()) => say(window, platform::NAMES.settings_hint),
            Err(error) => say(window, format!("{error:#}")),
        }
    });

    on!(on_apply_folder, |app, window| {
        if live(window) {
            let Ok(root) = root_of(app, window) else { return };
            let name = open_folder(app, window, &root);
            return crate::display::apply_playlist(app, window, &root.join(&name));
        }
        if app.prefs.lock().unwrap().manual_folder || !platform::NAMES.slideshow {
            match platform::open_background_settings() {
                Ok(()) => say(window, platform::NAMES.settings_hint),
                Err(error) => say(window, format!("{error:#}")),
            }
            return;
        }
        let Ok(root) = app.library() else {
            return;
        };
        let name = open_folder(app, window, &root);
        if local::images(&root.join(&name)).is_empty() {
            return say(window, tr!("Add some wallpapers to this folder first"));
        }
        match platform::set_slideshow(&root.join(&name)) {
            Ok(()) => say(window, tr!("Slideshow now uses {}", name)),
            Err(error) => say(window, format!("{error:#}")),
        }
    });

    on!(on_import_videos, |app, window| {
        let files = platform::pick_videos();
        for file in &files {
            import_live(app, window, file);
        }
        if !files.is_empty() {
            say(window, tr!("Added {} video(s) to your library", files.len()));
        }
    });

    on!(on_change_folder, |app, window| {
        let Some(folder) = platform::pick_folder() else {
            return;
        };
        let text = folder.display().to_string();
        app.config.lock().unwrap().download_dir = text.clone();
        if let Err(error) = settings::save_download_folder(&app.config_path, &text) {
            say(window, format!("{error:#}"));
        }
        window.global::<Ui>().set_download_folder(text.into());
        refresh(app, window);
    });

    on!(on_open_crumb, |app, window, index| {
        let Ok(root) = root_of(app, window) else { return };
        let folder = root.join(open_folder(app, window, &root));
        let parts: Vec<_> = folder.components().collect();
        // The last crumb copies the whole path; the others open their folder.
        let shown = crumbs(&folder).len();
        if index as usize + 1 >= shown {
            match crate::platform::copy_text(&folder.display().to_string()) {
                Ok(()) => say(window, tr!("Copied {}", folder.display())),
                Err(_) => say(window, tr!("Could not copy {}", folder.display())),
            }
            return;
        }
        let skip = parts.len().saturating_sub(shown);
        let upto: PathBuf = parts.iter().take(skip + index as usize + 1).collect();
        let _ = open::that_detached(upto);
    });

    on!(on_open_explorer, |app, window| {
        if let Ok(root) = root_of(app, window) {
            let folder = root.join(open_folder(app, window, &root));
            let _ = open::that_detached(folder);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_copies_into_the_selected_folder_and_ignores_other_types() {
        let root = std::env::temp_dir().join(format!("seetun-live-import-{}", std::process::id()));
        let source = root.join("incoming");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("a.mp4"), b"x").unwrap();
        std::fs::write(source.join("note.txt"), b"x").unwrap();
        let folder = root.join("Live").join(DOWNLOADS);
        let copied = local::transfer(&source.join("a.mp4"), &folder, false).unwrap();
        assert!(copied.exists() && source.join("a.mp4").exists());
        assert!(!local::is_live(&source.join("note.txt")));
        assert_eq!(local::live_files(&folder), vec!["a.mp4".to_string()]);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
