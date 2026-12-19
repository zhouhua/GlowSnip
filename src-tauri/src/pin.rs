use super::*;
use crate::pin_store::{now, Archive, Layout, Preferences};
use std::sync::OnceLock;
mod manage;
pub mod panel;
#[cfg(feature = "smoke-test")]
pub use manage::fixture_install;
pub use manage::{install, menu_event, restore_open};
use std::collections::HashMap;
use std::sync::mpsc;
use tauri::{PhysicalPosition as Pos, PhysicalSize as Size};

// A pin owns the crop, never the original desktop or the capture's undo stacks.
pub(crate) fn snapshot(source: &Session, revision: u64) -> Result<Session> {
    if revision != source.edit.revision {
        return Err("stale");
    }
    let r = source.edit.region.ok_or("empty")?;
    let mut marks = Vec::new();
    let mut clipped = false;
    for m in source.edit.marks.iter().filter(|m| !m.tool.is_mask()) {
        if m.points
            .iter()
            .any(|&[x, y]| x < r.x || y < r.y || x > r.x + r.w || y > r.y + r.h)
        {
            clipped = true;
            break;
        }
        let mut local = m.clone();
        for [x, y] in &mut local.points {
            *x -= r.x;
            *y -= r.y;
        }
        marks.push(local);
    }
    let image = if clipped {
        // Keep visible fragments and numbering without taking off-crop content along.
        marks.clear();
        source.render(revision)?
    } else {
        let mut image = image::imageops::crop_imm(&source.image, r.x, r.y, r.w, r.h).to_image();
        crate::redaction::flatten(&mut image, r, &source.edit.marks);
        image
    };
    let mut doc = Session::new(source.id, image);
    doc.edit.region = Some(Region {
        x: 0,
        y: 0,
        w: r.w,
        h: r.h,
    });
    doc.edit.marks = marks;
    doc.edit.revision = revision;
    Ok(doc)
}

#[derive(Clone, Copy)]
pub(crate) enum Orient {
    Cw,
    Ccw,
    FlipH,
    FlipV,
}

fn map_point(x: u32, y: u32, width: u32, height: u32, op: Orient) -> [u32; 2] {
    match op {
        Orient::Cw => [height.saturating_sub(y), x],
        Orient::Ccw => [y, width.saturating_sub(x)],
        Orient::FlipH => [width.saturating_sub(x), y],
        Orient::FlipV => [x, height.saturating_sub(y)],
    }
}

fn orient_image(image: &image::RgbaImage, op: Orient) -> image::RgbaImage {
    match op {
        Orient::Cw => image::imageops::rotate90(image),
        Orient::Ccw => image::imageops::rotate270(image),
        Orient::FlipH => image::imageops::flip_horizontal(image),
        Orient::FlipV => image::imageops::flip_vertical(image),
    }
}

fn box_tool(tool: crate::session::Tool) -> bool {
    !matches!(
        tool,
        crate::session::Tool::Arrow
            | crate::session::Tool::Line
            | crate::session::Tool::Pen
            | crate::session::Tool::Highlighter
    )
}

fn orient_mark(mark: &mut crate::session::Mark, width: u32, height: u32, op: Orient) -> Result<()> {
    for point in &mut mark.points {
        *point = map_point(point[0], point[1], width, height, op);
    }
    if box_tool(mark.tool) {
        if let [a, b] = mark.points.as_mut_slice() {
            let left = a[0].min(b[0]);
            let top = a[1].min(b[1]);
            let right = a[0].max(b[0]);
            let bottom = a[1].max(b[1]);
            *a = [left, top];
            *b = [right, bottom];
        }
    }
    if matches!(
        mark.tool,
        crate::session::Tool::Number | crate::session::Tool::SquareNumber
    ) {
        if let Some([x, y]) = mark.points.first().copied() {
            mark.points = vec![[x, y], [x + mark.weight, y + mark.weight]];
        }
    }
    if let Some(text) = mark.text.as_mut() {
        use base64::prelude::*;
        let bytes = BASE64_STANDARD
            .decode(&text.raster)
            .map_err(|_| "invalid")?;
        let raster = image::load_from_memory(&bytes)
            .map_err(|_| "invalid")?
            .into_rgba8();
        let turned = orient_image(&raster, op);
        text.raster = BASE64_STANDARD.encode(crate::session::png(&turned)?);
    }
    Ok(())
}

