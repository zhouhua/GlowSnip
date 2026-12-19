use crate::session::{Region, Result};

pub const FPS: u32 = 30;
pub const GIF_FPS: u32 = 15;
pub const GIF_MAX_MS: u64 = 60 * 1000;
const MAX_EDGE: u32 = 3840;
const MAX_PIXELS: u64 = 8_294_400;
pub const MAX_MS: u64 = 10 * 60 * 1000;

pub fn zoom_ok(zoom: f64) -> bool {
    zoom == 0.0 || zoom == 1.5 || zoom == 2.0 || zoom == 3.0 || zoom == 4.0
}

pub fn follow(image: &image::RgbaImage, cx: i32, cy: i32, zoom: f64) -> image::RgbaImage {
    let (width, height) = image.dimensions();
    if width < 2 || height < 2 || zoom <= 1.0 {
        return image.clone();
    }
    let crop_w = ((f64::from(width) / zoom).round() as u32).clamp(2, width);
    let crop_h = ((f64::from(height) / zoom).round() as u32).clamp(2, height);
    let x = (cx - crop_w as i32 / 2).clamp(0, width as i32 - crop_w as i32) as u32;
    let y = (cy - crop_h as i32 / 2).clamp(0, height as i32 - crop_h as i32) as u32;
    let crop = image::imageops::crop_imm(image, x, y, crop_w, crop_h).to_image();
    image::imageops::resize(&crop, width, height, image::imageops::FilterType::Triangle)
}

pub fn ripple(image: &mut image::RgbaImage, x: i32, y: i32, age_ms: u64, right: bool) {
    if age_ms > 420 {
        return;
    }
    let radius = 8.0 + age_ms as f32 / 18.0;
    let alpha = ((420 - age_ms) as f32 / 420.0 * 180.0) as u8;
    let color = if right {
        [80, 170, 255, alpha]
    } else {
        [255, 196, 72, alpha]
    };
    let (width, height) = image.dimensions();
    let r = radius.ceil() as i32;
    for py in (y - r)..=(y + r) {
        for px in (x - r)..=(x + r) {
            if px < 0 || py < 0 || px >= width as i32 || py >= height as i32 {
                continue;
            }
            let dx = px as f32 - x as f32;
            let dy = py as f32 - y as f32;
            let dist = (dx * dx + dy * dy).sqrt();
            if (dist - radius).abs() > 1.6 {
                continue;
            }
            let pixel = image.get_pixel_mut(px as u32, py as u32);
            let a = u32::from(color[3]);
            for i in 0..3 {
                pixel[i] = ((u32::from(color[i]) * a + u32::from(pixel[i]) * (255 - a)) / 255) as u8;
            }
            pixel[3] = 255;
        }
    }
}

pub fn spotlight(image: &mut image::RgbaImage, cx: i32, cy: i32) {
    let (width, height) = image.dimensions();
    let radius = (width.min(height) / 6).clamp(36, 160) as i32;
    let outer = radius + 18;
    for y in 0..height {
        for x in 0..width {
            let dx = x as i32 - cx;
            let dy = y as i32 - cy;
            let dist = ((dx * dx + dy * dy) as f32).sqrt();
            if dist <= radius as f32 {
                continue;
            }
            let fade = if dist >= outer as f32 {
                0.42
            } else {
                1.0 - (dist - radius as f32) / 18.0 * 0.58
            };
            let pixel = image.get_pixel_mut(x, y);
            for i in 0..3 {
                pixel[i] = (f32::from(pixel[i]) * fade) as u8;
            }
        }
    }
}

pub fn laser(image: &mut image::RgbaImage, x: i32, y: i32) {
    let (width, height) = image.dimensions();
    for dy in -7..=7 {
        for dx in -7..=7 {
            let dist = dx * dx + dy * dy;
            if dist > 49 {
                continue;
            }
            let px = x + dx;
            let py = y + dy;
            if px < 0 || py < 0 || px >= width as i32 || py >= height as i32 {
                continue;
            }
            let pixel = image.get_pixel_mut(px as u32, py as u32);
            let a = if dist <= 9 { 220 } else { 90 };
            pixel[0] = ((255 * a + u32::from(pixel[0]) * (255 - a)) / 255) as u8;
            pixel[1] = ((70 * a + u32::from(pixel[1]) * (255 - a)) / 255) as u8;
            pixel[2] = ((70 * a + u32::from(pixel[2]) * (255 - a)) / 255) as u8;
            pixel[3] = 255;
        }
    }
}

