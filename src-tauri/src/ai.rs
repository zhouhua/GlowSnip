use crate::{
    session::{png, Result},
    translate, vault,
};
use base64::prelude::*;
use image::RgbaImage;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

const MAX_PROMPT: usize = 4_000;
const MAX_REPLY: usize = 100_000;
const MAX_IMAGE: usize = 8_000_000;
const MAX_SESSIONS: usize = 200;
pub const BAILIAN_URL: &str = "https://dashscope.aliyuncs.com/compatible-mode/v1";
pub const BAILIAN_MODEL: &str = "qwen3-vl-plus";

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Prefs {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub active: String,
    #[serde(default)]
    pub profiles: Vec<Profile>,
}

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq, Debug)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub url: String,
    pub model: String,
}

pub fn official_at(origin: &str) -> Prefs {
    let origin = origin.trim().trim_end_matches('/').to_string();
    Prefs {
        url: origin.clone(),
        model: BAILIAN_MODEL.into(),
        active: "official".into(),
        profiles: vec![Profile {
            id: "official".into(),
            name: "官方".into(),
            url: origin,
            model: BAILIAN_MODEL.into(),
        }],
    }
}

pub fn unset(prefs: &Prefs) -> bool {
    prefs.url.trim().is_empty()
        && prefs.model.trim().is_empty()
        && prefs
            .profiles
            .iter()
            .all(|profile| profile.url.trim().is_empty() && profile.model.trim().is_empty())
}

pub fn normalize(mut prefs: Prefs) -> Prefs {
    if prefs.profiles.is_empty() && (!prefs.url.trim().is_empty() || !prefs.model.trim().is_empty())
    {
        prefs.profiles.push(Profile {
            id: "default".into(),
            name: "默认".into(),
            url: prefs.url.clone(),
            model: prefs.model.clone(),
        });
        prefs.active = "default".into();
    }
    prefs.profiles.retain(|profile| {
        !profile.id.trim().is_empty()
            && profile.id.len() <= 40
            && profile
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
            && profile.name.chars().count() <= 40
            && !profile.name.chars().any(char::is_control)
    });
    if prefs.profiles.len() > 8 {
        prefs.profiles.truncate(8);
    }
    if prefs.profiles.is_empty() {
        prefs.active.clear();
        prefs.url.clear();
        prefs.model.clear();
        return prefs;
    }
    if !prefs
        .profiles
        .iter()
        .any(|profile| profile.id == prefs.active)
    {
        prefs.active = prefs.profiles[0].id.clone();
    }
    if let Some(profile) = prefs
        .profiles
        .iter()
        .find(|profile| profile.id == prefs.active)
    {
        prefs.url = profile.url.clone();
        prefs.model = profile.model.clone();
    }
    prefs
}