pub(crate) fn orient_doc(doc: &mut Session, op: Orient) -> Result<()> {
    let (width, height) = doc.image.dimensions();
    doc.image = orient_image(&doc.image, op);
    let (next_w, next_h) = doc.image.dimensions();
    for mark in &mut doc.edit.marks {
        orient_mark(mark, width, height, op)?;
        if !mark.valid(next_w, next_h) {
            return Err("invalid");
        }
    }
    doc.edit.region = Some(Region {
        x: 0,
        y: 0,
        w: next_w,
        h: next_h,
    });
    doc.edit.revision = doc.edit.revision.saturating_add(1);
    doc.edit.redo = false;
    Ok(())
}

struct Pin {
    doc: Session,
    draft: Option<Session>,
    ready: Option<mpsc::Sender<()>>,
    layout: Layout,
    dragging: bool,
    bypass: bool,
    visible: bool,
    shift: bool,
    restore: Option<(Pos<i32>, Size<u32>)>,
}
#[derive(Default)]
pub struct Pins {
    windows: Mutex<HashMap<u64, Pin>>,
    archive: OnceLock<Mutex<Archive>>,
    restoring: std::sync::atomic::AtomicBool,
}

impl Pins {
    fn record(&self, layout: &Layout, doc: Option<&Session>) -> Result<()> {
        if let Some(archive) = self.archive.get() {
            return archive.lock().map_err(|_| "storage")?.record(layout, doc);
        }
        Err("storage")
    }

    fn access<T>(&self, label: &str, id: u64, f: impl FnOnce(&mut Pin) -> Result<T>) -> Result<T> {
        if label != format!("pin-{id}") {
            return Err("denied");
        }
        let mut pins = self.windows.lock().map_err(|_| "session")?;
        f(pins.get_mut(&id).ok_or("stale")?)
    }
    fn remove(&self, id: u64) {
        if let Ok(mut pins) = self.windows.lock() {
            pins.remove(&id);
        }
    }
    pub fn edit(&self, label: &str, id: u64, revision: u64, action: Action) -> Result<Edit> {
        self.access(label, id, |pin| {
            pin.draft.as_mut().ok_or("stale")?.apply(revision, action)
        })
    }
}

#[derive(serde::Serialize)]
pub struct Info {
    width: u32,
    height: u32,
    zoom: f64,
    alpha: f64,
    top: bool,
    locked: bool,
    through: bool,
    folded: bool,
    edit: Option<Edit>,
    revision: u64,
}
impl Pin {
    fn info(&self) -> Info {
        Info {
            width: self.doc.image.width(),
            height: self.doc.image.height(),
            zoom: self.layout.zoom,
            alpha: self.layout.alpha,
            top: self.layout.top,
            locked: self.layout.locked,
            through: self.layout.through,
            folded: self.layout.expanded.is_some(),
            edit: self.draft.as_ref().map(|d| d.edit.clone()),
            revision: self.doc.edit.revision,
        }
    }
}
fn frame(w: &WebviewWindow) -> Result<(Pos<i32>, Size<u32>)> {
    Ok((
        w.inner_position().map_err(|_| "window")?,
        w.inner_size().map_err(|_| "window")?,
    ))
}
fn place(w: &WebviewWindow, pos: Pos<i32>, size: Size<u32>) -> Result<()> {
    w.set_size(size).map_err(|_| "window")?;
    w.set_position(pos).map_err(|_| "window")
}
fn resize_around(pos: Pos<i32>, old: Size<u32>, new: Size<u32>, x: f64, y: f64) -> Pos<i32> {
    Pos::new(
        (pos.x as f64 + (old.width as f64 - new.width as f64) * x).round() as i32,
        (pos.y as f64 + (old.height as f64 - new.height as f64) * y).round() as i32,
    )
}
fn screen_size(w: &WebviewWindow) -> Result<Size<u32>> {
    Ok(w.current_monitor()
        .map_err(|_| "window")?
        .ok_or("window")?
        .work_area()
        .size)
}
fn min_size(w: &WebviewWindow) -> Result<Size<u32>> {
    let scale = w.scale_factor().map_err(|_| "window")?;
    Ok(Size::new(
        (scale * 112.).round() as u32,
        (scale * 80.).round() as u32,
    ))
}
fn zoom_size(base: Size<u32>, min: Size<u32>, zoom: f64) -> Size<u32> {
    Size::new(
        ((base.width as f64 * zoom).round() as u32).max(min.width),
        ((base.height as f64 * zoom).round() as u32).max(min.height),
    )
}

