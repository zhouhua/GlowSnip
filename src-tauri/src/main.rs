#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod account;
mod ai;
mod annotation;
mod audio;
mod ax;
mod autostart;
mod barcode;
mod color;
mod dragout;
mod history;
mod http;
mod glow;
mod layout;
mod movie;
mod ocr;
mod output;
mod pin;
mod pin_store;
mod platform;
mod record;
mod redaction;
mod screens;
mod scroll;
mod session;
#[cfg(feature = "smoke-test")]
mod smoke;
mod text;
mod translate;
mod translate_bitmap;
mod vault;
#[cfg(windows)]
mod wgc;
mod mcp;
mod update;
mod xlsx;

use session::{Action, Edit, Region, Result, Session};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Mutex,
};
use tauri::{
    ipc::Response, AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

#[derive(serde::Serialize, Clone)]
struct Meta {
    id: u64,
    width: u32,
    height: u32,
    windows: Vec<Region>,
    contents: Vec<Region>,
    glow: bool,
    multi: bool,
    source: Source,
}
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Source {
    Screen,
    Scroll,
    #[cfg(feature = "smoke-test")]
    Grid,
}
struct Active {
    data: Session,
    meta: Meta,
    #[cfg(target_os = "macos")]
    display: u32,
    #[cfg(windows)]
    origin: (i32, i32),
    scroll: Option<ScrollSession>,
}
struct ScrollSession {
    roll: scroll::Roll,
    pending: Option<image::RgbaImage>,
    region: Region,
    busy: bool,
    display: u32,
    window_id: u32,
    origin: (i32, i32),
}
#[derive(Default)]
struct Desktop {
    next: AtomicU64,
    starting: std::sync::atomic::AtomicBool,
    current: Mutex<Option<screens::Screens>>,
    shortcut: Mutex<Option<Shortcut>>,
    extra_keys: Mutex<Vec<(String, Shortcut)>>,
    recording: Mutex<Option<RecJob>>,
    last_record: Mutex<Option<std::path::PathBuf>>,
    ai_cancel: std::sync::atomic::AtomicBool,
    source_app: Mutex<String>,
    intent: Mutex<String>,
    ink_size: Mutex<(u32, u32)>,
    capture_ai: Mutex<Vec<u64>>,
}
struct RecJob {
    tx: std::sync::mpsc::Sender<RecCmd>,
    done: std::sync::mpsc::Receiver<Result<std::path::PathBuf>>,
    thread: Option<std::thread::JoinHandle<()>>,
    ink: std::sync::Arc<Mutex<Vec<session::Mark>>>,
    born: std::sync::Arc<Mutex<Vec<u64>>>,
    persist: std::sync::Arc<std::sync::atomic::AtomicBool>,
    laser: std::sync::Arc<Mutex<Option<(u32, u32, u64)>>>,
}
enum RecCmd {
    Arm,
    Pause,
    Resume,
    Stop,
    Cancel,
    Mic(bool),
}
fn home(w: &WebviewWindow) -> Result<()> {
    if w.label() == "main" {
        Ok(())
    } else {
        Err("denied")
    }
}
fn show_home(app: &AppHandle) {
    if cfg!(feature = "smoke-test") {
        return;
    }
    #[cfg(target_os = "macos")]
    let _ = app.show();
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

#[cfg(feature = "smoke-test")]
fn open_session(app: &AppHandle, source: Source, glow: bool) -> Result<()> {
    launch(app, source, glow, false)
}
fn launch(app: &AppHandle, source: Source, glow: bool, picker: bool) -> Result<()> {
    let state = app.state::<Desktop>();
    let captures = match source {
        Source::Screen => platform::capture()?,
        Source::Scroll => return Err("scroll"),
        #[cfg(feature = "smoke-test")]
        Source::Grid => smoke::frames(state.next.load(Ordering::Relaxed) + 1),
    };
    let multi = captures.len() > 1;
    let entries = captures
        .into_iter()
        .map(|cap| {
            let id = state.next.fetch_add(1, Ordering::Relaxed) + 1;
            let (width, height) = cap.image.dimensions();
            let mut contents = layout::regions(&cap.image);
            #[cfg(target_os = "macos")]
            {
                contents = ax::merge(contents, ax::regions(cap.display, (0, 0), width, height));
            }
            #[cfg(windows)]
            {
                contents = ax::merge(contents, ax::regions(0, cap.origin, width, height));
            }
            let meta = Meta {
                id,
                width,
                height,
                glow,
                multi,
                source,
                windows: cap
                    .windows
                    .into_iter()
                    .filter(|r| r.inside(width, height))
                    .collect(),
                contents,
            };
            Active {
                data: Session::new(id, cap.image),
                meta,
                #[cfg(target_os = "macos")]
                display: cap.display,
                #[cfg(windows)]
                origin: cap.origin,
                scroll: None,
            }
        })
        .collect();
    let group = screens::Screens::new(entries);
    let ids = group.ids();
    let first = *ids.first().ok_or("capture")?;
    {
        let mut slot = state.current.lock().map_err(|_| "session")?;
        if slot.is_some() {
            return Err("busy");
        }
        *slot = Some(group);
    }
    let _ = state.take_ai();
    for id in &ids {
        if let Err(e) = create_overlay(app, *id, picker) {
            if let Some(peers) = state.release(first, false) {
                screens::close(app, peers)
            }
            return Err(e);
        }
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(15));
        if let Some(ids) = handle.state::<Desktop>().release(first, true) {
            screens::close(&handle, ids);
            show_home(&handle);
            let _ = handle.emit_to("main", "failure", "window");
        }
    });
    if !cfg!(feature = "smoke-test") {
        let handle = app.clone();
        let scan = ids.clone();
        std::thread::spawn(move || enrich_contents(&handle, scan));
    }
    Ok(())
}

fn enrich_contents(app: &AppHandle, ids: Vec<u64>) {
    for id in ids {
        let Some((image, width, height)) = app.state::<Desktop>().frozen(id) else {
            continue;
        };
        let Ok(lines) = ocr::recognize(&image) else {
            continue;
        };
        let extra = layout::from_ocr(&lines, width, height);
        if extra.is_empty() {
            continue;
        }
        if app.state::<Desktop>().merge_contents(id, extra) {
            let _ = app.emit_to(format!("capture-{id}"), "contents-ready", ());
        }
    }
}

fn create_overlay(app: &AppHandle, id: u64, picker: bool) -> Result<()> {
    let label = format!("capture-{id}");
    let builder = WebviewWindowBuilder::new(
        app,
        label.clone(),
        WebviewUrl::App(format!("index.html?capture={id}&picker={picker}").into()),
    )
    .title("GlowSnip")
    .visible(false)
    .focused(false)
    .accept_first_mouse(true)
    .decorations(false)
    .shadow(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .disable_drag_drop_handler();
    #[cfg(all(feature = "smoke-test", target_os = "macos"))]
    let builder =
        builder.background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled);
    #[cfg(feature = "smoke-test")]
    let builder = builder.on_document_title_changed(move |window, title| {
        if let Some(check) = title.strip_prefix("fixture-failed-") {
            eprintln!(
                "Hidden WebView session {id} failed check {}",
                check.parse::<u32>().unwrap_or_default()
            );
            window.app_handle().exit(1);
        }
    });
    let editor = builder
        .inner_size(848., 744.)
        .build()
        .map_err(|_| "window")?;
    let handle = app.clone();
    editor.on_window_event(move |e| {
        if matches!(e, tauri::WindowEvent::Destroyed) {
            if let Some(mut peers) = handle.state::<Desktop>().release(id, false) {
                peers.retain(|&other| other != id);
                screens::close(&handle, peers);
                show_home(&handle)
            }
        }
    });
    if app
        .state::<Desktop>()
        .access(&label, id, |_| Ok(()))
        .is_err()
    {
        let _ = editor.destroy();
        return Err("stale");
    }
    Ok(())
}
#[tauri::command]
async fn begin(
    window: WebviewWindow,
    glow: bool,
    picker: Option<bool>,
    intent: Option<String>,
) -> Result<()> {
    home(&window)?;
    let app = window.app_handle().clone();
    let source = Source::Screen;
    let state = app.state::<Desktop>();
    if state.starting.swap(true, Ordering::SeqCst) {
        return Err("busy");
    }
    let task = || -> Result<()> {
        if state.current.lock().map_err(|_| "session")?.is_some() {
            return Err("busy");
        }
        let next = match intent.as_deref().unwrap_or("") {
            "" | "record" | "ocr" | "translate" => intent.clone().unwrap_or_default(),
            _ => return Err("invalid"),
        };
        *state.source_app.lock().map_err(|_| "session")? = record::front_app();
        *state.intent.lock().map_err(|_| "session")? = next;
        if window.is_visible().map_err(|_| "window")? && !window.is_minimized().unwrap_or(false) {
            #[cfg(windows)]
            window.minimize().map_err(|_| "window")?;
            #[cfg(not(windows))]
            window.hide().map_err(|_| "window")?;
            if source == Source::Screen {
                // Allow the compositor to remove our launcher before freezing the display.
                std::thread::sleep(std::time::Duration::from_millis(90));
            }
        }
        let result = if cfg!(feature = "smoke-test") {
            Err("permission")
        } else {
            launch(&app, source, glow, picker.unwrap_or_default())
        };
        // The permission guide follows System Settings only while it has focus.
        // Don't bring the launcher to the front on the way there.
        if !matches!(result, Ok(()) | Err("permission")) {
            show_home(&app)
        }
        result
    };
    let result = task();
    if result.is_err() {
        if let Ok(mut intent) = state.intent.lock() {
            intent.clear();
        }
    }
    state.starting.store(false, Ordering::SeqCst);
    result
}
#[tauri::command]
fn capture_intent(window: WebviewWindow, state: State<Desktop>) -> Result<String> {
    if window.label() == "main" || window.label().starts_with("pin-") {
        return Err("denied");
    }
    let mut intent = state.intent.lock().map_err(|_| "session")?;
    Ok(std::mem::take(&mut *intent))
}
#[tauri::command]
fn last_source(window: WebviewWindow, state: State<Desktop>) -> Result<String> {
    home(&window)?;
    Ok(state
        .source_app
        .lock()
        .map_err(|_| "session")?
        .clone())
}
#[tauri::command]
fn metadata(window: WebviewWindow, id: u64, state: State<Desktop>) -> Result<Meta> {
    state.access(window.label(), id, |a| Ok(a.meta.clone()))
}
#[tauri::command]
async fn pixels(window: WebviewWindow, id: u64, state: State<'_, Desktop>) -> Result<Response> {
    state.access(window.label(), id, |a| {
        Ok(Response::new(a.data.image.as_raw().clone()))
    })
}
#[tauri::command]
async fn glow_overlay(
    window: WebviewWindow,
    id: u64,
    width: f32,
    height: f32,
    pad: f32,
    time: f32,
    state: State<'_, Desktop>,
) -> Result<Response> {
    state.access(window.label(), id, |_| {
        let (w, h, x, y, hole_w, hole_h) = glow::layout(width, height, pad)?;
        let (overlay, pixels) = glow::render(w, h, x, y, hole_w, hole_h, time)?;
        Ok(Response::new(glow::pack(overlay, pixels)))
    })
}
#[tauri::command]
async fn reveal(window: WebviewWindow, id: u64, state: State<'_, Desktop>) -> Result<()> {
    if !cfg!(feature = "smoke-test") {
        #[cfg(target_os = "macos")]
        platform::place(
            &window,
            state.access(window.label(), id, |a| Ok(a.display))?,
        )?;
        #[cfg(windows)]
        {
            let ((x, y), width, height) = state.access(window.label(), id, |a| {
                Ok((a.origin, a.meta.width, a.meta.height))
            })?;
            window
                .set_position(tauri::PhysicalPosition::new(x, y))
                .map_err(|_| "window")?;
            window
                .set_size(tauri::PhysicalSize::new(width, height))
                .map_err(|_| "window")?;
        }
    }
    screens::reveal_group(&window, id, &state)
}
#[tauri::command]
fn edit(
    window: WebviewWindow,
    id: u64,
    revision: u64,
    action: Action,
    state: State<Desktop>,
) -> Result<Edit> {
    if window.label() == "main" {
        return window
            .state::<history::History>()
            .edit(id, revision, action);
    }
    if window.label().starts_with("pin-") {
        return window
            .state::<pin::Pins>()
            .edit(window.label(), id, revision, action);
    }
    state.apply(window.label(), id, revision, action)
}

fn copy_text(text: String) -> Result<()> {
    if text.chars().count() > 1_000_000 {
        return Err("copy");
    }
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let mut cb = arboard::Clipboard::new().map_err(|_| "copy")?;
    cb.set_text(text).map_err(|_| "copy")
}

