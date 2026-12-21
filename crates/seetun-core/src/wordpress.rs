//! Any WordPress site that publishes images or videos in its posts.
//!
//! WordPress sites answer `/wp-json/wp/v2/posts` with their posts. This reader
//! looks in each post for a video file (or, for an image source, the biggest
//! picture) and keeps the credit to the site and the link to the page.
//! Sources of this kind are made by `link::plugin_from_link` when the user
//! pastes the address of a site; the site's `robots.txt` is checked first.

use anyhow::{bail, Context, Result};
use serde_json::Value;

use crate::http::Http;
use crate::source::{MediaKind, Query, Source, Wallpaper};

const PER_PAGE: u32 = 24;
/// The file types the downloader accepts.
const VIDEOS: [&str; 2] = ["mp4", "webm"];
const IMAGES: [&str; 4] = ["jpg", "jpeg", "png", "webp"];

pub fn search(source: &Source, http: &Http, query: &Query) -> Result<Vec<Wallpaper>> {
    let page = query.page.max(1);
    let mut params = vec![
        ("per_page".to_string(), PER_PAGE.to_string()),
        ("page".to_string(), page.to_string()),
        ("_fields".to_string(), "id,slug,link,title,content".to_string()),
    ];
    if !query.text.trim().is_empty() {
        params.push(("search".to_string(), query.text.trim().to_string()));
    }
    let body = match http.get(&source.search.url, &params) {
        Ok(body) => body,
        // The page after the last one is an error.
        Err(_) if page > 1 => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let posts: Vec<Value> =
        serde_json::from_slice(&body).with_context(|| format!("{} did not answer with JSON", source.name))?;
    Ok(posts
        .iter()
        .filter_map(|post| parse_post(post, source, query.min_height))
        .collect())
}

/// The scheme and host of an address: `https://example.com`.
pub fn origin_of(url: &str) -> String {
    let rest = url.strip_prefix("https://").unwrap_or(url);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    format!("https://{host}")
}

/// One search result, or `None` when the post has no file of the kind of the source.
pub fn parse_post(post: &Value, source: &Source, min_height: u32) -> Option<Wallpaper> {
    let link = post.get("link")?.as_str()?;
    let id = post.get("id")?.as_u64()?;
    let content = post.pointer("/content/rendered")?.as_str()?;
    let origin = origin_of(&source.search.url);
    let media = media_of(content, &origin);
    let picture = media.picture.clone()?;
    let (preview, image, width, height) = (picture.preview, picture.full, picture.width, picture.height);
    let video_url = match source.kind {
        MediaKind::Video => media.video.clone()?,
        MediaKind::Image => String::new(),
    };
    if height > 0 && height < min_height {
        return None;
    }
    Some(Wallpaper {
        id: id.to_string(),
        source_id: source.id.clone(),
        source_name: source.name.clone(),
        preview_url: preview,
        image_url: image,
        page_url: link.to_string(),
        width,
        height,
        author: String::new(),
        license: source.response.license.clone(),
        kind: source.kind,
        video_url,
        duration_secs: 0,
        size_bytes: 0,
    })
}

/// A picture of a post: the small one for the grid and the full one.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub preview: String,
    pub full: String,
    pub width: u32,
    pub height: u32,
}

/// What a post offers.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Media {
    pub video: Option<String>,
    pub picture: Option<Picture>,
}

/// Looks for a video file and a picture in the HTML of a post.
pub fn media_of(content: &str, origin: &str) -> Media {
    let mut video = None;
    // Every address in the attributes that hold files.
    let mut pictures: Vec<(String, Option<(u32, u32)>)> = Vec::new();
    for attribute in [
        "src=\"",
        "data-src=\"",
        "href=\"",
        "data-orig-file=\"",
        "data-large-file=\"",
    ] {
        for part in content.split(attribute).skip(1) {
            let Some(end) = part.find('"') else { continue };
            let url = absolute(&part[..end].replace("&amp;", "&"), origin);
            let Some(url) = url else { continue };
            let extension = extension_of(&url);
            if video.is_none() && VIDEOS.contains(&extension.as_str()) {
                video = Some(url);
            } else if IMAGES.contains(&extension.as_str()) {
                let size = suffix_size(&url);
                if !pictures.iter().any(|(u, _)| *u == url) {
                    pictures.push((url, size));
                }
            }
        }
    }
    // The original has no `-300x200` ending; otherwise the biggest copy is the best one.
    let full = pictures
        .iter()
        .find(|(_, size)| size.is_none())
        .or_else(|| pictures.iter().max_by_key(|(_, size)| size.map_or(0, |s| s.0 * s.1)))
        .cloned();
    let preview = pictures
        .iter()
        .filter(|(_, size)| size.is_some_and(|s| s.0 >= 400 && s.0 <= 1200))
        .min_by_key(|(_, size)| size.map_or(0, |s| s.0))
        .cloned()
        .or_else(|| full.clone());
    let picture = full.zip(preview).map(|((full, size), (preview, _))| Picture {
        preview,
        full,
        width: size.map_or(0, |s| s.0),
        height: size.map_or(0, |s| s.1),
    });
    Media { video, picture }
}

