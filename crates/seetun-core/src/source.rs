//! Wallpaper sources.
//!
//! A source is not code. It is a TOML file that says where to search and where
//! to find each value in the JSON answer. The bundled sources in `sources/` use
//! exactly the same format as user plugins. See `docs/PLUGINS.md`.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::http::Http;

/// What the user is looking for.
#[derive(Debug, Clone, Default)]
pub struct Query {
    pub text: String,
    /// Page number, starting at 1.
    pub page: u32,
    /// Smallest image size wanted, usually the size of the monitor.
    pub min_width: u32,
    pub min_height: u32,
    /// "anime", "games", "minimalist" or "all". Empty means no category.
    pub category: String,
    /// Color to filter by, as `#rrggbb`. Empty means any color.
    pub color: String,
}

impl Query {
    /// The search text as one tag: words joined by underscores, as booru sites expect,
    /// with a wildcard so that "naruto" also finds `naruto_(series)` and `naruto_uzumaki`.
    pub fn tag(&self) -> String {
        let tag = self.text.split_whitespace().collect::<Vec<_>>().join("_");
        if tag.is_empty() || tag.contains('*') {
            tag
        } else {
            format!("{tag}*")
        }
    }
}

/// What a source offers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    #[default]
    Image,
    Video,
}

/// One search result.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wallpaper {
    pub id: String,
    pub source_id: String,
    pub source_name: String,
    /// Small image for the grid.
    pub preview_url: String,
    /// Full size image.
    pub image_url: String,
    /// Web page of the image on the source site, shown as part of the credit.
    pub page_url: String,
    pub width: u32,
    pub height: u32,
    /// Empty when the source does not say who made or uploaded the image.
    pub author: String,
    pub license: String,
    pub kind: MediaKind,
    /// The video file, for `MediaKind::Video`; `image_url` is then the poster.
    pub video_url: String,
    pub duration_secs: u32,
    pub size_bytes: u64,
}

/// The contents of a plugin file.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    /// Unique, lowercase, letters digits and dashes.
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Whether the source is on before the user changes anything.
    #[serde(default)]
    pub enabled_by_default: bool,
    /// `image` (default) or `video`.
    #[serde(default)]
    pub kind: MediaKind,
    /// A reader built into the app, for sites without an API. `motionbgs`, `lw4f` and `wordpress` exist.
    #[serde(default)]
    pub parser: Option<String>,
    pub search: Search,
    pub response: Response,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Search {
    pub url: String,
    /// Results per page, used to compute `{offset}`.
    #[serde(default = "default_page_size")]
    pub page_size: u32,
    /// Query parameters. Values may use `{query}`, `{page}`, `{offset}`,
    /// `{min_width}`, `{min_height}`, `{color}` and `{key}`.
    /// A parameter whose value ends up empty is not sent.
    #[serde(default)]
    pub params: BTreeMap<String, String>,
    /// Parameters that replace the ones above while a category is selected.
    #[serde(default)]
    pub categories: BTreeMap<String, BTreeMap<String, String>>,
    /// Colors the site can filter by, as `rrggbb`. `{color}` becomes the one
    /// closest to what the user picked.
    #[serde(default)]
    pub colors: Vec<String>,
}

fn default_page_size() -> u32 {
    24
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Response {
    /// JSON pointer to the list of results. A list or an object is accepted.
    pub items: String,
    pub fields: Fields,
    /// License shown when a result does not carry its own.
    #[serde(default)]
    pub license: String,
}

/// JSON pointers, relative to one result.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fields {
    pub id: String,
    pub preview: String,
    pub image: String,
    /// Pointer to the web page of the result. Use `page_template` when the site has none.
    pub page: Option<String>,
    /// Address of the page with `{id}` replaced by the id, for sites whose answer has none.
    pub page_template: Option<String>,
    pub width: Option<String>,
    pub height: Option<String>,
    pub author: Option<String>,
    pub license: Option<String>,
    /// Video sources only: pointer to the video file. Either this or
    /// `video_template` is required there.
    pub video: Option<String>,
    /// Video sources only: address of the video with `{id}` replaced by the id.
    pub video_template: Option<String>,
    /// Video sources only: length in seconds.
    pub duration: Option<String>,
    /// Video sources only: size in bytes.
    pub size: Option<String>,
}

