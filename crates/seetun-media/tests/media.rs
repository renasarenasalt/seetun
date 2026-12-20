//! Runs on Windows only: it uses the system's video decoders.
#![cfg(windows)]

use std::path::Path;

fn clip() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/clip.mp4"))
}

#[test]
fn probe_reports_size_and_duration() {
    let info = seetun_media::probe(clip()).unwrap();
    assert_eq!((info.width, info.height), (640, 360));
    assert!((1900..=2100).contains(&info.duration_ms), "{}", info.duration_ms);
}

#[test]
fn thumbnail_is_scaled_to_max_width() {
    let thumb = seetun_media::thumbnail(clip(), 320).unwrap();
    assert_eq!(thumb.width, 320);
    assert_eq!(thumb.height, 180);
    assert_eq!(thumb.rgba.len(), (thumb.width * thumb.height * 4) as usize);
    assert!(thumb.rgba.iter().any(|&b| b != 0));
}

#[test]
fn corrupt_file_is_an_error() {
    let path = std::env::temp_dir().join(format!("seetun-empty-{}.mp4", std::process::id()));
    std::fs::write(&path, b"").unwrap();
    assert!(seetun_media::probe(&path).is_err());
    assert!(seetun_media::thumbnail(&path, 320).is_err());
    let _ = std::fs::remove_file(path);
}

#[test]
fn a_missing_file_is_an_error() {
    assert!(seetun_media::probe(Path::new("C:/no/such/video.mp4")).is_err());
}