#[tauri::command]
fn open_link(url: String) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let url = url.trim();
    if url.len() > 2048
        || url.chars().any(|ch| ch.is_control() || ch.is_whitespace())
        || !(url.starts_with("https://") || url.starts_with("http://"))
    {
        return Err("link");
    }
    #[cfg(target_os = "macos")]
    {
        let status = std::process::Command::new("/usr/bin/open")
            .args(["--", url])
            .status()
            .map_err(|_| "link")?;
        if !status.success() {
            return Err("link");
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = std::ffi::OsStr::new(url)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let result = unsafe {
            windows_sys::Win32::UI::Shell::ShellExecuteW(
                std::ptr::null_mut(),
                std::ptr::null(),
                wide.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
            )
        };
        if result as isize <= 32 {
            return Err("link");
        }
    }
    Ok(())
}

fn local_path(raw: &str) -> Result<std::path::PathBuf> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > 4096 || raw.chars().any(char::is_control) {
        return Err("path");
    }
    let mut text = if let Some(rest) = raw.strip_prefix("file://") {
        let rest = rest.strip_prefix("localhost").unwrap_or(rest);
        percent_decode(rest).ok_or("path")?
    } else {
        raw.to_string()
    };
    if let Some(rest) = text.strip_prefix("~/") {
        let home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .map_err(|_| "path")?;
        text = std::path::PathBuf::from(home)
            .join(rest)
            .to_string_lossy()
            .into_owned();
    }
    #[cfg(windows)]
    if text.len() >= 3 && text.as_bytes()[0] == b'/' && text.as_bytes()[2] == b':' {
        text.remove(0);
    }
    let path = std::path::PathBuf::from(&text);
    if !path.is_absolute()
        || path
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir))
    {
        return Err("path");
    }
    Ok(path)
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = input.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

#[tauri::command]
fn open_path(path: String) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let dest = local_path(&path)?;
    if !dest.exists() {
        return Err("path");
    }
    #[cfg(target_os = "macos")]
    {
        let status = std::process::Command::new("/usr/bin/open")
            .arg("--")
            .arg(&dest)
            .status()
            .map_err(|_| "path")?;
        if !status.success() {
            return Err("path");
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = dest
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let result = unsafe {
            windows_sys::Win32::UI::Shell::ShellExecuteW(
                std::ptr::null_mut(),
                std::ptr::null(),
                wide.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
            )
        };
        if result as isize <= 32 {
            return Err("path");
        }
    }
    Ok(())
}

fn copy_image(out: &image::RgbaImage) -> Result<()> {
    let mut cb = arboard::Clipboard::new().map_err(|_| "copy")?;
    cb.set_image(arboard::ImageData {
        width: out.width() as _,
        height: out.height() as _,
        bytes: out.as_raw().into(),
    })
    .map_err(|_| "copy")
}
fn finish(window: &WebviewWindow, id: u64, state: &Desktop, restore: bool) -> Result<()> {
    if window.label() != format!("capture-{id}") {
        return Err("denied");
    }
    let ids = state.release(id, false).ok_or("stale")?;
    screens::close(window.app_handle(), ids);
    if restore {
        show_home(window.app_handle())
    }
    Ok(())
}
#[tauri::command]
async fn cancel(window: WebviewWindow, id: u64, state: State<'_, Desktop>) -> Result<()> {
    let restore = state.access(window.label(), id, |a| Ok(a.meta.source != Source::Screen))?;
    #[cfg(feature = "smoke-test")]
    if cfg!(feature = "smoke-test") {
        finish(&window, id, &state, false)?;
        if id == 9 {
            smoke::after_group_cancel(window.app_handle().clone());
            return Ok(());
        }
        let clean = id == 11
            && smoke::DIALOG_DISMISSED.load(Ordering::SeqCst)
            && state.current.lock().map_err(|_| "session")?.is_none();
        println!("cancel released session {id}: {clean}");
        if clean {
            let main = window
                .app_handle()
                .get_webview_window("main")
                .ok_or("window")?;
            main.eval(include_str!("history_smoke.js"))
                .map_err(|_| "window")?;
        } else {
            window.app_handle().exit(1)
        }
        return Ok(());
    }
    finish(&window, id, &state, restore)
}
#[tauri::command]
async fn export(
    window: WebviewWindow,
    id: u64,
    revision: u64,
    save: bool,
    quick: bool,
    output: Option<output::Output>,
    state: State<'_, Desktop>,
) -> Result<()> {
    let settings = output.unwrap_or_default();
    let (out, restore) = state.access(window.label(), id, |a| {
        Ok((a.data.render(revision)?, a.meta.source != Source::Screen))
    })?;
    #[cfg(feature = "smoke-test")]
    if cfg!(feature = "smoke-test") {
        if save {
            smoke::DIALOG_DISMISSED.store(true, Ordering::SeqCst);
            return Err("dismissed");
        }
        let doc = state.access(window.label(), id, |a| pin::snapshot(&a.data, revision))?;
        let sessions = state.take_ai();
        let history = remember_history(window.app_handle(), doc, history::Kind::Copy);
        link_ai(window.app_handle(), &sessions, history);
        return smoke::verify(&window, id, &state, out);
    }
    if save {
        let dest = output::destination(&window, settings.format, quick).await?;
        let bytes = output::encode(&out, settings)?;
        state.access(window.label(), id, |a| {
            if a.data.edit.revision != revision {
                return Err("stale");
            }
            std::fs::write(&dest, bytes).map_err(|_| "save")
        })?;
        output::remember(window.app_handle(), &dest);
    } else {
        let scaled = output::scaled(&out, settings)?;
        state.access(window.label(), id, |a| {
            if a.data.edit.revision != revision {
                return Err("stale");
            }
            copy_image(&scaled)
        })?;
    }
    // Cancelled saves and failed clipboard transfers return above without recording.
    if window.state::<history::History>().paused() {
        return finish(&window, id, &state, restore);
    }
    let doc = state.access(window.label(), id, |a| pin::snapshot(&a.data, revision))?;
    let app = window.app_handle().clone();
    let sessions = state.take_ai();
    finish(&window, id, &state, restore)?;
    let history = remember_history(
        &app,
        doc,
        if save {
            history::Kind::Save
        } else {
            history::Kind::Copy
        },
    );
    link_ai(&app, &sessions, history);
    Ok(())
}
#[tauri::command]
async fn recognize(
    window: WebviewWindow,
    source: String,
    id: u64,
    revision: u64,
    state: State<'_, Desktop>,
) -> Result<Vec<ocr::Line>> {
    let image = match source.as_str() {
        "capture" => state.access(window.label(), id, |a| a.data.render(revision))?,
        "draft" => {
            home(&window)?;
            history::rendered(window.app_handle(), id, revision)?
        }
        "pin" => pin::rendered(&window, id, revision)?,
        _ => return Err("ocr"),
    };
    tauri::async_runtime::spawn_blocking(move || ocr::recognize(&image))
        .await
        .map_err(|_| "ocr")?
}
#[tauri::command]
async fn scan_codes(
    window: WebviewWindow,
    source: String,
    id: u64,
    revision: u64,
    state: State<'_, Desktop>,
) -> Result<Vec<barcode::Code>> {
    let image = match source.as_str() {
        "capture" => state.access(window.label(), id, |a| a.data.render(revision))?,
        "draft" => {
            home(&window)?;
            history::rendered(window.app_handle(), id, revision)?
        }
        "pin" => pin::rendered(&window, id, revision)?,
        _ => return Err("ocr"),
    };
    tauri::async_runtime::spawn_blocking(move || barcode::scan(&image))
        .await
        .map_err(|_| "ocr")?
}
#[tauri::command]
fn smoke_mode() -> bool {
    cfg!(feature = "smoke-test")
}
fn remember_history(app: &AppHandle, doc: Session, kind: history::Kind) -> u64 {
    let source = app
        .state::<Desktop>()
        .source_app
        .lock()
        .ok()
        .map(|value| value.clone())
        .unwrap_or_default();
    if history::excluded(app, &source) {
        return 0;
    }
    history::completed(app, doc, kind, &source)
}
fn link_ai(app: &AppHandle, sessions: &[u64], history: u64) {
    if history == 0 || sessions.is_empty() {
        return;
    }
    if let Ok(dir) = ai_dir(app) {
        let _ = ai::attach_history(&dir, sessions, history);
    }
}
fn autostart_root(app: &tauri::AppHandle) -> Result<std::path::PathBuf> {
    app.path().app_data_dir().map_err(|_| "storage")
}
#[tauri::command]
fn autostart_get(app: tauri::AppHandle) -> Result<bool> {
    if cfg!(feature = "smoke-test") {
        return Ok(false);
    }
    Ok(autostart::read(&autostart_root(&app)?))
}
#[tauri::command]
fn autostart_set(app: tauri::AppHandle, enabled: bool) -> Result<bool> {
    autostart::set(&autostart_root(&app)?, enabled)
}
#[tauri::command]
async fn save_table(window: WebviewWindow, rows: Vec<Vec<String>>) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let label = window.label();
    if label != "main" && !label.starts_with("capture-") && !label.starts_with("pin-") {
        return Err("denied");
    }
    let bytes = xlsx::workbook(&rows)?;
    let dest = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .set_file_name("GlowSnip-table.xlsx")
        .add_filter("Excel", &["xlsx"])
        .save_file()
        .await
        .ok_or("dismissed")?;
    std::fs::write(dest.path(), bytes).map_err(|_| "save")
}
#[tauri::command]
async fn save_text(window: WebviewWindow, text: String, markdown: bool) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let label = window.label();
    if label != "main" && !label.starts_with("capture-") && !label.starts_with("pin-") {
        return Err("denied");
    }
    if text.chars().count() > 1_000_000 {
        return Err("ocr");
    }
    let ext = if markdown { "md" } else { "txt" };
    let dest = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .set_file_name(format!("GlowSnip-ocr.{ext}"))
        .add_filter(if markdown { "Markdown" } else { "Text" }, &[ext])
        .save_file()
        .await
        .ok_or("dismissed")?;
    if dest.path().exists() {
        return Err("exists");
    }
    std::fs::write(dest.path(), text).map_err(|_| "save")
}
#[tauri::command(rename = "copy_text")]
fn copy_plain(text: String) -> Result<()> {
    copy_text(text)
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Default)]
struct TranslateProfile {
    id: String,
    name: String,
    url: String,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct TranslatePrefs {
    url: String,
    source: String,
    target: String,
    #[serde(default)]
    active: String,
    #[serde(default)]
    profiles: Vec<TranslateProfile>,
}

#[derive(serde::Serialize)]
struct TranslateProfileView {
    id: String,
    name: String,
    url: String,
    has_key: bool,
}

#[derive(serde::Serialize)]
struct TranslateConfig {
    url: String,
    source: String,
    target: String,
    has_key: bool,
    active: String,
    origin: String,
    profiles: Vec<TranslateProfileView>,
}

fn normalize_translate(mut prefs: TranslatePrefs) -> TranslatePrefs {
    if prefs.profiles.is_empty() && !prefs.url.trim().is_empty() {
        prefs.profiles.push(TranslateProfile {
            id: "default".into(),
            name: "默认".into(),
            url: prefs.url.clone(),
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
    }
    prefs
}

fn translate_profile_id(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
        return Err("translate");
    }
    let id: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let id = id.trim_matches('-').to_string();
    if id.is_empty() {
        Ok("profile".into())
    } else {
        Ok(id)
    }
}

#[derive(serde::Serialize)]
struct TranslateResult {
    source: String,
    translated: String,
}

fn translate_alive(
    window: &WebviewWindow,
    state: &Desktop,
    source: &str,
    id: u64,
    revision: u64,
) -> Result<()> {
    match source {
        "capture" => state.access(window.label(), id, |a| {
            if a.data.edit.revision != revision {
                Err("stale")
            } else {
                Ok(())
            }
        }),
        "draft" => {
            home(window)?;
            history::rendered(window.app_handle(), id, revision).map(|_| ())
        }
        "pin" => pin::rendered(window, id, revision).map(|_| ()),
        _ => Err("translate"),
    }
}

fn translate_dir(app: &tauri::AppHandle) -> Result<std::path::PathBuf> {
    let dir = app.path().app_data_dir().map_err(|_| "storage")?;
    std::fs::create_dir_all(&dir).map_err(|_| "storage")?;
    Ok(dir)
}

fn load_translate_prefs(app: &tauri::AppHandle) -> TranslatePrefs {
    let fallback = TranslatePrefs {
        url: String::new(),
        source: "auto".into(),
        target: "zh".into(),
        active: String::new(),
        profiles: Vec::new(),
    };
    let Ok(dir) = translate_dir(app) else {
        return fallback;
    };
    let Ok(text) = std::fs::read_to_string(dir.join("translate.json")) else {
        return fallback;
    };
    normalize_translate(serde_json::from_str(&text).unwrap_or(fallback))
}

fn load_translate_keys(
    app: &tauri::AppHandle,
) -> Result<std::collections::BTreeMap<String, String>> {
    let dir = translate_dir(app)?;
    let mut keys = std::collections::BTreeMap::new();
    if let Ok(bytes) = std::fs::read(dir.join("translate-keys")) {
        let plain = vault::protect(&bytes, false)?;
        keys = serde_json::from_slice(&plain).map_err(|_| "storage")?;
    }
    if let Ok(bytes) = std::fs::read(dir.join("translate-key")) {
        let plain = vault::protect(&bytes, false)?;
        let key = String::from_utf8(plain).map_err(|_| "storage")?;
        keys.entry("default".into()).or_insert(key);
    }
    Ok(keys)
}

fn save_translate_keys(
    app: &tauri::AppHandle,
    keys: &std::collections::BTreeMap<String, String>,
) -> Result<()> {
    let dir = translate_dir(app)?;
    let sealed = vault::protect(&serde_json::to_vec(keys).map_err(|_| "storage")?, true)?;
    std::fs::write(dir.join("translate-keys"), sealed).map_err(|_| "storage")?;
    let _ = std::fs::remove_file(dir.join("translate-key"));
    Ok(())
}

fn load_translate_key(app: &tauri::AppHandle) -> Result<String> {
    let prefs = load_translate_prefs(app);
    let keys = load_translate_keys(app)?;
    Ok(keys
        .get(&prefs.active)
        .cloned()
        .or_else(|| keys.get("default").cloned())
        .unwrap_or_default())
}

#[tauri::command]
fn translate_config(app: tauri::AppHandle) -> Result<TranslateConfig> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    ensure_official_translate(&app)?;
    let prefs = load_translate_prefs(&app);
    let keys = load_translate_keys(&app).unwrap_or_default();
    Ok(TranslateConfig {
        has_key: keys
            .get(&prefs.active)
            .or_else(|| keys.get("default"))
            .is_some_and(|key| !key.is_empty()),
        url: prefs.url,
        source: prefs.source,
        target: prefs.target,
        active: prefs.active,
        origin: inkara_origin(&app).unwrap_or_default(),
        profiles: prefs
            .profiles
            .into_iter()
            .map(|profile| TranslateProfileView {
                has_key: keys.get(&profile.id).is_some_and(|key| !key.is_empty()),
                id: profile.id,
                name: profile.name,
                url: profile.url,
            })
            .collect(),
    })
}

#[tauri::command]
fn translate_save(
    app: tauri::AppHandle,
    url: String,
    source: String,
    target: String,
    key: Option<String>,
) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let origin = inkara_origin(&app)?;
    let url = if url.trim().is_empty() {
        String::new()
    } else if account::official_url(&url, &origin) {
        origin.clone()
    } else {
        translate::endpoint(&url)?.to_string()
    };
    translate::language(&source, true)?;
    translate::language(&target, false)?;
    let dir = translate_dir(&app)?;
    let mut prefs = load_translate_prefs(&app);
    prefs.source = source;
    prefs.target = target;
    prefs.url = url.clone();
    if prefs.profiles.is_empty() {
        prefs.profiles.push(TranslateProfile {
            id: "default".into(),
            name: "默认".into(),
            url: url.clone(),
        });
        prefs.active = "default".into();
    }
    if let Some(profile) = prefs
        .profiles
        .iter_mut()
        .find(|profile| profile.id == prefs.active)
    {
        profile.url = url;
    }
    std::fs::write(
        dir.join("translate.json"),
        serde_json::to_vec(&normalize_translate(prefs.clone())).map_err(|_| "storage")?,
    )
    .map_err(|_| "storage")?;
    if let Some(key) = key {
        if key.chars().count() > 500 {
            return Err("translate");
        }
        let mut keys = load_translate_keys(&app)?;
        if key.is_empty() {
            keys.remove(&prefs.active);
        } else {
            keys.insert(prefs.active.clone(), key);
        }
        save_translate_keys(&app, &keys)?;
    }
    Ok(())
}

