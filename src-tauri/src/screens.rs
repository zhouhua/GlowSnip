use super::*;

// Every overlay gets a distinct id. The first member starts under the pointer.
// Retiring peers before closing their windows makes late callbacks harmless.
pub struct Screens {
    items: Vec<Active>,
    pending: Vec<u64>,
}

impl Screens {
    pub fn new(items: Vec<Active>) -> Self {
        let pending = items.iter().map(|s| s.data.id).collect();
        Self { items, pending }
    }
    pub fn ids(&self) -> Vec<u64> {
        self.items.iter().map(|s| s.data.id).collect()
    }
    fn contains(&self, id: u64) -> bool {
        self.items.iter().any(|s| s.data.id == id)
    }
    fn ready(&mut self, id: u64) -> Result<Option<Vec<u64>>> {
        let index = self.pending.iter().position(|&n| n == id).ok_or("stale")?;
        self.pending.swap_remove(index);
        Ok(self.pending.is_empty().then(|| self.ids()))
    }
    fn claim(&mut self, id: u64) -> Result<Vec<u64>> {
        if !self.pending.is_empty() {
            return Err("busy");
        }
        let peers = self.ids().into_iter().filter(|&n| n != id).collect();
        self.items.retain(|s| s.data.id == id);
        Ok(peers)
    }
}

