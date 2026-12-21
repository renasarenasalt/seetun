//! Live wallpapers in the catalog and in the library.

use std::path::{Path, PathBuf};

use seetun_core::http::Http;
use seetun_core::library::{self, video_extension_of};
use seetun_core::local;
use seetun_core::source::{load_all, MediaKind, Source};
use seetun_core::Query;

const SOURCE: &str = r#"
id = "clips"
name = "Clips"
kind = "video"
[search]
url = "https://api.example.com/search"
[response]
items = "/hits"
license = "Free"
[response.fields]
id = "/id"
preview = "/poster"
image = "/poster"
page = "/page"
width = "/w"
height = "/h"
author = "/by"
video = "/file"
duration = "/secs"
size = "/bytes"
"#;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("seetun-video-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn query() -> Query {
    Query {
        page: 1,
        ..Query::default()
    }
}

#[test]
fn video_source_requires_the_video_pointer() {
    assert!(Source::parse(SOURCE).is_ok());
    let without = SOURCE.replace("video = \"/file\"\n", "");
    assert!(Source::parse(&without).is_err());
    // An image source does not need it.
    let image = SOURCE
        .replace("kind = \"video\"\n", "")
        .replace("video = \"/file\"\n", "");
    assert_eq!(Source::parse(&image).unwrap().kind, MediaKind::Image);
}

#[test]
fn results_carry_video_duration_and_size() {
    let source = Source::parse(SOURCE).unwrap();
    let json = serde_json::from_str(include_str!("data/video-source.json")).unwrap();
    let results = source.results(&json, &query());
    let first = &results[0];
    assert_eq!(first.kind, MediaKind::Video);
    assert_eq!(first.video_url, "https://cdn.example.com/v1.mp4");
    assert_eq!(first.image_url, "https://cdn.example.com/v1.jpg");
    assert_eq!(first.duration_secs, 12);
    assert_eq!(first.size_bytes, 3_456_789);
    assert_eq!(first.author, "Ana");
}

#[test]
fn video_results_need_https_video_url() {
    let source = Source::parse(SOURCE).unwrap();
    let json = serde_json::from_str(include_str!("data/video-source.json")).unwrap();
    let ids: Vec<String> = source.results(&json, &query()).into_iter().map(|w| w.id).collect();
    assert_eq!(ids, ["v1"], "v2 is http and v3 has no video");
}

#[test]
fn mp4_and_webm_are_recognised_by_content() {
    assert_eq!(video_extension_of(b"\x00\x00\x00\x20ftypisom"), Some("mp4"));
    assert_eq!(video_extension_of(&[0x1A, 0x45, 0xDF, 0xA3, 0x9F]), Some("webm"));
}

#[test]
fn a_png_is_not_a_video() {
    assert_eq!(video_extension_of(b"\x89PNG\r\n\x1a\n\0\0\0\0"), None);
    assert_eq!(video_extension_of(b""), None);
}

#[test]
fn live_folder_is_not_listed_as_a_library_folder() {
    let root = scratch("folders");
    local::prepare(&root).unwrap();
    std::fs::create_dir_all(root.join(local::LIVE_FOLDER)).unwrap();
    std::fs::create_dir_all(root.join("Mine")).unwrap();
    assert_eq!(local::folders(&root), ["Downloads", "Mine"]);
}

#[test]
fn is_live_accepts_mp4_webm_gif_only() {
    for name in ["a.mp4", "a.WEBM", "a.Gif"] {
        assert!(local::is_live(Path::new(name)), "{name}");
    }
    for name in ["a.jpg", "a.mov", "a.png", "a"] {
        assert!(!local::is_live(Path::new(name)), "{name}");
    }
    let folder = scratch("files");
    for name in ["b.mp4", "a.webm", "c.jpg", "d.txt"] {
        std::fs::write(folder.join(name), "x").unwrap();
    }
    assert_eq!(local::live_files(&folder), ["a.webm", "b.mp4"]);
}

#[test]
fn download_removes_part_file_on_failure() {
    let folder = scratch("download");
    let dest = folder.join("clip.mp4");
    // Nothing listens on this port, so the request fails.
    assert!(Http::default()
        .download_to("https://127.0.0.1:9/clip.mp4", &dest, 1024)
        .is_err());
    assert!(!dest.exists());
    assert!(!folder.join("clip.mp4.part").exists());
    // Plain http is refused before any request.
    assert!(Http::default()
        .download_to("http://example.com/a.mp4", &dest, 1024)
        .is_err());
}

