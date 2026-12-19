//! Local MCP server. Off by default, loopback only, redacted history only.
use crate::session::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    thread,
    time::Duration,
};
use tauri::{AppHandle, Manager, WebviewWindow};

const DEFAULT_PORT: u16 = 17321;
const MAX_BODY: usize = 64_000;

#[derive(Clone, Serialize, Deserialize)]
struct Config {
    #[serde(default)]
    enabled: bool,
    #[serde(default = "port")]
    port: u16,
    #[serde(default)]
    token: String,
}

fn port() -> u16 {
    DEFAULT_PORT
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: false,
            port: DEFAULT_PORT,
            token: String::new(),
        }
    }
}

#[derive(Clone, Serialize)]
pub struct Status {
    enabled: bool,
    running: bool,
    port: u16,
    token: String,
}

struct Live {
    stop: std::sync::Arc<AtomicBool>,
    port: u16,
}

static LIVE: Mutex<Option<Live>> = Mutex::new(None);

fn root(app: &AppHandle) -> Result<PathBuf> {
    app.path().app_data_dir().map_err(|_| "storage")
}

fn load(app: &AppHandle) -> Config {
    root(app)
        .ok()
        .and_then(|dir| fs::read(dir.join("mcp.json")).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save(app: &AppHandle, config: &Config) -> Result<()> {
    let dir = root(app)?;
    fs::create_dir_all(&dir).map_err(|_| "storage")?;
    fs::write(
        dir.join("mcp.json"),
        serde_json::to_vec_pretty(config).map_err(|_| "storage")?,
    )
    .map_err(|_| "storage")
}

fn token() -> Result<String> {
    let mut bytes = [0u8; 24];
    fill_random(&mut bytes)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn fill_random(bytes: &mut [u8]) -> Result<()> {
    #[cfg(unix)]
    {
        use std::io::Read;
        fs::File::open("/dev/urandom")
            .and_then(|mut file| file.read_exact(bytes))
            .map_err(|_| "storage")
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Security::Cryptography::{
            BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        };
        let ok = unsafe {
            BCryptGenRandom(
                std::ptr::null_mut(),
                bytes.as_mut_ptr(),
                bytes.len() as u32,
                BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            )
        };
        if ok == 0 {
            Ok(())
        } else {
            Err("storage")
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = bytes;
        Err("storage")
    }
}

fn ensure_token(config: &mut Config) -> Result<()> {
    if config.token.len() < 16 {
        config.token = token()?;
    }
    Ok(())
}

fn status_of(config: &Config) -> Status {
    let running = LIVE
        .lock()
        .ok()
        .and_then(|slot| slot.as_ref().map(|live| live.port))
        == Some(config.port)
        && config.enabled;
    Status {
        enabled: config.enabled,
        running,
        port: config.port,
        token: config.token.clone(),
    }
}

pub fn start(app: &AppHandle) {
    if cfg!(feature = "smoke-test") {
        return;
    }
    let mut config = load(app);
    if !config.enabled {
        return;
    }
    if ensure_token(&mut config).is_ok() {
        let _ = save(app, &config);
        let _ = bind(app, &config);
    }
}

fn stop_live() {
    if let Ok(mut slot) = LIVE.lock() {
        if let Some(live) = slot.take() {
            live.stop.store(true, Ordering::SeqCst);
            let _ = TcpStream::connect(("127.0.0.1", live.port));
        }
    }
}

fn bind(app: &AppHandle, config: &Config) -> Result<()> {
    stop_live();
    if !config.enabled {
        return Ok(());
    }
    if config.port < 1024 {
        return Err("mcp");
    }
    let listener = TcpListener::bind(("127.0.0.1", config.port)).map_err(|_| "mcp")?;
    listener.set_nonblocking(true).map_err(|_| "mcp")?;
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let token = config.token.clone();
    let handle = app.clone();
    thread::spawn(move || {
        while !flag.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, addr)) => {
                    if !addr.ip().is_loopback() {
                        continue;
                    }
                    let _ = serve(&handle, stream, &token);
                }
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(40));
                }
                Err(_) => break,
            }
        }
    });
    if let Ok(mut slot) = LIVE.lock() {
        *slot = Some(Live {
            stop,
            port: config.port,
        });
    }
    Ok(())
}

