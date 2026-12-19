use super::manage::with_archive;
use super::*;

#[derive(serde::Serialize)]
pub struct Card {
    key: u64,
    closed: Option<u64>,
    id: Option<u64>,
    hidden: bool,
    locked: bool,
    through: bool,
    folded: bool,
    top: bool,
    editing: bool,
    zoom: f64,
    alpha: f64,
    revision: u64,
    group: String,
}
impl Card {
    fn new(l: Layout, id: Option<u64>, editing: bool, revision: u64) -> Self {
        Self {
            key: l.key,
            closed: l.closed,
            id,
            hidden: false,
            locked: l.locked,
            through: l.through,
            folded: l.expanded.is_some(),
            top: l.top,
            editing,
            zoom: l.zoom,
            alpha: l.alpha,
            revision,
            group: l.group,
        }
    }
}
fn recent(pins: &Pins) -> Result<Vec<Layout>> {
    with_archive(pins, |a| {
        a.prune(now(), false)?;
        Ok(a.list()?
            .into_iter()
            .filter(|l| l.closed.is_some())
            .collect())
    })
}
fn active(pins: &Pins, key: u64) -> Result<u64> {
    pins.windows
        .lock()
        .map_err(|_| "session")?
        .iter()
        .find_map(|(&id, p)| (p.visible && p.layout.key == key).then_some(id))
        .ok_or("stale")
}
#[tauri::command]
pub async fn pin_list(window: WebviewWindow, pins: State<'_, Pins>) -> Result<Vec<Card>> {
    home(&window)?;
    // No window calls while holding the pin registry: destroy notifications also take this lock.
    let mut items = pins
        .windows
        .lock()
        .map_err(|_| "session")?
        .iter()
        .filter(|(_, p)| p.visible)
        .map(|(&id, p)| {
            Card::new(
                p.layout.clone(),
                Some(id),
                p.draft.is_some(),
                p.doc.edit.revision,
            )
        })
        .collect::<Vec<_>>();
    items.sort_by_key(|c| std::cmp::Reverse(c.key));
    for item in &mut items {
        if let Some(w) = item
            .id
            .and_then(|id| window.app_handle().get_webview_window(&format!("pin-{id}")))
        {
            item.hidden = !w.is_visible().map_err(|_| "window")?;
        }
    }
    for layout in recent(&pins)? {
        if !items.iter().any(|i| i.key == layout.key) {
            items.push(Card::new(layout, None, false, 0))
        }
    }
    Ok(items)
}
fn preview(s: &Session) -> Result<Response> {
    let image = s.render(s.edit.revision)?;
    let (w, h) = image.dimensions();
    let ratio = (480. / w as f64).min(300. / h as f64).min(1.);
    let small = image::imageops::thumbnail(
        &image,
        ((w as f64 * ratio).round() as u32).max(1),
        ((h as f64 * ratio).round() as u32).max(1),
    );
    Ok(Response::new(session::png(&small)?))
}
#[tauri::command]
pub async fn pin_preview(
    window: WebviewWindow,
    key: u64,
    pins: State<'_, Pins>,
) -> Result<Response> {
    home(&window)?;
    if let Ok(id) = active(&pins, key) {
        return pins.access(&format!("pin-{id}"), id, |p| preview(&p.doc));
    }
    let l = recent(&pins)?
        .into_iter()
        .find(|l| l.key == key)
        .ok_or("stale")?;
    let doc = with_archive(&pins, |a| a.read(&l, 0))?;
    preview(&doc)
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Control {
    Locate,
    Hide,
    Show,
    Lock,
    Through,
    Top,
    Fold,
    Close,
    Restore,
}
#[tauri::command]
pub async fn pin_control(
    window: WebviewWindow,
    key: u64,
    action: Control,
    pins: State<'_, Pins>,
) -> Result<()> {
    home(&window)?;
    let app = window.app_handle();
    if matches!(action, Control::Restore) {
        if cfg!(feature = "smoke-test") {
            return Err("denied");
        }
        if pins.restoring.swap(true, Ordering::SeqCst) {
            return Err("busy");
        }
        let result = async {
            if active(&pins, key).is_ok() {
                return Err("stale");
            }
            let layout = recent(&pins)?
                .into_iter()
                .find(|l| l.key == key)
                .ok_or("stale")?;
            let id = app.state::<Desktop>().next.fetch_add(1, Ordering::Relaxed) + 1;
            manage::reopen(app, layout, id).await
        }
        .await;
        pins.restoring.store(false, Ordering::SeqCst);
        return result;
    }
    let id = active(&pins, key)?;
    let w = app
        .get_webview_window(&format!("pin-{id}"))
        .ok_or("stale")?;
    if cfg!(feature = "smoke-test")
        && matches!(
            action,
            Control::Close | Control::Show | Control::Hide | Control::Locate
        )
    {
        return Err("denied");
    }
    let cmd = match action {
        Control::Locate | Control::Show => {
            w.show().map_err(|_| "window")?;
            if matches!(action, Control::Locate) {
                let (pos, size) = frame(&w)?;
                let [x, y] = manage::reachable(app, [pos.x, pos.y], size);
                if (x, y) != (pos.x, pos.y) {
                    place(&w, Pos::new(x, y), size)?;
                }
                w.set_focus().map_err(|_| "window")?;
            }
            return Ok(());
        }
        Control::Hide => return w.hide().map_err(|_| "window"),
        Control::Lock => Command::Lock,
        Control::Through => Command::Through,
        Control::Top => Command::Top,
        Control::Fold => Command::Fold,
        Control::Close => Command::Close,
        Control::Restore => unreachable!(),
    };
    pins.access(w.label(), id, |p| {
        if p.draft.is_some() {
            Err("busy")
        } else {
            Ok(())
        }
    })?;
    pin_action(w.clone(), id, cmd, pins).await?;
    if !matches!(action, Control::Close) {
        w.eval("window.dispatchEvent(new Event('pin-refresh'))")
            .map_err(|_| "window")?;
    }
    Ok(())
}

fn clean_group(group: &str) -> Result<String> {
    let group = group.trim();
    if group.chars().count() > 32 || group.chars().any(char::is_control) {
        return Err("invalid");
    }
    Ok(group.to_owned())
}

#[tauri::command]
pub async fn pin_group(
    window: WebviewWindow,
    key: u64,
    group: String,
    pins: State<'_, Pins>,
) -> Result<()> {
    home(&window)?;
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let group = clean_group(&group)?;
    if let Ok(id) = active(&pins, key) {
        pins.access(&format!("pin-{id}"), id, |p| {
            if p.draft.is_some() {
                return Err("busy");
            }
            p.layout.group = group.clone();
            pins.record(&p.layout, None)
        })?;
    } else {
        let mut layout = recent(&pins)?
            .into_iter()
            .find(|l| l.key == key)
            .ok_or("stale")?;
        layout.group = group;
        with_archive(&pins, |a| a.record(&layout, None))?;
    }
    let _ = window.emit_to("main", "pins-changed", ());
    Ok(())
}

pub fn toggle_hidden(app: &tauri::AppHandle) {
    if cfg!(feature = "smoke-test") {
        return;
    }
    let pins = app.state::<Pins>();
    let ids = match pins.windows.lock() {
        Ok(map) => map
            .iter()
            .filter(|(_, pin)| pin.visible)
            .map(|(&id, _)| id)
            .collect::<Vec<_>>(),
        Err(_) => return,
    };
    let windows = ids
        .into_iter()
        .filter_map(|id| app.get_webview_window(&format!("pin-{id}")))
        .collect::<Vec<_>>();
    let hide = windows
        .iter()
        .any(|window| window.is_visible().unwrap_or(false));
    for window in windows {
        let _ = if hide { window.hide() } else { window.show() };
    }
    let _ = app.emit_to("main", "pins-changed", ());
}