#[test]
fn existing_image_sources_still_parse() {
    let (sources, problems) = load_all(Path::new("/nonexistent"));
    assert!(problems.is_empty());
    let json = serde_json::from_str(include_str!("data/wallhaven.json")).unwrap();
    let results = sources[0].results(
        &json,
        &Query {
            text: "naruto".into(),
            page: 1,
            min_width: 2560,
            min_height: 1440,
            ..Query::default()
        },
    );
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].kind, MediaKind::Image);
    assert!(results[0].video_url.is_empty());
    assert_eq!(library::file_name(&results[0]), "wallhaven-abc123.png");
}

/// The provider files that used to ship with the app are kept as test data, because
/// they show the plugin format on real answers.
fn bundled(id: &str) -> Source {
    let text = match id {
        "wikimedia-commons" => include_str!("data/sources/wikimedia-commons.toml"),
        "nasa-video" => include_str!("data/sources/nasa-video.toml"),
        "wikimedia-commons-video" => include_str!("data/sources/wikimedia-commons-video.toml"),
        "pixabay-video" => include_str!("data/sources/pixabay-video.toml"),
        "danbooru-video" => include_str!("data/sources/danbooru-video.toml"),
        _ => {
            let (sources, _) = load_all(Path::new("/nonexistent"));
            return sources.into_iter().find(|s| s.id == id).unwrap();
        }
    };
    Source::parse(text).unwrap()
}

#[test]
fn nasa_video_results_parse() {
    let json = serde_json::from_str(include_str!("data/nasa-video.json")).unwrap();
    let results = bundled("nasa-video").results(&json, &query());
    assert_eq!(results.len(), 3);
    let first = &results[0];
    assert_eq!(first.id, "GSFC_20140421_EarthOrbit_m11525");
    assert_eq!(
        first.video_url,
        "https://images-assets.nasa.gov/video/GSFC_20140421_EarthOrbit_m11525/GSFC_20140421_EarthOrbit_m11525~medium.mp4"
    );
    assert_eq!(
        first.page_url,
        "https://images.nasa.gov/details/GSFC_20140421_EarthOrbit_m11525"
    );
    assert!(first.preview_url.starts_with("https://images-assets.nasa.gov/"));
    assert_eq!(first.author, "Goddard Space Flight Center");
    assert!(first.license.starts_with("NASA media"));
}

#[test]
fn nasa_ids_with_spaces_are_escaped_in_addresses() {
    let json = serde_json::from_str(include_str!("data/nasa-video.json")).unwrap();
    let results = bundled("nasa-video").results(&json, &query());
    let spaced = results
        .iter()
        .find(|w| w.id.contains(' '))
        .expect("the fixture has an id with spaces");
    assert!(!spaced.video_url.contains(' '));
    assert!(spaced.video_url.contains("%20"));
}

#[test]
fn commons_video_results_parse() {
    let json = serde_json::from_str(include_str!("data/commons-video.json")).unwrap();
    let results = bundled("wikimedia-commons-video").results(&json, &query());
    assert_eq!(results.len(), 2);
    let first = &results[0];
    assert_eq!(first.kind, MediaKind::Video);
    assert!(first.video_url.starts_with("https://upload.wikimedia.org/"));
    assert!(first.video_url.split('?').next().unwrap().ends_with(".webm"));
    assert_eq!(first.duration_secs, 161);
    assert_eq!(first.size_bytes, 153_869_254);
    assert!(first.preview_url.starts_with("https://"));
    assert!(!first.license.is_empty());
}

#[test]
fn pixabay_results_parse_and_need_a_key() {
    let source = bundled("pixabay-video");
    assert!(source.needs_key());
    let json = serde_json::from_str(include_str!("data/pixabay-video.json")).unwrap();
    let results = source.results(&json, &query());
    assert_eq!(results.len(), 1, "the hit without a medium video is skipped");
    let first = &results[0];
    assert_eq!(
        first.video_url,
        "https://cdn.pixabay.com/video/2020/01/01/31377-medium.mp4"
    );
    assert_eq!(
        (first.width, first.height, first.duration_secs, first.size_bytes),
        (1920, 1080, 14, 9_000_000)
    );
    assert_eq!(first.author, "ExampleUser");
    assert_eq!(first.license, "Pixabay Content License");
}