#[tauri::command]
fn translate_select(app: tauri::AppHandle, id: String) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let mut prefs = load_translate_prefs(&app);
    if !prefs.profiles.iter().any(|profile| profile.id == id) {
        return Err("translate");
    }
    prefs.active = id;
    let dir = translate_dir(&app)?;
    std::fs::write(
        dir.join("translate.json"),
        serde_json::to_vec(&normalize_translate(prefs)).map_err(|_| "storage")?,
    )
    .map_err(|_| "storage")
}

#[tauri::command]
fn translate_add(app: tauri::AppHandle, name: String) -> Result<String> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let mut prefs = load_translate_prefs(&app);
    if prefs.profiles.len() >= 8 {
        return Err("translate");
    }
    let mut id = translate_profile_id(&name)?;
    let mut n = 2u32;
    while prefs.profiles.iter().any(|profile| profile.id == id) {
        id = format!("{}{n}", translate_profile_id(&name)?);
        n += 1;
    }
    prefs.profiles.push(TranslateProfile {
        id: id.clone(),
        name: name.trim().to_string(),
        url: String::new(),
    });
    prefs.active = id.clone();
    let dir = translate_dir(&app)?;
    std::fs::write(
        dir.join("translate.json"),
        serde_json::to_vec(&normalize_translate(prefs)).map_err(|_| "storage")?,
    )
    .map_err(|_| "storage")?;
    Ok(id)
}

#[tauri::command]
fn translate_remove(app: tauri::AppHandle, id: String) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let mut prefs = load_translate_prefs(&app);
    prefs.profiles.retain(|profile| profile.id != id);
    if prefs.active == id {
        prefs.active = prefs
            .profiles
            .first()
            .map(|profile| profile.id.clone())
            .unwrap_or_default();
    }
    let dir = translate_dir(&app)?;
    std::fs::write(
        dir.join("translate.json"),
        serde_json::to_vec(&normalize_translate(prefs)).map_err(|_| "storage")?,
    )
    .map_err(|_| "storage")?;
    let mut keys = load_translate_keys(&app)?;
    keys.remove(&id);
    save_translate_keys(&app, &keys)
}

#[tauri::command]
async fn translate_text(
    window: WebviewWindow,
    source: String,
    id: u64,
    revision: u64,
    state: State<'_, Desktop>,
) -> Result<TranslateResult> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let image = match source.as_str() {
        "capture" => state.access(window.label(), id, |a| {
            if a.data.edit.revision != revision {
                return Err("stale");
            }
            a.data.render(revision)
        })?,
        "draft" => {
            home(&window)?;
            history::rendered(window.app_handle(), id, revision)?
        }
        "pin" => pin::rendered(&window, id, revision)?,
        _ => return Err("translate"),
    };
    let text = tauri::async_runtime::spawn_blocking(move || {
        let lines = ocr::recognize(&image)?;
        Ok::<_, &'static str>(
            lines
                .iter()
                .map(|line| line.text.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
        )
    })
    .await
    .map_err(|_| "translate")??;
    translate_alive(&window, &state, &source, id, revision)?;
    let app = window.app_handle().clone();
    ensure_official_translate(&app)?;
    let prefs = load_translate_prefs(&app);
    translate::language(&prefs.source, true)?;
    translate::language(&prefs.target, false)?;
    let origin = inkara_origin(&app)?;
    let translated = if account::official_url(&prefs.url, &origin) {
        let dir = account_dir(&app)?;
        let source_lang = prefs.source.clone();
        let target_lang = prefs.target.clone();
        let text_owned = text.clone();
        tauri::async_runtime::spawn_blocking(move || {
            account::translate(&dir, &origin, &text_owned, &source_lang, &target_lang)
        })
        .await
        .map_err(|_| "translate")??
    } else {
        let key = load_translate_key(&app)?;
        let url = translate::endpoint(&prefs.url)?.to_string();
        let body = translate::payload(&text, &prefs.source, &prefs.target, &key)?;
        tauri::async_runtime::spawn_blocking(move || translate::post(&url, &body))
            .await
            .map_err(|_| "translate")??
    };
    translate_alive(&window, &state, &source, id, revision)?;
    Ok(TranslateResult {
        source: text,
        translated,
    })
}

#[tauri::command]
async fn translate_output(
    window: WebviewWindow,
    source: String,
    id: u64,
    revision: u64,
    text: String,
    pin: bool,
    state: State<'_, Desktop>,
) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let image = match source.as_str() {
        "capture" => state.access(window.label(), id, |a| {
            if a.data.edit.revision != revision {
                return Err("stale");
            }
            a.data.render(revision)
        })?,
        "draft" => {
            home(&window)?;
            history::rendered(window.app_handle(), id, revision)?
        }
        "pin" => pin::rendered(&window, id, revision)?,
        _ => return Err("translate"),
    };
    let composed = translate_bitmap::overlay(&image, &text)?;
    translate_alive(&window, &state, &source, id, revision)?;
    if pin {
        let app = window.app_handle().clone();
        let next = app.state::<Desktop>().next.fetch_add(1, Ordering::Relaxed) + 1;
        let (w, h) = composed.dimensions();
        let mut doc = Session::new(next, composed);
        doc.edit.region = Some(Region { x: 0, y: 0, w, h });
        translate_alive(&window, &state, &source, id, revision)?;
        return pin::from_history(&app, doc).await;
    }
    let dest = output::destination(&window, output::Format::Png, false).await?;
    translate_alive(&window, &state, &source, id, revision)?;
    std::fs::write(&dest, session::png(&composed)?).map_err(|_| "save")?;
    output::remember(window.app_handle(), &dest);
    Ok(())
}

#[derive(serde::Serialize)]
struct AiProfileView {
    id: String,
    name: String,
    url: String,
    model: String,
    has_key: bool,
}
#[derive(serde::Serialize)]
struct AiConfig {
    url: String,
    model: String,
    has_key: bool,
    active: String,
    origin: String,
    profiles: Vec<AiProfileView>,
}

#[derive(serde::Serialize, Clone)]
struct AiDelta {
    token: u64,
    text: String,
}

#[derive(serde::Serialize)]
struct AiAnswer {
    session: u64,
    text: String,
}

fn ai_dir(app: &tauri::AppHandle) -> Result<std::path::PathBuf> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|_| "storage")?
        .join("ai-v1");
    std::fs::create_dir_all(&dir).map_err(|_| "storage")?;
    Ok(dir)
}

fn load_ai_prefs(app: &tauri::AppHandle) -> ai::Prefs {
    let Ok(dir) = ai_dir(app) else {
        return ai::Prefs::default();
    };
    let Ok(text) = std::fs::read_to_string(dir.join("ai.json")) else {
        return ai::Prefs::default();
    };
    ai::normalize(serde_json::from_str(&text).unwrap_or_default())
}

fn account_dir(app: &tauri::AppHandle) -> Result<std::path::PathBuf> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|_| "storage")?
        .join("account-v1");
    std::fs::create_dir_all(&dir).map_err(|_| "storage")?;
    Ok(dir)
}

fn inkara_origin(app: &tauri::AppHandle) -> Result<String> {
    Ok(account::origin_of(&account_dir(app)?))
}

fn translate_unset(prefs: &TranslatePrefs) -> bool {
    prefs.url.trim().is_empty() && prefs.profiles.is_empty()
}

fn official_translate_at(origin: &str) -> TranslatePrefs {
    let origin = origin.trim().trim_end_matches('/').to_string();
    TranslatePrefs {
        url: origin.clone(),
        source: "auto".into(),
        target: "zh".into(),
        active: "official".into(),
        profiles: vec![TranslateProfile {
            id: "official".into(),
            name: "官方".into(),
            url: origin,
        }],
    }
}

fn ensure_official_translate(app: &tauri::AppHandle) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Ok(());
    }
    let origin = inkara_origin(app)?;
    let prefs = load_translate_prefs(app);
    if translate_unset(&prefs) {
        let dir = translate_dir(app)?;
        std::fs::write(
            dir.join("translate.json"),
            serde_json::to_vec(&normalize_translate(official_translate_at(&origin)))
                .map_err(|_| "storage")?,
        )
        .map_err(|_| "storage")?;
    }
    Ok(())
}

fn ensure_official(app: &tauri::AppHandle) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Ok(());
    }
    let origin = inkara_origin(app)?;
    let mut prefs = load_ai_prefs(app);
    if ai::unset(&prefs) {
        prefs = ai::official_at(&origin);
        write_ai_prefs(app, &prefs)?;
        return Ok(());
    }
    let keys = load_ai_keys(app).unwrap_or_default();
    let active_key = keys
        .get(&prefs.active)
        .or_else(|| keys.get("default"))
        .cloned()
        .unwrap_or_default();
    let bailian = prefs.url.contains("dashscope.aliyuncs.com");
    if prefs.active == "bailian" || (bailian && active_key.is_empty()) {
        prefs = ai::official_at(&origin);
        write_ai_prefs(app, &prefs)?;
    }
    Ok(())
}