pub fn trail(image: &mut image::RgbaImage, points: &[(i32, i32)]) {
    let (width, height) = image.dimensions();
    let n = points.len().max(1);
    for (index, (x, y)) in points.iter().enumerate() {
        let alpha = ((index + 1) * 160 / n) as u8;
        for dy in -2..=2 {
            for dx in -2..=2 {
                if dx * dx + dy * dy > 5 {
                    continue;
                }
                let px = x + dx;
                let py = y + dy;
                if px < 0 || py < 0 || px >= width as i32 || py >= height as i32 {
                    continue;
                }
                let pixel = image.get_pixel_mut(px as u32, py as u32);
                let a = u32::from(alpha);
                pixel[0] = ((255 * a + u32::from(pixel[0]) * (255 - a)) / 255) as u8;
                pixel[1] = ((214 * a + u32::from(pixel[1]) * (255 - a)) / 255) as u8;
                pixel[2] = ((90 * a + u32::from(pixel[2]) * (255 - a)) / 255) as u8;
                pixel[3] = 255;
            }
        }
    }
}

fn glyph(ch: char) -> [u8; 7] {
    match ch {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0E],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x01, 0x01, 0x01, 0x01, 0x11, 0x11, 0x0E],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0E, 0x11, 0x10, 0x0E, 0x01, 0x11, 0x0E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0A],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F],
        '3' => [0x0E, 0x11, 0x01, 0x06, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        _ => [0; 7],
    }
}

pub fn inset(image: &mut image::RgbaImage, cx: i32, cy: i32, zoom: f64) {
    let zoom = if zoom > 1.0 { zoom } else { 2.0 };
    let (width, height) = image.dimensions();
    let side = (width.min(height) / 4).clamp(48, 180);
    if width < side + 16 || height < side + 16 {
        return;
    }
    let crop = ((f64::from(side) / zoom).round() as u32).clamp(8, side);
    let src_x = (cx - crop as i32 / 2).clamp(0, width as i32 - crop as i32) as u32;
    let src_y = (cy - crop as i32 / 2).clamp(0, height as i32 - crop as i32) as u32;
    let patch = image::imageops::crop_imm(image, src_x, src_y, crop, crop).to_image();
    let scaled = image::imageops::resize(&patch, side, side, image::imageops::FilterType::Triangle);
    let dest_x = width - side - 8;
    let dest_y = 8;
    for y in 0..side {
        for x in 0..side {
            let dx = x as i32 - side as i32 / 2;
            let dy = y as i32 - side as i32 / 2;
            if dx * dx + dy * dy > (side as i32 / 2) * (side as i32 / 2) {
                continue;
            }
            image.put_pixel(dest_x + x, dest_y + y, *scaled.get_pixel(x, y));
        }
    }
}

pub fn cursor_ring(image: &mut image::RgbaImage, x: i32, y: i32) {
    let (width, height) = image.dimensions();
    for py in (y - 12)..=(y + 12) {
        for px in (x - 12)..=(x + 12) {
            if px < 0 || py < 0 || px >= width as i32 || py >= height as i32 {
                continue;
            }
            let dx = px as f32 - x as f32;
            let dy = py as f32 - y as f32;
            let dist = (dx * dx + dy * dy).sqrt();
            if (dist - 9.0).abs() > 1.6 {
                continue;
            }
            let pixel = image.get_pixel_mut(px as u32, py as u32);
            pixel[0] = ((255 * 200 + u32::from(pixel[0]) * 55) / 255) as u8;
            pixel[1] = ((196 * 200 + u32::from(pixel[1]) * 55) / 255) as u8;
            pixel[2] = ((72 * 200 + u32::from(pixel[2]) * 55) / 255) as u8;
            pixel[3] = 255;
        }
    }
}

