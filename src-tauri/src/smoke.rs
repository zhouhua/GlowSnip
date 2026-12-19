use super::*;

pub static GUIDE_REQUESTS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
pub static DIALOG_DISMISSED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

// The hidden macOS fixtures run unthrottled, including the animated border.
// Stop pending display links before immediately recycling multiple WebViews.
pub fn drain(window: &WebviewWindow) {
    if cfg!(target_os = "macos") {
        let _ = window.eval(
            "document.getAnimations().forEach(animation => animation.cancel()); window.__glowsnipStopGlow?.()",
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

pub fn frames(first: u64) -> Vec<platform::Capture> {
    let frame = |image, screen: u32| platform::Capture {
        image,
        windows: vec![],
        #[cfg(target_os = "macos")]
        display: screen,
        #[cfg(windows)]
        origin: if screen == 1 { (-800, -120) } else { (0, 0) },
    };
    let mut frames = vec![frame(session::calibration(), 0)];
    if first == 7 || first == 9 {
        frames.push(frame(
            image::RgbaImage::from_fn(800, 600, |x, y| {
                image::Rgba([(x % 251) as u8, (y % 241) as u8, 157, 255])
            }),
            1,
        ));
    }
    frames
}

pub fn reveal(app: &AppHandle, ids: &[u64]) -> Result<()> {
    let target = match ids {
        [7, 8] => 8,
        [9, 10] => 9,
        [id] => *id,
        _ => return Err("invalid"),
    };
    if ids
        .iter()
        .any(|id| app.get_webview_window(&format!("capture-{id}")).is_none())
    {
        return Err("window");
    }
    app.get_webview_window(&format!("capture-{target}"))
        .ok_or("window")?
        .eval(include_str!("smoke.js"))
        .map_err(|_| "window")
}

pub fn after_group_cancel(app: AppHandle) {
    std::thread::spawn(move || {
        for _ in 0..100 {
            if !app
                .webview_windows()
                .keys()
                .any(|label| label.starts_with("capture-"))
            {
                if app.state::<Desktop>().current.lock().unwrap().is_some() {
                    app.exit(1);
                    return;
                }
                println!("Multi-display cancellation released both overlays: true");
                if open_session(&app, Source::Grid, true).is_err() {
                    app.exit(1)
                }
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        app.exit(1)
    });
}
pub fn start(app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    pin::fixture_install(app.handle())?;
    history::fixture_init(app.handle())?;
    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Prohibited);
    let builder = WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?
        .initialization_script("localStorage.welcomed='1';localStorage.historyNoted='1'");
    #[cfg(target_os = "macos")]
    let builder =
        builder.background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled);
    let _fixture = builder
        .on_document_title_changed(|w, title| {
            if title == "history-ok" {
                let ok = history::fixture_check(w.app_handle()).is_ok();
                println!("History masked, edited, favorited, cleared, imported, tagged and batch deleted: {ok}");
                w.app_handle().exit(if ok { 0 } else { 1 })
            } else if let Some(n) = title.strip_prefix("history-error-") {
                eprintln!(
                    "History fixture failed check {}",
                    n.parse::<u32>().unwrap_or_default()
                );
                w.app_handle().exit(1)
            }
        })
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
    let mut expected = session::calibration();
    if id == 3 {
        reference_masks(&mut expected);
    }
    if id == 4 {
        state.access(window.label(), id, |a| {
            reference_text(&mut expected, &a.data.edit)
        })?;
    }
    let ok = if id == 8 {
        let ok = decoded.dimensions() == (700, 100)
            && decoded.enumerate_pixels().all(|(x, y, p)| {
                p.0 == [((x + 100) % 251) as u8, ((y + 80) % 241) as u8, 157, 255]
            })
            && state.access("capture-7", 7, |_| Ok(())) == Err("stale");
        println!("2x → 1x secondary, drag past edge, exact pixels and retired peer: {ok}");
        ok
    } else if id == 5 {
        let ok = check_annotations(&decoded, &expected);
        println!("WebView → Rust → PNG, annotation pixels: {ok}");
        ok
    } else {
        let ok = decoded.dimensions() == (400, 200)
            && decoded
                .enumerate_pixels()
                .all(|(x, y, p)| *p == *expected.get_pixel(x + 200, y + 160));
        println!(
            "WebView → Rust → PNG, session {id}: {:?}, exact match: {ok}",
            decoded.dimensions()
        );
        ok
    };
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
    if !ok || (id > 5 && id != 8) {
        app.exit(1)
    } else {
        std::thread::spawn(move || {
            if wait_closed
                .recv_timeout(std::time::Duration::from_secs(3))
                .is_err()
                || open_session(&app, Source::Grid, id >= 2).is_err()
            {
                app.exit(1)
            }
        });
    }
    Ok(())
}

// Independent, intentionally slow reference for the three masks in smoke.js.
fn reference_masks(frame: &mut image::RgbaImage) {
    let original = frame.clone();
    let mean = |pixels: Vec<image::Rgba<u8>>| {
        let n = pixels.len() as f64;
        image::Rgba(std::array::from_fn(|c| {
            (pixels.iter().map(|p| f64::from(p[c])).sum::<f64>() / n).round() as u8
        }))
    };
    for y in (200..248).step_by(24) {
        for x in (240..336).step_by(24) {
            let mut tile = Vec::new();
            for j in y..y + 24 {
                for i in x..x + 24 {
                    tile.push(*original.get_pixel(i, j));
                }
            }
            let color = mean(tile);
            for j in y..y + 24 {
                for i in x..x + 24 {
                    frame.put_pixel(i, j, color);
                }
            }
        }
    }
    for y in 210..278 {
        for x in 390..450 {
            let rows = ((y - 8).max(210)..=(y + 8).min(277))
                .map(|j| {
                    mean(
                        ((x - 8).max(390)..=(x + 8).min(449))
                            .map(|i| *original.get_pixel(i, j))
                            .collect(),
                    )
                })
                .collect();
            frame.put_pixel(x, y, mean(rows));
        }
    }
    for y in 290..330 {
        for x in 470..530 {
            frame.put_pixel(x, y, image::Rgba([26, 29, 44, 255]));
        }
    }
}

// Compare opaque text to the WebView's glyph-only raster. Font outlines can vary
// by platform; both lines must contain ink and all other pixels must match.
fn reference_text(expected: &mut image::RgbaImage, edit: &Edit) -> Result<()> {
    use base64::prelude::*;
    let [mark] = edit.marks.as_slice() else {
        return Err("text count");
    };
    let text = mark.text.as_ref().ok_or("missing text")?;
    if text.value != "流光截图\nMix 70%"
        || !text.bold
        || text.background != Some(0x1a1d2c)
        || mark.color != 0xffffff
        || mark.weight != 40
        || mark.points[0] != [232, 185]
    {
        return Err("text attributes");
    }
    let bytes = BASE64_STANDARD
        .decode(&text.raster)
        .map_err(|_| "encoding")?;
    let layer = image::load_from_memory(&bytes)
        .map_err(|_| "decode")?
        .into_rgba8();
    let mut ink = [0, 0];
    for (x, y, pixel) in layer.enumerate_pixels() {
        if pixel[3] != 255 {
            return Err("missing background");
        }
        if pixel[0] > 180 {
            ink[usize::from(y >= layer.height() / 2)] += 1;
        }
        expected.put_pixel(x + 232, y + 185, *pixel);
    }
    if ink.iter().any(|count| *count < 30) || layer.get_pixel(0, 0).0 != [26, 29, 44, 255] {
        return Err("text pixels");
    }
    Ok(())
}

// Actual badge outlines and glyph metrics depend on the platform. Probe each
// interior and verify that everything outside the five footprints is untouched.
fn check_annotations(out: &image::RgbaImage, source: &image::RgbaImage) -> bool {
    if out.dimensions() != (400, 200) {
        return false;
    }
    let mut digits = [0, 0];
    for (x, y, p) in out.enumerate_pixels() {
        let old = source.get_pixel(x + 200, y + 160);
        let red = [255, 81, 71, 255];
        match (x, y) {
            (20..=169, 17..=22) => {
                if p.0 != red {
                    return false;
                }
            }
            (16..=173, 16..=23) => (),
            (18..=182, 49..=92) | (30..=154, 124..=155) => {
                // Red=74 also occurs outside grid lines. Check each input channel
                // independently against yellow (255,211,67) at 20% or 40%.
                let percent = if y < 100 { 20 } else { 40 };
                let blend = |source: u32, overlay: u32| {
                    ((source * (100 - percent) + overlay * percent + 50) / 100) as u8
                };
                if (old[0] == 74 && p[0] != blend(74, 255))
                    || (old[2] == 130 && p[2] != blend(130, 67))
                {
                    return false;
                }
            }
            (13..=171, 123..=156) => (),
            (232..=287, 19..=74) | (312..=367, 112..=167) => {
                if p.0 == [255; 4] {
                    digits[usize::from(x >= 312)] += 1;
                }
            }
            _ => {
                if p != old {
                    return false;
                }
            }
        }
    }
    digits.iter().all(|&n| n > 30)
        && out.get_pixel(240, 47).0 == [255, 81, 71, 255]
        && out.get_pixel(320, 140).0 == [255, 81, 71, 255]
}