fn load_ai_keys(app: &tauri::AppHandle) -> Result<std::collections::BTreeMap<String, String>> {
    let dir = ai_dir(app)?;
    let mut keys = std::collections::BTreeMap::new();
    let mapped = dir.join("ai-keys");
    if let Ok(bytes) = std::fs::read(&mapped) {
        let plain = vault::protect(&bytes, false)?;
        keys = serde_json::from_slice(&plain).map_err(|_| "storage")?;
    }
    if let Ok(bytes) = std::fs::read(dir.join("ai-key")) {
        let plain = vault::protect(&bytes, false)?;
        let key = String::from_utf8(plain).map_err(|_| "storage")?;
        keys.entry("default".into()).or_insert(key);
    }
    Ok(keys)
}

fn save_ai_keys(
    app: &tauri::AppHandle,
    keys: &std::collections::BTreeMap<String, String>,
) -> Result<()> {
    let dir = ai_dir(app)?;
    let sealed = vault::protect(&serde_json::to_vec(keys).map_err(|_| "storage")?, true)?;
    std::fs::write(dir.join("ai-keys"), sealed).map_err(|_| "storage")?;
    let _ = std::fs::remove_file(dir.join("ai-key"));
    Ok(())
}

fn load_ai_key(app: &tauri::AppHandle) -> Result<String> {
    let prefs = load_ai_prefs(app);
    let keys = load_ai_keys(app)?;
    Ok(keys
        .get(&prefs.active)
        .cloned()
        .or_else(|| keys.get("default").cloned())
        .unwrap_or_default())
}

fn write_ai_prefs(app: &tauri::AppHandle, prefs: &ai::Prefs) -> Result<()> {
    let dir = ai_dir(app)?;
    std::fs::write(
        dir.join("ai.json"),
        serde_json::to_vec(&ai::normalize(prefs.clone())).map_err(|_| "storage")?,
    )
    .map_err(|_| "storage")
}

#[tauri::command]
fn ai_config(app: tauri::AppHandle) -> Result<AiConfig> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    ensure_official(&app)?;
    let prefs = load_ai_prefs(&app);
    let keys = load_ai_keys(&app).unwrap_or_default();
    Ok(AiConfig {
        has_key: keys
            .get(&prefs.active)
            .or_else(|| keys.get("default"))
            .is_some_and(|key| !key.is_empty()),
        url: prefs.url,
        model: prefs.model,
        active: prefs.active,
        origin: inkara_origin(&app).unwrap_or_default(),
        profiles: prefs
            .profiles
            .into_iter()
            .map(|profile| AiProfileView {
                has_key: keys.get(&profile.id).is_some_and(|key| !key.is_empty()),
                id: profile.id,
                name: profile.name,
                url: profile.url,
                model: profile.model,
            })
            .collect(),
    })
}

#[tauri::command]
fn ai_save(app: tauri::AppHandle, url: String, model: String, key: Option<String>) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let origin = inkara_origin(&app)?;
    let url = if url.trim().is_empty() {
        String::new()
    } else if account::official_url(&url, &origin) {
        origin.clone()
    } else {
        ai::chat_url(&url)?;
        translate::endpoint(&url)?.to_string()
    };
    if !model.trim().is_empty() {
        ai::model_name(&model)?;
    }
    let mut prefs = load_ai_prefs(&app);
    if prefs.profiles.is_empty() {
        prefs.profiles.push(ai::Profile {
            id: "default".into(),
            name: "默认".into(),
            url: url.clone(),
            model: model.trim().to_string(),
        });
        prefs.active = "default".into();
    }
    if let Some(profile) = prefs
        .profiles
        .iter_mut()
        .find(|profile| profile.id == prefs.active)
    {
        profile.url = url.clone();
        profile.model = model.trim().to_string();
    }
    prefs.url = url;
    prefs.model = model.trim().to_string();
    write_ai_prefs(&app, &prefs)?;
    if let Some(key) = key {
        if key.chars().count() > 500 {
            return Err("ai");
        }
        let mut keys = load_ai_keys(&app)?;
        if key.is_empty() {
            keys.remove(&prefs.active);
        } else {
            keys.insert(prefs.active.clone(), key);
        }
        save_ai_keys(&app, &keys)?;
    }
    Ok(())
}

#[tauri::command]
fn ai_select(app: tauri::AppHandle, id: String) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let mut prefs = load_ai_prefs(&app);
    if !prefs.profiles.iter().any(|profile| profile.id == id) {
        return Err("ai");
    }
    prefs.active = id;
    write_ai_prefs(&app, &prefs)
}

#[tauri::command]
fn ai_add(app: tauri::AppHandle, name: String) -> Result<String> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let mut prefs = load_ai_prefs(&app);
    if prefs.profiles.len() >= 8 {
        return Err("ai");
    }
    let mut id = ai::profile_id(&name)?;
    let mut n = 2u32;
    while prefs.profiles.iter().any(|profile| profile.id == id) {
        id = format!("{}{n}", ai::profile_id(&name)?);
        n += 1;
    }
    prefs.profiles.push(ai::Profile {
        id: id.clone(),
        name: name.trim().to_string(),
        url: String::new(),
        model: String::new(),
    });
    prefs.active = id.clone();
    write_ai_prefs(&app, &prefs)?;
    Ok(id)
}

#[tauri::command]
fn ai_remove(app: tauri::AppHandle, id: String) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let mut prefs = load_ai_prefs(&app);
    prefs.profiles.retain(|profile| profile.id != id);
    if prefs.active == id {
        prefs.active = prefs
            .profiles
            .first()
            .map(|profile| profile.id.clone())
            .unwrap_or_default();
    }
    write_ai_prefs(&app, &prefs)?;
    let mut keys = load_ai_keys(&app)?;
    keys.remove(&id);
    save_ai_keys(&app, &keys)
}

#[tauri::command]
fn ai_stop(state: State<'_, Desktop>) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    state
        .ai_cancel
        .store(true, std::sync::atomic::Ordering::SeqCst);
    Ok(())
}

fn capture_image(
    window: &WebviewWindow,
    state: &Desktop,
    source: &str,
    id: u64,
    revision: u64,
) -> Result<image::RgbaImage> {
    match source {
        "capture" => state.access(window.label(), id, |a| {
            if a.data.edit.revision != revision {
                return Err("stale");
            }
            a.data.render(revision)
        }),
        "draft" => {
            home(window)?;
            history::rendered(window.app_handle(), id, revision)
        }
        "pin" => pin::rendered(window, id, revision),
        _ => Err("ai"),
    }
}

#[derive(serde::Deserialize)]
struct AiAsk {
    source: String,
    id: u64,
    revision: u64,
    prompt: String,
    session: Option<u64>,
    temporary: bool,
    token: u64,
    regenerate: bool,
}

#[tauri::command]
async fn ai_ask(window: WebviewWindow, ask: AiAsk, state: State<'_, Desktop>) -> Result<AiAnswer> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let AiAsk {
        source,
        id,
        revision,
        prompt,
        session,
        temporary,
        token,
        regenerate,
    } = ask;
    let prompt = ai::prompt_text(&prompt)?.to_string();
    let app = window.app_handle().clone();
    let dir = ai_dir(&app)?;
    let (png, mut turns, mut meta) = if source == "session" {
        home(&window)?;
        let session = session.ok_or("stale")?;
        let (meta, turns, png) = ai::load(&dir, session)?;
        (png, turns, meta)
    } else {
        let image = capture_image(&window, &state, &source, id, revision)?;
        ensure_official(&app)?;
        let prefs = load_ai_prefs(&app);
        ai::image_ready(&prefs.url, image.width(), image.height())?;
        let png = ai::encode_image(&image)?;
        if let Some(session) = session {
            let (meta, turns, _) = ai::load(&dir, session)?;
            (png, turns, meta)
        } else {
            (
                png,
                Vec::new(),
                ai::SessionMeta {
                    id: 0,
                    created: pin_store::now(),
                    title: ai::title_of(&prompt),
                    favorite: false,
                    temporary,
                    history: if source == "draft" {
                        history::draft_origin(&app, id).unwrap_or(0)
                    } else {
                        0
                    },
                },
            )
        }
    };
    if regenerate {
        if turns.last().is_some_and(|turn| turn.role == "assistant") {
            turns.pop();
        }
        if turns.last().is_some_and(|turn| turn.role == "user") {
            turns.pop();
        }
    }
    if source != "session" {
        translate_alive(&window, &state, &source, id, revision)?;
    }
    ensure_official(&app)?;
    let prefs = load_ai_prefs(&app);
    let origin = inkara_origin(&app)?;
    let official = account::official_url(&prefs.url, &origin);
    let key = load_ai_key(&app)?;
    let body = if official {
        String::new()
    } else {
        ai::payload(&prefs.model, &turns, &prompt, Some(&png), true)?
    };
    state
        .ai_cancel
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let url = prefs.url.clone();
    let app_events = app.clone();
    let ask_prompt = prompt.clone();
    let ask_turns = turns.clone();
    let ask_png = png.clone();
    let text = tauri::async_runtime::spawn_blocking(move || {
        let state = app_events.state::<Desktop>();
        if official {
            let dir = account_dir(&app_events)?;
            account::ask(
                &dir,
                &origin,
                &ask_turns,
                &ask_prompt,
                Some(&ask_png),
                &state.ai_cancel,
                &mut |delta| {
                    let _ = app_events.emit(
                        "ai-delta",
                        AiDelta {
                            token,
                            text: delta.to_string(),
                        },
                    );
                },
            )
        } else {
            ai::complete(&url, &key, &body, &state.ai_cancel, &mut |delta| {
                let _ = app_events.emit(
                    "ai-delta",
                    AiDelta {
                        token,
                        text: delta.to_string(),
                    },
                );
            })
        }
    })
    .await
    .map_err(|_| "ai")??;
    if source != "session" {
        translate_alive(&window, &state, &source, id, revision)?;
    }
    turns.push(ai::Turn {
        role: "user".into(),
        text: prompt,
    });
    turns.push(ai::Turn {
        role: "assistant".into(),
        text: text.clone(),
    });
    meta.temporary = temporary || meta.temporary;
    let saved = ai::save_session(&dir, meta, &turns, &png)?;
    if source == "capture" {
        state.remember_ai(saved.id);
    }
    Ok(AiAnswer {
        session: saved.id,
        text,
    })
}

#[tauri::command]
async fn ai_test(app: tauri::AppHandle, state: State<'_, Desktop>) -> Result<String> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    ensure_official(&app)?;
    let prefs = load_ai_prefs(&app);
    let origin = inkara_origin(&app)?;
    if account::official_url(&prefs.url, &origin) {
        let dir = account_dir(&app)?;
        let status = tauri::async_runtime::spawn_blocking(move || account::me(&dir, &origin))
            .await
            .map_err(|_| "account")??;
        if !status.logged_in {
            return Err("login");
        }
        return Ok("OK".into());
    }
    let key = load_ai_key(&app)?;
    let body = ai::payload(&prefs.model, &[], "Reply with OK.", None, false)?;
    state
        .ai_cancel
        .store(false, std::sync::atomic::Ordering::SeqCst);
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Desktop>();
        ai::complete(&prefs.url, &key, &body, &state.ai_cancel, &mut |_| {})
    })
    .await
    .map_err(|_| "ai")?
}

#[tauri::command]
async fn account_status(app: tauri::AppHandle) -> Result<account::Status> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let dir = account_dir(&app)?;
    let origin = inkara_origin(&app)?;
    tauri::async_runtime::spawn_blocking(move || account::me(&dir, &origin))
        .await
        .map_err(|_| "account")?
}

#[tauri::command]
async fn account_email(app: tauri::AppHandle, email: String) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let origin = inkara_origin(&app)?;
    tauri::async_runtime::spawn_blocking(move || account::email_send(&origin, &email))
        .await
        .map_err(|_| "account")?
}

#[tauri::command]
async fn account_login(app: tauri::AppHandle, email: String, code: String) -> Result<account::Status> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let dir = account_dir(&app)?;
    let origin = inkara_origin(&app)?;
    tauri::async_runtime::spawn_blocking(move || account::login(&dir, &origin, &email, &code))
        .await
        .map_err(|_| "account")?
}

#[tauri::command]
fn account_logout(app: tauri::AppHandle) -> Result<account::Status> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let dir = account_dir(&app)?;
    let origin = inkara_origin(&app)?;
    account::logout(&dir, &origin)
}

#[tauri::command]
async fn account_catalog(app: tauri::AppHandle) -> Result<Vec<account::CatalogItem>> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let origin = inkara_origin(&app)?;
    let (items, _) = tauri::async_runtime::spawn_blocking(move || account::catalog(&origin))
        .await
        .map_err(|_| "account")??;
    Ok(items)
}

#[tauri::command]
async fn account_ledger(app: tauri::AppHandle) -> Result<account::Ledger> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let dir = account_dir(&app)?;
    let origin = inkara_origin(&app)?;
    tauri::async_runtime::spawn_blocking(move || account::ledger(&dir, &origin))
        .await
        .map_err(|_| "account")?
}

#[tauri::command]
async fn account_checkout(app: tauri::AppHandle, sku: String) -> Result<String> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let dir = account_dir(&app)?;
    let origin = inkara_origin(&app)?;
    tauri::async_runtime::spawn_blocking(move || account::checkout(&dir, &origin, &sku))
        .await
        .map_err(|_| "account")?
}

