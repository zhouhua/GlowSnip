use super::*;

pub static GUIDE_REQUESTS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
pub static DIALOG_DISMISSED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub fn start(app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Prohibited);
    let _fixture = WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?
        .visible(false)
        .focused(false)
        .build()?;
    let handle = app.handle().clone();
    std::thread::spawn(move || {
        // Exercise AppKit positioning on the hidden launcher. Its asynchronous
        // resize notifications must not change the editor's fixed 2x mapping.
        #[cfg(target_os = "macos")]
        if platform::place(&_fixture, 0).is_err() {
            eprintln!("Fixture positioning failed");
            handle.exit(1);
            return;
        }
        #[cfg(target_os = "macos")]
        {
            for _ in 0..100 {
                if GUIDE_REQUESTS.load(Ordering::SeqCst) != 0 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            if GUIDE_REQUESTS.load(Ordering::SeqCst) != 1 || _fixture.is_visible().unwrap_or(true) {
                eprintln!("Hidden shortcut did not request exactly one permission guide");
                handle.exit(1);
                return;
            }
            println!("Hidden shortcut → missing permission → guide: true");
        }
        if let Err(e) = open_session(&handle, Source::Grid, true) {
            eprintln!("Fixture startup failed: {e}");
            handle.exit(1);
        }
        std::thread::sleep(std::time::Duration::from_secs(25));
        eprintln!("Hidden WebView did not finish the fixture test");
        handle.exit(1);
    });
    Ok(())
}
pub fn verify(
    window: &WebviewWindow,
    id: u64,
    state: &Desktop,
    out: image::RgbaImage,
) -> Result<()> {
    let bytes = session::png(&out)?;
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../artifacts/checks");
    std::fs::create_dir_all(&folder).map_err(|_| "save")?;
    std::fs::write(folder.join(format!("grid-{id}.png")), &bytes).map_err(|_| "save")?;
    let decoded = image::load_from_memory(&bytes)
        .map_err(|_| "encode")?
        .into_rgba8();
    let expected = session::calibration();
    let ok = decoded.dimensions() == (400, 200)
        && decoded
            .enumerate_pixels()
            .all(|(x, y, p)| *p == *expected.get_pixel(x + 200, y + 160));
    println!(
        "WebView → Rust → PNG, session {id}: {:?}, exact match: {ok}",
        decoded.dimensions()
    );
    let app = window.app_handle().clone();
    // Window destruction is asynchronous. Do not create the next WebView while
    // the previous one is still committing its final layers.
    let (closed, wait_closed) = std::sync::mpsc::channel();
    window.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            let _ = closed.send(());
        }
    });
    finish(window, id, state, false)?;
    if !ok || id > 2 {
        app.exit(1)
    } else {
        std::thread::spawn(move || {
            if wait_closed
                .recv_timeout(std::time::Duration::from_secs(3))
                .is_err()
                || open_session(&app, Source::Grid, id == 2).is_err()
            {
                app.exit(1)
            }
        });
    }
    Ok(())
}
