//! Turns an address that the user pastes into a plugin.
//!
//! Two kinds of address work: a plugin file (`.toml`, also a GitHub page of
//! one), and a WordPress site, whose posts are read through its public API
//! when its `robots.txt` allows it. Anything else is explained, not guessed.

use anyhow::{anyhow, bail, Context, Result};

use crate::http::Http;
use crate::source::{MediaKind, Source};
use crate::wordpress;

/// A plugin file is a few kilobytes; anything bigger is not one.
const MAX_PLUGIN_BYTES: usize = 64 * 1024;

/// Returns the text of a plugin for `link`, checked and ready to install.
pub fn plugin_from_link(http: &Http, link: &str) -> Result<String> {
    let link = link.trim();
    let Some(rest) = link.strip_prefix("https://") else {
        bail!("Enter a full address that starts with https://");
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if !host.contains('.') || host.contains('@') {
        bail!("Enter a full address that starts with https://");
    }
    let path = rest[host.len()..].split(['?', '#']).next().unwrap_or("");
    if path.to_ascii_lowercase().ends_with(".toml") {
        return plugin_file(http, link);
    }
    wordpress_site(http, host)
}

/// Downloads a plugin file; a GitHub page of the file is read from its raw address.
fn plugin_file(http: &Http, link: &str) -> Result<String> {
    let raw = raw_address(link);
    let body = http.get(&raw, &[]).context("the plugin file could not be downloaded")?;
    if body.len() > MAX_PLUGIN_BYTES {
        bail!("that file is too big to be a plugin");
    }
    let text = String::from_utf8(body).map_err(|_| anyhow!("that file is not text"))?;
    Source::parse(&text)?;
    Ok(text)
}

/// `github.com/u/r/blob/main/x.toml` becomes the raw file.
pub fn raw_address(link: &str) -> String {
    if let Some(rest) = link.strip_prefix("https://github.com/") {
        let parts: Vec<&str> = rest.splitn(4, '/').collect();
        if parts.len() == 4 && parts[2] == "blob" {
            return format!(
                "https://raw.githubusercontent.com/{}/{}/{}",
                parts[0], parts[1], parts[3]
            );
        }
    }
    link.to_string()
}

fn wordpress_site(http: &Http, host: &str) -> Result<String> {
    let origin = format!("https://{host}");
    let posts_url = format!("{origin}/wp-json/wp/v2/posts");
    if let Ok(robots) = http.get(&format!("{origin}/robots.txt"), &[]) {
        if !wordpress::robots_allows(&String::from_utf8_lossy(&robots), "/wp-json/wp/v2/posts") {
            bail!("{host} asks apps not to read its posts (robots.txt), so Seetun leaves it alone");
        }
    }
    let params = [
        ("per_page".to_string(), "8".to_string()),
        ("_fields".to_string(), "id,slug,link,title,content".to_string()),
    ];
    let body = http.get(&posts_url, &params).map_err(|_| {
        anyhow!("{host} gives no plugin file and no WordPress feed. Ask its author for a plugin file, or open it in your browser and drag the files in")
    })?;
    let posts = wordpress::posts_of(&body)?;
    let (mut videos, mut pictures) = (0, 0);
    for post in &posts {
        let content = post.pointer("/content/rendered").and_then(|c| c.as_str()).unwrap_or("");
        let media = wordpress::media_of(content, &origin);
        if media.picture.is_none() {
            continue;
        }
        if media.video.is_some() {
            videos += 1;
        } else {
            pictures += 1;
        }
    }
    if videos + pictures == 0 {
        bail!("{host} is a WordPress site, but its posts have no images or videos that Seetun can read");
    }
    let kind = if videos * 2 >= videos + pictures {
        MediaKind::Video
    } else {
        MediaKind::Image
    };
    let text = plugin_text(host, kind);
    Source::parse(&text)?;
    Ok(text)
}

/// The id of a plugin made for a site: `wp-` and the host with dashes.
pub fn id_for(host: &str) -> String {
    let mut id = String::from("wp-");
    for c in host.to_ascii_lowercase().chars() {
        let c = if c.is_ascii_alphanumeric() { c } else { '-' };
        if !(c == '-' && id.ends_with('-')) {
            id.push(c);
        }
    }
    id.truncate(40);
    id.trim_end_matches('-').to_string()
}

fn plugin_text(host: &str, kind: MediaKind) -> String {
    let (kind_word, video_line) = match kind {
        MediaKind::Video => ("video", format!("video_template = \"https://{host}/?p={{id}}\"\n")),
        MediaKind::Image => ("image", String::new()),
    };
    format!(
        "# Made by Seetun from the address of {host}. It reads the site's public WordPress API.\n\
         id = \"{id}\"\n\
         name = \"{host}\"\n\
         description = \"Posts of {host} (found from a link)\"\n\
         enabled_by_default = true\n\
         kind = \"{kind_word}\"\n\
         parser = \"wordpress\"\n\n\
         [search]\n\
         url = \"https://{host}/wp-json/wp/v2/posts\"\n\n\
         [response]\n\
         items = \"\"\n\
         license = \"From {host}; it belongs to its authors. Check the site's terms; personal use, with credit\"\n\n\
         [response.fields]\n\
         id = \"/id\"\n\
         preview = \"/preview\"\n\
         image = \"/image\"\n\
         page_template = \"https://{host}/?p={{id}}\"\n\
         {video_line}",
        id = id_for(host)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_pages_become_raw_files() {
        assert_eq!(
            raw_address("https://github.com/me/plugins/blob/main/a/b.toml"),
            "https://raw.githubusercontent.com/me/plugins/main/a/b.toml"
        );
        assert_eq!(raw_address("https://example.com/a.toml"), "https://example.com/a.toml");
    }

    #[test]
    fn made_plugins_are_valid() {
        for kind in [MediaKind::Image, MediaKind::Video] {
            let source = Source::parse(&plugin_text("walls.example.com", kind)).unwrap();
            assert_eq!(source.id, "wp-walls-example-com");
            assert_eq!(source.kind, kind);
            assert_eq!(source.parser.as_deref(), Some("wordpress"));
        }
    }

    #[test]
    fn ids_are_short_and_clean() {
        assert_eq!(id_for("Sub.Site-Name.org"), "wp-sub-site-name-org");
        assert!(id_for(&"a".repeat(80)).len() <= 40);
    }

    #[test]
    fn bad_addresses_are_explained() {
        let http = Http::default();
        assert!(plugin_from_link(&http, "http://a.b/")
            .unwrap_err()
            .to_string()
            .contains("https://"));
        assert!(plugin_from_link(&http, "https://localhost")
            .unwrap_err()
            .to_string()
            .contains("https://"));
    }

    #[test]
    #[ignore = "needs the network"]
    fn live_a_wordpress_site_and_a_site_without_a_feed() {
        let http = Http::default();
        // Its videos are behind download buttons, not in the posts: it has its own reader.
        let error = plugin_from_link(&http, "https://livewallpapers4free.com/some/page")
            .unwrap_err()
            .to_string();
        assert!(error.contains("Seetun can read"), "{error}");
        let text = plugin_from_link(&http, "https://wptavern.com/").unwrap();
        let source = Source::parse(&text).unwrap();
        println!("kind {:?}", source.kind);
        let found = source
            .search(
                &http,
                &crate::source::Query {
                    page: 1,
                    ..Default::default()
                },
                None,
            )
            .unwrap();
        println!(
            "generic reader found {} results; first: {:?}",
            found.len(),
            found.first().map(|w| (&w.preview_url, &w.image_url, &w.page_url))
        );
        assert!(!found.is_empty());
        let error = plugin_from_link(&http, "https://example.com").unwrap_err().to_string();
        println!("{error}");
        assert!(error.contains("no WordPress feed"));
    }
}
