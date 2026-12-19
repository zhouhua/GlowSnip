//! Check the official release channel. Never install a package silently.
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
const CHANNEL: &str = "https://github.com/zhouhua/GlowSnip/releases/latest/download/latest.json";
const RELEASES: &str = "https://github.com/zhouhua/GlowSnip/releases/latest";

#[derive(Clone, Serialize, Deserialize)]
pub struct Config {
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
            auto: true,
            skip: String::new(),
            checked: 0,
        }
    }
}

#[derive(Clone, Serialize)]
pub struct Status {
    auto: bool,
    skip: String,
    current: String,
    latest: String,
    url: String,
    notes: String,
    newer: bool,
    install: String,
    command: String,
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

pub fn parse_release(body: &str) -> Result<Found> {
    let value: serde_json::Value = serde_json::from_str(body).map_err(|_| "update")?;
    let version = value
        .get("version")
        .and_then(|v| v.as_str())
        .ok_or("update")?;
    let url = value
        .get("url")
        .and_then(|v| v.as_str())
        .filter(|item| !item.is_empty())
        .unwrap_or(RELEASES);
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

fn install_kind() -> &'static str {
    let Ok(exe) = std::env::current_exe() else {
        return "direct";
    };
    let path = exe.to_string_lossy().replace('\\', "/").to_lowercase();
    if path.contains("/caskroom/") || path.contains("/cellar/") {
        "homebrew"
    } else if path.contains("/scoop/apps/") {
        "scoop"
    } else {
        "direct"
    }
}

fn command_for(kind: &str) -> &'static str {
    match kind {
        "homebrew" => "brew upgrade --cask glowsnip",
        "scoop" => "scoop update glowsnip",
        _ => "",
    }
}

fn status_of(config: &Config, found: Option<&Found>) -> Status {
    let current = current();
    let latest = found.map(|item| item.version.clone()).unwrap_or_default();
    let newer =
        found.is_some_and(|item| newer(&item.version, &current) && item.version != config.skip);
    let install = install_kind().to_string();
    Status {
        auto: config.auto,
        skip: config.skip.clone(),
        current,
        latest,
        url: found
            .map(|item| item.url.clone())
            .unwrap_or_else(|| RELEASES.to_string()),
        notes: found.map(|item| item.notes.clone()).unwrap_or_default(),
        newer,
        command: command_for(&install).to_string(),
        install,
    }
}

fn fetch() -> Result<Found> {
    let body = crate::http::get(
        CHANNEL,
        &[("Accept", "application/json"), ("User-Agent", "GlowSnip")],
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
            if config.auto && now().saturating_sub(config.checked) >= DAY {
                if let Ok(found) = fetch() {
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
pub fn update_save(window: WebviewWindow, auto: bool) -> Result<Status> {
    home(&window)?;
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let mut config = load(window.app_handle());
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
    let found = fetch()?;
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
    fn channel_is_the_official_github_release() {
        assert_eq!(
            CHANNEL,
            "https://github.com/zhouhua/GlowSnip/releases/latest/download/latest.json"
        );
    }

    #[test]
    fn reads_official_latest_json() {
        let found = parse_release(
            r#"{"version":"0.24.0","url":"https://github.com/zhouhua/GlowSnip/releases/tag/v0.24.0","notes":"notes"}"#,
        )
        .unwrap();
        assert_eq!(found.version, "0.24.0");
        assert!(newer("0.24.0", "0.23.0"));
        assert!(!newer("0.23.0", "0.23.0"));
        assert!(!newer("0.22.9", "0.23.0"));
        assert!(parse_release(r#"{"version":"0.24.0","url":"http://cdn.example/app"}"#).is_err());
    }
}
