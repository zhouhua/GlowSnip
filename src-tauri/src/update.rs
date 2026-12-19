//! Check GitHub Releases or a CDN JSON feed. Never install a package silently.
use crate::session::Result;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

const DAY: u64 = 86_400;

#[derive(Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    feed: String,
    #[serde(default = "enabled")]
    auto: bool,
    #[serde(default)]
    skip: String,
    #[serde(default)]
    checked: u64,
}

fn enabled() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Self {
            feed: String::new(),
            auto: true,
            skip: String::new(),
            checked: 0,
        }
    }
}

#[derive(Clone, Serialize)]
pub struct Status {
    feed: String,
    auto: bool,
    skip: String,
    current: String,
    latest: String,
    url: String,
    notes: String,
    newer: bool,
}

#[derive(Clone)]
pub(crate) struct Found {
    version: String,
    url: String,
    notes: String,
}

static LAST: Mutex<Option<Found>> = Mutex::new(None);

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn root(app: &AppHandle) -> Result<PathBuf> {
    app.path().app_data_dir().map_err(|_| "storage")
}

fn path(app: &AppHandle) -> Result<PathBuf> {
    Ok(root(app)?.join("update.json"))
}

fn load(app: &AppHandle) -> Config {
    path(app)
        .ok()
        .and_then(|file| fs::read(file).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save(app: &AppHandle, config: &Config) -> Result<()> {
    let dir = root(app)?;
    fs::create_dir_all(&dir).map_err(|_| "storage")?;
    fs::write(
        dir.join("update.json"),
        serde_json::to_vec_pretty(config).map_err(|_| "storage")?,
    )
    .map_err(|_| "storage")
}

pub fn current() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

pub fn feed_url(feed: &str) -> Result<String> {
    let feed = feed.trim();
    if feed.is_empty() {
        return Err("updateUrl");
    }
    if feed.len() > 500 || feed.contains('@') || feed.chars().any(char::is_whitespace) {
        return Err("updateUrl");
    }
    if let Some(repo) = github_repo(feed) {
        return Ok(format!(
            "https://api.github.com/repos/{repo}/releases/latest"
        ));
    }
    crate::translate::endpoint(feed).map_err(|_| "updateUrl")?;
    Ok(feed.to_string())
}

fn github_repo(feed: &str) -> Option<String> {
    let raw = feed
        .strip_prefix("https://github.com/")
        .or_else(|| feed.strip_prefix("github.com/"))
        .unwrap_or(feed);
    let raw = raw.trim_end_matches('/');
    let raw = raw.strip_suffix("/releases").unwrap_or(raw);
    let raw = raw.strip_suffix("/releases/latest").unwrap_or(raw);
    let mut parts = raw.split('/');
    let owner = parts.next()?;
    let repo = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    let ok = |part: &str| {
        !part.is_empty()
            && part.len() <= 100
            && part
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
    };
    let github = !feed.contains("://") || feed.starts_with("https://github.com/");
    if github && ok(owner) && ok(repo) {
        Some(format!("{owner}/{repo}"))
    } else {
        None
    }
}

pub(crate) fn parse_release(body: &str) -> Result<Found> {
    let value: serde_json::Value = serde_json::from_str(body).map_err(|_| "update")?;
    if let Some(tag) = value.get("tag_name").and_then(|v| v.as_str()) {
        let url = value
            .get("html_url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if url.is_empty() {
            return Err("update");
        }
        return Ok(Found {
            version: normalize(tag),
            url,
            notes: value
                .get("body")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .chars()
                .take(2000)
                .collect(),
        });
    }
    let version = value
        .get("version")
        .and_then(|v| v.as_str())
        .ok_or("update")?;
    let url = value.get("url").and_then(|v| v.as_str()).ok_or("update")?;
    if url.is_empty() {
        return Err("update");
    }
    crate::translate::endpoint(url).map_err(|_| "update")?;
    Ok(Found {
        version: normalize(version),
        url: url.to_string(),
        notes: value
            .get("notes")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .chars()
            .take(2000)
            .collect(),
    })
}

fn normalize(version: &str) -> String {
    version.trim().trim_start_matches('v').to_string()
}

pub fn newer(latest: &str, current: &str) -> bool {
    parts(latest) > parts(current)
}

fn parts(version: &str) -> Vec<u64> {
    normalize(version)
        .split(|ch: char| !ch.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .map(|part| part.parse().unwrap_or(0))
        .collect()
}

fn status_of(config: &Config, found: Option<&Found>) -> Status {
    let current = current();
    let latest = found.map(|item| item.version.clone()).unwrap_or_default();
    let newer =
        found.is_some_and(|item| newer(&item.version, &current) && item.version != config.skip);
    Status {
        feed: config.feed.clone(),
        auto: config.auto,
        skip: config.skip.clone(),
        current,
        latest,
        url: found.map(|item| item.url.clone()).unwrap_or_default(),
        notes: found.map(|item| item.notes.clone()).unwrap_or_default(),
        newer,
    }
}

fn fetch(feed: &str) -> Result<Found> {
    let url = feed_url(feed)?;
    let body = crate::http::get(
        &url,
        &[
            ("Accept", "application/vnd.github+json, application/json"),
            ("User-Agent", "GlowSnip"),
        ],
    )?;
    parse_release(&body)
}

pub fn start(app: &AppHandle) {
    if cfg!(feature = "smoke-test") {
        return;
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(8));
        loop {
            let config = load(&handle);
            if config.auto
                && !config.feed.trim().is_empty()
                && now().saturating_sub(config.checked) >= DAY
            {
                if let Ok(found) = fetch(&config.feed) {
                    if let Ok(mut last) = LAST.lock() {
                        *last = Some(found.clone());
                    }
                    let mut next = config;
                    next.checked = now();
                    let _ = save(&handle, &next);
                    let status = status_of(&next, Some(&found));
                    if status.newer {
                        let _ = handle.emit_to("main", "update-available", status);
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
    });
}

fn home(window: &WebviewWindow) -> Result<()> {
    if window.label() == "main" {
        Ok(())
    } else {
        Err("denied")
    }
}

#[tauri::command]
pub fn update_config(window: WebviewWindow) -> Result<Status> {
    home(&window)?;
    let config = load(window.app_handle());
    let last = LAST.lock().ok().and_then(|slot| slot.clone());
    Ok(status_of(&config, last.as_ref()))
}

#[tauri::command]
pub fn update_save(window: WebviewWindow, feed: String, auto: bool) -> Result<Status> {
    home(&window)?;
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let feed = feed.trim().to_string();
    if !feed.is_empty() {
        feed_url(&feed)?;
    }
    let mut config = load(window.app_handle());
    config.feed = feed;
    config.auto = auto;
    save(window.app_handle(), &config)?;
    let last = LAST.lock().ok().and_then(|slot| slot.clone());
    Ok(status_of(&config, last.as_ref()))
}

#[tauri::command]
pub fn update_check(window: WebviewWindow) -> Result<Status> {
    home(&window)?;
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let mut config = load(window.app_handle());
    if config.feed.trim().is_empty() {
        return Err("updateUrl");
    }
    let found = fetch(&config.feed)?;
    if let Ok(mut last) = LAST.lock() {
        *last = Some(found.clone());
    }
    config.checked = now();
    save(window.app_handle(), &config)?;
    Ok(status_of(&config, Some(&found)))
}

#[tauri::command]
pub fn update_skip(window: WebviewWindow, version: String) -> Result<Status> {
    home(&window)?;
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let mut config = load(window.app_handle());
    config.skip = normalize(&version);
    save(window.app_handle(), &config)?;
    let last = LAST.lock().ok().and_then(|slot| slot.clone());
    Ok(status_of(&config, last.as_ref()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_github_and_cdn_feeds() {
        assert_eq!(
            feed_url("octo/glowsnip").unwrap(),
            "https://api.github.com/repos/octo/glowsnip/releases/latest"
        );
        assert_eq!(
            feed_url("https://github.com/octo/glowsnip").unwrap(),
            "https://api.github.com/repos/octo/glowsnip/releases/latest"
        );
        assert_eq!(
            feed_url("https://cdn.example/glowsnip.json").unwrap(),
            "https://cdn.example/glowsnip.json"
        );
        assert!(feed_url("http://cdn.example/glowsnip.json").is_err());
        assert!(feed_url("").is_err());
    }

    #[test]
    fn reads_github_and_cdn_payloads() {
        let github = parse_release(
            r#"{"tag_name":"v0.24.0","html_url":"https://github.com/octo/glowsnip/releases/tag/v0.24.0","body":"notes"}"#,
        )
        .unwrap();
        assert_eq!(github.version, "0.24.0");
        let cdn = parse_release(
            r#"{"version":"0.24.0","url":"https://cdn.example/GlowSnip.zip","notes":"notes"}"#,
        )
        .unwrap();
        assert_eq!(cdn.url, "https://cdn.example/GlowSnip.zip");
        assert!(newer("0.24.0", "0.23.0"));
        assert!(!newer("0.23.0", "0.23.0"));
        assert!(!newer("0.22.9", "0.23.0"));
    }
}