#[tauri::command]
pub async fn pin_capture(
    window: WebviewWindow,
    id: u64,
    revision: u64,
    state: State<'_, Desktop>,
    pins: State<'_, Pins>,
) -> Result<()> {
    let (doc, r, width, height) = state.access(window.label(), id, |a| {
        Ok((
            snapshot(&a.data, revision)?,
            a.data.edit.region.ok_or("empty")?,
            a.meta.width,
            a.meta.height,
        ))
    })?;
    let (pos, screen) = frame(&window)?;
    let px = |x: u32| (x as f64 * screen.width as f64 / width as f64).round() as u32;
    let py = |y: u32| (y as f64 * screen.height as f64 / height as f64).round() as u32;
    let original = Size::new(px(r.w).max(1), py(r.h).max(1));
    let size = zoom_size(original, min_size(&window)?, 1.);
    let origin = Pos::new(
        pos.x + px(r.x).min(screen.width.saturating_sub(size.width)) as i32,
        pos.y + py(r.y).min(screen.height.saturating_sub(size.height)) as i32,
    );
    let layout = Layout::new([origin.x, origin.y], [original.width, original.height]);
    let app = window.app_handle().clone();
    let child = present(&app, id, doc, layout, size).await?;
    let start = (|| {
        state.access(window.label(), id, |a| {
            if a.data.edit.revision == revision {
                Ok(())
            } else {
                Err("stale")
            }
        })?;
        pins.access(child.label(), id, |p| pins.record(&p.layout, Some(&p.doc)))?;
        display(&child, id, &pins)?;
        finish(&window, id, &state, false)?;
        #[cfg(feature = "smoke-test")]
        child
            .eval(include_str!("pin_smoke.js"))
            .map_err(|_| "window")?;
        Ok(())
    })();
    if start.is_err() {
        pins.remove(id);
        let _ = child.destroy();
    }
    start
}
pub async fn from_history(app: &AppHandle, doc: Session) -> Result<()> {
    let id = doc.id;
    let pins = app.state::<Pins>();
    let home = app.get_webview_window("main").ok_or("window")?;
    let m = home
        .current_monitor()
        .map_err(|_| "window")?
        .ok_or("window")?;
    let area = m.work_area();
    let base = Size::new(doc.image.width(), doc.image.height());
    let zoom = (area.size.width as f64 / base.width as f64)
        .min(area.size.height as f64 / base.height as f64)
        .clamp(0.1, 1.);
    let size = zoom_size(base, min_size(&home)?, zoom);
    let mut layout = Layout::new(
        [
            area.position.x + (area.size.width.saturating_sub(size.width) / 2) as i32,
            area.position.y + (area.size.height.saturating_sub(size.height) / 2) as i32,
        ],
        [base.width, base.height],
    );
    layout.zoom = zoom;
    let w = present(app, id, doc, layout, size).await?;
    if let Err(error) = pins
        .access(w.label(), id, |p| pins.record(&p.layout, Some(&p.doc)))
        .and_then(|_| display(&w, id, &pins))
    {
        pins.remove(id);
        let _ = w.destroy();
        return Err(error);
    }
    Ok(())
}

