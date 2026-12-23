use crate::{ai, http, session::Result, vault};
use base64::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

pub const DEFAULT_ORIGIN: &str = "https://inkara.zhouhua.site";
pub const APP_ID: &str = "glowsnip";

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Status {
    pub logged_in: bool,
    pub email: String,
    pub origin: String,
    pub purchased: i64,
    pub daily: i64,
    pub goodwill: i64,
    #[serde(default)]
    pub ask_cost: i64,
    #[serde(default)]
    pub translate_cost: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetryAction {
    Replay,
    RetryOnce,
    Wait,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct CatalogItem {
    pub sku: String,
    pub kind: String,
    #[serde(default)]
    pub price_fen: i64,
    #[serde(default, rename = "priceFen", skip_serializing)]
    pub price_fen_camel: i64,
    #[serde(default)]
    pub credits: i64,
    #[serde(default)]
    pub months: i64,
}

#[derive(Deserialize)]
struct CatalogReply {
    items: Vec<CatalogItem>,
    #[serde(default)]
    official: Option<OfficialCosts>,
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct OfficialCosts {
    #[serde(default, rename = "askCost")]
    pub ask_cost: i64,
    #[serde(default, rename = "translateCost")]
    pub translate_cost: i64,
    #[serde(default, rename = "translateCostTemporary")]
    pub translate_cost_temporary: bool,
}

#[derive(Deserialize)]
struct LoginReply {
    token: String,
}

#[derive(Deserialize)]
struct MeReply {
    email: Option<String>,
    credits: Credits,
    #[serde(default)]
    official: Option<OfficialCosts>,
}

#[derive(Deserialize)]
struct Credits {
    purchased: i64,
    daily: i64,
    goodwill: i64,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct LedgerEntry {
    pub id: String,
    pub delta: i64,
    pub reason: String,
    #[serde(default)]
    pub app: Option<String>,
    pub created_at: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct LedgerOrder {
    pub id: String,
    pub sku: String,
    pub amount_fen: i64,
    pub status: String,
    pub created_at: String,
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Ledger {
    pub entries: Vec<LedgerEntry>,
    pub orders: Vec<LedgerOrder>,
}

#[derive(Deserialize)]
struct CheckoutReply {
    #[serde(rename = "payUrl")]
    pay_url: Option<String>,
    #[serde(rename = "codeUrl")]
    code_url: Option<String>,
}

#[derive(Deserialize)]
struct ErrorReply {
    error: Option<String>,
}

pub fn origin_of(dir: &Path) -> String {
    if let Ok(value) = std::env::var("GLOWSNIP_INKARA_URL") {
        let value = value.trim().trim_end_matches('/').to_string();
        if allowed_origin(&value) {
            let _ = fs::create_dir_all(dir);
            let _ = fs::write(dir.join("origin"), &value);
            return value;
        }
    }
    if let Ok(value) = fs::read_to_string(dir.join("origin")) {
        let value = value.trim().trim_end_matches('/').to_string();
        if allowed_origin(&value) {
            return value;
        }
    }
    DEFAULT_ORIGIN.into()
}

pub fn allowed_origin(url: &str) -> bool {
    crate::translate::endpoint(url).is_ok()
}

pub fn official_url(url: &str, origin: &str) -> bool {
    let url = url.trim().trim_end_matches('/');
    let origin = origin.trim().trim_end_matches('/');
    url == origin || url.starts_with(&format!("{origin}/"))
}

fn token_path(dir: &Path) -> PathBuf {
    dir.join("token")
}

pub fn load_token(dir: &Path) -> Result<String> {
    let path = token_path(dir);
    if !path.is_file() {
        return Ok(String::new());
    }
    let plain = vault::protect(&fs::read(&path).map_err(|_| "storage")?, false)?;
    String::from_utf8(plain).map_err(|_| "storage")
}

pub fn save_token(dir: &Path, token: &str) -> Result<()> {
    fs::create_dir_all(dir).map_err(|_| "storage")?;
    if token.is_empty() {
        let _ = fs::remove_file(token_path(dir));
        return Ok(());
    }
    if token.len() > 800 || token.chars().any(char::is_whitespace) {
        return Err("account");
    }
    let sealed = vault::protect(token.as_bytes(), true)?;
    fs::write(token_path(dir), sealed).map_err(|_| "storage")
}

fn error_code(status: u16, body: &str) -> &'static str {
    let code = serde_json::from_str::<ErrorReply>(body)
        .ok()
        .and_then(|value| value.error)
        .unwrap_or_default();
    match (status, code.as_str()) {
        (401, _) | (_, "login_required") => "login",
        (403, _) | (_, "banned") => "banned",
        (429, _) | (_, "quota_exhausted") => "quota",
        (_, "invalid_email") | (_, "invalid_phone") | (_, "invalid_credentials") => "account",
        (_, "otp_invalid") | (_, "otp_expired") | (_, "otp_locked") | (_, "otp_not_found") => "otp",
        (_, "otp_rate_limited") => "otp",
        (_, "image_not_allowed") | (_, "empty_text") | (_, "text_too_long") => "translate",
        _ => "account",
    }
}

fn json_ok(status: u16, body: &str) -> Result<&str> {
    if (200..300).contains(&status) {
        Ok(body)
    } else {
        Err(error_code(status, body))
    }
}

fn auth_header(token: &str) -> Result<String> {
    if token.is_empty() {
        Err("login")
    } else {
        Ok(format!("Bearer {token}"))
    }
}

fn app_headers(auth: Option<&str>) -> Vec<(&str, &str)> {
    let mut headers = vec![("X-App-Id", APP_ID)];
    if let Some(auth) = auth {
        headers.push(("Authorization", auth));
    }
    headers
}

pub fn normalize_email(raw: &str) -> Result<String> {
    let email = raw.trim().to_lowercase();
    if email.len() < 5
        || email.len() > 254
        || !email.contains('@')
        || email.starts_with('@')
        || email.ends_with('@')
        || email.chars().any(char::is_whitespace)
    {
        return Err("account");
    }
    Ok(email)
}

pub fn email_login_body(email: &str, code: &str) -> Result<String> {
    let email = normalize_email(email)?;
    let code = code.trim();
    if code.len() != 6 || !code.chars().all(|c| c.is_ascii_digit()) {
        return Err("otp");
    }
    Ok(serde_json::json!({ "email": email, "code": code, "app": APP_ID }).to_string())
}

pub fn translate_body(text: &str, source: &str, target: &str, request_id: &str) -> Result<String> {
    let text = text.trim();
    if text.is_empty() || text.len() > 8_000 || text.starts_with("data:image/") {
        return Err("translate");
    }
    Ok(serde_json::json!({
        "text": text,
        "sourceLang": source,
        "targetLang": target,
        "requestId": request_id,
        "app": APP_ID,
    })
    .to_string())
}

pub fn retry_action(status: &str) -> RetryAction {
    match status {
        "succeeded" => RetryAction::Replay,
        "failed_refunded" => RetryAction::RetryOnce,
        _ => RetryAction::Wait,
    }
}

pub fn new_request_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!(
        "gs_{:x}_{:x}_{:x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|value| value.as_millis())
            .unwrap_or(0),
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

pub fn email_send(origin: &str, email: &str) -> Result<()> {
    let email = normalize_email(email)?;
    let body = serde_json::json!({ "email": email, "app": APP_ID }).to_string();
    let cancel = AtomicBool::new(false);
    let (status, text) = http::exchange(
        "POST",
        &format!("{origin}/api/desktop/email/send"),
        &app_headers(None),
        Some(&body),
        &cancel,
    )?;
    json_ok(status, &text)?;
    Ok(())
}

pub fn login(dir: &Path, origin: &str, email: &str, code: &str) -> Result<Status> {
    let body = email_login_body(email, code)?;
    let cancel = AtomicBool::new(false);
    let (status, text) = http::exchange(
        "POST",
        &format!("{origin}/api/desktop/email/login"),
        &app_headers(None),
        Some(&body),
        &cancel,
    )?;
    let reply: LoginReply = serde_json::from_str(json_ok(status, &text)?).map_err(|_| "account")?;
    save_token(dir, &reply.token)?;
    me(dir, origin)
}

pub fn logout(dir: &Path, origin: &str) -> Result<Status> {
    save_token(dir, "")?;
    Ok(Status {
        origin: origin.into(),
        ..Status::default()
    })
}

pub fn me(dir: &Path, origin: &str) -> Result<Status> {
    let token = load_token(dir)?;
    if token.is_empty() {
        return Ok(Status {
            origin: origin.into(),
            ..Status::default()
        });
    }
    let auth = auth_header(&token)?;
    let cancel = AtomicBool::new(false);
    let (status, text) = http::exchange(
        "GET",
        &format!("{origin}/api/desktop/me"),
        &app_headers(Some(auth.as_str())),
        None,
        &cancel,
    )?;
    if status == 401 {
        save_token(dir, "")?;
        return Ok(Status {
            origin: origin.into(),
            ..Status::default()
        });
    }
    let reply: MeReply = serde_json::from_str(json_ok(status, &text)?).map_err(|_| "account")?;
    let official = reply.official.unwrap_or_default();
    Ok(Status {
        logged_in: true,
        email: reply.email.unwrap_or_default(),
        origin: origin.into(),
        purchased: reply.credits.purchased,
        daily: reply.credits.daily,
        goodwill: reply.credits.goodwill,
        ask_cost: official.ask_cost,
        translate_cost: official.translate_cost,
    })
}

pub fn catalog(origin: &str) -> Result<(Vec<CatalogItem>, OfficialCosts)> {
    let cancel = AtomicBool::new(false);
    let (status, text) = http::exchange(
        "GET",
        &format!("{origin}/api/desktop/catalog"),
        &app_headers(None),
        None,
        &cancel,
    )?;
    let mut reply: CatalogReply =
        serde_json::from_str(json_ok(status, &text)?).map_err(|_| "account")?;
    for item in &mut reply.items {
        if item.price_fen == 0 {
            item.price_fen = item.price_fen_camel;
        }
    }
    Ok((reply.items, reply.official.unwrap_or_default()))
}

pub fn ledger(dir: &Path, origin: &str) -> Result<Ledger> {
    let token = load_token(dir)?;
    let auth = auth_header(&token)?;
    let cancel = AtomicBool::new(false);
    let (status, text) = http::exchange(
        "GET",
        &format!("{origin}/api/desktop/ledger"),
        &app_headers(Some(auth.as_str())),
        None,
        &cancel,
    )?;
    serde_json::from_str(json_ok(status, &text)?).map_err(|_| "account")
}

pub fn checkout(dir: &Path, origin: &str, sku: &str) -> Result<String> {
    let token = load_token(dir)?;
    let auth = auth_header(&token)?;
    let sku = sku.trim();
    if sku.is_empty() || sku.len() > 40 {
        return Err("account");
    }
    let channel = if origin.contains("127.0.0.1") || origin.contains("localhost") {
        "mock"
    } else {
        "alipay"
    };
    let body = serde_json::json!({ "sku": sku, "channel": channel, "app": APP_ID }).to_string();
    let cancel = AtomicBool::new(false);
    let (status, text) = http::exchange(
        "POST",
        &format!("{origin}/api/desktop/checkout"),
        &app_headers(Some(auth.as_str())),
        Some(&body),
        &cancel,
    )?;
    let reply: CheckoutReply =
        serde_json::from_str(json_ok(status, &text)?).map_err(|_| "account")?;
    reply
        .pay_url
        .or(reply.code_url)
        .filter(|url| url.starts_with("https://") || url.starts_with("http://"))
        .ok_or("account")
}

pub fn ask(
    dir: &Path,
    origin: &str,
    turns: &[ai::Turn],
    prompt: &str,
    png: Option<&[u8]>,
    cancel: &AtomicBool,
    on_delta: &mut dyn FnMut(&str),
) -> Result<String> {
    let prompt = ai::prompt_text(prompt)?;
    ask_with_retry(dir, origin, turns, prompt, png, cancel, on_delta)
}

#[allow(clippy::too_many_arguments)]
fn ask_once(
    origin: &str,
    auth: &str,
    turns: &[ai::Turn],
    prompt: &str,
    png: Option<&[u8]>,
    request_id: &str,
    cancel: &AtomicBool,
    on_delta: &mut dyn FnMut(&str),
) -> Result<String> {
    let image = png.map(|bytes| format!("data:image/png;base64,{}", BASE64_STANDARD.encode(bytes)));
    let body = serde_json::to_string(&serde_json::json!({
        "prompt": prompt,
        "image": image,
        "turns": turns,
        "locale": "zh",
        "requestId": request_id,
        "app": APP_ID,
    }))
    .map_err(|_| "ai")?;
    let (status, text) = http::exchange(
        "POST",
        &format!("{origin}/api/desktop/ask"),
        &app_headers(Some(auth)),
        Some(&body),
        cancel,
    )?;
    if !(200..300).contains(&status) {
        return Err(error_code(status, &text));
    }
    parse_ask_sse(&text, on_delta)
}

fn ask_with_retry(
    dir: &Path,
    origin: &str,
    turns: &[ai::Turn],
    prompt: &str,
    png: Option<&[u8]>,
    cancel: &AtomicBool,
    on_delta: &mut dyn FnMut(&str),
) -> Result<String> {
    let token = load_token(dir)?;
    let auth = auth_header(&token)?;
    let mut request_id = new_request_id();
    let mut retried = false;
    loop {
        match ask_once(
            origin,
            &auth,
            turns,
            prompt,
            png,
            &request_id,
            cancel,
            on_delta,
        ) {
            Ok(text) => return Ok(text),
            Err(error @ ("login" | "quota" | "banned" | "otp")) => {
                return Err(error);
            }
            Err(error) => {
                let status = request_status(dir, origin, &request_id).unwrap_or_default();
                match retry_action(&status) {
                    RetryAction::Replay => {
                        return ask_once(
                            origin,
                            &auth,
                            turns,
                            prompt,
                            png,
                            &request_id,
                            cancel,
                            on_delta,
                        );
                    }
                    RetryAction::RetryOnce if !retried => {
                        retried = true;
                        request_id = new_request_id();
                    }
                    RetryAction::Wait => {
                        std::thread::sleep(std::time::Duration::from_millis(400));
                        let again = request_status(dir, origin, &request_id).unwrap_or_default();
                        match retry_action(&again) {
                            RetryAction::Replay => {
                                return ask_once(
                                    origin,
                                    &auth,
                                    turns,
                                    prompt,
                                    png,
                                    &request_id,
                                    cancel,
                                    on_delta,
                                );
                            }
                            RetryAction::RetryOnce if !retried => {
                                retried = true;
                                request_id = new_request_id();
                            }
                            _ => return Err(error),
                        }
                    }
                    _ => return Err(error),
                }
            }
        }
    }
}

pub fn request_status(dir: &Path, origin: &str, request_id: &str) -> Result<String> {
    let token = load_token(dir)?;
    let auth = auth_header(&token)?;
    let cancel = AtomicBool::new(false);
    let (status, text) = http::exchange(
        "GET",
        &format!("{origin}/api/desktop/requests/{request_id}"),
        &app_headers(Some(auth.as_str())),
        None,
        &cancel,
    )?;
    let value: serde_json::Value =
        serde_json::from_str(json_ok(status, &text)?).map_err(|_| "account")?;
    Ok(value
        .get("status")
        .and_then(|item| item.as_str())
        .unwrap_or("unknown_or_pending")
        .to_string())
}

#[derive(Deserialize)]
struct TranslateReply {
    text: String,
}

pub fn translate(
    dir: &Path,
    origin: &str,
    text: &str,
    source: &str,
    target: &str,
) -> Result<String> {
    let token = load_token(dir)?;
    let auth = auth_header(&token)?;
    let mut request_id = new_request_id();
    let mut retried = false;
    let mut replayed = false;
    loop {
        let body = translate_body(text, source, target, &request_id)?;
        let cancel = AtomicBool::new(false);
        let (status, reply) = http::exchange(
            "POST",
            &format!("{origin}/api/desktop/translate"),
            &app_headers(Some(auth.as_str())),
            Some(&body),
            &cancel,
        )?;
        if (200..300).contains(&status) {
            let parsed: TranslateReply =
                serde_json::from_str(&reply).map_err(|_| "translate")?;
            let translated = parsed.text.trim().to_string();
            if translated.is_empty() {
                return Err("translate");
            }
            return Ok(translated);
        }
        let error = error_code(status, &reply);
        if matches!(error, "login" | "quota" | "banned" | "otp") {
            return Err(error);
        }
        let mapped = if error == "account" { "translate" } else { error };
        let state = request_status(dir, origin, &request_id).unwrap_or_default();
        match retry_action(&state) {
            RetryAction::Replay if !replayed => {
                replayed = true;
            }
            RetryAction::RetryOnce if !retried => {
                retried = true;
                replayed = false;
                request_id = new_request_id();
            }
            RetryAction::Wait => {
                std::thread::sleep(std::time::Duration::from_millis(400));
                let again = request_status(dir, origin, &request_id).unwrap_or_default();
                match retry_action(&again) {
                    RetryAction::Replay if !replayed => {
                        replayed = true;
                    }
                    RetryAction::RetryOnce if !retried => {
                        retried = true;
                        replayed = false;
                        request_id = new_request_id();
                    }
                    _ => return Err(mapped),
                }
            }
            _ => return Err(mapped),
        }
    }
}

pub fn parse_ask_sse(body: &str, on_delta: &mut dyn FnMut(&str)) -> Result<String> {
    let mut reply = String::new();
    let mut done = String::new();
    for line in body.lines() {
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        let data = data.trim();
        if data.is_empty() || data == "[DONE]" {
            continue;
        }
        let value: serde_json::Value = serde_json::from_str(data).map_err(|_| "ai")?;
        match value.get("type").and_then(|item| item.as_str()) {
            Some("delta") => {
                if let Some(text) = value.get("text").and_then(|item| item.as_str()) {
                    reply.push_str(text);
                    on_delta(text);
                }
            }
            Some("done") => {
                if let Some(text) = value.get("text").and_then(|item| item.as_str()) {
                    done = text.to_string();
                }
            }
            Some("error") => {
                let code = value
                    .get("error")
                    .and_then(|item| item.as_str())
                    .unwrap_or("ai");
                return Err(match code {
                    "login_required" => "login",
                    "quota_exhausted" => "quota",
                    _ => "ai",
                });
            }
            _ => {}
        }
    }
    let text = if done.trim().is_empty() { reply } else { done };
    let text = text.trim().to_string();
    if text.is_empty() {
        Err("ai")
    } else {
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn official_origin_matches_desktop_paths() {
        assert!(official_url(
            "https://inkara.zhouhua.site",
            "https://inkara.zhouhua.site"
        ));
        assert!(official_url(
            "https://inkara.zhouhua.site/api/desktop",
            "https://inkara.zhouhua.site"
        ));
        assert!(!official_url(
            "https://dashscope.aliyuncs.com/compatible-mode/v1",
            "https://inkara.zhouhua.site"
        ));
        assert!(allowed_origin("http://127.0.0.1:3000"));
        assert!(!allowed_origin("http://example.com"));
    }

    #[test]
    fn ask_sse_collects_delta_and_done() {
        let mut seen = String::new();
        let text = parse_ask_sse(
            "data: {\"type\":\"accepted\",\"requestId\":\"gs_1\",\"cost\":1}\n\ndata: {\"type\":\"delta\",\"text\":\"画\"}\n\ndata: {\"type\":\"delta\",\"text\":\"面\"}\n\ndata: {\"type\":\"done\",\"text\":\"画面\"}\n\n",
            &mut |delta| seen.push_str(delta),
        )
        .unwrap();
        assert_eq!(text, "画面");
        assert_eq!(seen, "画面");
        assert_eq!(
            parse_ask_sse(
                "data: {\"type\":\"error\",\"error\":\"quota_exhausted\"}\n",
                &mut |_| {}
            ),
            Err("quota")
        );
    }

    #[test]
    fn email_login_payload_uses_glowsnip_app() {
        let body = email_login_body(" User@Example.COM ", "123456").unwrap();
        let value: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(value["email"], "user@example.com");
        assert_eq!(value["code"], "123456");
        assert_eq!(value["app"], "glowsnip");
        assert!(email_login_body("bad", "123456").is_err());
        assert!(email_login_body("user@example.com", "12").is_err());
    }

    #[test]
    fn official_translate_payload_rejects_images_and_sends_text_only() {
        let body = translate_body("hello", "en", "zh", "gs_req_1").unwrap();
        let value: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(value["text"], "hello");
        assert_eq!(value["sourceLang"], "en");
        assert_eq!(value["targetLang"], "zh");
        assert_eq!(value["requestId"], "gs_req_1");
        assert_eq!(value["app"], "glowsnip");
        assert!(value.get("image").is_none());
        assert!(translate_body("data:image/png;base64,aaaa", "en", "zh", "gs_req_1").is_err());
    }

    #[test]
    fn ledger_keeps_source_app() {
        let ledger: Ledger = serde_json::from_str(
            r#"{"entries":[{"id":"led_1","delta":-1,"reason":"consume:daily_grant","app":"glowsnip","created_at":"2026-12-21"}],"orders":[]}"#,
        )
        .unwrap();
        assert_eq!(ledger.entries[0].app.as_deref(), Some("glowsnip"));
    }

    #[test]
    fn retry_decision_follows_original_request_status() {
        assert_eq!(retry_action("succeeded"), RetryAction::Replay);
        assert_eq!(retry_action("failed_refunded"), RetryAction::RetryOnce);
        assert_eq!(retry_action("unknown_or_pending"), RetryAction::Wait);
        assert_eq!(retry_action(""), RetryAction::Wait);
    }
}
