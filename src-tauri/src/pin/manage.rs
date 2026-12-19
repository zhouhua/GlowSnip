use super::*;

pub fn dimensions(l: &Layout, min: Size<u32>) -> Size<u32> {
    if l.expanded.is_some() {
        return min;
    }
    zoom_size(Size::new(l.original[0], l.original[1]), min, l.zoom)
}
pub fn reachable(app: &AppHandle, pos: [i32; 2], size: Size<u32>) -> [i32; 2] {
    let Ok(monitors) = app.available_monitors() else {
        return pos;
    };
    if monitors.iter().any(|m| {
        let area = m.work_area();
        let x = pos[0] as i64 - area.position.x as i64;
        let y = pos[1] as i64 - area.position.y as i64;
        x + size.width as i64 >= 48
            && y + size.height as i64 >= 48
            && x < area.size.width as i64 - 48
            && y < area.size.height as i64 - 48
    }) {
        return pos;
    }
    if let Ok(Some(m)) = app.primary_monitor() {
        let a = m.work_area();
        return [
            a.position.x + (a.size.width.saturating_sub(size.width) / 2) as i32,
            a.position.y + (a.size.height.saturating_sub(size.height) / 2) as i32,
        ];
    }
    pos
}

type Frame = (Pos<i32>, Size<u32>);
fn snap((pos, size): Frame, targets: &[Frame], threshold: i32) -> Pos<i32> {
    fn align(
        start: i32,
        len: u32,
        others: impl Iterator<Item = (i32, u32)>,
        threshold: i32,
    ) -> i32 {
        let mut best = threshold + 1;
        for (p, n) in others {
            for offset in [
                p - start,
                p + n as i32 - start,
                p - start - len as i32,
                p + n as i32 - start - len as i32,
                p + (n as i32 - len as i32) / 2 - start,
            ] {
                if offset.abs() < best.abs() {
                    best = offset;
                }
            }
        }
        if best.abs() <= threshold {
            start + best
        } else {
            start
        }
    }
    Pos::new(
        align(
            pos.x,
            size.width,
            targets.iter().map(|(p, s)| (p.x, s.width)),
            threshold,
        ),
        align(
            pos.y,
            size.height,
            targets.iter().map(|(p, s)| (p.y, s.height)),
            threshold,
        ),
    )
}

fn adjust(w: &WebviewWindow, others: &[WebviewWindow], enabled: bool) -> Result<Pos<i32>> {
    let (pos, size) = frame(w)?;
    if !enabled {
        return Ok(pos);
    }
    let m = w.current_monitor().map_err(|_| "window")?.ok_or("window")?;
    let area = m.work_area();
    let mut targets = vec![(area.position, area.size)];
    for other in others {
        if other.label() != w.label() {
            if let Ok(target) = frame(other) {
                targets.push(target)
            }
        }
    }
    // Screen edges must not attract the *outside* of the moving window.
    let near = snap(
        (pos, size),
        &targets,
        (m.scale_factor() * 8.).round() as i32,
    );
    let final_pos = Pos::new(
        if near.x + size.width as i32 <= area.position.x
            || near.x >= area.position.x + area.size.width as i32
        {
            pos.x
        } else {
            near.x
        },
        if near.y + size.height as i32 <= area.position.y
            || near.y >= area.position.y + area.size.height as i32
        {
            pos.y
        } else {
            near.y
        },
    );
    if final_pos != pos {
        w.set_position(final_pos).map_err(|_| "window")?;
    }
    Ok(final_pos)
}

