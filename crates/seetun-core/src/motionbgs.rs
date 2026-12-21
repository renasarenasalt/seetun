//! MotionBgs (motionbgs.com): fan-made live wallpapers.
//!
//! The site has no API, so the public result pages are read, like a browser
//! does, one page per search and only when the user asks. Its `robots.txt`
//! allows this. Every result keeps the credit to MotionBgs and a link to its
//! page. If the site asks for it to stop, remove the source.

use anyhow::Result;

use crate::http::Http;
use crate::source::{MediaKind, Query, Source, Wallpaper};

const SITE: &str = "https://motionbgs.com";

pub fn search(source: &Source, http: &Http, query: &Query) -> Result<Vec<Wallpaper>> {
    let page = query.page.max(1);
    let html = match fetch_page(http, query.text.trim(), page) {
        Ok(html) => html,
        // The page after the last one does not exist.
        Err(_) if page > 1 => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let html = String::from_utf8_lossy(&html).into_owned();
    let mut found = parse_items(&html, source);
    found.retain(|w| w.height == 0 || w.height >= query.min_height);
    Ok(found)
}

fn fetch_page(http: &Http, text: &str, page: u32) -> Result<Vec<u8>> {
    if text.is_empty() {
        let url = if page == 1 {
            format!("{SITE}/tag:anime/")
        } else {
            format!("{SITE}/tag:anime/{page}/")
        };
        return http.get(&url, &[]);
    }
    let q = ("q".to_string(), text.to_string());
    let first = http.get(&format!("{SITE}/search"), std::slice::from_ref(&q))?;
    if page == 1 {
        return Ok(first);
    }
    // A word that is a tag redirects to the page of that tag, which is paged by path.
    if let Some(base) = tag_base(&String::from_utf8_lossy(&first)) {
        return http.get(&format!("{base}{page}/"), &[]);
    }
    http.get(&format!("{SITE}/search"), &[q, ("page".to_string(), page.to_string())])
}

/// The address of a tag page without its page number, found from the link to page 2.
fn tag_base(html: &str) -> Option<String> {
    const MARK: &str = "href=https://motionbgs.com/tag:";
    html.match_indices(MARK).find_map(|(at, _)| {
        let link = html[at + 5..].split([' ', '>']).next()?;
        link.strip_suffix("2/").map(str::to_string)
    })
}

/// The text between `start` and the first of `ends` after it.
fn between<'a>(text: &'a str, start: &str, ends: &[char]) -> Option<&'a str> {
    let from = text.find(start)? + start.len();
    let rest = &text[from..];
    Some(&rest[..rest.find(ends).unwrap_or(rest.len())])
}

pub fn parse_items(html: &str, source: &Source) -> Vec<Wallpaper> {
    let mut out = Vec::new();
    for chunk in html.split("<a title=\"").skip(1) {
        let Some(title_end) = chunk.find('"') else { continue };
        let Some(slug) = between(chunk, "href=/", &[' ', '>']) else {
            continue;
        };
        let Some(media) = between(chunk, "src=/i/c/364x205/media/", &[' ', '>']) else {
            continue;
        };
        // The first item is the link, so the slug must be a plain word with dashes.
        if slug.is_empty() || !slug.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            continue;
        }
        let Some((id, name)) = media.split_once('/') else {
            continue;
        };
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let label = between(chunk, "<span class=frm>", &['<'])
            .unwrap_or("")
            .trim()
            .to_ascii_uppercase();
        let four_k = label.contains("4K");
        // The picture is named "slug.3840x2160.jpg"; the HD file is 1920x1080.
        let (width, height) = if four_k {
            name.rsplit('.')
                .nth(1)
                .and_then(|d| d.split_once('x'))
                .map_or((3840, 2160), |(w, h)| {
                    (w.parse().unwrap_or(3840), h.parse().unwrap_or(2160))
                })
        } else {
            (1920, 1080)
        };
        let _ = title_end;
        out.push(Wallpaper {
            id: slug.to_string(),
            source_id: source.id.clone(),
            source_name: source.name.clone(),
            preview_url: format!("{SITE}/i/c/960x540/media/{media}"),
            image_url: format!("{SITE}/i/c/1920x1080/media/{media}"),
            page_url: format!("{SITE}/{slug}"),
            width,
            height,
            author: String::new(),
            license: source.response.license.clone(),
            kind: MediaKind::Video,
            video_url: format!("{SITE}/dl/{}/{id}/", if four_k { "4k" } else { "hd" }),
            duration_secs: 0,
            size_bytes: 0,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<link href=https://motionbgs.com/tag:anime/><div class=tmb><a title="Celestial Veil live wallpaper" href=/celestial-veil> <figure><picture><source srcset=/i/c/364x205/media/8626/celestial-veil.3840x2160.jpg.webp type=image/webp><img alt="x" src=/i/c/364x205/media/8626/celestial-veil.3840x2160.jpg width=364></picture></figure> <span class=ttl>Celestial Veil</span> <span class=frm> 4K </span> </a><a title="Old Pond live wallpaper" href=/old-pond> <figure><picture><img alt="x" src=/i/c/364x205/media/12/old-pond.1920x1080.jpg width=364></picture></figure> <span class=frm> HD </span> </a><a title="Menu" href=/page/about> no picture </a></div><a href=https://motionbgs.com/tag:anime/2/>2</a>"#;

    fn source() -> Source {
        Source::parse(include_str!("../sources/motionbgs.toml")).unwrap()
    }

    #[test]
    fn items_carry_credit_page_and_download_links() {
        let items = parse_items(PAGE, &source());
        assert_eq!(items.len(), 2, "{items:?}");
        let first = &items[0];
        assert_eq!(first.id, "celestial-veil");
        assert_eq!(first.page_url, "https://motionbgs.com/celestial-veil");
        assert_eq!(first.video_url, "https://motionbgs.com/dl/4k/8626/");
        assert_eq!((first.width, first.height), (3840, 2160));
        assert_eq!(first.source_name, "MotionBgs");
        assert!(first.preview_url.ends_with("/media/8626/celestial-veil.3840x2160.jpg"));
        assert_eq!(items[1].video_url, "https://motionbgs.com/dl/hd/12/");
        assert_eq!(items[1].height, 1080);
    }

    /// Needs the network: `cargo test -p seetun-core motionbgs -- --ignored`.
    #[test]
    #[ignore]
    fn live_search_finds_wallpapers_and_the_next_page() {
        let http = Http::default();
        let source = source();
        for text in ["anime", "scenery", ""] {
            let one = search(
                &source,
                &http,
                &Query {
                    text: text.into(),
                    page: 1,
                    ..Query::default()
                },
            )
            .unwrap();
            let two = search(
                &source,
                &http,
                &Query {
                    text: text.into(),
                    page: 2,
                    ..Query::default()
                },
            )
            .unwrap();
            println!("{text:?}: page1={} page2={}", one.len(), two.len());
            assert!(!one.is_empty(), "no results for {text:?}");
            // The app drops repeats, so a few shared items between pages are fine.
            assert!(
                two.iter().any(|x| one.iter().all(|w| w.id != x.id)),
                "page 2 is the same as page 1"
            );
        }
    }

    #[test]
    fn tag_pages_are_paged_by_path() {
        assert_eq!(tag_base(PAGE).as_deref(), Some("https://motionbgs.com/tag:anime/"));
        assert_eq!(tag_base("no links"), None);
    }
}