#[test]
fn danbooru_videos_parse_with_poster_artist_and_length() {
    let json = serde_json::from_str(include_str!("data/danbooru-video.json")).unwrap();
    let results = bundled("danbooru-video").results(&json, &query());
    assert_eq!(results.len(), 3);
    let first = &results[0];
    assert_eq!(first.kind, MediaKind::Video);
    assert!(first.video_url.starts_with("https://cdn.donmai.us/original/") && first.video_url.ends_with(".mp4"));
    assert!(first.preview_url.contains("360x360"));
    assert_eq!(first.page_url, format!("https://danbooru.donmai.us/posts/{}", first.id));
    assert!(first.duration_secs > 0 && first.size_bytes > 0 && first.width > first.height);
    assert!(!first.author.is_empty());
}

#[test]
fn danbooru_search_asks_for_safe_landscape_videos_with_one_tag() {
    let source = bundled("danbooru-video");
    let mut q = query();
    q.text = "genshin impact".into();
    let params = source.params(&q, "");
    let tags = params.iter().find(|(k, _)| k == "tags").unwrap().1.clone();
    assert_eq!(tags, "video rating:g ratio:>1.2 width:>=1280 genshin_impact*");
    q.text = String::new();
    let tags = source.params(&q, "").into_iter().find(|(k, _)| k == "tags").unwrap().1;
    assert_eq!(tags, "video rating:g ratio:>1.2 width:>=1280");
}

#[test]
fn videos_the_player_cannot_play_are_dropped() {
    let source = bundled("danbooru-video");
    let mut json: serde_json::Value = serde_json::from_str(include_str!("data/danbooru-video.json")).unwrap();
    json[0]["file_url"] = "https://cdn.donmai.us/original/aa/bb/x.gif".into();
    json[1]["file_url"] = "https://cdn.donmai.us/original/aa/bb/y.zip".into();
    assert_eq!(source.results(&json, &query()).len(), 1);
}

#[test]
fn nasa_is_off_by_default_and_danbooru_is_on() {
    assert!(!bundled("nasa-video").enabled_by_default);
    assert!(bundled("danbooru-video").enabled_by_default);
}

#[test]
fn plugins_install_and_remove_without_touching_built_in_sources() {
    use seetun_core::source::{downloads_of, install_plugin, is_bundled, load_all, remove_plugin};
    let base = std::env::temp_dir().join(format!("seetun-plugin-{}", std::process::id()));
    let plugins = base.join("plugins");
    std::fs::create_dir_all(&base).unwrap();
    let file = base.join("mine.toml");
    let text = include_str!("data/sources/danbooru-video.toml").replace("id = \"danbooru-video\"", "id = \"my-booru\"");
    std::fs::write(&file, &text).unwrap();
    let known: Vec<String> = load_all(&plugins).0.iter().map(|s| s.id.clone()).collect();
    let installed = install_plugin(&plugins, &file, &known).unwrap();
    assert_eq!(installed.id, "my-booru");
    assert!(load_all(&plugins).0.iter().any(|s| s.id == "my-booru"));
    // Installing twice, or over a built-in source, is refused.
    let known: Vec<String> = load_all(&plugins).0.iter().map(|s| s.id.clone()).collect();
    assert!(install_plugin(&plugins, &file, &known).is_err());
    assert!(is_bundled("wallhaven") && !is_bundled("my-booru"));
    assert!(remove_plugin(&plugins, "wallhaven").is_err());
    // Downloads are found by the source's prefix, and the plugin goes away alone.
    std::fs::write(base.join("my-booru-1.mp4"), b"abc").unwrap();
    std::fs::write(base.join("other-2.mp4"), b"abc").unwrap();
    assert_eq!(downloads_of(&base, "my-booru").len(), 1);
    remove_plugin(&plugins, "my-booru").unwrap();
    assert!(!load_all(&plugins).0.iter().any(|s| s.id == "my-booru"));
    assert!(
        base.join("my-booru-1.mp4").exists(),
        "removing a plugin keeps downloads unless asked"
    );
    std::fs::remove_dir_all(&base).unwrap();
}