/// Makes an address of an attribute complete; `None` for anything that is not a web address.
fn absolute(url: &str, origin: &str) -> Option<String> {
    if url.starts_with("https://") {
        Some(url.to_string())
    } else if let Some(rest) = url.strip_prefix("//") {
        Some(format!("https://{rest}"))
    } else if url.starts_with('/') {
        Some(format!("{origin}{url}"))
    } else {
        None
    }
}

/// The lowercase file type of an address, without the query.
fn extension_of(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or("");
    path.rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

/// WordPress names its copies `picture-300x200.jpg`: gives (300, 200).
fn suffix_size(url: &str) -> Option<(u32, u32)> {
    let path = url.split(['?', '#']).next()?;
    let stem = path.rsplit_once('.')?.0;
    let tail = stem.rsplit_once('-')?.1;
    let (w, h) = tail.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

/// True when `robots.txt` lets every agent read `path`.
pub fn robots_allows(robots: &str, path: &str) -> bool {
    let mut in_group = false;
    let mut best: Option<(usize, bool)> = None;
    let mut last_was_agent = false;
    for line in robots.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let (name, value) = (name.trim().to_ascii_lowercase(), value.trim());
        match name.as_str() {
            "user-agent" => {
                // Several agents can share the lines that follow.
                in_group = if last_was_agent {
                    in_group || value == "*"
                } else {
                    value == "*"
                };
                last_was_agent = true;
                continue;
            }
            "allow" | "disallow" if in_group && !value.is_empty() => {
                let allow = name == "allow";
                if path.starts_with(value) && best.is_none_or(|(len, _)| value.len() >= len) {
                    best = Some((value.len(), allow));
                }
            }
            _ => {}
        }
        last_was_agent = false;
    }
    best.is_none_or(|(_, allow)| allow)
}

/// Checks that an answer is a list of posts and returns them.
pub fn posts_of(body: &[u8]) -> Result<Vec<Value>> {
    let posts: Vec<Value> = serde_json::from_slice(body).context("the answer is not a list of posts")?;
    if posts.is_empty() {
        bail!("the site has no posts");
    }
    Ok(posts)
}

#[cfg(test)]
mod tests {
    use super::*;

    const POST: &str = r#"<p><img src="https://site.test/wp-content/uploads/a-300x200.jpg">
        <img src="https://site.test/wp-content/uploads/a-768x512.jpg">
        <img src="https://site.test/wp-content/uploads/a.jpg">
        <video><source src="/wp-content/uploads/a.mp4?x=1&amp;y=2"></video></p>"#;

    #[test]
    fn finds_the_video_and_the_original_picture() {
        let media = media_of(POST, "https://site.test");
        assert_eq!(
            media.video.as_deref(),
            Some("https://site.test/wp-content/uploads/a.mp4?x=1&y=2")
        );
        let picture = media.picture.unwrap();
        assert_eq!(picture.full, "https://site.test/wp-content/uploads/a.jpg");
        assert_eq!(picture.preview, "https://site.test/wp-content/uploads/a-768x512.jpg");
    }

    #[test]
    fn a_post_without_files_gives_nothing() {
        let media = media_of(
            "<p>Just words, and a <a href=\"/about\">link</a></p>",
            "https://site.test",
        );
        assert_eq!(media, Media::default());
    }

    #[test]
    fn robots_rules_use_the_longest_match() {
        let robots = "User-agent: Googlebot\nDisallow: /\n\nUser-agent: *\nDisallow: /wp-json\nAllow: /wp-json/wp/v2/posts\nDisallow: /private";
        assert!(robots_allows(robots, "/wp-json/wp/v2/posts"));
        assert!(!robots_allows(robots, "/wp-json/other"));
        assert!(!robots_allows(robots, "/private/x"));
        assert!(robots_allows("", "/wp-json/wp/v2/posts"));
        assert!(!robots_allows("User-agent: *\nDisallow: /", "/wp-json/wp/v2/posts"));
    }

    #[test]
    fn origin_drops_the_path() {
        assert_eq!(origin_of("https://a.b/c/d?e=1"), "https://a.b");
    }
}
