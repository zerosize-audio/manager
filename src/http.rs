//! A small blocking HTTP client for the GitHub API, raw files and downloads.

use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

use serde::de::DeserializeOwned;

#[derive(Clone)]
pub struct Client {
    agent: ureq::Agent,
    token: Option<String>,
}

#[derive(Debug)]
pub enum Error {
    /// GitHub refused for the hour: too many requests without a token.
    RateLimited,
    NotFound,
    Status(u16),
    Network(String),
    Io(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::RateLimited => write!(f, "GitHub rate limit reached, try again later"),
            Self::NotFound => write!(f, "not found"),
            Self::Status(s) => write!(f, "server answered {s}"),
            Self::Network(e) => write!(f, "network: {e}"),
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

const USER_AGENT: &str = concat!("zerosize-manager/", env!("CARGO_PKG_VERSION"));

impl Client {
    pub fn new() -> Self {
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_per_read(Some(Duration::from_secs(30)))
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                    .build(),
            )
            .build();
        // An optional token lifts GitHub's limit of 60 API requests an hour.
        let token = ["ZEROSIZE_GITHUB_TOKEN", "GITHUB_TOKEN"]
            .iter()
            .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()));
        Self {
            agent: config.into(),
            token,
        }
    }

    fn get(&self, url: &str) -> Result<ureq::http::Response<ureq::Body>, Error> {
        let mut req = self.agent.get(url).header("User-Agent", USER_AGENT);
        if url.starts_with("https://api.github.com/") {
            req = req
                .header("Accept", "application/vnd.github+json")
                .header("X-GitHub-Api-Version", "2022-11-28");
            if let Some(t) = &self.token {
                req = req.header("Authorization", &format!("Bearer {t}"));
            }
        }
        let resp = req.call().map_err(|e| Error::Network(e.to_string()))?;
        let status = resp.status().as_u16();
        match status {
            200..=299 => Ok(resp),
            404 => Err(Error::NotFound),
            403 | 429
                if resp
                    .headers()
                    .get("x-ratelimit-remaining")
                    .is_some_and(|v| v == "0")
                    || status == 429 =>
            {
                Err(Error::RateLimited)
            }
            _ => Err(Error::Status(status)),
        }
    }

    pub fn json<T: DeserializeOwned>(&self, url: &str) -> Result<T, Error> {
        let mut resp = self.get(url)?;
        resp.body_mut()
            .with_config()
            .limit(32 * 1024 * 1024)
            .read_json()
            .map_err(|e| Error::Network(e.to_string()))
    }

    pub fn text(&self, url: &str) -> Result<String, Error> {
        let mut resp = self.get(url)?;
        resp.body_mut()
            .with_config()
            .limit(8 * 1024 * 1024)
            .read_to_string()
            .map_err(|e| Error::Network(e.to_string()))
    }

    pub fn bytes(&self, url: &str) -> Result<Vec<u8>, Error> {
        let mut resp = self.get(url)?;
        resp.body_mut()
            .with_config()
            .limit(64 * 1024 * 1024)
            .read_to_vec()
            .map_err(|e| Error::Network(e.to_string()))
    }

    /// Downloads `url` to `dest`, calling `progress(done, total)` as it goes; `total` is 0
    /// when the server does not say. Writes to a temporary file and renames it at the end,
    /// so `dest` is only ever complete.
    pub fn download(
        &self,
        url: &str,
        dest: &Path,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<(), Error> {
        let mut resp = self.get(url)?;
        let total = resp
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok()?.parse().ok())
            .unwrap_or(0);
        if let Some(dir) = dest.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let part = dest.with_extension("part");
        let mut file = std::fs::File::create(&part)?;
        let mut reader = resp.body_mut().as_reader();
        let mut buf = vec![0; 256 * 1024];
        let mut done = 0;
        progress(0, total);
        loop {
            let n = reader
                .read(&mut buf)
                .map_err(|e| Error::Network(e.to_string()))?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])?;
            done += n as u64;
            progress(done, total);
        }
        file.flush()?;
        drop(file);
        if total != 0 && done != total {
            let _ = std::fs::remove_file(&part);
            return Err(Error::Network(format!(
                "download stopped at {done} of {total} bytes"
            )));
        }
        std::fs::rename(&part, dest)?;
        Ok(())
    }
}