#[tauri::command]
fn ai_list(window: WebviewWindow, query: Option<String>) -> Result<Vec<ai::SessionMeta>> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    home(&window)?;
    ai::list(
        &ai_dir(window.app_handle())?,
        query.as_deref().unwrap_or(""),
    )
}

#[tauri::command]
fn ai_get(window: WebviewWindow, id: u64) -> Result<(ai::SessionMeta, Vec<ai::Turn>, Vec<u8>)> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    home(&window)?;
    ai::load(&ai_dir(window.app_handle())?, id)
}

#[tauri::command]
fn ai_rename(window: WebviewWindow, id: u64, title: String) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    home(&window)?;
    ai::update_meta(&ai_dir(window.app_handle())?, id, Some(title), None)
}

#[tauri::command]
fn ai_star(window: WebviewWindow, id: u64, favorite: bool) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    home(&window)?;
    ai::update_meta(&ai_dir(window.app_handle())?, id, None, Some(favorite))
}

#[tauri::command]
fn ai_delete(window: WebviewWindow, id: u64) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let dir = ai_dir(window.app_handle())?;
    if window.label() != "main" {
        let (meta, _, _) = ai::load(&dir, id)?;
        if !meta.temporary {
            return Err("denied");
        }
    }
    ai::delete(&dir, id)
}

#[tauri::command]
async fn ai_export(window: WebviewWindow, id: u64) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    home(&window)?;
    let (meta, turns, _) = ai::load(&ai_dir(window.app_handle())?, id)?;
    let dest = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .set_file_name("GlowSnip-AI.md")
        .add_filter("Markdown", &["md"])
        .save_file()
        .await
        .ok_or("dismissed")?;
    std::fs::write(dest.path(), ai::markdown(&meta, &turns)).map_err(|_| "save")
}

#[derive(serde::Serialize)]
struct ScrollView {
    width: u32,
    height: u32,
    added: u32,
    phase: &'static str,
    axis: &'static str,
    forward: bool,
    guess: u32,
}

fn scroll_view(roll: &scroll::Roll, push: Option<scroll::Push>) -> ScrollView {
    let (width, height) = roll.image().dimensions();
    let (phase, added, axis, forward, guess) = match push {
        Some(scroll::Push::Grew {
            added,
            axis,
            forward,
        }) => (
            "run",
            added,
            if axis == scroll::Axis::X { "x" } else { "y" },
            forward,
            0,
        ),
        Some(scroll::Push::Still) => ("still", 0, roll.axis_name(), true, 0),
        Some(scroll::Push::Unsure {
            axis,
            forward,
            guess,
        }) => (
            "unsure",
            0,
            if axis == scroll::Axis::X { "x" } else { "y" },
            forward,
            guess,
        ),
        None => ("ready", 0, roll.axis_name(), true, 0),
    };
    ScrollView {
        width,
        height,
        added,
        phase,
        axis,
        forward,
        guess,
    }
}

fn scroll_idle(window: &WebviewWindow) {
    let _ = platform::scroll_mode(window, false);
}

#[tauri::command]
fn scroll_begin(
    window: WebviewWindow,
    id: u64,
    revision: u64,
    state: State<Desktop>,
) -> Result<ScrollView> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    if !platform::accessibility() {
        return Err("accessibility");
    }
    let frame = state.access(window.label(), id, |a| {
        if a.scroll.is_some() {
            return Err("busy");
        }
        a.data.render(revision)
    })?;
    let roll = scroll::Roll::start(frame)?;
    let region = state.access(window.label(), id, |a| a.data.edit.region.ok_or("empty"))?;
    #[cfg(target_os = "macos")]
    let (display, window_id, origin) = (
        state.access(window.label(), id, |a| Ok(a.display))?,
        platform::window_id(&window)?,
        (0, 0),
    );
    #[cfg(windows)]
    let (display, window_id, origin) = (0, 0, state.access(window.label(), id, |a| Ok(a.origin))?);
    #[cfg(not(any(target_os = "macos", windows)))]
    let (display, window_id, origin) = (0, 0, (0, 0));
    state.access(window.label(), id, |a| {
        if a.data.edit.revision != revision {
            return Err("stale");
        }
        a.scroll = Some(ScrollSession {
            roll,
            pending: None,
            region,
            busy: false,
            display,
            window_id,
            origin,
        });
        Ok(())
    })?;
    if let Err(err) = platform::scroll_mode(&window, true) {
        let _ = state.access(window.label(), id, |a| {
            a.scroll = None;
            Ok(())
        });
        return Err(err);
    }
    state.access(window.label(), id, |a| {
        Ok(scroll_view(&a.scroll.as_ref().ok_or("scroll")?.roll, None))
    })
}

#[tauri::command]
async fn scroll_step(
    window: WebviewWindow,
    id: u64,
    forward: bool,
    state: State<'_, Desktop>,
) -> Result<ScrollView> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let shot = state.access(window.label(), id, |a| {
        let job = a.scroll.as_mut().ok_or("scroll")?;
        if job.busy {
            return Err("busy");
        }
        job.busy = true;
        Ok((job.display, job.origin, job.window_id, job.region))
    })?;
    let host = window.clone();
    let captured = match tauri::async_runtime::spawn_blocking(move || {
        platform::grab(shot.0, shot.1, shot.2, shot.3, forward)
    })
    .await
    {
        Ok(result) => result,
        Err(_) => Err("scroll"),
    };
    let frame = match captured {
        Ok(frame) => frame,
        Err(err) => {
            let _ = state.access(host.label(), id, |a| {
                if let Some(job) = a.scroll.as_mut() {
                    job.busy = false;
                }
                Ok(())
            });
            scroll_idle(&host);
            if err == "pause" {
                return state.access(host.label(), id, |a| {
                    Ok(scroll_view(&a.scroll.as_ref().ok_or("scroll")?.roll, None))
                });
            }
            return Err(err);
        }
    };
    state.access(window.label(), id, |a| {
        let job = a.scroll.as_mut().ok_or("scroll")?;
        job.busy = false;
        let push = job.roll.push(&frame)?;
        if matches!(push, scroll::Push::Unsure { .. }) {
            job.pending = Some(frame);
        } else {
            job.pending = None;
        }
        Ok(scroll_view(&job.roll, Some(push)))
    })
}

#[tauri::command]
fn scroll_hold(window: WebviewWindow, id: u64, state: State<Desktop>) -> Result<ScrollView> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let view = state.access(window.label(), id, |a| {
        let job = a.scroll.as_mut().ok_or("scroll")?;
        job.busy = false;
        Ok(scroll_view(&job.roll, None))
    })?;
    scroll_idle(&window);
    Ok(view)
}

#[tauri::command]
fn scroll_apply(
    window: WebviewWindow,
    id: u64,
    forward: bool,
    shift: u32,
    state: State<Desktop>,
) -> Result<ScrollView> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    state.access(window.label(), id, |a| {
        let job = a.scroll.as_mut().ok_or("scroll")?;
        let frame = job.pending.clone().ok_or("scroll")?;
        job.roll.force(&frame, forward, shift)?;
        job.pending = None;
        Ok(scroll_view(&job.roll, None))
    })
}

#[tauri::command]
fn scroll_undo(window: WebviewWindow, id: u64, state: State<Desktop>) -> Result<ScrollView> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    state.access(window.label(), id, |a| {
        let job = a.scroll.as_mut().ok_or("scroll")?;
        job.roll.undo()?;
        job.pending = None;
        Ok(scroll_view(&job.roll, None))
    })
}

#[tauri::command]
fn scroll_finish(window: WebviewWindow, id: u64, state: State<Desktop>) -> Result<Edit> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let edit = state.access(window.label(), id, |a| {
        let job = a.scroll.take().ok_or("scroll")?;
        let (w, h) = job.roll.image().dimensions();
        let edit = a.data.adopt(job.roll.image().clone())?;
        a.meta.width = w;
        a.meta.height = h;
        a.meta.source = Source::Scroll;
        a.meta.windows.clear();
        Ok(edit)
    })?;
    scroll_idle(&window);
    Ok(edit)
}

fn scroll_image(window: &WebviewWindow, id: u64, state: &Desktop) -> Result<image::RgbaImage> {
    state.access(window.label(), id, |a| {
        Ok(a.scroll.as_ref().ok_or("scroll")?.roll.image().clone())
    })
}

#[tauri::command]
async fn scroll_output(
    window: WebviewWindow,
    id: u64,
    pdf: bool,
    state: State<'_, Desktop>,
) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let image = scroll_image(&window, id, &state)?;
    let output = output::Output {
        format: if pdf {
            output::Format::Pdf
        } else {
            output::Format::Png
        },
        ..output::Output::default()
    };
    let dest = output::destination(&window, output.format, false).await?;
    let bytes = output::encode(&image, output)?;
    state.access(window.label(), id, |a| {
        if a.scroll.is_none() {
            return Err("stale");
        }
        std::fs::write(&dest, bytes).map_err(|_| "save")
    })?;
    output::remember(window.app_handle(), &dest);
    Ok(())
}

#[tauri::command]
async fn scroll_slices(window: WebviewWindow, id: u64, state: State<'_, Desktop>) -> Result<u32> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let image = scroll_image(&window, id, &state)?;
    let folder = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .pick_folder()
        .await
        .ok_or("dismissed")?;
    let slices = output::slices(&image);
    let stamp = output::local_stamp();
    state.access(window.label(), id, |a| {
        if a.scroll.is_none() {
            return Err("stale");
        }
        for (i, slice) in slices.iter().enumerate() {
            let path = output::unused_file(
                folder.path(),
                &format!("GlowSnip-{stamp}-{}", i + 1),
                "png",
            );
            std::fs::write(path, session::png(slice)?).map_err(|_| "save")?;
        }
        Ok(())
    })?;
    Ok(slices.len() as u32)
}

fn record_file(app: &AppHandle, extension: &str) -> Result<std::path::PathBuf> {
    let dir = output::remembered(app)
        .or_else(|| {
            let dir = app.path().app_data_dir().ok()?.join("recordings");
            std::fs::create_dir_all(&dir).ok()?;
            Some(dir)
        })
        .ok_or("storage")?;
    Ok(output::unused_file(
        &dir,
        &format!("GlowSnip-{}", output::local_stamp()),
        extension,
    ))
}

