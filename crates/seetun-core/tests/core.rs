use seetun_core::source::{load_all, Source};
use seetun_core::{library, Query, Wallpaper};

fn query() -> Query {
    Query {
        text: "naruto".into(),
        page: 1,
        min_width: 2560,
        min_height: 1440,
        ..Query::default()
    }
}

fn folder(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("seetun-test-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn bundled_sources_are_valid() {
    let (sources, problems) = load_all(std::path::Path::new("/nonexistent"));
    assert!(problems.is_empty());
    assert_eq!(sources.len(), 7);
}

#[test]
fn keeps_only_complete_https_results_that_fit_the_monitor() {
    let (sources, _) = load_all(std::path::Path::new("/nonexistent"));
    let json = serde_json::from_str(include_str!("data/wallhaven.json")).unwrap();
    let results = sources[0].results(&json, &query());
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].id, "abc123");
    assert_eq!(results[0].license, "Belongs to its owner");
}

#[test]
fn the_example_plugin_is_valid() {
    Source::parse(include_str!("../../../plugins/example.toml")).unwrap();
    Source::parse(include_str!("../../../plugins/example-video.toml")).unwrap();
}

#[test]
fn rejects_plain_http_and_bad_ids() {
    let example = include_str!("../../../plugins/example.toml");
    assert!(Source::parse(&example.replace("https://", "http://")).is_err());
    assert!(Source::parse(&example.replace("id = \"example\"", "id = \"../x\"")).is_err());
}

#[test]
fn a_plugin_cannot_replace_a_bundled_source() {
    let dir = folder("dup");
    let copy = include_str!("../../../plugins/example.toml").replace("id = \"example\"", "id = \"wallhaven\"");
    std::fs::write(dir.join("copy.toml"), copy).unwrap();
    let (sources, problems) = load_all(&dir);
    assert_eq!(sources.len(), 7);
    assert_eq!(problems.len(), 1);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn saves_images_with_credit_and_refuses_other_files() {
    let dir = folder("save");
    let wallpaper = Wallpaper {
        id: "../../evil".into(),
        source_id: "wallhaven".into(),
        source_name: "Wallhaven".into(),
        image_url: "https://example.com/a.png".into(),
        ..Default::default()
    };
    let name = library::file_name(&wallpaper);
    assert_eq!(name, "wallhaven-evil.png");
    let path = dir.join(name);
    assert!(library::save(&wallpaper, b"<html>no</html>", &path).is_err());
    library::save(&wallpaper, b"\x89PNG....", &path).unwrap();
    assert!(path.with_extension("credit.txt").exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn categories_and_colors_become_parameters() {
    let (sources, _) = load_all(std::path::Path::new("/nonexistent"));
    let query = Query {
        category: "minimalist".into(),
        color: "#ff6b76".into(),
        page: 1,
        ..Query::default()
    };
    let params = sources[0].params(&query, "");
    let value = |name: &str| params.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str());
    assert_eq!(value("q"), Some("minimalism"));
    assert_eq!(value("colors"), Some("ea4c88"));
    // Without a color the parameter is left out.
    let params = sources[0].params(&Query::default(), "");
    assert!(params.iter().all(|(n, _)| n != "colors" && n != "q"));
}

#[test]
fn amoled_asks_for_black_backgrounds_in_every_category_without_a_size_limit() {
    let (sources, _) = load_all(std::path::Path::new("/nonexistent"));
    let wallhaven = sources.iter().find(|s| s.id == "wallhaven").unwrap();
    assert!(wallhaven.has_category("amoled"));
    assert!(!sources
        .iter()
        .find(|s| s.id != "wallhaven")
        .unwrap()
        .has_category("amoled"));
    let query = Query {
        text: "dragon".into(),
        page: 1,
        category: "amoled".into(),
        ..Query::default()
    };
    let params: std::collections::BTreeMap<_, _> = wallhaven.params(&query, "").into_iter().collect();
    assert_eq!(params["q"], "dragon black background");
    assert_eq!(params["colors"], "000000");
    assert_eq!(params["categories"], "111");
    assert!(!params.contains_key("atleast"));
}