pub fn cursor_arrow(image: &mut image::RgbaImage, x: i32, y: i32) {
    let (width, height) = image.dimensions();
    for row in 0..16 {
        let span = if row < 11 { row + 1 } else { 16 - row };
        for col in 0..span {
            let px = x + col;
            let py = y + row;
            if px < 0 || py < 0 || px >= width as i32 || py >= height as i32 {
                continue;
            }
            let edge = col == 0 || col + 1 == span || row == 0;
            let pixel = image.get_pixel_mut(px as u32, py as u32);
            *pixel = if edge {
                image::Rgba([20, 20, 20, 255])
            } else {
                image::Rgba([255, 255, 255, 255])
            };
        }
    }
}

pub fn stamp_at(image: &mut image::RgbaImage, text: &str, top: bool) {
    let label: String = text
        .chars()
        .map(|ch| ch.to_ascii_uppercase())
        .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '+')
        .take(24)
        .collect();
    if label.is_empty() {
        return;
    }
    let scale = 2u32;
    let pad = 6u32;
    let width = pad * 2 + label.len() as u32 * 6 * scale;
    let height = pad * 2 + 7 * scale;
    let (img_w, img_h) = image.dimensions();
    if img_w < width + 8 || img_h < height + 8 {
        return;
    }
    let origin_x = 8;
    let origin_y = if top { 8 } else { img_h - height - 8 };
    for y in 0..height {
        for x in 0..width {
            let pixel = image.get_pixel_mut(origin_x + x, origin_y + y);
            pixel[0] = (u32::from(pixel[0]) * 2 / 5) as u8;
            pixel[1] = (u32::from(pixel[1]) * 2 / 5) as u8;
            pixel[2] = (u32::from(pixel[2]) * 2 / 5) as u8;
            pixel[3] = 255;
        }
    }
    for (index, ch) in label.chars().enumerate() {
        let bits = glyph(ch);
        let gx = origin_x + pad + index as u32 * 6 * scale;
        let gy = origin_y + pad;
        for (row, line) in bits.iter().enumerate() {
            for col in 0..5 {
                if line & (1 << (4 - col)) == 0 {
                    continue;
                }
                for oy in 0..scale {
                    for ox in 0..scale {
                        let pixel = image.get_pixel_mut(
                            gx + col * scale + ox,
                            gy + row as u32 * scale + oy,
                        );
                        *pixel = image::Rgba([255, 255, 255, 255]);
                    }
                }
            }
        }
    }
}

pub fn combo() -> Option<String> {
    if cfg!(feature = "smoke-test") {
        return None;
    }
    #[cfg(target_os = "macos")]
    {
        let mut buf = [0i8; 64];
        let ok = unsafe { gs_record_combo(buf.as_mut_ptr(), buf.len() as u32) };
        if !ok {
            return None;
        }
        let text = unsafe { std::ffi::CStr::from_ptr(buf.as_ptr()) }
            .to_string_lossy()
            .into_owned();
        (!text.is_empty()).then_some(text)
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
        let down = |key: i32| unsafe { GetAsyncKeyState(key) < 0 };
        let mut parts = Vec::new();
        if down(0x11) {
            parts.push("Ctrl".to_string());
        }
        if down(0x12) {
            parts.push("Alt".to_string());
        }
        if down(0x10) {
            parts.push("Shift".to_string());
        }
        if down(0x5B) || down(0x5C) {
            parts.push("Win".to_string());
        }
        if parts.is_empty() {
            return None;
        }
        let mut key = None;
        for code in 0x30..=0x39 {
            if down(code) {
                key = Some(((code as u8) as char).to_string());
            }
        }
        for code in 0x41..=0x5A {
            if down(code) {
                key = Some(((code as u8) as char).to_string());
            }
        }
        for (code, name) in [
            (0x70, "F1"),
            (0x71, "F2"),
            (0x72, "F3"),
            (0x73, "F4"),
            (0x74, "F5"),
            (0x75, "F6"),
            (0x76, "F7"),
            (0x77, "F8"),
            (0x78, "F9"),
            (0x79, "F10"),
            (0x7A, "F11"),
            (0x7B, "F12"),
        ] {
            if down(code) {
                key = Some(name.to_string());
            }
        }
        parts.push(key?);
        Some(parts.join("+"))
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        None
    }
}