fn record_worker(
    spec: RecSpec,
    rx: std::sync::mpsc::Receiver<RecCmd>,
    opened: std::sync::mpsc::Sender<Result<()>>,
    ready: std::sync::mpsc::Sender<Result<()>>,
    done: std::sync::mpsc::Sender<Result<std::path::PathBuf>>,
) {
    let mut announced = false;
    let fail =
        |ready: &std::sync::mpsc::Sender<Result<()>>, announced: &mut bool, err: &'static str| {
            if !*announced {
                *announced = true;
                let _ = ready.send(Err(err));
            }
            let _ = std::fs::remove_file(&spec.path);
            let _ = done.send(Err(err));
        };
    let live = match movie::Live::open(
        spec.display,
        spec.origin,
        spec.window,
        spec.region,
        spec.cursor && spec.cursor_style == 0 && cfg!(target_os = "macos"),
    ) {
        Ok(live) => live,
        Err(err) => {
            let _ = opened.send(Err(err));
            return fail(&ready, &mut announced, err);
        }
    };
    let _ = opened.send(Ok(()));
    let want_audio = spec.kind == movie::Kind::Mp4 && (spec.system || spec.mic);
    let mut sound = if want_audio {
        match audio::Capture::open(spec.system, spec.mic) {
            Ok(sound) => Some(sound),
            Err(err) => {
                let _ = opened.send(Err(err));
                return fail(&ready, &mut announced, err);
            }
        }
    } else {
        None
    };
    let (out_w, out_h) = match record::scaled_size(spec.region.w, spec.region.h, spec.scale) {
        Ok(size) => size,
        Err(err) => return fail(&ready, &mut announced, err),
    };
    let mut film = match movie::Movie::create_audio(
        &spec.path,
        out_w,
        out_h,
        spec.kind,
        want_audio,
        spec.quality,
    ) {
        Ok(film) => film,
        Err(err) => return fail(&ready, &mut announced, err),
    };
    loop {
        match rx.recv_timeout(std::time::Duration::from_secs(3)) {
            Ok(RecCmd::Arm) => break,
            Ok(RecCmd::Cancel) | Err(_) => {
                drop(film);
                return fail(&ready, &mut announced, "record");
            }
            Ok(_) => {}
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(50));
    let mut clock = record::Clock::start(0);
    let origin = std::time::Instant::now();
    let mut generation = 0u64;
    let mut frames = 0u32;
    let mut buffer = vec![0u8; spec.region.w as usize * spec.region.h as usize * 4];
    let mut was_left = false;
    let mut was_right = false;
    let mut clicks: Vec<(i32, i32, u64, bool)> = Vec::new();
    let mut trail: Vec<(i32, i32)> = Vec::new();
    let mut combo = String::new();
    let mut combo_at = 0u64;
    let _ = live.pull(&mut buffer, &mut generation);
    loop {
        let message = rx.recv_timeout(std::time::Duration::from_millis(
            1000 / u64::from(record::FPS),
        ));
        let now = origin.elapsed().as_millis() as u64;
        let stop = matches!(
            message,
            Ok(RecCmd::Stop) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
        );
        if matches!(message, Ok(RecCmd::Cancel)) {
            drop(film);
            return fail(&ready, &mut announced, "record");
        }
        if matches!(message, Ok(RecCmd::Pause)) {
            clock.pause(now);
        }
        if matches!(message, Ok(RecCmd::Resume)) {
            clock.resume(now);
        }
        if let Ok(RecCmd::Mic(on)) = message {
            if let Some(sound) = sound.as_mut() {
                sound.set_mic(on);
            }
        }
        let limit = if spec.kind == movie::Kind::Gif {
            record::GIF_MAX_MS
        } else {
            record::MAX_MS
        };
        if stop || (clock.elapsed() >= limit && frames > 0) {
            let saved = frames > 0 && film.finish().is_ok();
            if !announced {
                let _ = ready.send(if saved { Ok(()) } else { Err("record") });
            }
            if saved {
                let _ = done.send(Ok(spec.path));
            } else {
                let _ = std::fs::remove_file(&spec.path);
                let _ = done.send(Err("record"));
            }
            return;
        }
        if clock.paused() {
            continue;
        }
        clock.seek(now);
        let pulled = live.pull(&mut buffer, &mut generation);
        let Some((width, height)) = pulled.unwrap_or(None) else {
            if !announced && now > 4000 {
                drop(film);
                return fail(&ready, &mut announced, "record");
            }
            continue;
        };
        if width != spec.region.w || height != spec.region.h {
            continue;
        }
        let live_ink = spec.ink.lock().map(|marks| !marks.is_empty()).unwrap_or(false);
        let live_laser = spec.laser.lock().map(|p| p.is_some()).unwrap_or(false);
        if !spec.marks.is_empty()
            || live_ink
            || live_laser
            || spec.clicks
            || spec.zoom > 1.0
            || spec.spotlight
            || spec.trail
            || spec.keys
            || spec.inset
            || (spec.cursor && (spec.cursor_style != 0 || cfg!(windows)))
        {
            if let Some(mut image) =
                image::RgbaImage::from_raw(width, height, std::mem::take(&mut buffer))
            {
                if !spec.marks.is_empty() {
                    redaction::flatten(&mut image, spec.region, &spec.marks);
                }
                if let Ok(live) = spec.ink.lock() {
                    let born = spec.born.lock().ok();
                    let persist = spec.persist.load(std::sync::atomic::Ordering::SeqCst);
                    let now_ms = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis() as u64)
                        .unwrap_or(0);
                    let kept: Vec<session::Mark> = live
                        .iter()
                        .enumerate()
                        .filter(|(i, mark)| {
                            if persist {
                                return true;
                            }
                            let age = born
                                .as_ref()
                                .and_then(|times| times.get(*i).copied())
                                .map(|at| now_ms.saturating_sub(at))
                                .unwrap_or(0);
                            let limit = if mark.tool == session::Tool::Pen {
                                3000
                            } else {
                                5000
                            };
                            age <= limit
                        })
                        .map(|(_, mark)| mark.clone())
                        .collect();
                    if !kept.is_empty() {
                        let _ = session::paint_ink(&mut image, &kept);
                    }
                }
                if let Ok(laser) = spec.laser.lock() {
                    if let Some((x, y, at)) = *laser {
                        let now_ms = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_millis() as u64)
                            .unwrap_or(0);
                        if now_ms.saturating_sub(at) <= 180 {
                            record::laser(&mut image, x as i32, y as i32);
                        }
                    }
                }
                let pointer = record::pointer(spec.display, spec.origin, spec.region);
                if let Some(pointer) = pointer {
                    if spec.trail {
                        trail.push((pointer.x, pointer.y));
                        if trail.len() > 18 {
                            trail.remove(0);
                        }
                        record::trail(&mut image, &trail);
                    }
                    if spec.spotlight {
                        record::spotlight(&mut image, pointer.x, pointer.y);
                    }
                    if spec.clicks {
                        let elapsed = clock.elapsed();
                        if pointer.left && !was_left {
                            clicks.push((pointer.x, pointer.y, elapsed, false));
                        }
                        if pointer.right && !was_right {
                            clicks.push((pointer.x, pointer.y, elapsed, true));
                        }
                        was_left = pointer.left;
                        was_right = pointer.right;
                        clicks.retain(|(_, _, at, _)| elapsed.saturating_sub(*at) <= 420);
                        for (x, y, at, right) in &clicks {
                            record::ripple(
                                &mut image,
                                *x,
                                *y,
                                elapsed.saturating_sub(*at),
                                *right,
                            );
                        }
                    }
                    if spec.keys {
                        if let Some(next) = record::combo() {
                            combo = next;
                            combo_at = clock.elapsed();
                        }
                        if !combo.is_empty() && clock.elapsed().saturating_sub(combo_at) <= 900 {
                            record::stamp_at(&mut image, &combo, spec.key_top);
                        }
                    }
                    if spec.cursor && (spec.cursor_style != 0 || cfg!(windows)) {
                        if spec.cursor_style == 1 {
                            record::cursor_ring(&mut image, pointer.x, pointer.y);
                        } else {
                            record::cursor_arrow(&mut image, pointer.x, pointer.y);
                        }
                    }
                    if spec.inset {
                        record::inset(&mut image, pointer.x, pointer.y, spec.zoom);
                    }
                    if spec.zoom > 1.0 && !spec.inset {
                        image = record::follow(&image, pointer.x, pointer.y, spec.zoom);
                    }
                } else if spec.keys {
                    if let Some(next) = record::combo() {
                        combo = next;
                        combo_at = clock.elapsed();
                    }
                    if !combo.is_empty() && clock.elapsed().saturating_sub(combo_at) <= 900 {
                        record::stamp_at(&mut image, &combo, spec.key_top);
                    }
                }
                buffer = image.into_raw();
            }
        }
        let mut frame = buffer.clone();
        if out_w != width || out_h != height {
            if let Some(image) = image::RgbaImage::from_raw(width, height, frame) {
                frame = image::imageops::resize(
                    &image,
                    out_w,
                    out_h,
                    image::imageops::FilterType::Triangle,
                )
                .into_raw();
            } else {
                frame = buffer.clone();
            }
        }
        match film.push(&frame, clock.elapsed()) {
            Ok(true) => {
                frames += 1;
                if let Some(sound) = sound.as_mut() {
                    let pcm = sound.pull(audio::frames_for_ms(1000 / u64::from(record::FPS)));
                    let _ = film.push_pcm(&pcm, clock.elapsed());
                }
                if !announced {
                    announced = true;
                    let _ = ready.send(Ok(()));
                }
            }
            Ok(false) => {}
            Err(_) => {
                drop(film);
                return fail(&ready, &mut announced, "record");
            }
        }
    }
}

struct RecSpec {
    path: std::path::PathBuf,
    region: Region,
    marks: Vec<session::Mark>,
    display: u32,
    origin: (i32, i32),
    window: u32,
    cursor: bool,
    cursor_style: u8,
    zoom: f64,
    clicks: bool,
    spotlight: bool,
    trail: bool,
    keys: bool,
    key_top: bool,
    inset: bool,
    system: bool,
    mic: bool,
    scale: u32,
    quality: u32,
    kind: movie::Kind,
    ink: std::sync::Arc<Mutex<Vec<session::Mark>>>,
    born: std::sync::Arc<Mutex<Vec<u64>>>,
    persist: std::sync::Arc<std::sync::atomic::AtomicBool>,
    laser: std::sync::Arc<Mutex<Option<(u32, u32, u64)>>>,
}

#[derive(serde::Deserialize)]
struct RecordStart {
    cursor: bool,
    cursor_style: Option<String>,
    format: String,
    zoom: Option<f64>,
    clicks: Option<bool>,
    spotlight: Option<bool>,
    trail: Option<bool>,
    keys: Option<bool>,
    key_pos: Option<String>,
    inset: Option<bool>,
    system: Option<bool>,
    mic: Option<bool>,
    scale: Option<u32>,
    quality: Option<u32>,
}

#[tauri::command]
fn record_start(
    window: WebviewWindow,
    id: u64,
    revision: u64,
    opts: RecordStart,
    state: State<Desktop>,
) -> Result<String> {
    let cursor = opts.cursor;
    let cursor_style = match opts.cursor_style.as_deref() {
        Some("ring") => 1,
        Some("arrow") => 2,
        Some("system") | None => 0,
        _ => return Err("record"),
    };
    let key_top = match opts.key_pos.as_deref() {
        Some("top") => true,
        Some("bottom") | None => false,
        _ => return Err("record"),
    };
    let format = opts.format;
    let zoom = opts.zoom;
    let clicks = opts.clicks;
    let spotlight = opts.spotlight.unwrap_or(false);
    let trail = opts.trail.unwrap_or(false);
    let keys = opts.keys.unwrap_or(false);
    let inset = opts.inset.unwrap_or(false);
    let system = opts.system.unwrap_or(true) && format == "mp4";
    let mic = opts.mic.unwrap_or(false) && format == "mp4";
    let scale = match opts.scale.unwrap_or(100) {
        50 | 75 | 100 => opts.scale.unwrap_or(100),
        _ => return Err("record"),
    };
    let quality = match opts.quality.unwrap_or(100) {
        50 | 100 | 150 => opts.quality.unwrap_or(100),
        _ => return Err("record"),
    };
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    if mic && !audio::request_mic()? {
        return Err("microphone");
    }
    if state.recording.lock().map_err(|_| "record")?.is_some() {
        return Err("busy");
    }
    let region = state.access(window.label(), id, |active| {
        if active.data.edit.revision != revision {
            return Err("stale");
        }
        record::frame_size(active.data.edit.region.ok_or("empty")?)
    })?;
    let marks = state.access(window.label(), id, |active| {
        Ok(active.data.edit.marks.clone())
    })?;
    #[cfg(target_os = "macos")]
    let (display, origin, window_id) = (
        state.access(window.label(), id, |active| Ok(active.display))?,
        (0, 0),
        platform::window_id(&window)?,
    );
    #[cfg(windows)]
    let (display, origin, window_id) = (
        0,
        state.access(window.label(), id, |active| Ok(active.origin))?,
        0,
    );
    #[cfg(not(any(target_os = "macos", windows)))]
    let (display, origin, window_id) = (0, 0, 0);
    let kind = match format.as_str() {
        "mp4" => movie::Kind::Mp4,
        "gif" => movie::Kind::Gif,
        _ => return Err("record"),
    };
    let zoom = zoom.unwrap_or(0.0);
    if !record::zoom_ok(zoom) {
        return Err("record");
    }
    let path = record_file(
        window.app_handle(),
        if kind == movie::Kind::Gif {
            "gif"
        } else {
            "mp4"
        },
    )?;
    let spec = RecSpec {
        path: path.clone(),
        region,
        marks,
        display,
        origin,
        window: window_id,
        cursor,
        cursor_style,
        zoom,
        clicks: clicks.unwrap_or(false),
        spotlight,
        trail,
        keys,
        key_top,
        inset,
        system,
        mic,
        scale,
        quality,
        kind,
        ink: std::sync::Arc::new(Mutex::new(Vec::new())),
        born: std::sync::Arc::new(Mutex::new(Vec::new())),
        persist: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)),
        laser: std::sync::Arc::new(Mutex::new(None)),
    };
    *state.ink_size.lock().map_err(|_| "record")? = (region.w, region.h);
    let ink = spec.ink.clone();
    let born = spec.born.clone();
    let persist = spec.persist.clone();
    let laser = spec.laser.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let (opened_tx, opened_rx) = std::sync::mpsc::channel();
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || record_worker(spec, rx, opened_tx, ready_tx, done_tx));
    match opened_rx.recv_timeout(std::time::Duration::from_secs(20)) {
        Ok(Ok(())) => {}
        Ok(Err(err)) => {
            let _ = thread.join();
            return Err(err);
        }
        Err(_) => {
            let _ = tx.send(RecCmd::Cancel);
            let _ = thread.join();
            return Err(ready_rx
                .try_recv()
                .ok()
                .and_then(Result::err)
                .unwrap_or("record"));
        }
    }
    if let Err(err) = movie::chrome(&window, true) {
        let _ = tx.send(RecCmd::Cancel);
        let _ = thread.join();
        let _ = movie::chrome(&window, false);
        return Err(err);
    }
    let _ = tx.send(RecCmd::Arm);
    match ready_rx.recv_timeout(std::time::Duration::from_secs(5)) {
        Ok(Ok(())) => {
            *state.recording.lock().map_err(|_| "record")? = Some(RecJob {
                tx,
                done: done_rx,
                thread: Some(thread),
                ink,
                born,
                persist,
                laser,
            });
            Ok(path.to_string_lossy().into_owned())
        }
        other => {
            let _ = tx.send(RecCmd::Cancel);
            let _ = thread.join();
            let _ = movie::chrome(&window, false);
            Err(match other {
                Ok(Err(err)) => err,
                _ => "record",
            })
        }
    }
}

