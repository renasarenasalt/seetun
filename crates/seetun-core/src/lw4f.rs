//! LiveWallpapers4Free (livewallpapers4free.com): free live wallpapers, many in 4K.
//!
//! The site is WordPress and publishes its posts through the public REST API
//! (`/wp-json`), which is what is read here, one page per search and only when
//! the user asks. Each post lists the same video in several sizes; the link
//! that its own Download button uses is followed, nothing else. `robots.txt`
//! allows `/wp-json` and `/download/`. Every result keeps the credit to the
//! site and a link to its page. If the site asks for it to stop, remove the source.

use anyhow::{Context, Result};
use serde_json::Value;

use crate::http::Http;
use crate::source::{MediaKind, Query, Source, Wallpaper};

const SITE: &str = "https://livewallpapers4free.com";
const PER_PAGE: u32 = 24;

pub fn search(source: &Source, http: &Http, query: &Query) -> Result<Vec<Wallpaper>> {
    let page = query.page.max(1);
    let text = query.text.trim();
    let mut posts = fetch(http, text, page)?;
    // The site matches whole words: "chainsawman" finds nothing but "chainsaw" does.
    // A long single word that finds nothing is shortened until it does.
    let single_word = !text.is_empty() && !text.contains(char::is_whitespace);
    if posts.is_empty() && single_word && text.chars().count() >= 6 && (page == 1 || fetch(http, text, 1)?.is_empty()) {
        let letters: Vec<char> = text.chars().collect();
        for keep in (5..letters.len()).rev() {
            let shorter: String = letters[..keep].iter().collect();
            posts = fetch(http, &shorter, page)?;
            if !posts.is_empty() {
                break;
            }
        }
    }
    Ok(posts
        .iter()
        .filter_map(|post| parse_post(post, source, query.min_height))
        .collect())
}

/// One page of posts for `text` (all posts when empty); empty past the last page.
fn fetch(http: &Http, text: &str, page: u32) -> Result<Vec<Value>> {
    let mut params = vec![
        ("per_page".to_string(), PER_PAGE.to_string()),
        ("page".to_string(), page.to_string()),
        ("_fields".to_string(), "id,slug,link,title,content".to_string()),
    ];
    if !text.is_empty() {
        params.push(("search".to_string(), text.to_string()));
    }
    let body = match http.get(&format!("{SITE}/wp-json/wp/v2/posts"), &params) {
        Ok(body) => body,
        // The page after the last one is an error.
        Err(_) if page > 1 => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    serde_json::from_slice(&body).context("LiveWallpapers4Free did not answer with JSON")
}

/// One search result, or `None` when the post has no usable video link.
pub fn parse_post(post: &Value, source: &Source, min_height: u32) -> Option<Wallpaper> {
    let slug = post.get("slug")?.as_str()?;
    let link = post.get("link")?.as_str()?;
    let content = post.pointer("/content/rendered")?.as_str()?;
    let sizes = download_links(content);
    let (width, height, video_url) = pick(&sizes, min_height)?;
    let poster = between(content, "itemprop=\"thumbnailUrl\" content=\"", '"')?.to_string();
    Some(Wallpaper {
        // The size is part of the id, so each size is its own file.
        id: format!("{slug}-{height}p"),
        source_id: source.id.clone(),
        source_name: source.name.clone(),
        preview_url: poster.clone(),
        image_url: poster,
        page_url: link.to_string(),
        width,
        height,
        author: String::new(),
        license: source.response.license.clone(),
        kind: MediaKind::Video,
        video_url,
        duration_secs: 0,
        size_bytes: 0,
    })
}

/// The text between `start` and the next `end` after it.
fn between<'a>(text: &'a str, start: &str, end: char) -> Option<&'a str> {
    let from = text.find(start)? + start.len();
    let rest = &text[from..];
    Some(&rest[..rest.find(end)?])
}

/// The video of a post in each size it offers: (width, height, link).
fn download_links(content: &str) -> Vec<(u32, u32, String)> {
    let mut out = Vec::new();
    for chunk in content.split("wpz-sc-box").skip(1) {
        let Some(link) = between(chunk, "href=\"", '"') else {
            continue;
        };
        if !link.starts_with(&format!("{SITE}/download/")) {
            continue;
        }
        let label = chunk.split("<br>").next().unwrap_or("");
        if let Some((w, h)) = size_in(label) {
            out.push((w, h, link.to_string()));
        }
    }
    out
}

