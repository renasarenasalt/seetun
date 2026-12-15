//! Network access. Everything goes through here so that limits apply everywhere.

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
}