fn display(child: &WebviewWindow, id: u64, pins: &Pins) -> Result<()> {
    if !cfg!(feature = "smoke-test") {
        child.show().map_err(|_| "window")?;
    }
    pins.access(child.label(), id, |p| {
        p.visible = true;
        Ok(())
    })?;
    let _ = child.emit_to("main", "pins-changed", ());
    Ok(())
}
async fn present(
    app: &AppHandle,
    id: u64,
    doc: Session,
    layout: Layout,
    size: Size<u32>,
) -> Result<WebviewWindow> {
    let pins = app.state::<Pins>();
    let origin = Pos::new(layout.pos[0], layout.pos[1]);
    let top = layout.top;
    let alpha = layout.alpha;
    let through = layout.through;
    let (tx, rx) = mpsc::channel();
    {
        let mut storage = pins.windows.lock().map_err(|_| "session")?;
        if storage.contains_key(&id) {
            return Err("busy");
        }
        storage.insert(
            id,
            Pin {
                doc,
                draft: None,
                ready: Some(tx),
                layout,
                dragging: false,
                bypass: false,
                visible: false,
                shift: false,
                restore: None,
            },
        );
    }
    let builder = WebviewWindowBuilder::new(
        app,
        format!("pin-{id}"),
        WebviewUrl::App(format!("index.html?pin={id}").into()),
    )
    .title("GlowSnip")
    .visible(false)
    .focused(false)
    .decorations(false)
    .shadow(true)
    .resizable(false)
    .skip_taskbar(true)
    .always_on_top(top)
    .disable_drag_drop_handler();
    #[cfg(feature = "smoke-test")]
    let builder = builder.on_document_title_changed(|window, title| {
        if let Some(n) = title.strip_prefix("pin-failed-") {
            eprintln!("Pin failed check {}", n.parse::<u32>().unwrap_or_default());
            window.app_handle().exit(1);
        }
    });
    #[cfg(all(feature = "smoke-test", target_os = "macos"))]
    let builder =
        builder.background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled);
    let open = builder.build();
    let Ok(child) = open else {
        pins.remove(id);
        return Err("window");
    };
    let handle = app.clone();
    child.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            handle.state::<Pins>().remove(id)
        }
    });
    let start = async {
        place(&child, origin, size)?;
        tauri::async_runtime::spawn_blocking(move || {
            rx.recv_timeout(std::time::Duration::from_secs(10))
        })
        .await
        .map_err(|_| "window")?
        .map_err(|_| "window")?;
        if alpha != 1. {
            platform::pin_alpha(&child, alpha)?;
        }
        if through {
            child.set_ignore_cursor_events(true).map_err(|_| "window")?;
        }
        Ok(())
    }
    .await;
    if start.is_err() {
        pins.remove(id);
        let _ = child.destroy();
    }
    start.map(|()| child)
}

#[tauri::command]
pub async fn pin_pixels(window: WebviewWindow, id: u64, pins: State<'_, Pins>) -> Result<Response> {
    pins.access(window.label(), id, |p| {
        let bytes = match &p.draft {
            Some(d) => d.image.as_raw().clone(),
            None => p.doc.render(p.doc.edit.revision)?.into_raw(),
        };
        Ok(Response::new(bytes))
    })
}

#[derive(serde::Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Command {
    Info,
    Ready,
    Drag {
        shift: bool,
    },
    Lock,
    Through,
    Fold,
    Close,
    Top,
    Copy {
        #[serde(default)]
        output: crate::output::Output,
    },
    Save {
        #[serde(default)]
        output: crate::output::Output,
        #[serde(default)]
        quick: bool,
    },
    Edit,
    Discard,
    Commit {
        revision: u64,
    },
    Zoom {
        value: f64,
        x: f64,
        y: f64,
    },
    Alpha {
        value: f64,
    },
    Turn {
        clockwise: bool,
    },
    Flip {
        horizontal: bool,
    },
    Hide,
    Star,
}
pub(crate) fn rendered(window: &WebviewWindow, id: u64, revision: u64) -> Result<image::RgbaImage> {
    window
        .state::<Pins>()
        .access(window.label(), id, |pin| pin.doc.render(revision))
}