/// "Download 4K 3840&#215;2160 wallpaper" gives (3840, 2160).
fn size_in(label: &str) -> Option<(u32, u32)> {
    let label = label.replace("&#215;", "x").replace('×', "x");
    let bytes = label.as_bytes();
    for (at, byte) in bytes.iter().enumerate() {
        if *byte != b'x' || at == 0 || !bytes[at - 1].is_ascii_digit() {
            continue;
        }
        let start = label[..at].rfind(|c: char| !c.is_ascii_digit()).map_or(0, |i| i + 1);
        let width: u32 = label[start..at].parse().ok()?;
        let tail = &label[at + 1..];
        let end = tail.find(|c: char| !c.is_ascii_digit()).unwrap_or(tail.len());
        let height: u32 = tail[..end].parse().ok()?;
        if width >= 640 && height >= 360 {
            return Some((width, height));
        }
    }
    None
}

/// With a minimum height: the smallest size that reaches it. Without: the largest up to 4K.
fn pick(sizes: &[(u32, u32, String)], min_height: u32) -> Option<(u32, u32, String)> {
    let chosen = if min_height > 0 {
        sizes.iter().filter(|s| s.1 >= min_height).min_by_key(|s| s.1)
    } else {
        sizes
            .iter()
            .filter(|s| s.1 <= 2160)
            .max_by_key(|s| s.1)
            .or_else(|| sizes.iter().min_by_key(|s| s.1))
    };
    chosen.cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTENT: &str = r#"<meta itemprop="thumbnailUrl" content="https://livewallpapers4free.com/wp-content/uploads/2026/11/yuta-HD-live_thumb1.jpg"><div class="wpz-sc-box tick ">Download HD 1920&#215;1080 wallpaper<br><div class="wp-block-button"><a class="dlm-download-link" href="https://livewallpapers4free.com/download/54102/" rel="nofollow">hd.mp4</a></div><br></div><div class="wpz-sc-box tick ">Download 4K 3840&#215;2160 wallpaper<br><div><a class="dlm-download-link" href="https://livewallpapers4free.com/download/54096/" rel="nofollow">4k.mp4</a></div></div><div class="wpz-sc-box tick ">Download 8K 7680&#215;4320 wallpaper<br><div><a href="https://livewallpapers4free.com/download/54093/">8k.mp4</a></div></div>"#;

    fn source() -> Source {
        Source::parse(include_str!("../sources/livewallpapers4free.toml")).unwrap()
    }

    fn post() -> Value {
        serde_json::json!({
            "slug": "yuta-okkotsu-and-rika-jujutsu-kaisen",
            "link": "https://livewallpapers4free.com/yuta-okkotsu-and-rika-jujutsu-kaisen/",
            "content": { "rendered": CONTENT }
        })
    }

    #[test]
    fn sizes_come_from_the_download_buttons() {
        let sizes = download_links(CONTENT);
        let heights: Vec<u32> = sizes.iter().map(|s| s.1).collect();
        assert_eq!(heights, vec![1080, 2160, 4320]);
        assert_eq!(sizes[1].0, 3840);
        assert_eq!(
            size_in("Download QHD UltraWide 3440&#215;1440 wallpaper"),
            Some((3440, 1440))
        );
        assert_eq!(size_in("no size here"), None);
    }

    #[test]
    fn the_size_follows_the_filter() {
        let four_k = parse_post(&post(), &source(), 2160).unwrap();
        assert_eq!((four_k.width, four_k.height), (3840, 2160));
        assert_eq!(four_k.video_url, "https://livewallpapers4free.com/download/54096/");
        assert_eq!(four_k.source_name, "LiveWallpapers4Free");
        assert!(four_k.preview_url.ends_with("yuta-HD-live_thumb1.jpg"));
        assert!(four_k.page_url.ends_with("jujutsu-kaisen/"));
        let hd = parse_post(&post(), &source(), 1080).unwrap();
        assert_eq!(hd.height, 1080);
        // No filter: the biggest that is not 8K.
        assert_eq!(parse_post(&post(), &source(), 0).unwrap().height, 2160);
        // Too big a minimum: no result.
        assert!(parse_post(&post(), &source(), 8000).is_none());
    }

    /// Needs the network: `cargo test -p seetun-core lw4f -- --ignored`.
    #[test]
    #[ignore]
    fn live_search_finds_wallpapers_and_the_next_page() {
        let http = Http::default();
        let source = source();
        for text in ["naruto", "genshin", "chainsawman", ""] {
            let query = Query {
                text: text.into(),
                min_height: 2160,
                ..Query::default()
            };
            let one = search(
                &source,
                &http,
                &Query {
                    page: 1,
                    ..query.clone()
                },
            )
            .unwrap();
            let two = search(
                &source,
                &http,
                &Query {
                    page: 2,
                    ..query.clone()
                },
            )
            .unwrap();
            println!("{text:?}: page1={} page2={}", one.len(), two.len());
            assert!(!one.is_empty(), "no results for {text:?}");
            assert!(one
                .iter()
                .all(|w| w.height >= 2160 && w.video_url.contains("/download/")));
        }
    }
}