/// Sources that ship with the app.
const BUNDLED: [&str; 3] = [
    include_str!("../sources/wallhaven.toml"),
    include_str!("../sources/motionbgs.toml"),
    include_str!("../sources/livewallpapers4free.toml"),
];

impl Source {
    /// Reads and validates a plugin file.
    pub fn parse(text: &str) -> Result<Self> {
        let source: Source = toml::from_str(text).context("not a valid plugin file")?;
        let id_ok = !source.id.is_empty()
            && source
                .id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !id_ok {
            bail!("the id may only use lowercase letters, digits and dashes");
        }
        if !source.search.url.starts_with("https://") {
            bail!("the search url must start with https://");
        }
        let fields = &source.response.fields;
        if source.kind == MediaKind::Video && fields.video.is_none() && fields.video_template.is_none() {
            bail!("a video source needs `video` or `video_template` in [response.fields]");
        }
        if fields.page.is_none() && fields.page_template.is_none() {
            bail!("[response.fields] needs `page` or `page_template`");
        }
        for template in [&fields.page_template, &fields.video_template].into_iter().flatten() {
            if !template.starts_with("https://") {
                bail!("a template must start with https://");
            }
        }
        Ok(source)
    }

    /// True when the plugin needs the user's own API key.
    pub fn needs_key(&self) -> bool {
        self.search.params.values().any(|v| v.contains("{key}"))
    }

    /// Runs a search. `key` is the user's API key for this source, if any.
    pub fn search(&self, http: &Http, query: &Query, key: Option<&str>) -> Result<Vec<Wallpaper>> {
        let key = key.unwrap_or("");
        if self.needs_key() && key.is_empty() {
            bail!("{} needs an API key; add it to the settings file", self.name);
        }
        if let Some(parser) = &self.parser {
            return match parser.as_str() {
                "motionbgs" => crate::motionbgs::search(self, http, query),
                "lw4f" => crate::lw4f::search(self, http, query),
                "wordpress" => crate::wordpress::search(self, http, query),
                other => bail!("{}: unknown parser \"{other}\"", self.name),
            };
        }
        let body = http.get(&self.search.url, &self.params(query, key))?;
        let json: Value =
            serde_json::from_slice(&body).with_context(|| format!("{} did not answer with JSON", self.name))?;
        // Some APIs answer 200 with an error message, such as a busy search server.
        if let Some(info) = json.pointer("/error/info").and_then(Value::as_str) {
            bail!("{} answered with an error: {info}", self.name);
        }
        Ok(self.results(&json, query))
    }

    /// True when the source has its own way of searching a category.
    pub fn has_category(&self, name: &str) -> bool {
        self.search.categories.contains_key(name)
    }

    /// Fills the placeholders in the query parameters.
    pub fn params(&self, query: &Query, key: &str) -> Vec<(String, String)> {
        let offset = query.page.saturating_sub(1).saturating_mul(self.search.page_size);
        let color = self.nearest_color(&query.color);
        let mut templates = self.search.params.clone();
        if let Some(overrides) = self.search.categories.get(&query.category) {
            templates.extend(overrides.clone());
        }
        templates
            .into_iter()
            .filter_map(|(name, template)| {
                // The search text is inserted last, so that text such as "{key}"
                // typed in the search box is sent as is and never expanded.
                let value = template
                    .replace("{page}", &query.page.to_string())
                    .replace("{offset}", &offset.to_string())
                    .replace("{min_width}", &query.min_width.to_string())
                    .replace("{min_height}", &query.min_height.to_string())
                    .replace("{color}", &color)
                    .replace("{key}", key)
                    .replace("{tag}", &query.tag())
                    .replace("{query}", &query.text);
                let value = value.trim().to_string();
                (!value.is_empty()).then_some((name, value))
            })
            .collect()
    }

