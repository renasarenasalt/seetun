//! Looks for a newer release on GitHub and installs it: on Windows and Linux by
//! replacing the program file, on macOS by replacing Seetun.app with the one in
//! the new disk image. It is used from the next start.

use std::path::{Path, PathBuf};
use std::process::Command;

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
/// system.
pub fn asset() -> Option<&'static str> {
    if cfg!(windows) {
        Some("seetun.exe")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("seetun-linux-x86_64")
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("Seetun-macos-arm64.dmg")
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
    if cfg!(target_os = "macos") {
        return install_image(&program);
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

/// The Seetun.app a program file is inside of.
fn bundle_of(program: &Path) -> Option<PathBuf> {
    program
        .ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .map(Path::to_path_buf)
}

/// Where the replaced app waits until the next start.
fn old_bundle(bundle: &Path) -> PathBuf {
    bundle.with_file_name(".Seetun.old.app")
}

fn run(program: &str, args: &[&std::ffi::OsStr]) -> Result<()> {
    let output = Command::new(program)
        .args(args)
        .output()
        .with_context(|| format!("could not start {program}"))?;
    if !output.status.success() {
        bail!("{program} failed: {}", String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(())
}

/// Mounts the downloaded disk image, copies its app next to this one and, only
/// once the copy is complete and its signature holds, puts it in place.
fn install_image(image: &[u8]) -> Result<()> {
    let bundle = bundle_of(&std::env::current_exe()?).context("Seetun is not running from Seetun.app")?;
    let work = std::env::temp_dir().join(format!("seetun-update-{}", std::process::id()));
    let mount = work.join("mount");
    std::fs::create_dir_all(&mount)?;
    let file = work.join("Seetun.dmg");
    std::fs::write(&file, image)?;
    run(
        "hdiutil",
        &[
            "attach".as_ref(),
            "-nobrowse".as_ref(),
            "-readonly".as_ref(),
            "-mountpoint".as_ref(),
            mount.as_os_str(),
            file.as_os_str(),
        ],
    )?;
    let outcome = replace_bundle(&mount.join("Seetun.app"), &bundle);
    let _ = run("hdiutil", &["detach".as_ref(), mount.as_os_str()]);
    let _ = std::fs::remove_file(&file);
    outcome
}

fn replace_bundle(source: &Path, bundle: &Path) -> Result<()> {
    let new = bundle.with_file_name(".Seetun.new.app");
    let old = old_bundle(bundle);
    let _ = std::fs::remove_dir_all(&new);
    let copied = run("ditto", &[source.as_os_str(), new.as_os_str()]).and_then(|()| {
        run(
            "codesign",
            &[
                "--verify".as_ref(),
                "--deep".as_ref(),
                "--strict".as_ref(),
                new.as_os_str(),
            ],
        )
    });
    if let Err(error) = copied {
        let _ = std::fs::remove_dir_all(&new);
        return Err(error);
    }
    let _ = std::fs::remove_dir_all(&old);
    std::fs::rename(bundle, &old)?;
    if let Err(error) = std::fs::rename(&new, bundle) {
        std::fs::rename(&old, bundle)?;
        return Err(error.into());
    }
    Ok(())
}

/// Removes what the last update left behind.
pub fn clean_up() {
    if let Ok(target) = std::env::current_exe() {
        if let Some(bundle) = bundle_of(&target) {
            let _ = std::fs::remove_dir_all(old_bundle(&bundle));
        }
        let _ = std::fs::remove_file(target.with_extension("old"));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn versions_compare_by_number() {
        assert!(super::version("v0.10.0") > super::version("0.9.1"));
    }

    #[test]
    fn finds_the_app_around_the_program() {
        let program = std::path::Path::new("/Applications/Seetun.app/Contents/MacOS/seetun");
        assert_eq!(
            super::bundle_of(program).unwrap(),
            std::path::Path::new("/Applications/Seetun.app")
        );
        assert!(super::bundle_of(std::path::Path::new("/usr/bin/seetun")).is_none());
    }
}