fn report(app: &AppHandle, error: &'static str) {
    show_home(app);
    let _ = app.emit_to("main", "failure", error);
}
fn monitor(app: AppHandle) {
    let pins = app.state::<Pins>();
    let mut clean_at = now() + 60000;
    loop {
        if now() >= clean_at {
            let _ = with_archive(&pins, |a| a.prune(now(), false));
            clean_at = now() + 60000;
        }
        let Ok(states) = pins.windows.lock().map(|all| {
            all.iter()
                .filter(|(_, p)| p.visible && p.draft.is_none())
                .map(|(&id, p)| {
                    (
                        id,
                        p.layout.through,
                        p.bypass,
                        p.dragging,
                        p.shift,
                        p.layout.pos,
                    )
                })
                .collect::<Vec<_>>()
        }) else {
            return;
        };
        let active = states.iter().any(|(_, pass, _, drag, _, _)| *pass || *drag);
        if active {
            let flags = platform::pin_modifiers();
            let held = flags & 1 != 0;
            let alt = flags & 4 != 0;
            let other_windows: Vec<_> = states
                .iter()
                .filter_map(|(id, ..)| app.get_webview_window(&format!("pin-{id}")))
                .collect();
            for (id, pass, bypass, drag, shift, origin) in states {
                let Some(w) = app.get_webview_window(&format!("pin-{id}")) else {
                    continue;
                };
                if pass && alt != bypass && !held && w.set_ignore_cursor_events(!alt).is_ok() {
                    let _ = pins.access(w.label(), id, |p| {
                        p.bypass = alt;
                        Ok(())
                    });
                }
                if drag && !held {
                    if w.inner_position().is_ok_and(|pos| [pos.x, pos.y] == origin) {
                        let _ = pins.access(w.label(), id, |p| {
                            p.dragging = false;
                            Ok(())
                        });
                        continue;
                    }
                    let enabled = !shift
                        && flags & 2 == 0
                        && with_archive(&pins, |a| Ok(a.prefs.snap)).unwrap_or(false);
                    if let Ok(pos) = adjust(&w, &other_windows, enabled) {
                        let result = pins.access(w.label(), id, |p| {
                            if p.draft.is_some() || !p.visible {
                                return Ok(());
                            }
                            p.dragging = false;
                            p.layout.pos = [pos.x, pos.y];
                            pins.record(&p.layout, None)
                        });
                        if result == Err("storage") {
                            report(&app, "storage")
                        }
                    }
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(if active {
            60
        } else {
            200
        }));
    }
}
pub(super) fn with_archive<T>(pins: &Pins, f: impl FnOnce(&mut Archive) -> Result<T>) -> Result<T> {
    let mut archive = pins
        .archive
        .get()
        .ok_or("storage")?
        .lock()
        .map_err(|_| "storage")?;
    f(&mut archive)
}
pub fn install(app: &AppHandle) -> Result<Preferences> {
    let root = app
        .path()
        .app_local_data_dir()
        .map_err(|_| "storage")?
        .join("pins-v1");
    let archive = Archive::open(root)?;
    let prefs = archive.prefs;
    app.state::<Pins>()
        .archive
        .set(Mutex::new(archive))
        .map_err(|_| "storage")?;
    let handle = app.clone();
    std::thread::spawn(move || monitor(handle));
    Ok(prefs)
}
pub(super) async fn reopen(app: &AppHandle, mut l: Layout, id: u64) -> Result<()> {
    let pins = app.state::<Pins>();

    let doc = with_archive(&pins, |a| a.read(&l, id))?;
    let home = app.get_webview_window("main").ok_or("window")?;
    let size = dimensions(&l, min_size(&home)?);
    l.pos = reachable(app, l.pos, size);
    l.closed = None;
    let w = present(app, id, doc, l.clone(), size).await?;
    if let Err(e) = display(&w, id, &pins).and_then(|_| pins.record(&l, None)) {
        pins.remove(id);
        let _ = w.destroy();
        return Err(e);
    }
    Ok(())
}
fn restore(app: AppHandle, recent: bool) {
    if app.state::<Pins>().restoring.swap(true, Ordering::SeqCst) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let pins = app.state::<Pins>();
        let entries = with_archive(&pins, |a| {
            a.prune(now(), false)?;
            a.list()
        });
        match entries {
            Ok(items) => {
                let mut restored = false;
                for item in items.into_iter().filter(|l| l.closed.is_some() == recent) {
                    let id = app.state::<Desktop>().next.fetch_add(1, Ordering::Relaxed) + 1;
                    match reopen(&app, item, id).await {
                        Ok(()) => {
                            restored = true;
                            if recent {
                                break;
                            }
                        }
                        Err(e) => {
                            report(&app, e);
                            if recent {
                                restored = true;
                                break;
                            }
                        }
                    }
                }
                if recent && !restored {
                    report(&app, "noPins")
                }
            }
            Err(e) => report(&app, e),
        }
        pins.restoring.store(false, Ordering::SeqCst);
    });
}
pub fn restore_open(app: &AppHandle) {
    restore(app.clone(), false)
}
fn update(app: &AppHandle, action: &str) -> Result<()> {
    let pins = app.state::<Pins>();
    if action == "pin-reset" {
        let ids = pins
            .windows
            .lock()
            .map_err(|_| "session")?
            .keys()
            .copied()
            .collect::<Vec<_>>();
        for id in ids {
            if let Some(w) = app.get_webview_window(&format!("pin-{id}")) {
                w.set_ignore_cursor_events(false).map_err(|_| "window")?;
                pins.access(w.label(), id, |p| {
                    p.layout.through = false;
                    p.bypass = false;
                    pins.record(&p.layout, None)
                })?;
            }
        }
        return Ok(());
    }
    if action == "pin-clear" {
        return with_archive(&pins, |a| a.prune(now(), true));
    }
    let enabled = with_archive(&pins, |a| {
        let mut prefs = a.prefs;
        match action {
            "pin-auto" => prefs.restore = !prefs.restore,
            "pin-recent" => prefs.recent = !prefs.recent,
            "pin-snap" => prefs.snap = !prefs.snap,
            _ => return Err("invalid"),
        }
        a.configure(prefs)?;
        Ok(prefs.restore)
    })?;
    if action == "pin-auto" && enabled {
        for p in pins
            .windows
            .lock()
            .map_err(|_| "session")?
            .values()
            .filter(|p| p.visible)
        {
            pins.record(&p.layout, Some(&p.doc))?;
        }
    }
    Ok(())
}
pub fn menu_event(app: &AppHandle, id: &str) {
    if id == "pin-reopen" {
        restore(app.clone(), true);
        return;
    }
    let handle = app.clone();
    let action = id.to_owned();
    std::thread::spawn(move || {
        if let Err(e) = update(&handle, &action) {
            report(&handle, e)
        } else {
            let _ = handle.emit_to("main", "pins-changed", ());
        }
    });
}

