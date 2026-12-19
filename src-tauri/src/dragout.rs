use crate::session::Result;
use std::path::Path;
use tauri::WebviewWindow;

pub fn start(window: &WebviewWindow, path: &Path) -> Result<()> {
    let file = std::fs::canonicalize(path).map_err(|_| "drag")?;
    let preview = file.clone();
    let handle = window.clone();
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    window
        .run_on_main_thread(move || {
            let started = drag::start_drag(
                &handle,
                drag::DragItem::Files(vec![file]),
                drag::Image::File(preview),
                |_, _| {},
                drag::Options::default(),
            )
            .map_err(|_| "drag");
            let _ = tx.send(started);
        })
        .map_err(|_| "drag")?;
    rx.recv().map_err(|_| "drag")?
}
