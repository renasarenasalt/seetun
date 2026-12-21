//! Searches a bundled source for real and downloads its first video.
//! `cargo run -p seetun-core --example provider-check -- motionbgs "earth" [--download]`
//! Needs the network. A key for sources that want one: environment variable `SEETUN_KEY`.

use std::path::Path;

use seetun_core::http::Http;
use seetun_core::library;
use seetun_core::source::{load_all, MediaKind};
use seetun_core::Query;

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let id = args.next().unwrap_or_else(|| "motionbgs".into());
    let text = args.next().unwrap_or_else(|| "earth".into());
    let download = args.any(|a| a == "--download");
    let (sources, _) = load_all(Path::new("/nonexistent"));
    let source = sources
        .iter()
        .find(|s| s.id == id)
        .ok_or_else(|| anyhow::anyhow!("no bundled source named {id}"))?;
    let http = Http::default();
    let key = std::env::var("SEETUN_KEY").ok();
    let query = Query {
        text,
        page: 1,
        ..Query::default()
    };
    let results = source.search(&http, &query, key.as_deref())?;
    println!("{}: {} result(s)", source.name, results.len());
    for w in results.iter().take(5) {
        println!(
            "  {} | {:?} | {}x{} | {} s | {} MB | {} | {} | {}",
            w.id,
            w.kind,
            w.width,
            w.height,
            w.duration_secs,
            w.size_bytes / (1024 * 1024),
            w.author,
            w.license,
            if w.kind == MediaKind::Video {
                &w.video_url
            } else {
                &w.image_url
            }
        );
    }
    if download {
        // The smallest known video of the first few results, to keep the check quick.
        let pick = results
            .iter()
            .take(5)
            .filter(|w| w.kind == MediaKind::Video)
            .min_by_key(|w| if w.size_bytes == 0 { u64::MAX / 2 } else { w.size_bytes })
            .ok_or_else(|| anyhow::anyhow!("nothing to download"))?;
        let folder = std::env::temp_dir().join("seetun-provider-check");
        let path = library::download_video(&http, pick, &folder)?;
        let length = std::fs::metadata(&path)?.len();
        println!("downloaded {} ({} MB)", path.display(), length / (1024 * 1024));
    }
    Ok(())
}