    /// The color of this source closest to `wanted`, or nothing.
    fn nearest_color(&self, wanted: &str) -> String {
        let Some(wanted) = rgb(wanted) else {
            return String::new();
        };
        let distance = |c: &&String| {
            rgb(c).map_or(u32::MAX, |c| {
                c.iter().zip(wanted).map(|(a, b)| u32::from(a.abs_diff(b)).pow(2)).sum()
            })
        };
        self.search
            .colors
            .iter()
            .min_by_key(distance)
            .cloned()
            .unwrap_or_default()
    }

    /// Turns the JSON answer into wallpapers, skipping incomplete or too small ones.
    pub fn results(&self, json: &Value, query: &Query) -> Vec<Wallpaper> {
        let items: Vec<&Value> = match json.pointer(&self.response.items) {
            Some(Value::Array(list)) => list.iter().collect(),
            Some(Value::Object(map)) => map.values().collect(),
            _ => Vec::new(),
        };
        let fields = &self.response.fields;
        items
            .into_iter()
            .filter_map(|item| {
                let text = |pointer: &str| match item.pointer(pointer) {
                    Some(Value::String(s)) => s.clone(),
                    Some(Value::Number(n)) => n.to_string(),
                    _ => String::new(),
                };
                let optional = |pointer: &Option<String>| pointer.as_deref().map(text).unwrap_or_default();
                let id = text(&fields.id);
                let filled = |template: &Option<String>| {
                    template
                        .as_deref()
                        .map(|t| t.replace("{id}", &encode_path(&id)))
                        .unwrap_or_default()
                };
                let from = |pointer: &Option<String>, template: &Option<String>| {
                    let value = optional(pointer);
                    if value.is_empty() {
                        filled(template)
                    } else {
                        value
                    }
                };
                let license = optional(&fields.license);
                let wallpaper = Wallpaper {
                    id: id.clone(),
                    source_id: self.id.clone(),
                    source_name: self.name.clone(),
                    preview_url: text(&fields.preview),
                    image_url: text(&fields.image),
                    page_url: from(&fields.page, &fields.page_template),
                    width: optional(&fields.width).parse().unwrap_or(0),
                    height: optional(&fields.height).parse().unwrap_or(0),
                    author: strip_html(&optional(&fields.author)),
                    license: if license.is_empty() {
                        self.response.license.clone()
                    } else {
                        license
                    },
                    kind: self.kind,
                    video_url: from(&fields.video, &fields.video_template),
                    duration_secs: optional(&fields.duration)
                        .parse::<f64>()
                        .map_or(0, |s| s.max(0.0) as u32),
                    size_bytes: optional(&fields.size).parse().unwrap_or(0),
                };
                let video_ok = self.kind == MediaKind::Image
                    || (wallpaper.video_url.starts_with("https://") && playable_extension(&wallpaper.video_url));
                let complete = video_ok
                    && !wallpaper.id.is_empty()
                    && wallpaper.preview_url.starts_with("https://")
                    && wallpaper.image_url.starts_with("https://")
                    && wallpaper.page_url.starts_with("https://");
                // A size of 0 means the source did not tell us, so keep it.
                let too_small = (wallpaper.width != 0 && wallpaper.width < query.min_width)
                    || (wallpaper.height != 0 && wallpaper.height < query.min_height);
                (complete && !too_small).then_some(wallpaper)
            })
            .collect()
    }
}

/// True unless the address names a file type the player cannot play (GIF, ZIP...).
/// Addresses with no file type are kept: the download checks the real data.
fn playable_extension(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or("");
    let name = path.rsplit('/').next().unwrap_or("");
    match name.rsplit_once('.') {
        Some((_, ext)) if (1..=5).contains(&ext.len()) => {
            ext.eq_ignore_ascii_case("mp4") || ext.eq_ignore_ascii_case("webm")
        }
        _ => true,
    }
}