#[cfg(feature = "smoke-test")]
fn fixture_path() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("glowsnip-test-pins-{}", std::process::id()))
}
#[cfg(feature = "smoke-test")]
pub fn fixture_install(app: &AppHandle) -> Result<()> {
    std::fs::create_dir(fixture_path()).map_err(|_| "storage")?;
    app.state::<Pins>()
        .archive
        .set(Mutex::new(Archive::open(fixture_path())?))
        .map_err(|_| "storage")
}
#[cfg(feature = "smoke-test")]
pub async fn fixture_restore(app: &AppHandle) -> Result<()> {
    let pins = app.state::<Pins>();
    let records = Archive::open(fixture_path())?.list()?;
    let [item] = records.as_slice() else {
        return Err("empty");
    };
    if item.closed.is_none() || !item.locked || item.expanded.is_none() {
        return Err("layout");
    }
    let main = app.get_webview_window("main").ok_or("window")?;
    let cards = panel::pin_list(main.clone(), app.state()).await?;
    if cards.len() != 1 {
        return Err("stale");
    }
    panel::pin_preview(main.clone(), item.key, app.state()).await?;
    reopen(app, item.clone(), 900).await?;
    panel::pin_control(main.clone(), item.key, panel::Control::Lock, app.state()).await?;
    if pins.access("pin-900", 900, |p| Ok(p.layout.locked))? {
        return Err("locked");
    }
    panel::pin_control(main, item.key, panel::Control::Lock, app.state()).await?;
    let window = app.get_webview_window("pin-900").ok_or("window")?;
    if window.is_visible().map_err(|_| "window")? {
        return Err("window");
    }
    pins.access(window.label(), 900, |p| {
        if !p.layout.locked
            || p.layout.expanded.is_none()
            || p.layout.top
            || p.layout.alpha != 0.95
            || p.layout.zoom != 1.1
            || !p.doc.edit.marks.is_empty()
            || p.doc.image.get_pixel(40, 40).0 != [26, 29, 44, 255]
        {
            return Err("invalid");
        }
        Ok(())
    })?;
    smoke::drain(&window);
    window.destroy().map_err(|_| "window")?;
    let reopened = Archive::open(fixture_path())?.list()?;
    if reopened.len() != 1 || reopened[0].closed.is_some() {
        return Err("storage");
    }
    std::fs::remove_dir_all(fixture_path()).map_err(|_| "storage")?;
    println!("Encrypted pin reopen, folded, locked and masked: true");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aligns_to_edges_and_centers_with_negative_coordinates() {
        let target = (Pos::new(-1800, -100), Size::new(1200, 800));
        let size = Size::new(200, 100);
        assert_eq!(
            snap((Pos::new(-1794, 598), size), &[target], 8),
            Pos::new(-1800, 600)
        );
        assert_eq!(
            snap((Pos::new(-1295, 245), size), &[target], 8),
            Pos::new(-1300, 250)
        );
        assert_eq!(
            snap((Pos::new(-1611, 500), size), &[target], 8),
            Pos::new(-1611, 500)
        );
        assert_eq!(
            snap((Pos::new(-596, 404), size), &[target], 8),
            Pos::new(-600, 404)
        );
    }
}