pub fn profile_id(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
        return Err("ai");
    }
    Ok(format!(
        "p{:x}",
        name.bytes().fold(0xcbf29ce484222325u64, |hash, byte| hash
            .wrapping_mul(0x100000001b3)
            .wrapping_add(u64::from(byte)))
            ^ (name.len() as u64)
    ))
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Turn {
    pub role: String,
    pub text: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct SessionMeta {
    pub id: u64,
    pub created: u64,
    pub title: String,
    pub favorite: bool,
    pub temporary: bool,
    #[serde(default)]
    pub history: u64,
}

#[derive(Clone, Serialize, Deserialize)]
struct Index {
    next: u64,
    items: Vec<SessionMeta>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Record {
    meta: SessionMeta,
    turns: Vec<Turn>,
}

pub fn chat_url(base: &str) -> Result<String> {
    let base = translate::endpoint(base).map_err(|_| "aiUrl")?;
    let base = base.trim_end_matches('/');
    if base.ends_with("/chat/completions") {
        Ok(base.to_string())
    } else {
        Ok(format!("{base}/chat/completions"))
    }
}

pub fn model_name(model: &str) -> Result<&str> {
    let model = model.trim();
    if model.is_empty() || model.len() > 120 || model.chars().any(char::is_whitespace) {
        Err("ai")
    } else {
        Ok(model)
    }
}

pub fn prompt_text(prompt: &str) -> Result<&str> {
    let prompt = prompt.trim();
    if prompt.is_empty() {
        Err("empty")
    } else if prompt.chars().count() > MAX_PROMPT {
        Err("ai")
    } else {
        Ok(prompt)
    }
}

pub fn title_of(prompt: &str) -> String {
    let title: String = prompt.chars().take(32).collect();
    if title.is_empty() {
        "AI".into()
    } else {
        title
    }
}

pub fn payload(
    model: &str,
    turns: &[Turn],
    prompt: &str,
    png: Option<&[u8]>,
    stream: bool,
) -> Result<String> {
    let model = model_name(model)?;
    let prompt = prompt_text(prompt)?;
    if let Some(png) = png {
        if png.len() < 8 || png.len() > MAX_IMAGE || &png[..8] != b"\x89PNG\r\n\x1a\n" {
            return Err("ai");
        }
    }
    let mut messages = Vec::new();
    for turn in turns {
        if turn.role != "user" && turn.role != "assistant" {
            return Err("ai");
        }
        messages.push(serde_json::json!({
            "role": turn.role,
            "content": turn.text,
        }));
    }
    let content = if let Some(png) = png {
        serde_json::json!([
            { "type": "text", "text": prompt },
            { "type": "image_url", "image_url": { "url": format!("data:image/png;base64,{}", BASE64_STANDARD.encode(png)) } }
        ])
    } else {
        serde_json::json!(prompt)
    };
    messages.push(serde_json::json!({
        "role": "user",
        "content": content,
    }));
    serde_json::to_string(&serde_json::json!({
        "model": model,
        "stream": stream,
        "messages": messages,
    }))
    .map_err(|_| "ai")
}

fn content_text(value: &serde_json::Value) -> Option<String> {
    if let Some(text) = value.as_str() {
        let text = text.trim();
        return (!text.is_empty()).then(|| text.to_string());
    }
    let mut text = String::new();
    for item in value.as_array()? {
        if let Some(part) = item.get("text").and_then(|part| part.as_str()) {
            text.push_str(part);
        }
    }
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}

pub fn reply_from_json(body: &str) -> Result<String> {
    let value: serde_json::Value = serde_json::from_str(body).map_err(|_| "ai")?;
    let text = value
        .pointer("/choices/0/message/content")
        .and_then(content_text)
        .or_else(|| {
            value
                .pointer("/choices/0/delta/content")
                .and_then(content_text)
        })
        .ok_or("ai")?;
    if text.chars().count() > MAX_REPLY {
        return Err("ai");
    }
    Ok(text)
}

pub fn apply_sse(buffer: &mut String, chunk: &str, reply: &mut String) -> Result<bool> {
    buffer.push_str(chunk);
    let mut done = false;
    while let Some(end) = buffer.find('\n') {
        let mut line = buffer[..end].to_string();
        buffer.drain(..=end);
        if line.ends_with('\r') {
            line.pop();
        }
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        let data = data.trim();
        if data == "[DONE]" {
            done = true;
            continue;
        }
        if data.is_empty() {
            continue;
        }
        let value: serde_json::Value = serde_json::from_str(data).map_err(|_| "ai")?;
        if let Some(text) = value
            .pointer("/choices/0/delta/content")
            .and_then(content_text)
        {
            reply.push_str(&text);
            if reply.chars().count() > MAX_REPLY {
                return Err("ai");
            }
        }
    }
    Ok(done)
}

pub fn image_ready(url: &str, width: u32, height: u32) -> Result<()> {
    if (url.contains(BAILIAN_URL)
        || crate::account::official_url(url, crate::account::DEFAULT_ORIGIN)
        || url.contains("127.0.0.1")
        || url.contains("localhost"))
        && (width < 11 || height < 11)
    {
        Err("aiSmall")
    } else {
        Ok(())
    }
}

pub fn encode_image(image: &RgbaImage) -> Result<Vec<u8>> {
    if image.width() == 0 || image.height() == 0 {
        return Err("empty");
    }
    if image.width() > 8192 || image.height() > 8192 {
        return Err("ai");
    }
    let bytes = png(image)?;
    if bytes.len() > MAX_IMAGE {
        return Err("ai");
    }
    Ok(bytes)
}

pub fn complete(
    url: &str,
    key: &str,
    body: &str,
    cancel: &AtomicBool,
    on_delta: &mut dyn FnMut(&str),
) -> Result<String> {
    let url = chat_url(url)?;
    let mut headers = Vec::new();
    let auth;
    if !key.is_empty() {
        auth = format!("Bearer {key}");
        headers.push(("Authorization", auth.as_str()));
    }
    let mut sse = String::new();
    let mut reply = String::new();
    let mut raw = Vec::new();
    let mut pending = Vec::new();
    let text = crate::http::post_stream(&url, &headers, body, cancel, &mut |chunk| {
        pending.extend_from_slice(chunk);
        let valid = match std::str::from_utf8(&pending) {
            Ok(_) => pending.len(),
            Err(err) => err.valid_up_to(),
        };
        if valid == 0 {
            return Ok(());
        }
        let piece = std::str::from_utf8(&pending[..valid])
            .map_err(|_| "ai")?
            .to_string();
        pending.drain(..valid);
        raw.extend_from_slice(piece.as_bytes());
        if raw.windows(5).any(|window| window == b"data:") {
            let before = reply.len();
            apply_sse(&mut sse, &piece, &mut reply)?;
            if reply.len() > before {
                on_delta(&reply[before..]);
            }
        }
        Ok(())
    })?;
    if !pending.is_empty() {
        return Err("ai");
    }
    if reply.trim().is_empty() {
        reply = reply_from_json(&text)?;
        on_delta(&reply);
    }
    let reply = reply.trim().to_string();
    if reply.is_empty() {
        Err("ai")
    } else {
        Ok(reply)
    }
}

fn index_path(dir: &Path) -> PathBuf {
    dir.join("index")
}
fn record_path(dir: &Path, id: u64) -> PathBuf {
    dir.join(format!("{id}.json"))
}
fn image_path(dir: &Path, id: u64) -> PathBuf {
    dir.join(format!("{id}.png"))
}

fn read_sealed(path: &Path) -> Result<Vec<u8>> {
    let bytes = fs::read(path).map_err(|_| "storage")?;
    vault::protect(&bytes, false)
}

fn write_sealed(path: &Path, plain: &[u8]) -> Result<()> {
    let sealed = vault::protect(plain, true)?;
    fs::write(path, sealed).map_err(|_| "storage")
}

fn load_index(dir: &Path) -> Result<Index> {
    let path = index_path(dir);
    if !path.is_file() {
        return Ok(Index {
            next: 1,
            items: Vec::new(),
        });
    }
    serde_json::from_slice(&read_sealed(&path)?).map_err(|_| "storage")
}

fn save_index(dir: &Path, index: &Index) -> Result<()> {
    write_sealed(
        &index_path(dir),
        &serde_json::to_vec(index).map_err(|_| "storage")?,
    )
}

pub fn list(dir: &Path, query: &str) -> Result<Vec<SessionMeta>> {
    let query = query.trim().to_lowercase();
    let mut items = Vec::new();
    for item in load_index(dir)?.items {
        if item.temporary {
            continue;
        }
        if query.is_empty() || item.title.to_lowercase().contains(&query) {
            items.push(item);
            continue;
        }
        let (_, turns, _) = load(dir, item.id)?;
        if turns
            .iter()
            .any(|turn| turn.text.to_lowercase().contains(&query))
        {
            items.push(item);
        }
    }
    Ok(items)
}

pub fn load(dir: &Path, id: u64) -> Result<(SessionMeta, Vec<Turn>, Vec<u8>)> {
    let record: Record =
        serde_json::from_slice(&read_sealed(&record_path(dir, id))?).map_err(|_| "storage")?;
    if record.meta.id != id {
        return Err("stale");
    }
    let image = read_sealed(&image_path(dir, id))?;
    Ok((record.meta, record.turns, image))
}

pub fn save_session(
    dir: &Path,
    mut meta: SessionMeta,
    turns: &[Turn],
    image: &[u8],
) -> Result<SessionMeta> {
    fs::create_dir_all(dir).map_err(|_| "storage")?;
    let mut index = load_index(dir)?;
    if meta.id == 0 {
        meta.id = index.next;
        index.next += 1;
    }
    write_sealed(
        &record_path(dir, meta.id),
        &serde_json::to_vec(&Record {
            meta: meta.clone(),
            turns: turns.to_vec(),
        })
        .map_err(|_| "storage")?,
    )?;
    write_sealed(&image_path(dir, meta.id), image)?;
    index.items.retain(|item| item.id != meta.id);
    if !meta.temporary {
        index.items.insert(0, meta.clone());
    }
    trim(dir, &mut index)?;
    save_index(dir, &index)?;
    Ok(meta)
}

fn trim(dir: &Path, index: &mut Index) -> Result<()> {
    let mut kept = Vec::new();
    let mut ordinary = 0usize;
    for item in index.items.drain(..) {
        if item.favorite || ordinary < MAX_SESSIONS {
            if !item.favorite {
                ordinary += 1;
            }
            kept.push(item);
        } else {
            let _ = fs::remove_file(record_path(dir, item.id));
            let _ = fs::remove_file(image_path(dir, item.id));
        }
    }
    index.items = kept;
    Ok(())
}

pub fn update_meta(
    dir: &Path,
    id: u64,
    title: Option<String>,
    favorite: Option<bool>,
) -> Result<()> {
    let mut index = load_index(dir)?;
    let item = index
        .items
        .iter_mut()
        .find(|item| item.id == id)
        .ok_or("stale")?;
    if let Some(title) = title {
        let title = title.trim();
        if title.is_empty() || title.chars().count() > 80 {
            return Err("ai");
        }
        item.title = title.to_string();
    }
    if let Some(favorite) = favorite {
        item.favorite = favorite;
    }
    let meta = item.clone();
    save_index(dir, &index)?;
    let (_, turns, _) = load(dir, id)?;
    write_sealed(
        &record_path(dir, id),
        &serde_json::to_vec(&Record { meta, turns }).map_err(|_| "storage")?,
    )?;
    Ok(())
}

pub fn delete(dir: &Path, id: u64) -> Result<()> {
    let mut index = load_index(dir)?;
    index.items.retain(|item| item.id != id);
    save_index(dir, &index)?;
    let _ = fs::remove_file(record_path(dir, id));
    let _ = fs::remove_file(image_path(dir, id));
    Ok(())
}

pub fn store_dir(app: &tauri::AppHandle) -> Result<PathBuf> {
    use tauri::Manager;
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|_| "storage")?
        .join("ai-v1");
    fs::create_dir_all(&dir).map_err(|_| "storage")?;
    Ok(dir)
}

pub fn attach_history(dir: &Path, ids: &[u64], history: u64) -> Result<()> {
    if history == 0 {
        return Ok(());
    }
    let mut index = load_index(dir)?;
    let mut dirty = false;
    for id in ids {
        let Ok((mut meta, turns, _)) = load(dir, *id) else {
            continue;
        };
        if meta.history == 0 {
            meta.history = history;
            write_sealed(
                &record_path(dir, *id),
                &serde_json::to_vec(&Record {
                    meta: meta.clone(),
                    turns,
                })
                .map_err(|_| "storage")?,
            )?;
            if let Some(item) = index.items.iter_mut().find(|item| item.id == *id) {
                item.history = history;
                dirty = true;
            }
        }
    }
    if dirty {
        save_index(dir, &index)?;
    }
    Ok(())
}

pub fn delete_history(dir: &Path, history: u64) -> Result<()> {
    if history == 0 {
        return Ok(());
    }
    let ids: Vec<u64> = load_index(dir)?
        .items
        .iter()
        .filter(|item| item.history == history)
        .map(|item| item.id)
        .collect();
    for id in ids {
        delete(dir, id)?;
    }
    // Temporary sessions are omitted from the index but still occupy files.
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(stem) = name.to_str().and_then(|value| value.strip_suffix(".json")) else {
                continue;
            };
            let Ok(id) = stem.parse::<u64>() else {
                continue;
            };
            if let Ok((meta, _, _)) = load(dir, id) {
                if meta.history == history {
                    let _ = delete(dir, id);
                }
            }
        }
    }
    Ok(())
}