/// Escapes what is not safe in a web address path.
fn encode_path(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Reads "#rrggbb" or "rrggbb".
pub fn rgb(text: &str) -> Option<[u8; 3]> {
    let hex = text.strip_prefix('#').unwrap_or(text);
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some([channel(0)?, channel(2)?, channel(4)?])
}

/// Some sites return the author as a snippet of HTML. Keep only the text.
fn strip_html(value: &str) -> String {
    let mut out = String::new();
    let mut inside_tag = false;
    for c in value.chars() {
        match c {
            '<' => inside_tag = true,
            '>' => inside_tag = false,
            _ if !inside_tag => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Loads the bundled sources and every `.toml` file in the plugin folder.
///
/// Returns the sources and a list of problems to show the user. A broken plugin
/// never stops the app, and a plugin cannot replace a source with the same id.
pub fn load_all(plugin_dir: &Path) -> (Vec<Source>, Vec<String>) {
    let mut sources: Vec<Source> = BUNDLED
        .iter()
        .map(|text| Source::parse(text).expect("bundled sources are tested"))
        .collect();
    let mut problems = Vec::new();
    let mut files: Vec<_> = std::fs::read_dir(plugin_dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "toml"))
        .collect();
    files.sort();
    for path in files {
        let loaded = std::fs::read_to_string(&path)
            .map_err(anyhow::Error::from)
            .and_then(|text| Source::parse(&text));
        match loaded {
            Ok(source) if sources.iter().any(|s| s.id == source.id) => {
                problems.push(format!("{}: the id \"{}\" is already used", path.display(), source.id))
            }
            Ok(source) => sources.push(source),
            Err(error) => problems.push(format!("{}: {error:#}", path.display())),
        }
    }
    (sources, problems)
}

/// True for a source that is part of Seetun, which can be turned off but not removed.
pub fn is_bundled(id: &str) -> bool {
    BUNDLED
        .iter()
        .filter_map(|text| Source::parse(text).ok())
        .any(|s| s.id == id)
}

/// Checks a plugin file and copies it into the plugin folder, named after its id.
///
/// `known` are the ids in use, so that a plugin cannot replace a source.
pub fn install_plugin(plugin_dir: &Path, file: &Path, known: &[String]) -> Result<Source> {
    let text = std::fs::read_to_string(file).with_context(|| format!("{} could not be read", file.display()))?;
    install_plugin_text(plugin_dir, text, known)
}

/// Like `install_plugin`, for a plugin whose text is already in memory.
pub fn install_plugin_text(plugin_dir: &Path, text: String, known: &[String]) -> Result<Source> {
    let source = Source::parse(&text)?;
    if known.contains(&source.id) {
        bail!("a source called \"{}\" is already installed", source.id);
    }
    std::fs::create_dir_all(plugin_dir)?;
    std::fs::write(plugin_dir.join(format!("{}.toml", source.id)), text)?;
    Ok(source)
}

/// Removes the plugin file of `id`. A built-in source is refused.
pub fn remove_plugin(plugin_dir: &Path, id: &str) -> Result<()> {
    if is_bundled(id) {
        bail!("\"{id}\" is built in: turn it off instead");
    }
    for entry in std::fs::read_dir(plugin_dir)?.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "toml") {
            let found = std::fs::read_to_string(&path)
                .ok()
                .and_then(|text| Source::parse(&text).ok())
                .is_some_and(|s| s.id == id);
            if found {
                std::fs::remove_file(&path)?;
                return Ok(());
            }
        }
    }
    bail!("the plugin \"{id}\" was not found")
}

/// The files that a source downloaded into `folder`: their names start with `<id>-`.
pub fn downloads_of(folder: &Path, id: &str) -> Vec<(std::path::PathBuf, u64)> {
    let prefix = format!("{id}-");
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(&prefix))
        .filter_map(|e| Some((e.path(), e.metadata().ok().filter(|m| m.is_file())?.len())))
        .collect()
}