impl Desktop {
    pub fn group<T>(
        &self,
        label: &str,
        id: u64,
        read: impl FnOnce(&mut Screens) -> Result<T>,
    ) -> Result<T> {
        if label != format!("capture-{id}") {
            return Err("denied");
        }
        let mut current = self.current.lock().map_err(|_| "session")?;
        read(current.as_mut().filter(|s| s.contains(id)).ok_or("stale")?)
    }
    pub fn access<T>(
        &self,
        label: &str,
        id: u64,
        read: impl FnOnce(&mut Active) -> Result<T>,
    ) -> Result<T> {
        self.group(label, id, |screens| {
            read(
                screens
                    .items
                    .iter_mut()
                    .find(|s| s.data.id == id)
                    .ok_or("stale")?,
            )
        })
    }
    pub fn apply(&self, label: &str, id: u64, revision: u64, action: Action) -> Result<Edit> {
        self.group(label, id, |screens| {
            if !screens.pending.is_empty()
                || screens.items.len() != 1
                || screens.items[0].scroll.is_some()
            {
                return Err("busy");
            }
            screens.items[0].data.apply(revision, action)
        })
    }
    pub fn frozen(&self, id: u64) -> Option<(image::RgbaImage, u32, u32)> {
        let current = self.current.lock().ok()?;
        let group = current.as_ref()?;
        let active = group.items.iter().find(|item| item.data.id == id)?;
        Some((
            active.data.image.clone(),
            active.meta.width,
            active.meta.height,
        ))
    }
    pub fn merge_contents(&self, id: u64, extra: Vec<Region>) -> bool {
        let Ok(mut current) = self.current.lock() else {
            return false;
        };
        let Some(group) = current.as_mut() else {
            return false;
        };
        let Some(active) = group.items.iter_mut().find(|item| item.data.id == id) else {
            return false;
        };
        active.meta.contents = ax::merge(std::mem::take(&mut active.meta.contents), extra);
        true
    }
    pub fn take_ai(&self) -> Vec<u64> {
        self.capture_ai
            .lock()
            .map(|mut ids| std::mem::take(&mut *ids))
            .unwrap_or_default()
    }
    pub fn remember_ai(&self, id: u64) {
        if let Ok(mut ids) = self.capture_ai.lock() {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    pub fn release(&self, id: u64, loading_only: bool) -> Option<Vec<u64>> {
        let mut slot = self.current.lock().ok()?;
        let group = slot.as_ref()?;
        if !group.contains(id) || (loading_only && group.pending.is_empty()) {
            return None;
        }
        slot.take().map(|s| s.ids())
    }
}

pub fn close(app: &AppHandle, ids: Vec<u64>) {
    for id in ids {
        if let Some(w) = app.get_webview_window(&format!("capture-{id}")) {
            let _ = w.hide();
            #[cfg(feature = "smoke-test")]
            smoke::drain(&w);
            let _ = w.destroy();
        }
    }
}

#[tauri::command]
pub async fn activate_screen(
    window: WebviewWindow,
    id: u64,
    claim: bool,
    state: State<'_, Desktop>,
) -> Result<()> {
    let peers = state.group(window.label(), id, |s| {
        if claim {
            s.claim(id)
        } else if s.items.len() > 1 && s.pending.is_empty() {
            Ok(vec![])
        } else {
            Err("stale")
        }
    })?;
    close(window.app_handle(), peers);
    if !cfg!(feature = "smoke-test") && !window.is_focused().unwrap_or(false) {
        window.set_focus().map_err(|_| "window")?;
    }
    Ok(())
}

pub fn reveal_group(window: &WebviewWindow, id: u64, state: &Desktop) -> Result<()> {
    let Some(ids) = state.group(window.label(), id, |s| s.ready(id))? else {
        return Ok(());
    };
    let app = window.app_handle();
    #[cfg(feature = "smoke-test")]
    if cfg!(feature = "smoke-test") {
        return smoke::reveal(app, &ids);
    }
    for &n in ids.iter().rev() {
        let w = app
            .get_webview_window(&format!("capture-{n}"))
            .ok_or("window")?;
        w.show().map_err(|_| "window")?;
        if n == ids[0] {
            w.set_focus().map_err(|_| "window")?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desktop() -> Desktop {
        let entries = [1, 2].map(|id| {
            let width = if id == 1 { 200 } else { 100 };
            Active {
                meta: Meta {
                    id,
                    width,
                    height: 80,
                    windows: vec![],
                    contents: vec![],
                    multi: true,
                    glow: true,
                    source: Source::Screen,
                },
                data: Session::new(
                    id,
                    image::RgbaImage::from_pixel(width, 80, image::Rgba([id as u8, 0, 0, 255])),
                ),
                #[cfg(target_os = "macos")]
                display: id as u32,
                #[cfg(windows)]
                origin: if id == 1 { (0, 0) } else { (-100, -30) },
                scroll: None,
            }
        });
        Desktop {
            current: Mutex::new(Some(Screens::new(entries.into()))),
            ..Default::default()
        }
    }
    fn ready(state: &Desktop) {
        assert_eq!(state.group("capture-2", 2, |s| s.ready(2)), Ok(None));
        assert_eq!(state.group("capture-2", 2, |s| s.ready(2)), Err("stale"));
        assert_eq!(state.group("capture-2", 2, |s| s.claim(2)), Err("busy"));
        assert_eq!(
            state.group("capture-1", 1, |s| s.ready(1)),
            Ok(Some(vec![1, 2]))
        );
    }
    #[test]
    fn readiness_requires_both_screens_and_a_claim_before_editing() {
        let state = desktop();
        ready(&state);
        assert_eq!(state.release(1, true), None);
        assert_eq!(state.group("capture-2", 1, |s| s.claim(1)), Err("denied"));
        let select = || {
            Action::Select(Region {
                x: 80,
                y: 10,
                w: 20,
                h: 15,
            })
        };
        assert_eq!(
            state.apply("capture-2", 2, 0, select()).unwrap_err(),
            "busy"
        );
        assert_eq!(state.group("capture-2", 2, |s| s.claim(2)), Ok(vec![1]));
        assert_eq!(state.release(1, false), None);
        assert_eq!(
            state.apply("capture-1", 1, 0, select()).unwrap_err(),
            "stale"
        );
        state.apply("capture-2", 2, 0, select()).unwrap();
        let pixels = state.access("capture-2", 2, |a| a.data.render(1)).unwrap();
        assert_eq!(pixels.dimensions(), (20, 15));
        assert!(pixels.pixels().all(|p| p.0 == [2, 0, 0, 255]));
        assert_eq!(state.release(2, false), Some(vec![2]));
    }
    #[test]
    fn timeout_discards_the_whole_group_including_the_loaded_screen() {
        let state = desktop();
        state.group("capture-1", 1, |s| s.ready(1)).unwrap();
        assert_eq!(state.release(1, true), Some(vec![1, 2]));
        assert_eq!(state.group("capture-2", 2, |s| s.ready(2)), Err("stale"));
        assert_eq!(state.release(2, false), None);
    }
    #[test]
    fn two_simultaneous_clicks_leave_exactly_one_editable_screen() {
        let state = desktop();
        ready(&state);
        let barrier = std::sync::Barrier::new(2);
        let winners = std::thread::scope(|scope| {
            let threads = [1, 2].map(|id| {
                let state = &state;
                let barrier = &barrier;
                scope.spawn(move || {
                    barrier.wait();
                    state.group(&format!("capture-{id}"), id, |s| s.claim(id))
                })
            });
            threads.map(|t| t.join().unwrap())
        });
        assert!(matches!(
            winners,
            [Ok(_), Err("stale")] | [Err("stale"), Ok(_)]
        ));
        assert_eq!(
            state.current.lock().unwrap().as_ref().unwrap().ids().len(),
            1
        );
    }
}
