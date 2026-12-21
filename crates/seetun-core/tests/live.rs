use std::path::{Path, PathBuf};

use seetun_core::live::*;

fn paths(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(PathBuf::from).collect()
}

#[test]
fn request_round_trips_as_one_line() {
    let request = Request::Apply {
        monitor: Some("DISPLAY1".into()),
        file: PathBuf::from("a.mp4"),
    };
    let line = encode(&request);
    assert!(line.ends_with('\n'));
    assert_eq!(line.matches('\n').count(), 1);
    assert_eq!(decode_request(&line).unwrap(), request);
}

#[test]
fn every_request_kind_round_trips() {
    let all = vec![
        Request::Status,
        Request::Pause,
        Request::Resume,
        Request::Next,
        Request::SetFps { fps: 24 },
        Request::Clear { monitor: None },
        Request::Quit,
        Request::Preview {
            file: "C:\\clips\\a.mp4".into(),
        },
        Request::ClosePreview,
        Request::ApplyPlaylist {
            monitor: None,
            playlist: Playlist::default(),
        },
    ];
    for request in all {
        assert_eq!(decode_request(&encode(&request)).unwrap(), request);
    }
}

#[test]
fn responses_round_trip() {
    let status = Response::Status(Status {
        pid: 7,
        paused: false,
        fps: 30,
        monitors: vec![MonitorStatus {
            id: "m1".into(),
            file: Some(PathBuf::from("a.mp4")),
            state: PlayState::Paused(PauseReason::Fullscreen),
        }],
    });
    assert_eq!(decode_response(&encode(&status)).unwrap(), status);
    let error = Response::Error { message: "no".into() };
    assert_eq!(decode_response(&encode(&error)).unwrap(), error);
}

#[test]
fn unknown_request_type_is_an_error() {
    assert!(decode_request(r#"{"type":"explode"}"#).is_err());
    assert!(decode_request("not json").is_err());
}

#[test]
fn settings_default_to_30_fps_and_all_pauses() {
    let s = LiveSettings::default();
    assert_eq!(s.fps, 30);
    assert!(s.pause_fullscreen && s.pause_maximized && s.pause_battery);
    assert!(s.assignments.is_empty());
}

#[test]
fn settings_file_round_trips() {
    let dir = std::env::temp_dir().join(format!("seetun-live-test-{}", std::process::id()));
    let file = dir.join("live.toml");
    let mut s = LiveSettings {
        fps: 60,
        ..Default::default()
    };
    s.assignments.insert(
        r"\\?\DISPLAY#X#1".into(),
        Assignment::File(PathBuf::from(r"C:\v\a.mp4")),
    );
    s.assignments.insert(
        "m2".into(),
        Assignment::Playlist(Playlist {
            items: paths(&["a.mp4", "b.mp4"]),
            shuffle: true,
            interval_secs: 30,
        }),
    );
    s.save(&file).unwrap();
    assert_eq!(LiveSettings::load(&file).unwrap(), s);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn missing_settings_file_gives_defaults() {
    let s = LiveSettings::load(Path::new("/definitely/not/here/live.toml")).unwrap();
    assert_eq!(s, LiveSettings::default());
}

#[test]
fn decide_precedence_is_user_locked_fullscreen_maximized_battery() {
    let s = LiveSettings::default();
    let none = Conditions::default();
    assert_eq!(decide(&s, &none), None);
    let only = |f: fn(&mut Conditions)| {
        let mut c = Conditions::default();
        f(&mut c);
        decide(&s, &c)
    };
    assert_eq!(only(|c| c.user_paused = true), Some(PauseReason::User));
    assert_eq!(only(|c| c.locked = true), Some(PauseReason::Locked));
    assert_eq!(only(|c| c.fullscreen_app = true), Some(PauseReason::Fullscreen));
    assert_eq!(only(|c| c.maximized_window = true), Some(PauseReason::Covered));
    assert_eq!(only(|c| c.battery_saver = true), Some(PauseReason::Battery));
    let both = Conditions {
        user_paused: true,
        fullscreen_app: true,
        ..Conditions::default()
    };
    assert_eq!(decide(&s, &both), Some(PauseReason::User));
}

#[test]
fn disabled_rules_do_not_pause() {
    let s = LiveSettings {
        pause_maximized: false,
        pause_fullscreen: false,
        pause_battery: false,
        ..Default::default()
    };
    let c = Conditions {
        fullscreen_app: true,
        maximized_window: true,
        battery_saver: true,
        ..Conditions::default()
    };
    assert_eq!(decide(&s, &c), None);
}

#[test]
fn shuffle_never_repeats_the_current_item_when_two_or_more_exist() {
    let list = Playlist {
        items: paths(&["a", "b", "c"]),
        shuffle: true,
        interval_secs: 1,
    };
    for seed in 0..200 {
        for current in 0..3 {
            let next = list.next_index(Some(current), seed, &|_| true).unwrap();
            assert_ne!(next, current);
        }
    }
}

#[test]
fn shuffle_with_one_item_repeats_it() {
    let list = Playlist {
        items: paths(&["a"]),
        shuffle: true,
        interval_secs: 1,
    };
    assert_eq!(list.next_index(Some(0), 5, &|_| true), Some(0));
}

#[test]
fn playlist_skips_missing_files() {
    let list = Playlist {
        items: paths(&["a", "gone", "c"]),
        shuffle: false,
        interval_secs: 1,
    };
    let exists = |p: &Path| p != Path::new("gone");
    assert_eq!(list.next_index(Some(0), 0, &exists), Some(2));
    assert_eq!(list.next_index(Some(2), 0, &exists), Some(0));
    let shuffled = Playlist { shuffle: true, ..list };
    for seed in 0..50 {
        assert_ne!(shuffled.next_index(None, seed, &exists), Some(1));
    }
}

#[test]
fn playlist_with_no_existing_files_returns_none() {
    let list = Playlist {
        items: paths(&["a", "b"]),
        shuffle: false,
        interval_secs: 1,
    };
    assert_eq!(list.next_index(None, 0, &|_| false), None);
    assert_eq!(Playlist::default().next_index(None, 0, &|_| true), None);
}

#[test]
fn ordered_playlist_wraps_around() {
    let list = Playlist {
        items: paths(&["a", "b", "c"]),
        shuffle: false,
        interval_secs: 1,
    };
    assert_eq!(list.next_index(None, 0, &|_| true), Some(0));
    assert_eq!(list.next_index(Some(1), 0, &|_| true), Some(2));
    assert_eq!(list.next_index(Some(2), 0, &|_| true), Some(0));
}