fn serve(app: &AppHandle, mut stream: TcpStream, token: &str) -> Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let mut buf = vec![0u8; MAX_BODY + 2048];
    let mut n = 0;
    loop {
        let read = stream.read(&mut buf[n..]).map_err(|_| "mcp")?;
        if read == 0 {
            break;
        }
        n += read;
        if n >= buf.len() {
            return reply(&mut stream, 413, "text/plain", b"too large");
        }
        if let Some(end) = find_headers(&buf[..n]) {
            let header = std::str::from_utf8(&buf[..end]).map_err(|_| "mcp")?;
            let len = content_length(header).unwrap_or(0);
            if len > MAX_BODY {
                return reply(&mut stream, 413, "text/plain", b"too large");
            }
            if n >= end + 4 + len {
                return dispatch(
                    app,
                    &mut stream,
                    header,
                    &buf[end + 4..end + 4 + len],
                    token,
                );
            }
        }
    }
    Err("mcp")
}

fn find_headers(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|part| part == b"\r\n\r\n")
}

fn content_length(header: &str) -> Option<usize> {
    header.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if name.eq_ignore_ascii_case("content-length") {
            value.trim().parse().ok()
        } else {
            None
        }
    })
}

fn header_value<'a>(header: &'a str, key: &str) -> Option<&'a str> {
    header.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case(key).then_some(value.trim())
    })
}

fn dispatch(
    app: &AppHandle,
    stream: &mut TcpStream,
    header: &str,
    body: &[u8],
    token: &str,
) -> Result<()> {
    let mut lines = header.lines();
    let request = lines.next().unwrap_or("");
    if request.starts_with("GET ") {
        return reply(
            stream,
            200,
            "application/json",
            br#"{"name":"glowsnip","transport":"mcp"}"#,
        );
    }
    if !request.starts_with("POST ") {
        return reply(stream, 405, "text/plain", b"method");
    }
    let auth = header_value(header, "authorization").unwrap_or("");
    if auth != format!("Bearer {token}") {
        return reply(stream, 401, "text/plain", b"unauthorized");
    }
    let payload: Value = serde_json::from_slice(body).map_err(|_| "mcp")?;
    let response = rpc(app, &payload);
    let bytes = serde_json::to_vec(&response).map_err(|_| "mcp")?;
    reply(stream, 200, "application/json", &bytes)
}

pub fn rpc(app: &AppHandle, payload: &Value) -> Value {
    let id = payload.get("id").cloned().unwrap_or(Value::Null);
    let method = payload.get("method").and_then(Value::as_str).unwrap_or("");
    match method {
        "initialize" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "protocolVersion": "2024-11-05",
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "glowsnip", "version": crate::update::current() }
            }
        }),
        "notifications/initialized" | "ping" => json!({ "jsonrpc": "2.0", "id": id, "result": {} }),
        "tools/list" => json!({ "jsonrpc": "2.0", "id": id, "result": { "tools": tools() } }),
        "tools/call" => {
            let params = payload.get("params").cloned().unwrap_or(json!({}));
            match call(app, &params) {
                Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
                Err(message) => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{ "type": "text", "text": message }],
                        "isError": true
                    }
                }),
            }
        }
        _ => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32601, "message": "Method not found" }
        }),
    }
}

fn tools() -> Value {
    json!([
        {
            "name": "glowsnip_app_info",
            "title": "App info",
            "description": "Return GlowSnip version and local MCP limits. Does not capture the screen.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
            "annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false }
        },
        {
            "name": "glowsnip_list_history",
            "title": "List history",
            "description": "List local history metadata after redaction. Does not return OCR text or original frames.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "minimum": 1, "maximum": 50, "default": 20 }
                },
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false }
        },
        {
            "name": "glowsnip_search_history",
            "title": "Search history",
            "description": "Search redacted history titles, sources and OCR index. Returns metadata only.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "minLength": 1, "maxLength": 200 },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 50, "default": 20 }
                },
                "required": ["query"],
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false }
        },
        {
            "name": "glowsnip_get_history_image",
            "title": "Get history image",
            "description": "Return a flattened PNG of one history record after mosaic, blur and cover were merged. Cannot restore the original.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "integer", "minimum": 1 }
                },
                "required": ["id"],
                "additionalProperties": false
            },
            "annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false }
        }
    ])
}

