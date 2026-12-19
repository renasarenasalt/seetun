//! Looks for a newer release on GitHub and, on Windows and Linux, installs it by
//! replacing the program file.
//! The new file is used from the next start.

use anyhow::{bail, Context, Result};
use seetun_core::http::Http;
use sha2::{Digest, Sha256};

const LATEST: &str = "https://api.github.com/repos/renasarenasalt/seetun/releases/latest";
const DOWNLOAD: &str = "https://github.com/renasarenasalt/seetun/releases/download";

/// "v0.2.0" or "0.2.0" as numbers that can be compared.
fn version(text: &str) -> Vec<u32> {
    text.trim_start_matches('v')
        .split('.')
        .filter_map(|p| p.parse().ok())
        .collect()
}

/// The tag of a release newer than this program, if there is one.
pub fn newer(http: &Http) -> Result<Option<String>> {
    let answer = http.get(LATEST, &[])?;
    let json: serde_json::Value = serde_json::from_slice(&answer).context("GitHub did not answer with JSON")?;
    let tag = json["tag_name"].as_str().context("no release found")?;
    // The tag goes into an address, so accept only digits and dots.
    let plain = tag
        .trim_start_matches('v')
        .chars()
        .all(|c| c.is_ascii_digit() || c == '.');
    Ok((plain && version(tag) > version(env!("CARGO_PKG_VERSION"))).then(|| tag.to_string()))
}

/// The release file that replaces this program, if one is published for this
/// system. macOS updates come as a new disk image, installed by hand.
pub fn asset() -> Option<&'static str> {
    if cfg!(windows) {
        Some("seetun.exe")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("seetun-linux-x86_64")
    } else {
        None
    }
}

/// Downloads that release, checks it against its published checksum and puts it
/// in place of the running program.
pub fn install(http: &Http, tag: &str) -> Result<()> {
    let Some(asset) = asset() else {
        bail!("automatic installation is not available on this system");
    };
    let program = http.get(&format!("{DOWNLOAD}/{tag}/{asset}"), &[])?;
    let published = http.get(&format!("{DOWNLOAD}/{tag}/{asset}.sha256"), &[])?;
    let published = String::from_utf8_lossy(&published).to_ascii_lowercase();
    let actual: String = Sha256::digest(&program).iter().map(|b| format!("{b:02x}")).collect();
    if published.split_whitespace().next() != Some(actual.as_str()) {
        bail!("the download does not match its checksum");
    }
    let target = std::env::current_exe()?;
    let new = target.with_extension("new");
    let old = target.with_extension("old");
    std::fs::write(&new, program)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755))?;
    }
    let _ = std::fs::remove_file(&old);
    // A running program can be renamed, though not overwritten.
    std::fs::rename(&target, &old)?;
    if let Err(error) = std::fs::rename(&new, &target) {
        std::fs::rename(&old, &target)?;
        return Err(error.into());
    }
    Ok(())
}

/// Removes what the last update left behind.
pub fn clean_up() {
    if let Ok(target) = std::env::current_exe() {
        let _ = std::fs::remove_file(target.with_extension("old"));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn versions_compare_by_number() {
        assert!(super::version("v0.10.0") > super::version("0.9.1"));
    }
}
