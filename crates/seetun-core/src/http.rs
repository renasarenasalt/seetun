//! Network access. Everything goes through here so that limits apply everywhere.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, Context, Result};

/// Sites such as Wikimedia ask every app to identify itself.
const USER_AGENT: &str = concat!(
    "Seetun/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/renasarenasalt/seetun)"
);

/// Largest file that will be read into memory (images included).
const MAX_BYTES: u64 = 40 * 1024 * 1024;

/// A reusable HTTP client. Cloning it is cheap.
#[derive(Clone)]
pub struct Http {
    agent: ureq::Agent,
}

impl Default for Http {
    fn default() -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            // Refuse plain http, including after a redirect.
            .https_only(true)
            .user_agent(USER_AGENT)
            .build();
        Self { agent: config.into() }
    }
}

impl Http {
    /// Downloads a URL with the given query parameters.
    pub fn get(&self, url: &str, params: &[(String, String)]) -> Result<Vec<u8>> {
        if !url.starts_with("https://") {
            bail!("only https addresses are allowed: {url}");
        }
        let mut request = self.agent.get(url);
        for (name, value) in params {
            request = request.query(name, value);
        }
        // The error text never includes the parameters, which may hold an API key.
        let mut response = request.call().with_context(|| format!("request to {url} failed"))?;
        response
            .body_mut()
            .with_config()
            .limit(MAX_BYTES)
            .read_to_vec()
            .with_context(|| format!("could not read the answer from {url}"))
    }

    /// Streams a big file to `dest` through `dest.part`, so memory stays small and
    /// a failure never leaves a half file. At most `max_bytes` are accepted.
    pub fn download_to(&self, url: &str, dest: &Path, max_bytes: u64) -> Result<u64> {
        if !url.starts_with("https://") {
            bail!("only https addresses are allowed: {url}");
        }
        // A big file takes longer than the usual 30 seconds, so the timeout is for each step.
        let response = self
            .agent
            .get(url)
            .config()
            .timeout_global(None)
            .timeout_recv_body(Some(Duration::from_secs(60)))
            .build()
            .call()
            .with_context(|| format!("request to {url} failed"))?;
        let (_, mut body) = response.into_parts();
        let mut reader = body.as_reader();
        stream_to(&mut reader, dest, max_bytes)
    }
}

fn partial_path(dest: &Path) -> PathBuf {
    let mut name = dest.as_os_str().to_owned();
    name.push(".part");
    PathBuf::from(name)
}

/// Copies `reader` into `dest.part` and renames it to `dest` when it is complete.
/// The `.part` file is deleted on any error.
pub fn stream_to(reader: &mut dyn Read, dest: &Path, max_bytes: u64) -> Result<u64> {
    let partial = partial_path(dest);
    let result = (|| -> Result<u64> {
        if let Some(folder) = dest.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let mut file = std::fs::File::create(&partial)?;
        let copied = std::io::copy(&mut reader.take(max_bytes + 1), &mut file)?;
        if copied > max_bytes {
            bail!("the file is bigger than the {} MB limit", max_bytes / (1024 * 1024));
        }
        file.flush()?;
        drop(file);
        std::fs::rename(&partial, dest)?;
        Ok(copied)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_keeps_the_file_only_when_complete() {
        let dir = std::env::temp_dir().join(format!("seetun-stream-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let dest = dir.join("a.bin");
        assert_eq!(stream_to(&mut &b"12345"[..], &dest, 10).unwrap(), 5);
        assert!(dest.exists() && !partial_path(&dest).exists());
        let big = dir.join("b.bin");
        assert!(stream_to(&mut &b"123456789012"[..], &big, 10).is_err());
        assert!(!big.exists() && !partial_path(&big).exists());
    }
}
