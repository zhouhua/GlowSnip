use super::*;

fn format_color(c: u32, mode: u8) -> Result<String> {
    if c > 0xffffff {
        return Err("invalid");
    }
    let [_, r, g, b] = c.to_be_bytes();
    match mode {
        0 => Ok(format!("#{c:06X}")),
        1 => Ok(format!("rgb({r}, {g}, {b})")),
        2 | 3 => {
            let [r, g, b] = [r, g, b].map(f64::from);
            let v = r.max(g).max(b);
            let d = v - r.min(g).min(b);
            let h = if d == 0. {
                0.
            } else if v == r {
                (g - b) / d
            } else if v == g {
                2. + (b - r) / d
            } else {
                4. + (r - g) / d
            };
            let hue = ((h * 60. + 360.).round() as u32) % 360;
            let l = v - d / 2.;
            let (name, s, t) = if mode == 2 {
                (
                    "hsl",
                    if d == 0. {
                        0.
                    } else {
                        d / 2. / l.min(255. - l)
                    },
                    l,
                )
            } else {
                ("hsv", if v == 0. { 0. } else { d / v }, v)
            };
            Ok(format!(
                "{name}({hue}, {}%, {}%)",
                (100. * s).round(),
                (100. * t / 255.).round()
            ))
        }
        _ => Err("invalid"),
    }
}
fn copy(c: u32, mode: u8) -> Result<()> {
    let value = format_color(c, mode)?;
    if cfg!(feature = "smoke-test") {
        return Ok(());
    }
    arboard::Clipboard::new()
        .and_then(|mut cb| cb.set_text(value))
        .map_err(|_| "copy")
}
fn sample(s: &Session, x: u32, y: u32) -> Result<u32> {
    if s.edit.revision != 0 || s.edit.region.is_some() || !s.edit.marks.is_empty() {
        return Err("stale");
    }
    let [r, g, b, _] = s.image.get_pixel_checked(x, y).ok_or("invalid")?.0;
    Ok(u32::from_be_bytes([0, r, g, b]))
}
#[tauri::command]
pub async fn pick(
    window: WebviewWindow,
    state: State<'_, Desktop>,
    id: u64,
    x: u32,
    y: u32,
    mode: u8,
) -> Result<()> {
    state.access(window.label(), id, |a| {
        let c = sample(&a.data, x, y)?;
        copy(c, mode)?;
        history::color_change(window.app_handle(), c, "pick")
    })
}
#[tauri::command]
pub async fn palette(window: WebviewWindow, c: u32, mode: u8, action: String) -> Result<()> {
    home(&window)?;
    if !matches!(action.as_str(), "copy" | "star" | "remove") || c > 0xffffff {
        return Err("invalid");
    }
    history::color_change(window.app_handle(), c, &action)?;
    if action == "copy" {
        copy(c, mode)?
    }
    Ok(())
}
#[test]
fn formats() {
    for (i, v) in [
        "#FF0080",
        "rgb(255, 0, 128)",
        "hsl(330, 100%, 50%)",
        "hsv(330, 100%, 100%)",
    ]
    .iter()
    .enumerate()
    {
        assert_eq!(format_color(0xff0080, i as u8).unwrap(), *v)
    }
    assert_eq!(format_color(0, 3).unwrap(), "hsv(0, 0%, 0%)");
    assert!(format_color(0, 4).is_err());
}
#[test]
fn bounds_and_edits() {
    let mut s = Session::new(
        1,
        image::RgbaImage::from_pixel(2, 1, image::Rgba([1, 2, 3, 255])),
    );
    assert_eq!(sample(&s, 1, 0), Ok(0x010203));
    assert!(sample(&s, 2, 0).is_err());
    s.edit.revision = 1;
    assert!(sample(&s, 1, 0).is_err());
}
