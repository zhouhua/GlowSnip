use crate::session::{Region, Result};
use image::RgbaImage;

pub struct Capture {
    pub image: RgbaImage,
    pub windows: Vec<Region>,
    #[cfg(target_os = "macos")]
    pub display: u32,
    #[cfg(windows)]
    pub origin: (i32, i32),
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use std::ffi::c_void;
    type Receive = extern "C" fn(*mut c_void, u32, u32, *const u8, *const Region, usize, u32);
    extern "C" {
        fn gs_capture(ctx: *mut c_void, receive: Receive) -> i32;
        fn gs_chinese() -> bool;
        fn gs_position(handle: *mut c_void, display: u32) -> bool;
    }
    extern "C" fn receive(
        ctx: *mut c_void,
        w: u32,
        h: u32,
        pixels: *const u8,
        boxes: *const Region,
        count: usize,
        display: u32,
    ) {
        // Both slices belong to the synchronous Objective-C callback.
        unsafe {
            let raw = std::slice::from_raw_parts(pixels, w as usize * h as usize * 4);
            let windows = std::slice::from_raw_parts(boxes, count).to_vec();
            let dest = &mut *ctx.cast::<Vec<Capture>>();
            dest.push(Capture {
                image: RgbaImage::from_raw(w, h, raw.to_vec()).expect("validated RGBA dimensions"),
                windows,
                display,
            });
        }
    }
    pub fn chinese() -> bool {
        unsafe { gs_chinese() }
    }
    pub fn capture() -> Result<Vec<Capture>> {
        let mut result: Vec<Capture> = Vec::new();
        match unsafe { gs_capture(std::ptr::addr_of_mut!(result).cast(), receive) } {
            0 if !result.is_empty() => Ok(result),
            1 => Err("permission"),
            _ => Err("capture"),
        }
    }
    pub fn recording_permission(
        window: &tauri::WebviewWindow,
        open_settings: bool,
    ) -> Result<&'static str> {
        use mac_permission_guide::Permission;
        let (tx, rx) = std::sync::mpsc::channel();
        window
            .run_on_main_thread(move || {
                // Only the host selects the permission. Never accept a Settings URL or app path over IPC.
                let screen = Permission::ScreenRecording;
                let state = if open_settings {
                    screen.open_settings()
                } else {
                    screen.status()
                };
                let _ = tx.send(state);
            })
            .map_err(|_| "settings")?;
        rx.recv_timeout(std::time::Duration::from_secs(10))
            .map_err(|_| "settings")?
            .map(|state| state.as_str())
            .map_err(|_| "settings")
    }

    pub fn place(window: &tauri::WebviewWindow, display: u32) -> Result<()> {
        let w = window.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        window
            .run_on_main_thread(move || {
                let ok = w
                    .ns_window()
                    .is_ok_and(|handle| unsafe { gs_position(handle, display) });
                let _ = tx.send(ok);
            })
            .map_err(|_| "window")?;
        if rx.recv_timeout(std::time::Duration::from_secs(4)) == Ok(true) {
            Ok(())
        } else {
            Err("window")
        }
    }
}
#[cfg(target_os = "macos")]
pub use mac::*;

