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
    let image = SOURCE.replace("kind = \"video\"\n", "").replace("video = \"/file\"\n", "");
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
    assert!(Http::default().download_to("http://example.com/a.mp4", &dest, 1024).is_err());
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