fn record_send(state: &Desktop, cmd: RecCmd) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    state
        .recording
        .lock()
        .map_err(|_| "record")?
        .as_ref()
        .ok_or("record")?
        .tx
        .send(cmd)
        .map_err(|_| "record")
}

fn finish_record(
    window: &WebviewWindow,
    state: &Desktop,
    cmd: RecCmd,
) -> Result<Option<std::path::PathBuf>> {
    let Some(mut job) = state.recording.lock().map_err(|_| "record")?.take() else {
        let _ = movie::chrome(window, false);
        close_ink(window.app_handle());
        return Err("record");
    };
    let _ = job.tx.send(cmd);
    let end = job
        .done
        .recv_timeout(std::time::Duration::from_secs(8))
        .map_err(|_| "record")?;
    if let Some(thread) = job.thread.take() {
        let _ = thread.join();
    }
    let _ = movie::chrome(window, false);
    close_ink(window.app_handle());
    end.map(Some)
}

fn close_ink(app: &AppHandle) {
    if let Some(ink) = app.get_webview_window("record-ink") {
        let _ = ink.destroy();
    }
}

fn ink_window(window: &WebviewWindow) -> Result<()> {
    if window.label() == "record-ink" || window.label().starts_with("capture-") {
        Ok(())
    } else {
        Err("denied")
    }
}

fn place_ink(capture: &WebviewWindow, region: Region) -> Result<(i32, i32, u32, u32)> {
    let monitor = capture
        .current_monitor()
        .map_err(|_| "window")?
        .ok_or("window")?;
    let origin = monitor.position();
    Ok((
        origin.x + region.x as i32,
        origin.y + region.y as i32,
        region.w,
        region.h,
    ))
}

fn open_ink(app: &AppHandle, capture: &WebviewWindow, region: Region) -> Result<()> {
    close_ink(app);
    let (x, y, w, h) = place_ink(capture, region)?;
    let ink = WebviewWindowBuilder::new(
        app,
        "record-ink",
        WebviewUrl::App(format!("index.html?ink=1&w={w}&h={h}").into()),
    )
    .title("GlowSnip")
    .visible(false)
    .focused(true)
    .accept_first_mouse(true)
    .decorations(false)
    .shadow(false)
    .transparent(true)
    .always_on_top(true)
    .skip_taskbar(true)
    .disable_drag_drop_handler()
    .inner_size(f64::from(w), f64::from(h))
    .build()
    .map_err(|_| "window")?;
    ink.set_position(tauri::PhysicalPosition::new(x, y))
        .map_err(|_| "window")?;
    ink.set_size(tauri::PhysicalSize::new(w, h))
        .map_err(|_| "window")?;
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE,
        };
        if let Ok(hwnd) = ink.hwnd() {
            unsafe {
                let _ = SetWindowDisplayAffinity(
                    hwnd.0 as *mut std::ffi::c_void,
                    WDA_EXCLUDEFROMCAPTURE,
                );
            }
        }
    }
    ink.show().map_err(|_| "window")?;
    let _ = capture.set_always_on_top(true);
    let _ = capture.show();
    Ok(())
}

#[tauri::command]
fn record_ink_open(window: WebviewWindow, id: u64, state: State<Desktop>) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    if window.label() != format!("capture-{id}") {
        return Err("denied");
    }
    if state.recording.lock().map_err(|_| "record")?.is_none() {
        return Err("record");
    }
    let region = state.access(window.label(), id, |active| {
        record::frame_size(active.data.edit.region.ok_or("empty")?)
    })?;
    open_ink(window.app_handle(), &window, region)
}

#[tauri::command]
fn record_ink_close(window: WebviewWindow) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    ink_window(&window)?;
    close_ink(window.app_handle());
    Ok(())
}

#[tauri::command]
fn record_ink(
    window: WebviewWindow,
    marks: Vec<session::Mark>,
    state: State<Desktop>,
) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    ink_window(&window)?;
    let (width, height) = *state.ink_size.lock().map_err(|_| "record")?;
    if marks.len() > 200
        || marks.iter().any(|mark| {
            !matches!(
                mark.tool,
                session::Tool::Pen | session::Tool::Line | session::Tool::Arrow | session::Tool::Box
            ) || !mark.valid(width.max(1), height.max(1))
        })
    {
        return Err("invalid");
    }
    let job = state.recording.lock().map_err(|_| "record")?;
    let job = job.as_ref().ok_or("record")?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let mut ink = job.ink.lock().map_err(|_| "record")?;
    let mut born = job.born.lock().map_err(|_| "record")?;
    let next_born = marks
        .iter()
        .enumerate()
        .map(|(i, mark)| {
            if ink.get(i) == Some(mark) {
                born.get(i).copied().unwrap_or(now)
            } else {
                now
            }
        })
        .collect();
    *ink = marks;
    *born = next_born;
    Ok(())
}

#[tauri::command]
fn record_ink_persist(window: WebviewWindow, persist: bool, state: State<Desktop>) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    ink_window(&window)?;
    let job = state.recording.lock().map_err(|_| "record")?;
    job.as_ref()
        .ok_or("record")?
        .persist
        .store(persist, std::sync::atomic::Ordering::SeqCst);
    Ok(())
}

#[tauri::command]
fn record_laser(window: WebviewWindow, x: u32, y: u32, state: State<Desktop>) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    ink_window(&window)?;
    let (width, height) = *state.ink_size.lock().map_err(|_| "record")?;
    if x > width || y > height {
        return Err("invalid");
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let job = state.recording.lock().map_err(|_| "record")?;
    *job.as_ref().ok_or("record")?.laser.lock().map_err(|_| "record")? = Some((x, y, now));
    Ok(())
}

#[tauri::command]
fn record_mic(on: bool, state: State<Desktop>) -> Result<()> {
    record_send(&state, RecCmd::Mic(on))
}

#[tauri::command]
fn record_pause(state: State<Desktop>) -> Result<()> {
    record_send(&state, RecCmd::Pause)
}

#[tauri::command]
fn record_resume(state: State<Desktop>) -> Result<()> {
    record_send(&state, RecCmd::Resume)
}

#[tauri::command]
fn record_stop(window: WebviewWindow, state: State<Desktop>) -> Result<String> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let path = finish_record(&window, &state, RecCmd::Stop)?.ok_or("record")?;
    *state.last_record.lock().map_err(|_| "record")? = Some(path.clone());
    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command]
fn record_cancel(window: WebviewWindow, state: State<Desktop>) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    if let Ok(Some(path)) = finish_record(&window, &state, RecCmd::Cancel) {
        let _ = std::fs::remove_file(path);
    }
    Ok(())
}

fn saved_recording(path: &str, state: &Desktop) -> Result<std::path::PathBuf> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let saved = state.last_record.lock().map_err(|_| "record")?.clone();
    let file = std::path::PathBuf::from(path);
    if saved.as_ref() != Some(&file) {
        return Err("record");
    }
    Ok(file)
}

#[tauri::command]
fn record_show(path: String, state: State<Desktop>) -> Result<()> {
    let file = saved_recording(&path, &state)?;
    if !file.is_file() {
        return Err("record");
    }
    #[cfg(target_os = "macos")]
    let opened = std::process::Command::new("open").arg(&file).status();
    #[cfg(windows)]
    let opened = std::process::Command::new("explorer").arg(&file).status();
    #[cfg(not(any(target_os = "macos", windows)))]
    let opened: std::io::Result<std::process::ExitStatus> = Err(std::io::Error::other("record"));
    if opened.map(|status| status.success()).unwrap_or(false) {
        Ok(())
    } else {
        Err("record")
    }
}

#[tauri::command]
fn record_folder(path: String, state: State<Desktop>) -> Result<()> {
    let file = saved_recording(&path, &state)?;
    let dir = file.parent().filter(|dir| dir.is_dir()).ok_or("record")?;
    #[cfg(target_os = "macos")]
    let opened = std::process::Command::new("open").arg(dir).status();
    #[cfg(windows)]
    let opened = std::process::Command::new("explorer").arg(dir).status();
    #[cfg(not(any(target_os = "macos", windows)))]
    let opened: std::io::Result<std::process::ExitStatus> = Err(std::io::Error::other("record"));
    if opened.map(|status| status.success()).unwrap_or(false) {
        Ok(())
    } else {
        Err("record")
    }
}

#[tauri::command]
fn record_delete(path: String, state: State<Desktop>) -> Result<()> {
    let file = saved_recording(&path, &state)?;
    if file.is_file() {
        std::fs::remove_file(&file).map_err(|_| "record")?;
    }
    *state.last_record.lock().map_err(|_| "record")? = None;
    Ok(())
}

#[tauri::command]
fn record_copy(path: String, state: State<Desktop>) -> Result<()> {
    let file = saved_recording(&path, &state)?;
    if !file.is_file() {
        return Err("record");
    }
    record::copy_file(&file)
}

#[tauri::command]
async fn record_save(window: WebviewWindow, path: String, state: State<'_, Desktop>) -> Result<()> {
    let file = saved_recording(&path, &state)?;
    if !file.is_file() {
        return Err("record");
    }
    let ext = file
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("mp4");
    let dest = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .set_file_name(
            file.file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("GlowSnip.mp4"),
        )
        .add_filter(ext, &[ext])
        .save_file()
        .await
        .map(|picked| picked.path().to_path_buf())
        .ok_or("dismissed")?;
    if dest == file {
        return Ok(());
    }
    if dest.exists() {
        return Err("exists");
    }
    std::fs::copy(&file, &dest).map_err(|_| "save")?;
    Ok(())
}

#[tauri::command]
fn record_preview(path: String, state: State<Desktop>) -> Result<Response> {
    let file = saved_recording(&path, &state)?;
    let meta = std::fs::metadata(&file).map_err(|_| "record")?;
    if !meta.is_file() || meta.len() > 800_000_000 {
        return Err("record");
    }
    let bytes = std::fs::read(&file).map_err(|_| "record")?;
    Ok(Response::new(bytes))
}

#[tauri::command]
fn scroll_cancel(window: WebviewWindow, id: u64, state: State<Desktop>) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let _ = state.access(window.label(), id, |a| {
        a.scroll = None;
        Ok(())
    });
    scroll_idle(&window);
    Ok(())
}
#[tauri::command]
async fn output_size(
    window: WebviewWindow,
    source: String,
    id: u64,
    revision: u64,
    output: output::Output,
    state: State<'_, Desktop>,
) -> Result<u64> {
    let image = match source.as_str() {
        "capture" => state.access(window.label(), id, |a| a.data.render(revision))?,
        "draft" => {
            home(&window)?;
            history::rendered(window.app_handle(), id, revision)?
        }
        "pin" => pin::rendered(&window, id, revision)?,
        _ => return Err("output"),
    };
    Ok(output::encode(&image, output)?.len() as u64)
}
#[tauri::command]
async fn hotkey(window: WebviewWindow, key: String, state: State<'_, Desktop>) -> Result<()> {
    home(&window)?;
    if cfg!(feature = "smoke-test") {
        // The launcher subscribes before registration. Exercise the same event without a real key.
        #[cfg(target_os = "macos")]
        window
            .emit_to("main", "capture", ())
            .map_err(|_| "window")?;
        return Err("denied");
    }

    let mut active = state.shortcut.lock().map_err(|_| "shortcut")?;
    if key.is_empty() {
        if let Some(old) = *active {
            window
                .global_shortcut()
                .unregister(old)
                .map_err(|_| "shortcut")?;
            *active = None;
        }
        return Ok(());
    }
    let next = key.parse::<Shortcut>().map_err(|_| "invalid")?;
    if active.as_ref() == Some(&next) {
        return Ok(());
    }
    window
        .global_shortcut()
        .on_shortcut(next, |app, _, event| {
            if event.state == ShortcutState::Pressed {
                let _ = app.emit_to("main", "capture", ());
            }
        })
        .map_err(|_| "shortcut")?;
    if let Some(old) = active.as_ref() {
        if window.global_shortcut().unregister(*old).is_err() {
            let _ = window.global_shortcut().unregister(next);
            return Err("shortcut");
        }
    }
    *active = Some(next);
    Ok(())
}