#[cfg(windows)]
mod win {
    use super::*;
    use std::ptr::{copy_nonoverlapping, null_mut};
    use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*};
    pub fn chinese() -> bool {
        unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() & 0x03ff == 4 }
    }
    struct Candidates {
        screen: RECT,
        windows: Vec<Region>,
    }
    unsafe extern "system" fn each(hwnd: HWND, ctx: LPARAM) -> i32 {
        let list = &mut *(ctx as *mut Candidates);
        if list.windows.len() >= 128 {
            return 0;
        }
        let mut r = RECT::default();
        if IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 && GetWindowRect(hwnd, &mut r) != 0 {
            let b = list.screen;
            let x = r.left.max(b.left);
            let y = r.top.max(b.top);
            let w = r.right.min(b.right) - x;
            let h = r.bottom.min(b.bottom) - y;
            if w >= 12 && h >= 12 {
                list.windows.push(Region {
                    x: (x - b.left) as _,
                    y: (y - b.top) as _,
                    w: w as _,
                    h: h as _,
                })
            }
        }
        1
    }
    unsafe extern "system" fn collect_monitor(
        _: HMONITOR,
        _: HDC,
        rect: *mut RECT,
        data: LPARAM,
    ) -> i32 {
        let screens = &mut *(data as *mut Vec<RECT>);
        let b = *rect;
        if !screens
            .iter()
            .any(|r| (r.left, r.top, r.right, r.bottom) == (b.left, b.top, b.right, b.bottom))
        {
            screens.push(b);
        }
        1
    }
    pub fn capture() -> Result<Vec<Capture>> {
        unsafe {
            let mut screens = Vec::<RECT>::new();
            let mut cursor = POINT::default();
            if GetCursorPos(&mut cursor) == 0
                || EnumDisplayMonitors(
                    null_mut(),
                    std::ptr::null(),
                    Some(collect_monitor),
                    std::ptr::addr_of_mut!(screens) as LPARAM,
                ) == 0
                || screens.is_empty()
            {
                return Err("capture");
            }
            screens.sort_by_key(|b| {
                !(b.left <= cursor.x
                    && cursor.x < b.right
                    && b.top <= cursor.y
                    && cursor.y < b.bottom)
            });
            // Keep each DIB in monitor-local physical pixels and finish all
            // blits before the first overlay is created.
            screens.into_iter().map(capture_screen).collect()
        }
    }
    fn capture_screen(b: RECT) -> Result<Capture> {
        unsafe {
            let w = b.right - b.left;
            let h = b.bottom - b.top;
            if w <= 0 || h <= 0 || i64::from(w) * i64::from(h) > 64000000 {
                return Err("capture");
            }
            let mut bmp = BITMAPINFO::default();
            bmp.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as _,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            };
            let dc = GetDC(null_mut());
            if dc.is_null() {
                return Err("capture");
            }
            let dest = CreateCompatibleDC(dc);
            let mut data = null_mut();
            let dib = CreateDIBSection(dc, &bmp, DIB_RGB_COLORS, &mut data, null_mut(), 0);
            let mut image = RgbaImage::new(w as u32, h as u32);
            let mut ok = false;
            if !dest.is_null() && !dib.is_null() && !data.is_null() {
                let old = SelectObject(dest, dib);
                if !old.is_null() {
                    ok = BitBlt(dest, 0, 0, w, h, dc, b.left, b.top, SRCCOPY | CAPTUREBLT) != 0;
                    GdiFlush();
                    if ok {
                        copy_nonoverlapping(data.cast::<u8>(), image.as_mut_ptr(), image.len());
                    }
                    SelectObject(dest, old);
                }
            }
            if !dib.is_null() {
                DeleteObject(dib);
            }
            if !dest.is_null() {
                DeleteDC(dest);
            }
            ReleaseDC(null_mut(), dc);
            if !ok {
                return Err("capture");
            }
            for p in image.chunks_exact_mut(4) {
                p.swap(0, 2);
                p[3] = 255;
            }
            let mut list = Candidates {
                screen: b,
                windows: vec![],
            };
            EnumWindows(Some(each), std::ptr::addr_of_mut!(list) as LPARAM);
            Ok(Capture {
                image,
                windows: list.windows,
                origin: (b.left, b.top),
            })
        }
    }
}
#[cfg(windows)]
pub use win::*;

#[cfg(target_os = "macos")]
pub fn pin_alpha(window: &tauri::WebviewWindow, alpha: f64) -> Result<()> {
    extern "C" {
        fn gs_pin_alpha(handle: *mut std::ffi::c_void, alpha: f64);
    }
    let w = window.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    window
        .run_on_main_thread(move || {
            let _ = tx.send(
                w.ns_window()
                    .map(|handle| unsafe { gs_pin_alpha(handle, alpha) })
                    .is_ok(),
            );
        })
        .map_err(|_| "window")?;
    if rx.recv_timeout(std::time::Duration::from_secs(3)) == Ok(true) {
        Ok(())
    } else {
        Err("window")
    }
}

#[cfg(windows)]
pub fn pin_alpha(window: &tauri::WebviewWindow, alpha: f64) -> Result<()> {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let hwnd = window.hwnd().map_err(|_| "window")?.0 as *mut std::ffi::c_void;
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_EXSTYLE);
        SetWindowLongW(hwnd, GWL_EXSTYLE, style | WS_EX_LAYERED as i32);
        if SetLayeredWindowAttributes(hwnd, 0, (255. * alpha).round() as u8, LWA_ALPHA) == 0 {
            return Err("window");
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn pin_modifiers() -> u32 {
    extern "C" {
        fn gs_pin_modifiers() -> u32;
    }
    unsafe { gs_pin_modifiers() }
}
#[cfg(windows)]
pub fn pin_modifiers() -> u32 {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    let held = |key: u16| u32::from(unsafe { GetAsyncKeyState(key as i32) } < 0);
    held(VK_LBUTTON) | (held(VK_SHIFT) << 1) | (held(VK_MENU) << 2)
}