pub fn markdown(meta: &SessionMeta, turns: &[Turn]) -> String {
    let mut out = format!("# {}\n\n", meta.title);
    for turn in turns {
        let who = if turn.role == "user" { "问" } else { "答" };
        out.push_str(&format!("## {who}\n\n{}\n\n", turn.text));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn request_sends_processed_png_and_prompt_only() {
        let png = b"\x89PNG\r\n\x1a\nfixture";
        let body = payload("demo-model", &[], "总结画面", Some(png), true).unwrap();
        let value: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(value["model"], "demo-model");
        assert_eq!(value["stream"], true);
        let content = &value["messages"][0]["content"];
        assert_eq!(content[0]["text"], "总结画面");
        let url = content[1]["image_url"]["url"].as_str().unwrap();
        assert!(url.starts_with("data:image/png;base64,"));
        assert!(!body.contains("history"));
        assert!(!body.contains("/Users/"));
        assert_eq!(
            chat_url("https://api.example/v1").unwrap(),
            "https://api.example/v1/chat/completions"
        );
        assert_eq!(chat_url("http://example.com/v1"), Err("aiUrl"));
        assert_eq!(
            chat_url(BAILIAN_URL).unwrap(),
            "https://dashscope.aliyuncs.com/compatible-mode/v1/chat/completions"
        );
        let official = official_at(crate::account::DEFAULT_ORIGIN);
        assert_eq!(official.model, BAILIAN_MODEL);
        assert_eq!(official.url, crate::account::DEFAULT_ORIGIN);
        assert_eq!(official.active, "official");
        assert!(unset(&Prefs::default()));
        assert!(!unset(&official));
        assert_eq!(image_ready(BAILIAN_URL, 10, 20), Err("aiSmall"));
        assert!(image_ready(BAILIAN_URL, 11, 11).is_ok());
        assert_eq!(
            image_ready(crate::account::DEFAULT_ORIGIN, 10, 20),
            Err("aiSmall")
        );
        assert!(image_ready("https://api.example/v1", 1, 1).is_ok());
        assert_eq!(
            reply_from_json(
                r#"{"choices":[{"message":{"content":[{"type":"text","text":"画面说明"}]}}]}"#
            )
            .unwrap(),
            "画面说明"
        );
    }

    #[test]
    fn sse_collects_delta_text_and_stops_at_done() {
        let mut buffer = String::new();
        let mut reply = String::new();
        assert!(!apply_sse(
            &mut buffer,
            "data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n",
            &mut reply
        )
        .unwrap());
        assert!(apply_sse(
            &mut buffer,
            "data: {\"choices\":[{\"delta\":{\"content\":\"lo\"}}]}\ndata: [DONE]\n",
            &mut reply
        )
        .unwrap());
        assert_eq!(reply, "Hello");
        assert_eq!(
            reply_from_json(r#"{"choices":[{"message":{"content":"完整回复"}}]}"#).unwrap(),
            "完整回复"
        );
    }

    #[test]
    fn old_prefs_become_one_profile_and_active_wins() {
        let old: Prefs =
            serde_json::from_str(r#"{"url":"https://api.example/v1","model":"demo"}"#).unwrap();
        let prefs = normalize(old);
        assert_eq!(prefs.profiles.len(), 1);
        assert_eq!(prefs.active, "default");
        assert_eq!(prefs.url, "https://api.example/v1");
        let switched = normalize(Prefs {
            url: String::new(),
            model: String::new(),
            active: "other".into(),
            profiles: vec![
                Profile {
                    id: "default".into(),
                    name: "默认".into(),
                    url: "https://api.example/v1".into(),
                    model: "demo".into(),
                },
                Profile {
                    id: "other".into(),
                    name: "本机".into(),
                    url: "http://127.0.0.1:11434/v1".into(),
                    model: "local".into(),
                },
            ],
        });
        assert_eq!(switched.url, "http://127.0.0.1:11434/v1");
        assert_eq!(switched.model, "local");
        assert!(profile_id("本机").unwrap().starts_with('p'));
        assert_eq!(profile_id(""), Err("ai"));
    }

    #[test]
    fn session_roundtrip_keeps_image_and_skips_temporary() {
        let dir = std::env::temp_dir().join(format!("glowsnip-ai-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let png = b"\x89PNG\r\n\x1a\nfixture-bytes";
        let saved = save_session(
            &dir,
            SessionMeta {
                id: 0,
                created: 1,
                title: title_of("总结画面"),
                favorite: false,
                temporary: false,
                history: 0,
            },
            &[Turn {
                role: "user".into(),
                text: "总结画面".into(),
            }],
            png,
        )
        .unwrap();
        let listed = list(&dir, "").unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, saved.id);
        let (_, turns, image) = load(&dir, saved.id).unwrap();
        assert_eq!(turns[0].text, "总结画面");
        assert_eq!(image, png);
        let raw = fs::read(dir.join(format!("{}.png", saved.id))).unwrap();
        assert_ne!(raw, png);
        save_session(
            &dir,
            SessionMeta {
                id: 0,
                created: 2,
                title: "临时".into(),
                favorite: false,
                temporary: true,
                history: 0,
            },
            &[],
            png,
        )
        .unwrap();
        assert_eq!(list(&dir, "").unwrap().len(), 1);
        assert_eq!(list(&dir, "总结").unwrap().len(), 1);
        attach_history(&dir, &[saved.id], 42).unwrap();
        assert_eq!(load(&dir, saved.id).unwrap().0.history, 42);
        delete_history(&dir, 42).unwrap();
        assert!(list(&dir, "").unwrap().is_empty());
        delete(&dir, saved.id).unwrap();
        assert!(list(&dir, "").unwrap().is_empty());
        let _ = AtomicBool::new(false);
        let _ = fs::remove_dir_all(&dir);
    }
}