async fn deliver_pin(
    window: &WebviewWindow,
    pins: &Pins,
    id: u64,
    save: bool,
    output: crate::output::Output,
    quick: bool,
) -> Result<()> {
    let (revision, image) = pins.access(window.label(), id, |p| {
        Ok((p.doc.edit.revision, p.doc.render(p.doc.edit.revision)?))
    })?;
    if save {
        let dest = crate::output::destination(window, output.format, quick).await?;
        let bytes = crate::output::encode(&image, output)?;
        pins.access(window.label(), id, |p| {
            if p.doc.edit.revision != revision || p.draft.is_some() {
                return Err("stale");
            }
            std::fs::write(&dest, bytes).map_err(|_| "save")
        })?;
        crate::output::remember(window.app_handle(), &dest);
    } else {
        let scaled = crate::output::scaled(&image, output)?;
        pins.access(window.label(), id, |p| {
            if p.doc.edit.revision != revision || p.draft.is_some() {
                return Err("stale");
            }
            copy_image(&scaled)
        })?;
    }
    Ok(())
}

#[tauri::command]
pub async fn pin_action(
    window: WebviewWindow,
    id: u64,
    command: Command,
    pins: State<'_, Pins>,
) -> Result<Info> {
    let notify = !matches!(
        command,
        Command::Info
            | Command::Ready
            | Command::Drag { .. }
            | Command::Zoom { .. }
            | Command::Alpha { .. }
    );
    let app = window.app_handle().clone();
    let result = run_command(window, id, command, pins).await;
    if notify && result.is_ok() {
        let _ = app.emit_to("main", "pins-changed", ());
    }
    result
}
async fn run_command(
    window: WebviewWindow,
    id: u64,
    command: Command,
    pins: State<'_, Pins>,
) -> Result<Info> {
    use Command::*;
    let access = |f: &mut dyn FnMut(&mut Pin) -> Result<()>| {
        pins.access(window.label(), id, |p| {
            let before = p.layout.clone();
            f(p)?;
            if p.visible && p.layout != before {
                pins.record(&p.layout, None)?;
            }
            Ok(p.info())
        })
    };
    let info = access(&mut |_| Ok(()))?;
    if matches!(command, Info) {
        return Ok(info);
    }
    if matches!(command, Ready) {
        return access(&mut |p| p.ready.take().ok_or("stale")?.send(()).map_err(|_| "stale"));
    }
    if matches!(command, Close) {
        #[cfg(feature = "smoke-test")]
        {
            let app = window.app_handle().clone();
            let verified = pins.access(window.label(), id, |p| {
                Ok(p.draft.is_none()
                    && p.doc.edit.marks.is_empty()
                    && p.doc.image.dimensions() == (400, 200)
                    && p.doc.image.get_pixel(40, 40).0 == [26, 29, 44, 255])
            })?;
            if !verified || window.is_visible().unwrap_or(true) {
                app.exit(1);
                return Err("invalid");
            }
            window.on_window_event(move |event| {
                if matches!(event, tauri::WindowEvent::Destroyed) {
                    let handle = app.clone();
                    std::thread::spawn(move || {
                        if tauri::async_runtime::block_on(manage::fixture_restore(&handle)).is_err()
                        {
                            eprintln!("Pin restore failed");
                            handle.exit(1);
                            return;
                        }
                        println!("Pin mask, edit, discard and close: true");
                        if open_session(&handle, Source::Grid, true).is_err() {
                            handle.exit(1)
                        }
                    });
                }
            });
        }
        pins.access(window.label(), id, |p| {
            if p.visible {
                let mut closed = p.layout.clone();
                closed.closed = Some(now());
                pins.record(&closed, Some(&p.doc))?;
                p.visible = false;
            }
            Ok(())
        })?;
        #[cfg(feature = "smoke-test")]
        smoke::drain(&window);
        window.destroy().map_err(|_| "window")?;
        pins.remove(id);
        return Ok(info);
    }
    if info.edit.is_some() != matches!(command, Commit { .. } | Discard) {
        return Err("busy");
    }
    if info.locked
        && matches!(
            command,
            Drag { .. } | Zoom { .. } | Alpha { .. } | Edit | Fold | Turn { .. } | Flip { .. }
        )
    {
        return Err("locked");
    }
    if info.folded && matches!(command, Zoom { .. } | Edit | Turn { .. } | Flip { .. }) {
        return Err("folded");
    }
    match command {
        Drag { shift } => {
            if !cfg!(feature = "smoke-test") {
                access(&mut |p| {
                    p.dragging = true;
                    p.shift = shift;
                    Ok(())
                })?;
                window.start_dragging().map_err(|_| "window")?;
            }
        }
        Lock => {
            return access(&mut |p| {
                p.layout.locked = !p.layout.locked;
                Ok(())
            })
        }
        Through => {
            window
                .set_ignore_cursor_events(!info.through)
                .map_err(|_| "window")?;
            return access(&mut |p| {
                p.layout.through = !info.through;
                p.bypass = false;
                Ok(())
            });
        }
        Fold => {
            let (pos, _) = frame(&window)?;
            let mut layout = pins.access(window.label(), id, |p| Ok(p.layout.clone()))?;
            if let Some(expanded) = layout.expanded.take() {
                layout.pos = expanded;
            } else {
                layout.pos = [pos.x, pos.y];
                layout.expanded = Some(layout.pos);
            }
            let size = manage::dimensions(&layout, min_size(&window)?);
            layout.pos = manage::reachable(window.app_handle(), layout.pos, size);
            place(&window, Pos::new(layout.pos[0], layout.pos[1]), size)?;
            return access(&mut |p| {
                p.layout = layout.clone();
                Ok(())
            });
        }
        Top => {
            window.set_always_on_top(!info.top).map_err(|_| "window")?;
            return access(&mut |p| {
                p.layout.top = !info.top;
                Ok(())
            });
        }
        Alpha { value } if (0.2..=1.).contains(&value) => {
            platform::pin_alpha(&window, value)?;
            return access(&mut |p| {
                p.layout.alpha = value;
                Ok(())
            });
        }
        Zoom { value, x, y }
            if (0.1..=5.).contains(&value)
                && (0.0..=1.).contains(&x)
                && (0.0..=1.).contains(&y) =>
        {
            let base = pins.access(window.label(), id, |p| {
                Ok(Size::new(p.layout.original[0], p.layout.original[1]))
            })?;
            let (pos, old) = frame(&window)?;
            let size = zoom_size(base, min_size(&window)?, value);
            let new_pos = resize_around(pos, old, size, x, y);
            place(&window, new_pos, size)?;
            return access(&mut |p| {
                p.layout.pos = [new_pos.x, new_pos.y];
                p.layout.zoom = value;
                Ok(())
            });
        }
        Edit => {
            let (pos, old) = frame(&window)?;
            let limit = screen_size(&window)?;
            let scale = window.scale_factor().map_err(|_| "window")?;
            let size = Size::new(
                old.width.max((760. * scale) as u32).min(limit.width),
                old.height.max((520. * scale) as u32).min(limit.height),
            );
            let mut target = resize_around(pos, old, size, 0.5, 0.5);
            if let Ok(Some(m)) = window.current_monitor() {
                let area = m.work_area();
                target.x = target.x.clamp(
                    area.position.x,
                    area.position.x + (area.size.width.saturating_sub(size.width)) as i32,
                );
                target.y = target.y.clamp(
                    area.position.y,
                    area.position.y + (area.size.height.saturating_sub(size.height)) as i32,
                );
            }
            platform::pin_alpha(&window, 1.)?;
            place(&window, target, size)?;
            return access(&mut |p| {
                p.draft = Some(snapshot(&p.doc, p.doc.edit.revision)?);
                p.restore = Some((pos, old));
                Ok(())
            });
        }
        Commit { .. } | Discard => {
            let (pos, _) = pins.access(window.label(), id, |p| p.restore.ok_or("stale"))?;
            // Leave the editor in place on disk/keychain failure. Never publish a
            // replacement in memory while its previous pixels remain on disk.
            let next = pins.access(window.label(), id, |p| {
                if let Commit { revision } = command {
                    let doc = snapshot(p.draft.as_ref().ok_or("stale")?, revision)?;
                    let layout = Layout {
                        original: [doc.image.width(), doc.image.height()],
                        ..p.layout.clone()
                    };
                    pins.record(&layout, Some(&doc))?;
                    p.doc = doc;
                    p.layout = layout;
                }
                p.draft = None;
                p.restore = None;
                Ok(p.info())
            })?;
            let layout = pins.access(window.label(), id, |p| Ok(p.layout.clone()))?;
            let size = manage::dimensions(&layout, min_size(&window)?);
            if place(&window, pos, size).is_err()
                || platform::pin_alpha(&window, info.alpha).is_err()
            {
                let _ = window.emit_to("main", "failure", "window");
            }
            return Ok(next);
        }
        Hide => {
            if cfg!(feature = "smoke-test") {
                return Err("denied");
            }
            window.hide().map_err(|_| "window")?;
            return Ok(info);
        }
        Star => {
            let doc = pins.access(window.label(), id, |p| {
                snapshot(&p.doc, p.doc.edit.revision)
            })?;
            crate::history::keep_favorite(window.app_handle(), doc)?;
            return Ok(info);
        }
        Turn { .. } | Flip { .. } => {
            let op = match command {
                Turn { clockwise: true } => Orient::Cw,
                Turn { .. } => Orient::Ccw,
                Flip { horizontal: true } => Orient::FlipH,
                _ => Orient::FlipV,
            };
            let (pos, old) = frame(&window)?;
            let next = pins.access(window.label(), id, |p| {
                if p.draft.is_some() {
                    return Err("busy");
                }
                let mut fresh = Session::new(p.doc.id, p.doc.image.clone());
                fresh.edit = p.doc.edit.clone();
                orient_doc(&mut fresh, op)?;
                let layout = Layout {
                    original: [fresh.image.width(), fresh.image.height()],
                    ..p.layout.clone()
                };
                pins.record(&layout, Some(&fresh))?;
                p.doc = fresh;
                p.layout = layout;
                Ok(p.layout.clone())
            })?;
            let size = manage::dimensions(&next, min_size(&window)?);
            let target = resize_around(pos, old, size, 0.5, 0.5);
            place(&window, target, size)?;
            return pins.access(window.label(), id, |p| {
                p.layout.pos = [target.x, target.y];
                pins.record(&p.layout, None)?;
                Ok(p.info())
            });
        }
        Copy { output } => {
            if cfg!(feature = "smoke-test") {
                return Err("denied");
            }
            deliver_pin(&window, &pins, id, false, output, false).await?;
        }
        Save { output, quick } => {
            if cfg!(feature = "smoke-test") {
                return Err("denied");
            }
            deliver_pin(&window, &pins, id, true, output, quick).await?;
        }
        _ => return Err("invalid"),
    }
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{Mark, Tool};
    use image::{Rgba, RgbaImage};

    fn crop() -> Session {
        let mut s = Session::new(
            3,
            RgbaImage::from_fn(60, 40, |x, y| Rgba([x as u8, y as u8, 80, 255])),
        );
        s.apply(
            0,
            Action::Select(Region {
                x: 10,
                y: 6,
                w: 40,
                h: 30,
            }),
        )
        .unwrap();
        s
    }
    fn mark(tool: Tool, points: [[u32; 2]; 2]) -> Action {
        Action::Draw(Mark {
            tool,
            points: points.to_vec(),
            weight: 4,
            color: 0xa02040,
            breaks: vec![],
            text: None,
            fill: None,
        })
    }

    #[test]
    fn crop_rebases_marks_burns_in_masks_and_starts_with_no_undo_history() {
        for tool in [Tool::Cover, Tool::Mosaic, Tool::Blur] {
            let mut original = crop();
            original.apply(1, mark(tool, [[10, 6], [30, 30]])).unwrap();
            let redacted = original.render(2).unwrap();
            original
                .apply(2, mark(Tool::Box, [[15, 10], [44, 31]]))
                .unwrap();
            let mut pin = snapshot(&original, 3).unwrap();
            assert_eq!(pin.image, redacted);
            assert_eq!(pin.edit.marks.len(), 1);
            assert_eq!(pin.edit.marks[0].points, [[5, 4], [34, 25]]);
            assert_eq!(pin.render(3).unwrap(), original.render(3).unwrap());
            assert_eq!(pin.apply(3, Action::Undo).unwrap_err(), "empty");
            assert_eq!(pin.apply(3, Action::Redo).unwrap_err(), "empty");
            pin.apply(3, Action::Delete(0)).unwrap();
            assert_eq!(pin.render(4).unwrap(), redacted);
        }
    }
    #[test]
    fn clipped_shapes_never_bring_in_hidden_pixels_or_geometry() {
        let mut original = crop();
        original
            .apply(1, mark(Tool::Line, [[0, 10], [52, 33]]))
            .unwrap();
        assert!(matches!(snapshot(&original, 1), Err("stale")));
        let pin = snapshot(&original, 2).unwrap();
        assert_eq!(pin.image.dimensions(), (40, 30));
        assert_eq!(pin.image, original.render(2).unwrap());
        assert!(pin.edit.marks.is_empty());
    }
    #[test]
    fn recropping_a_pin_keeps_only_the_new_pixels() {
        let mut pin = snapshot(&crop(), 1).unwrap();
        pin.apply(
            1,
            Action::Select(Region {
                x: 4,
                y: 5,
                w: 12,
                h: 10,
            }),
        )
        .unwrap();
        let next = snapshot(&pin, pin.edit.revision).unwrap();
        assert_eq!(next.image.dimensions(), (12, 10));
        assert_eq!(
            next.image.get_pixel(0, 0).0,
            pin.render(pin.edit.revision).unwrap().get_pixel(0, 0).0
        );
        assert_ne!(next.image.dimensions(), pin.image.dimensions());
    }
    #[test]
    fn pin_rejects_other_windows_and_released_ids() {
        let pins = Pins::default();
        for label in ["main", "capture-3", "pin-4"] {
            assert_eq!(pins.access(label, 3, |_| Ok(())), Err("denied"));
        }
        assert_eq!(pins.access("pin-3", 3, |_| Ok(())), Err("stale"));
    }
    #[test]
    fn four_clockwise_turns_restore_pixels_and_a_box_mark() {
        let mut pin = snapshot(&crop(), 1).unwrap();
        pin.apply(1, mark(Tool::Box, [[4, 5], [18, 16]])).unwrap();
        let before = pin.render(pin.edit.revision).unwrap();
        let mark_before = pin.edit.marks[0].clone();
        for _ in 0..4 {
            orient_doc(&mut pin, Orient::Cw).unwrap();
        }
        assert_eq!(pin.image.dimensions(), (40, 30));
        assert_eq!(pin.edit.marks[0].points, mark_before.points);
        assert_eq!(pin.render(pin.edit.revision).unwrap(), before);
    }

    #[test]
    fn clockwise_turn_moves_the_top_left_pixel_to_the_top_right() {
        let mut pin = snapshot(&crop(), 1).unwrap();
        let origin = pin.image.get_pixel(0, 0).0;
        orient_doc(&mut pin, Orient::Cw).unwrap();
        assert_eq!(pin.image.dimensions(), (30, 40));
        assert_eq!(pin.image.get_pixel(29, 0).0, origin);
    }

    #[test]
    fn zoom_keeps_pointer_fixed_on_negative_monitor() {
        let next = resize_around(
            Pos::new(-900, 65),
            Size::new(300, 400),
            Size::new(600, 800),
            0.3,
            0.75,
        );
        assert_eq!(next, Pos::new(-990, -235));
    }
}