pub fn copy_file(path: &std::path::Path) -> Result<()> {
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    #[cfg(target_os = "macos")]
    {
        let raw = std::ffi::CString::new(path.to_string_lossy().as_bytes()).map_err(|_| "copy")?;
        if unsafe { gs_copy_file(raw.as_ptr()) } {
            Ok(())
        } else {
            Err("copy")
        }
    }
    #[cfg(windows)]
    {
        win_copy_file(path)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = path;
        Err("copy")
    }
}

#[cfg(windows)]
fn win_copy_file(path: &std::path::Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{HANDLE, HWND};
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows_sys::Win32::System::Ole::CF_HDROP;
    #[repr(C)]
    struct DropFiles {
        p_files: u32,
        x: i32,
        y: i32,
        nc: i32,
        wide: i32,
    }
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);
    wide.push(0);
    let header = std::mem::size_of::<DropFiles>();
    let bytes = header + wide.len() * 2;
    unsafe {
        if OpenClipboard(0 as HWND) == 0 {
            return Err("copy");
        }
        EmptyClipboard();
        let handle = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if handle.is_null() {
            CloseClipboard();
            return Err("copy");
        }
        let ptr = GlobalLock(handle) as *mut u8;
        if ptr.is_null() {
            CloseClipboard();
            return Err("copy");
        }
        let drop = DropFiles {
            p_files: header as u32,
            x: 0,
            y: 0,
            nc: 0,
            wide: 1,
        };
        std::ptr::copy_nonoverlapping(
            (&drop as *const DropFiles).cast::<u8>(),
            ptr,
            header,
        );
        std::ptr::copy_nonoverlapping(wide.as_ptr().cast::<u8>(), ptr.add(header), wide.len() * 2);
        GlobalUnlock(handle);
        let set = SetClipboardData(CF_HDROP as u32, handle as HANDLE);
        CloseClipboard();
        if set.is_null() {
            Err("copy")
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Pointer {
    pub x: i32,
    pub y: i32,
    pub left: bool,
    pub right: bool,
}

pub fn pointer(display: u32, origin: (i32, i32), region: Region) -> Option<Pointer> {
    #[cfg(target_os = "macos")]
    {
        let _ = origin;
        let mut x = 0i32;
        let mut y = 0i32;
        let mut left = false;
        let mut right = false;
        let ok = unsafe {
            gs_record_pointer(
                display,
                region.x,
                region.y,
                &mut x,
                &mut y,
                &mut left,
                &mut right,
            )
        };
        ok.then_some(Pointer { x, y, left, right })
    }
    #[cfg(windows)]
    {
        let _ = display;
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
        let mut point = POINT { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut point) } == 0 {
            return None;
        }
        Some(Pointer {
            x: point.x - origin.0 - region.x as i32,
            y: point.y - origin.1 - region.y as i32,
            left: unsafe { GetAsyncKeyState(VK_LBUTTON as i32) } < 0,
            right: unsafe { GetAsyncKeyState(VK_RBUTTON as i32) } < 0,
        })
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (display, origin, region);
        None
    }
}

pub fn front_app() -> String {
    if cfg!(feature = "smoke-test") {
        return String::new();
    }
    #[cfg(target_os = "macos")]
    {
        let raw = unsafe { gs_front_app() };
        if raw.is_null() {
            return String::new();
        }
        unsafe { std::ffi::CStr::from_ptr(raw) }
            .to_string_lossy()
            .trim()
            .chars()
            .take(200)
            .collect()
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
        use windows_sys::Win32::System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetForegroundWindow, GetWindowThreadProcessId,
        };
        let window = unsafe { GetForegroundWindow() };
        if window.is_null() {
            return String::new();
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(window, &mut pid) };
        if pid == 0 {
            return String::new();
        }
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if process.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 260];
        let mut len = buf.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len) };
        unsafe { CloseHandle(process as HANDLE) };
        if ok == 0 || len == 0 {
            return String::new();
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit(['\\', '/'])
            .next()
            .unwrap_or("")
            .trim()
            .chars()
            .take(200)
            .collect()
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        String::new()
    }
}

