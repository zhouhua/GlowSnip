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
}

/// H.264 wants even edges. The origin stays; only the far edge is trimmed.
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
}
