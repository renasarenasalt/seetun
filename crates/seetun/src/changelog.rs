//! The list of changes shown once after an update and kept in Settings.
//!
//! It is read from `CHANGELOG.md` at the root of the repository: a line
//! `## 0.4.0 - 2026-12-19` starts a version and each `- ` line below it is
//! one change.

const TEXT: &str = include_str!("../../../CHANGELOG.md");

/// One version and what changed in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: String,
    pub date: String,
    pub items: Vec<String>,
}

pub fn releases() -> Vec<Release> {
    parse(TEXT)
}

/// What changed in `version`, if the list knows it.
pub fn of(version: &str) -> Option<Release> {
    releases().into_iter().find(|r| r.version == version)
}

fn parse(text: &str) -> Vec<Release> {
    let mut found: Vec<Release> = Vec::new();
    for line in text.lines() {
        if let Some(head) = line.strip_prefix("## ") {
            let (version, date) = head.split_once(" - ").unwrap_or((head, ""));
            found.push(Release {
                version: version.trim().to_string(),
                date: date.trim().to_string(),
                items: Vec::new(),
            });
        } else if let Some(item) = line.strip_prefix("- ") {
            if let Some(last) = found.last_mut() {
                last.items.push(item.trim().to_string());
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_versions_dates_and_items() {
        let found = parse("# Changelog\n\n## 1.2.3 - 2026-01-02\n- one\n- two\n\n## 1.0.0 - 2025-12-31\n- first\n");
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].version, "1.2.3");
        assert_eq!(found[0].date, "2026-01-02");
        assert_eq!(found[0].items, vec!["one", "two"]);
        assert_eq!(found[1].items, vec!["first"]);
    }

    #[test]
    fn the_current_version_is_in_the_list() {
        let current = env!("CARGO_PKG_VERSION");
        let release = of(current).expect("add this version to CHANGELOG.md");
        assert!(!release.items.is_empty());
    }
}