#[cfg(target_os = "macos")]
extern "C" {
    fn gs_record_pointer(
        display: u32,
        rx: u32,
        ry: u32,
        x: *mut i32,
        y: *mut i32,
        left: *mut bool,
        right: *mut bool,
    ) -> bool;
    fn gs_front_app() -> *const std::ffi::c_char;
    fn gs_record_combo(out: *mut std::ffi::c_char, cap: u32) -> bool;
    fn gs_copy_file(path: *const std::ffi::c_char) -> bool;
}

/// H.264 wants even edges. The origin stays; only the far edge is trimmed.
pub fn scaled_size(width: u32, height: u32, scale: u32) -> Result<(u32, u32)> {
    if !matches!(scale, 50 | 75 | 100) {
        return Err("record");
    }
    let w = (width.saturating_mul(scale) / 100) & !1;
    let h = (height.saturating_mul(scale) / 100) & !1;
    if w < 2 || h < 2 {
        return Err("recordLarge");
    }
    Ok((w, h))
}

pub fn frame_size(region: Region) -> Result<Region> {
    let w = region.w - region.w % 2;
    let h = region.h - region.h % 2;
    if w < 2 || h < 2 || w > MAX_EDGE || h > MAX_EDGE || u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err("recordLarge");
    }
    Ok(Region {
        x: region.x,
        y: region.y,
        w,
        h,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clock {
    now: u64,
    started: u64,
    paused_at: Option<u64>,
    parked: u64,
}

impl Clock {
    pub fn start(now: u64) -> Self {
        Self {
            now,
            started: now,
            paused_at: None,
            parked: 0,
        }
    }

    pub fn seek(&mut self, now: u64) {
        if now >= self.now {
            self.now = now;
        }
    }

    pub fn pause(&mut self, now: u64) {
        self.seek(now);
        if self.paused_at.is_none() {
            self.paused_at = Some(self.now);
        }
    }

    pub fn resume(&mut self, now: u64) {
        self.seek(now);
        if let Some(at) = self.paused_at.take() {
            self.parked = self.parked.saturating_add(self.now.saturating_sub(at));
        }
    }

    pub fn paused(&self) -> bool {
        self.paused_at.is_some()
    }

    pub fn elapsed(&self) -> u64 {
        let live = self
            .paused_at
            .map(|at| self.now.saturating_sub(at))
            .unwrap_or(0);
        self.now
            .saturating_sub(self.started)
            .saturating_sub(self.parked.saturating_add(live))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odd_edges_shrink_and_huge_selections_are_rejected() {
        assert_eq!(
            frame_size(Region {
                x: 5,
                y: 7,
                w: 101,
                h: 80
            }),
            Ok(Region {
                x: 5,
                y: 7,
                w: 100,
                h: 80
            })
        );
        assert_eq!(
            frame_size(Region {
                x: 0,
                y: 0,
                w: 1,
                h: 80
            }),
            Err("recordLarge")
        );
        assert_eq!(
            frame_size(Region {
                x: 0,
                y: 0,
                w: 4000,
                h: 3000
            }),
            Err("recordLarge")
        );
    }

    #[test]
    fn pause_freezes_the_timeline_and_resume_continues() {
        let mut clock = Clock::start(1_000);
        clock.seek(1_500);
        assert_eq!(clock.elapsed(), 500);
        clock.pause(1_500);
        clock.seek(1_900);
        assert!(clock.paused());
        assert_eq!(clock.elapsed(), 500);
        clock.pause(1_950);
        assert_eq!(clock.elapsed(), 500);
        clock.resume(2_000);
        clock.seek(2_250);
        assert!(!clock.paused());
        assert_eq!(clock.elapsed(), 750);
    }

    #[test]
    fn follow_zoom_keeps_the_output_size_and_moves_with_the_pointer() {
        let image = image::RgbaImage::from_fn(8, 8, |x, y| image::Rgba([x as u8, y as u8, 0, 255]));
        let zoomed = follow(&image, 1, 1, 2.0);
        assert_eq!(zoomed.dimensions(), (8, 8));
        assert_eq!(zoomed.get_pixel(0, 0).0[0], 0);
        let shifted = follow(&image, 6, 6, 2.0);
        assert_ne!(shifted.get_pixel(0, 0).0, zoomed.get_pixel(0, 0).0);
        assert!(zoom_ok(2.0) && zoom_ok(0.0) && !zoom_ok(2.5));
    }

    #[test]
    fn click_ripple_marks_nearby_pixels_and_expires() {
        let mut image = image::RgbaImage::from_pixel(24, 24, image::Rgba([10, 10, 10, 255]));
        ripple(&mut image, 12, 12, 40, false);
        assert_ne!(image.get_pixel(12, 2).0, [10, 10, 10, 255]);
        let mut faded = image::RgbaImage::from_pixel(24, 24, image::Rgba([10, 10, 10, 255]));
        ripple(&mut faded, 12, 12, 500, false);
        assert_eq!(faded.get_pixel(12, 2).0, [10, 10, 10, 255]);
    }

    #[test]
    fn spotlight_darkens_outside_the_pointer_and_trail_marks_recent_points() {
        let mut image = image::RgbaImage::from_pixel(80, 80, image::Rgba([200, 200, 200, 255]));
        spotlight(&mut image, 40, 40);
        assert_eq!(image.get_pixel(40, 40).0, [200, 200, 200, 255]);
        assert!(image.get_pixel(2, 2).0[0] < 200);
        let mut trail_image = image::RgbaImage::from_pixel(200, 80, image::Rgba([10, 10, 10, 255]));
        trail(&mut trail_image, &[(8, 8), (20, 20)]);
        assert_ne!(trail_image.get_pixel(20, 20).0, [10, 10, 10, 255]);
        stamp_at(&mut trail_image, "Cmd+Shift+A", false);
        assert_ne!(trail_image.get_pixel(10, 60).0, [10, 10, 10, 255]);
        let mut top_stamp = image::RgbaImage::from_pixel(200, 80, image::Rgba([10, 10, 10, 255]));
        stamp_at(&mut top_stamp, "Cmd+Shift+A", true);
        assert_ne!(top_stamp.get_pixel(10, 12).0, [10, 10, 10, 255]);
        assert_eq!(top_stamp.get_pixel(10, 60).0, [10, 10, 10, 255]);
        let mut ring = image::RgbaImage::from_pixel(32, 32, image::Rgba([10, 10, 10, 255]));
        cursor_ring(&mut ring, 16, 16);
        assert_ne!(ring.get_pixel(16, 7).0, [10, 10, 10, 255]);
        assert_eq!(ring.get_pixel(16, 16).0, [10, 10, 10, 255]);
        let mut arrow = image::RgbaImage::from_pixel(32, 32, image::Rgba([10, 10, 10, 255]));
        cursor_arrow(&mut arrow, 4, 4);
        assert_ne!(arrow.get_pixel(4, 4).0, [10, 10, 10, 255]);
        assert_eq!(arrow.get_pixel(30, 30).0, [10, 10, 10, 255]);
        let mut inset_image =
            image::RgbaImage::from_fn(120, 120, |x, y| image::Rgba([x as u8, y as u8, 40, 255]));
        inset(&mut inset_image, 20, 20, 2.0);
        assert_ne!(inset_image.get_pixel(90, 30).0, [90, 30, 40, 255]);
        let mut laser_image = image::RgbaImage::from_pixel(24, 24, image::Rgba([10, 10, 10, 255]));
        laser(&mut laser_image, 12, 12);
        assert_ne!(laser_image.get_pixel(12, 12).0, [10, 10, 10, 255]);
        assert_eq!(laser_image.get_pixel(0, 0).0, [10, 10, 10, 255]);
        assert_eq!(scaled_size(100, 80, 50).unwrap(), (50, 40));
        assert_eq!(scaled_size(101, 81, 100).unwrap(), (100, 80));
    }
}