fn call(app: &AppHandle, params: &Value) -> std::result::Result<Value, String> {
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let args = params.get("arguments").cloned().unwrap_or(json!({}));
    match name {
        "glowsnip_app_info" => Ok(text_result(json!({
            "name": "GlowSnip",
            "version": crate::update::current(),
            "mcp": "loopback",
            "history": "redacted"
        }))),
        "glowsnip_list_history" => {
            let limit = limit_of(&args)?;
            let items = crate::history::mcp_shots(app, "", limit).map_err(|e| e.to_string())?;
            Ok(text_result(json!({ "items": items })))
        }
        "glowsnip_search_history" => {
            let query = args
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if query.is_empty() || query.chars().count() > 200 {
                return Err("query required".into());
            }
            let limit = limit_of(&args)?;
            let items = crate::history::mcp_shots(app, query, limit).map_err(|e| e.to_string())?;
            Ok(text_result(json!({ "items": items })))
        }
        "glowsnip_get_history_image" => {
            let id = args
                .get("id")
                .and_then(Value::as_u64)
                .ok_or("id required")?;
            let png = crate::history::mcp_png(app, id).map_err(|e| e.to_string())?;
            let encoded = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, png);
            Ok(json!({
                "content": [{ "type": "image", "data": encoded, "mimeType": "image/png" }],
                "structuredContent": { "id": id, "mimeType": "image/png" },
                "isError": false
            }))
        }
        _ => Err("unknown tool".into()),
    }
}

fn limit_of(args: &Value) -> std::result::Result<usize, String> {
    let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(20);
    if !(1..=50).contains(&limit) {
        return Err("limit must be 1 to 50".into());
    }
    Ok(limit as usize)
}

fn text_result(value: Value) -> Value {
    json!({
        "content": [{ "type": "text", "text": value.to_string() }],
        "structuredContent": value,
        "isError": false
    })
}

fn reply(stream: &mut TcpStream, status: u16, kind: &str, body: &[u8]) -> Result<()> {
    let reason = match status {
        200 => "OK",
        401 => "Unauthorized",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        _ => "Error",
    };
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes()).map_err(|_| "mcp")?;
    stream.write_all(body).map_err(|_| "mcp")?;
    Ok(())
}

fn home(window: &WebviewWindow) -> Result<()> {
    if window.label() == "main" {
        Ok(())
    } else {
        Err("denied")
    }
}

#[tauri::command]
pub fn mcp_config(window: WebviewWindow) -> Result<Status> {
    home(&window)?;
    let mut config = load(window.app_handle());
    if config.token.is_empty() && !cfg!(feature = "smoke-test") {
        ensure_token(&mut config)?;
        save(window.app_handle(), &config)?;
    }
    Ok(status_of(&config))
}

#[tauri::command]
pub fn mcp_save(window: WebviewWindow, enabled: bool, port: u16) -> Result<Status> {
    home(&window)?;
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    if port < 1024 {
        return Err("mcp");
    }
    let mut config = load(window.app_handle());
    ensure_token(&mut config)?;
    config.enabled = enabled;
    config.port = port;
    save(window.app_handle(), &config)?;
    bind(window.app_handle(), &config)?;
    Ok(status_of(&config))
}

#[tauri::command]
pub fn mcp_rotate(window: WebviewWindow) -> Result<Status> {
    home(&window)?;
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let mut config = load(window.app_handle());
    config.token = token()?;
    save(window.app_handle(), &config)?;
    if config.enabled {
        bind(window.app_handle(), &config)?;
    }
    Ok(status_of(&config))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_read_only_tools() {
        let tools = tools();
        let names: Vec<_> = tools
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap().to_string())
            .collect();
        assert!(names.contains(&"glowsnip_app_info".into()));
        assert!(names.contains(&"glowsnip_get_history_image".into()));
        assert!(!names
            .iter()
            .any(|name| name.contains("capture") || name.contains("clipboard")));
    }
}