#[tauri::command]
fn extra_hotkey(
    window: WebviewWindow,
    kind: String,
    key: String,
    state: State<Desktop>,
) -> Result<()> {
    home(&window)?;
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    if !matches!(
        kind.as_str(),
        "record" | "ocr" | "translate" | "picker" | "delay"
    ) {
        return Err("invalid");
    }
    let mut extras = state.extra_keys.lock().map_err(|_| "shortcut")?;
    if let Some(index) = extras.iter().position(|(name, _)| name == &kind) {
        let old = extras[index].1;
        window
            .global_shortcut()
            .unregister(old)
            .map_err(|_| "shortcut")?;
        extras.remove(index);
    }
    if key.is_empty() {
        return Ok(());
    }
    let next = key.parse::<Shortcut>().map_err(|_| "invalid")?;
    if state.shortcut.lock().map_err(|_| "shortcut")?.as_ref() == Some(&next)
        || extras.iter().any(|(_, shortcut)| shortcut == &next)
    {
        return Err("shortcut");
    }
    let event_name = match kind.as_str() {
        "record" => "capture-record",
        "ocr" => "capture-ocr",
        "picker" => "picker",
        "delay" => "delay",
        _ => "capture-translate",
    };
    window
        .global_shortcut()
        .on_shortcut(next, move |app, _, event| {
            if event.state == ShortcutState::Pressed {
                let _ = app.emit_to("main", event_name, ());
            }
        })
        .map_err(|_| "shortcut")?;
    extras.push((kind, next));
    Ok(())
}
#[tauri::command]
async fn load_failed(window: WebviewWindow, id: u64, state: State<'_, Desktop>) -> Result<()> {
    let app = window.app_handle().clone();
    finish(&window, id, &state, true)?;
    let _ = app.emit_to("main", "failure", "window");
    Ok(())
}
fn recording_permission(window: WebviewWindow, open_settings: bool) -> Result<&'static str> {
    home(&window)?;
    #[cfg(feature = "smoke-test")]
    if cfg!(feature = "smoke-test") {
        if open_settings {
            smoke::GUIDE_REQUESTS.fetch_add(1, Ordering::SeqCst);
            return Ok("guiding");
        }
        return Ok("required");
    }
    #[cfg(target_os = "macos")]
    {
        let result = platform::recording_permission(&window, open_settings);
        if open_settings && result.is_err() {
            show_home(window.app_handle());
        }
        result
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = open_settings;
        Ok("unsupported")
    }
}

#[tauri::command]
async fn permission_status(window: WebviewWindow) -> Result<&'static str> {
    recording_permission(window, false)
}

#[tauri::command]
async fn guide_permission(window: WebviewWindow) -> Result<&'static str> {
    recording_permission(window, true)
}

fn main() {
    let mut context = tauri::generate_context!();
    if cfg!(feature = "smoke-test") {
        context.config_mut().identifier.push_str(".smoke");
    }
    tauri::Builder::default()
        .manage(Desktop::default())
        .manage(history::History::default())
        .manage(pin::Pins::default())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            history::files::import_image,
            history::files::export_many,
            history::files::draft_output,
            history::history,
            history::history_texts,
            history::history_image,
            history::history_drag,
            history::history_output,
            history::history_begin,
            history::history_pixels,
            history::history_finish,
            pin::panel::pin_list,
            pin::panel::pin_preview,
            pin::panel::pin_control,
            pin::panel::pin_group,
            pin::pin_capture,
            pin::pin_pixels,
            pin::pin_action,
            begin,
            capture_intent,
            last_source,
            color::pick,
            color::palette,
            screens::activate_screen,
            metadata,
            pixels,
            glow_overlay,
            reveal,
            edit,
            cancel,
            export,
            recognize,
            scan_codes,
            save_table,
            save_text,
            smoke_mode,
            autostart_get,
            autostart_set,
            copy_plain,
            open_link,
            open_path,
            translate_config,
            translate_save,
            translate_select,
            translate_add,
            translate_remove,
            translate_text,
            translate_output,
            account_status,
            account_email,
            account_login,
            account_logout,
            account_catalog,
            account_ledger,
            account_checkout,
            ai_config,
            ai_save,
            ai_select,
            ai_add,
            ai_remove,
            ai_stop,
            ai_ask,
            ai_test,
            ai_list,
            ai_get,
            ai_star,
            ai_rename,
            ai_delete,
            ai_export,
            scroll_begin,
            scroll_step,
            scroll_hold,
            scroll_apply,
            scroll_undo,
            scroll_finish,
            scroll_output,
            scroll_slices,
            scroll_cancel,
            record_start,
            record_pause,
            record_resume,
            record_stop,
            record_cancel,
            record_show,
            record_folder,
            record_delete,
            record_copy,
            record_save,
            record_preview,
            record_ink_open,
            record_ink_close,
            record_ink,
            record_ink_persist,
            record_laser,
            record_mic,
            extra_hotkey,
            output_size,
            hotkey,
            load_failed,
            permission_status,
            guide_permission,
            update::update_config,
            update::update_save,
            update::update_check,
            update::update_skip,
            mcp::mcp_config,
            mcp::mcp_save,
            mcp::mcp_rotate
        ])
        .setup(|app| {
            #[cfg(feature = "smoke-test")]
            if cfg!(feature = "smoke-test") {
                return smoke::start(app);
            }
            use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Regular);
            let cn = platform::chinese();
            let item = |id: &str, zh: &str, en: &str| {
                MenuItem::with_id(app, id, if cn { zh } else { en }, true, None::<&str>)
            };
            let picker = item("picker", "取色", "Color picker")?;
            let delay = item("delay", "延时截图…", "Delayed capture…")?;
            let capture = item("capture", "截图", "Capture")?;
            let record_item = item("record", "录屏", "Record")?;
            let ocr_item = item("ocr", "识别文字", "Recognize text")?;
            let translate_item = item("translate", "翻译", "Translate")?;
            let history_item = item("history", "历史记录", "History")?;
            let prefs_item = item("settings", "偏好设置", "Preferences")?;
            let pins_toggle = item("pins-toggle", "显示或隐藏贴图", "Show or hide pins")?;
            let open = item("open", "打开 GlowSnip", "Open GlowSnip")?;
            let quit = item("quit", "退出", "Quit")?;
            let settings = pin::install(app.handle());
            let prefs = settings.unwrap_or_default();
            let toggle = |id: &str, zh: &str, en: &str, on| {
                CheckMenuItem::with_id(
                    app,
                    id,
                    if cn { zh } else { en },
                    settings.is_ok(),
                    on,
                    None::<&str>,
                )
            };
            let reopen = item("pin-reopen", "恢复最近关闭的贴图", "Reopen last closed pin")?;
            let reset = item(
                "pin-reset",
                "解除全部鼠标穿透",
                "Disable click-through for all pins",
            )?;
            let clear = item("pin-clear", "清空最近关闭", "Clear recently closed pins")?;
            let auto = toggle(
                "pin-auto",
                "启动时恢复贴图",
                "Restore pins on launch",
                prefs.restore,
            )?;
            let recent = toggle(
                "pin-recent",
                "保留最近关闭的贴图（关闭即清空）",
                "Keep recent pins (off clears them)",
                prefs.recent,
            )?;
            let snap = toggle("pin-snap", "贴图自动吸附", "Snap pins", prefs.snap)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let pins = Submenu::with_items(
                app,
                if cn { "贴图" } else { "Pins" },
                true,
                &[&reopen, &reset, &sep, &auto, &snap, &recent, &clear],
            )?;
            let menu = Menu::with_items(
                app,
                &[
                    &open,
                    &capture,
                    &record_item,
                    &ocr_item,
                    &translate_item,
                    &picker,
                    &delay,
                    &history_item,
                    &prefs_item,
                    &pins,
                    &pins_toggle,
                    &quit,
                ],
            )?;
            tauri::tray::TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .menu(&menu)
                .show_menu_on_left_click(true)
                .show_menu_on_right_click(true)
                .on_menu_event(|app, e| match e.id().as_ref() {
                    "picker" => {
                        let _ = app.emit_to("main", "picker", ());
                    }
                    "delay" => {
                        show_home(app);
                        let _ = app.emit_to("main", "delay", ());
                    }
                    "capture" => {
                        let _ = app.emit_to("main", "capture", ());
                    }
                    "record" => {
                        let _ = app.emit_to("main", "capture-record", ());
                    }
                    "ocr" => {
                        let _ = app.emit_to("main", "capture-ocr", ());
                    }
                    "translate" => {
                        let _ = app.emit_to("main", "capture-translate", ());
                    }
                    "history" => {
                        show_home(app);
                        let _ = app.emit_to("main", "page", "history");
                    }
                    "settings" => {
                        show_home(app);
                        let _ = app.emit_to("main", "page", "settings");
                    }
                    "pins-toggle" => pin::panel::toggle_hidden(app),
                    "open" => show_home(app),
                    id if id.starts_with("pin-") => pin::menu_event(app, id),
                    "quit" => app.exit(0),
                    _ => (),
                })
                .build(app)?;
            let home =
                WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?.build()?;
            home.show()?;
            history::cleanup(app.handle());
            update::start(app.handle());
            mcp::start(app.handle());
            if let Ok(dir) = app.path().app_data_dir() {
                autostart::restore(&dir);
            }
            if settings.is_ok() && prefs.restore {
                pin::restore_open(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if let Some(id) = window
                    .label()
                    .strip_prefix("pin-")
                    .and_then(|s| s.parse::<u64>().ok())
                {
                    api.prevent_close();
                    let app = window.app_handle().clone();
                    if let Some(w) = app.get_webview_window(window.label()) {
                        tauri::async_runtime::spawn(async move {
                            if let Err(e) = pin::pin_action(
                                w,
                                id,
                                pin::Command::Close,
                                app.state::<pin::Pins>(),
                            )
                            .await
                            {
                                show_home(&app);
                                let _ = app.emit_to("main", "failure", e);
                            }
                        });
                    }
                } else if window.label() == "main" {
                    api.prevent_close();
                    #[cfg(windows)]
                    let _ = window.minimize();
                    #[cfg(not(windows))]
                    let _ = window.hide();
                }
            }
        })
        .build(context)
        .expect("GlowSnip startup failed")
        .run(|_app, _event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                if !_app
                    .webview_windows()
                    .keys()
                    .any(|label| label.starts_with("capture-"))
                {
                    show_home(_app)
                }
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn session_is_owned_by_one_window_and_cannot_be_revived() {
        let state = Desktop::default();
        let entry = Active {
            data: Session::new(42, image::RgbaImage::new(1, 1)),
            meta: Meta {
                id: 42,
                width: 1,
                height: 1,
                glow: true,
                multi: false,
                windows: vec![],
                contents: vec![],
                source: Source::Screen,
            },
            #[cfg(target_os = "macos")]
            display: 0,
            #[cfg(windows)]
            origin: (0, 0),
            scroll: None,
        };
        *state.current.lock().unwrap() = Some(screens::Screens::new(vec![entry]));
        assert_eq!(state.access("main", 42, |_| Ok(())), Err("denied"));
        assert_eq!(state.access("capture-41", 41, |_| Ok(())), Err("stale"));
        assert_eq!(state.release(41, false), None);
        assert_eq!(state.access("capture-42", 42, |a| Ok(a.data.id)), Ok(42));
        assert_eq!(state.release(42, false), Some(vec![42]));
        assert_eq!(state.access("capture-42", 42, |_| Ok(())), Err("stale"));
    }

    #[test]
    fn parse_custom_hotkeys_without_registering_system_keys() {
        use tauri_plugin_global_shortcut::{Code, Modifiers};
        let custom = "Control+Alt+Super+Digit7".parse::<Shortcut>().unwrap();
        assert_eq!(
            custom.mods,
            Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER
        );
        assert_eq!(custom.key, Code::Digit7);
        assert_eq!("F9".parse::<Shortcut>().unwrap().key, Code::F9);
        assert!("Control+Shift".parse::<Shortcut>().is_err());
    }

    #[test]
    fn old_translate_prefs_become_one_profile() {
        let prefs = normalize_translate(
            serde_json::from_str(
                r#"{"url":"https://translate.example","source":"auto","target":"zh"}"#,
            )
            .unwrap(),
        );
        assert_eq!(prefs.active, "default");
        assert_eq!(prefs.profiles.len(), 1);
        assert_eq!(prefs.url, "https://translate.example");
        assert!(!translate_unset(&prefs));
        assert!(translate_unset(&TranslatePrefs {
            url: String::new(),
            source: "auto".into(),
            target: "zh".into(),
            active: String::new(),
            profiles: Vec::new(),
        }));
        let official = official_translate_at("https://example.test");
        assert_eq!(official.active, "official");
        assert_eq!(official.url, "https://example.test");
    }

    #[test]
    fn local_paths_must_be_absolute_and_cannot_climb() {
        assert!(local_path("relative/file.txt").is_err());
        assert!(local_path("/tmp/../etc/passwd").is_err());
        assert!(local_path("https://example.com").is_err());
        #[cfg(unix)]
        {
            assert_eq!(
                local_path("/Users/demo/shot.png").unwrap(),
                std::path::PathBuf::from("/Users/demo/shot.png")
            );
            assert_eq!(
                local_path("file:///Users/demo/My%20Shot.png").unwrap(),
                std::path::PathBuf::from("/Users/demo/My Shot.png")
            );
        }
    }
}
