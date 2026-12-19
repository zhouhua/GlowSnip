use crate::session::{Region, Result};
use std::path::Path;

pub struct Movie {
    path: std::path::PathBuf,
    raw: MovieRaw,
    done: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Mp4,
    Gif,
}

enum MovieRaw {
    Gif(GifMovie),
    #[cfg(target_os = "macos")]
    Mac(*mut std::ffi::c_void),
    #[cfg(windows)]
    Win(WinMovie),
    #[cfg(not(any(target_os = "macos", windows)))]
    None,
}

struct GifMovie {
    encoder: Option<image::codecs::gif::GifEncoder<std::io::BufWriter<std::fs::File>>>,
    width: u32,
    height: u32,
    frames: u32,
    last_ms: u64,
}

impl GifMovie {
    fn empty() -> Self {
        Self {
            encoder: None,
            width: 0,
            height: 0,
            frames: 0,
            last_ms: 0,
        }
    }

    fn open(path: &Path, width: u32, height: u32) -> Result<Self> {
        use image::codecs::gif::{GifEncoder, Repeat};
        let file = std::fs::File::create(path).map_err(|_| "record")?;
        let mut encoder = GifEncoder::new_with_speed(std::io::BufWriter::new(file), 10);
        encoder.set_repeat(Repeat::Infinite).map_err(|_| "record")?;
        Ok(Self {
            encoder: Some(encoder),
            width,
            height,
            frames: 0,
            last_ms: 0,
        })
    }

    fn push(&mut self, rgba: &[u8], pts_ms: u64) -> Result<bool> {
        let slot = 1000 / u64::from(crate::record::GIF_FPS);
        if self.frames > 0 && pts_ms.saturating_sub(self.last_ms) < slot {
            return Ok(true);
        }
        let image =
            image::RgbaImage::from_raw(self.width, self.height, rgba.to_vec()).ok_or("record")?;
        let delay = image::Delay::from_numer_denom_ms(u32::try_from(slot).unwrap_or(66), 1);
        let frame = image::Frame::from_parts(image, 0, 0, delay);
        self.encoder
            .as_mut()
            .ok_or("record")?
            .encode_frame(frame)
            .map_err(|_| "record")?;
        self.frames += 1;
        self.last_ms = pts_ms;
        Ok(true)
    }

    fn finish(mut self) -> Result<()> {
        if self.frames == 0 {
            return Err("record");
        }
        self.encoder.take();
        Ok(())
    }
}

pub struct Live {
    raw: LiveRaw,
    width: u32,
    height: u32,
}

enum LiveRaw {
    #[cfg(target_os = "macos")]
    Mac(*mut std::ffi::c_void),
    #[cfg(windows)]
    Win(WinLive),
    #[cfg(not(any(target_os = "macos", windows)))]
    None,
}

impl Movie {
    pub fn create_audio(
        path: &Path,
        width: u32,
        height: u32,
        kind: Kind,
        audio: bool,
        quality: u32,
    ) -> Result<Self> {
        if kind == Kind::Gif {
            return Ok(Self {
                path: path.to_path_buf(),
                raw: MovieRaw::Gif(GifMovie::open(path, width, height)?),
                done: false,
            });
        }
        #[cfg(target_os = "macos")]
        {
            let text =
                std::ffi::CString::new(path.to_string_lossy().as_bytes()).map_err(|_| "record")?;
            let raw = unsafe {
                gs_movie_open(
                    text.as_ptr(),
                    width as i32,
                    height as i32,
                    audio,
                    quality as i32,
                )
            };
            if raw.is_null() {
                return Err("record");
            }
            Ok(Self {
                path: path.to_path_buf(),
                raw: MovieRaw::Mac(raw),
                done: false,
            })
        }
        #[cfg(windows)]
        {
            Ok(Self {
                path: path.to_path_buf(),
                raw: MovieRaw::Win(WinMovie::create(path, width, height, audio, quality)?),
                done: false,
            })
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        {
            let _ = (path, width, height, audio, quality);
            Err("record")
        }
    }

    /// False means the encoder is busy and the same frame should be retried.
    pub fn push(&mut self, rgba: &[u8], pts_ms: u64) -> Result<bool> {
        match &mut self.raw {
            MovieRaw::Gif(film) => film.push(rgba, pts_ms),
            #[cfg(target_os = "macos")]
            MovieRaw::Mac(raw) => Ok(unsafe { gs_movie_frame(*raw, rgba.as_ptr(), pts_ms as i64) }),
            #[cfg(windows)]
            MovieRaw::Win(movie) => movie.push(rgba, pts_ms),
            #[cfg(not(any(target_os = "macos", windows)))]
            MovieRaw::None => {
                let _ = (rgba, pts_ms);
                Err("record")
            }
        }
    }

    pub fn push_pcm(&mut self, pcm: &[i16], pts_ms: u64) -> Result<()> {
        if pcm.is_empty() {
            return Ok(());
        }
        match &mut self.raw {
            MovieRaw::Gif(_) => Ok(()),
            #[cfg(target_os = "macos")]
            MovieRaw::Mac(raw) => {
                if unsafe {
                    gs_movie_pcm(*raw, pcm.as_ptr(), (pcm.len() / 2) as u32, pts_ms as i64)
                } {
                    Ok(())
                } else {
                    Err("record")
                }
            }
            #[cfg(windows)]
            MovieRaw::Win(movie) => movie.push_pcm(pcm, pts_ms),
            #[cfg(not(any(target_os = "macos", windows)))]
            MovieRaw::None => Err("record"),
        }
    }

    pub fn finish(mut self) -> Result<()> {
        self.done = true;
        match std::mem::replace(&mut self.raw, MovieRaw::Gif(GifMovie::empty())) {
            MovieRaw::Gif(film) => film.finish(),
            #[cfg(target_os = "macos")]
            MovieRaw::Mac(raw) => {
                if unsafe { gs_movie_finish(raw) } {
                    Ok(())
                } else {
                    Err("record")
                }
            }
            #[cfg(windows)]
            MovieRaw::Win(movie) => movie.finish(),
            #[cfg(not(any(target_os = "macos", windows)))]
            MovieRaw::None => Err("record"),
        }
    }
}

impl Drop for Movie {
    fn drop(&mut self) {
        if self.done {
            return;
        }
        match std::mem::replace(&mut self.raw, MovieRaw::Gif(GifMovie::empty())) {
            MovieRaw::Gif(_) => {}
            #[cfg(target_os = "macos")]
            MovieRaw::Mac(raw) => {
                if !raw.is_null() {
                    unsafe { gs_movie_finish(raw) };
                }
            }
            #[cfg(windows)]
            MovieRaw::Win(movie) => {
                let _ = movie.finish();
            }
            #[cfg(not(any(target_os = "macos", windows)))]
            MovieRaw::None => {}
        }
        let _ = std::fs::remove_file(&self.path);
    }
}

impl Live {
    pub fn open(
        display: u32,
        origin: (i32, i32),
        window: u32,
        region: Region,
        cursor: bool,
    ) -> Result<Self> {
        #[cfg(target_os = "macos")]
        {
            let _ = origin;
            if !unsafe { gs_screen_ok() } {
                return Err("permission");
            }
            let raw = unsafe {
                gs_live_open(
                    display, region.x, region.y, region.w, region.h, window, cursor,
                )
            };
            if raw.is_null() {
                return Err("record");
            }
            Ok(Self {
                raw: LiveRaw::Mac(raw),
                width: region.w,
                height: region.h,
            })
        }
        #[cfg(windows)]
        {
            let _ = (display, window, cursor);
            Ok(Self {
                raw: LiveRaw::Win(WinLive::open(origin, region)?),
                width: region.w,
                height: region.h,
            })
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        {
            let _ = (display, origin, window, region, cursor);
            Err("record")
        }
    }

    pub fn pull(&self, into: &mut [u8], generation: &mut u64) -> Result<Option<(u32, u32)>> {
        if into.len() < self.width as usize * self.height as usize * 4 {
            return Err("record");
        }
        #[cfg(target_os = "macos")]
        {
            let LiveRaw::Mac(raw) = self.raw;
            let mut width = 0u32;
            let mut height = 0u32;
            let fresh = unsafe {
                gs_live_pull(
                    raw,
                    into.as_mut_ptr(),
                    into.len() as u32,
                    &mut width,
                    &mut height,
                    generation,
                )
            };
            Ok(fresh.then_some((width, height)))
        }
        #[cfg(windows)]
        {
            let LiveRaw::Win(live) = &self.raw;
            live.pull(into)?;
            *generation = generation.saturating_add(1);
            Ok(Some((self.width, self.height)))
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        {
            let _ = generation;
            Err("record")
        }
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        #[cfg(target_os = "macos")]
        {
            let LiveRaw::Mac(raw) = self.raw;
            if !raw.is_null() {
                unsafe { gs_live_close(raw) };
            }
        }
    }
}

pub fn chrome(window: &tauri::WebviewWindow, on: bool) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        let host = window.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        window
            .run_on_main_thread(move || {
                extern "C" {
                    fn gs_record_chrome(handle: *mut std::ffi::c_void, on: bool);
                }
                let _ = tx.send(
                    host.ns_window()
                        .map(|handle| unsafe { gs_record_chrome(handle, on) })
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
    {
        win_chrome(window, on)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (window, on);
        Err("record")
    }
}

#[cfg(target_os = "macos")]
extern "C" {
    fn gs_movie_open(
        path: *const std::ffi::c_char,
        width: i32,
        height: i32,
        audio: bool,
        quality: i32,
    ) -> *mut std::ffi::c_void;
    fn gs_movie_frame(handle: *mut std::ffi::c_void, rgba: *const u8, pts_ms: i64) -> bool;
    fn gs_movie_pcm(
        handle: *mut std::ffi::c_void,
        pcm: *const i16,
        frames: u32,
        pts_ms: i64,
    ) -> bool;
    fn gs_movie_finish(handle: *mut std::ffi::c_void) -> bool;
    fn gs_screen_ok() -> bool;
    fn gs_live_open(
        display: u32,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        exclude: u32,
        cursor: bool,
    ) -> *mut std::ffi::c_void;
    fn gs_live_pull(
        handle: *mut std::ffi::c_void,
        out: *mut u8,
        capacity: u32,
        width: *mut u32,
        height: *mut u32,
        generation: *mut u64,
    ) -> bool;
    fn gs_live_close(handle: *mut std::ffi::c_void);
}

#[cfg(windows)]
struct WinMovie {
    writer: Option<windows::Win32::Media::MediaFoundation::IMFSinkWriter>,
    stream: u32,
    audio: Option<u32>,
    width: u32,
    height: u32,
}

#[cfg(windows)]
impl WinMovie {
    fn create(path: &Path, width: u32, height: u32, audio: bool, quality: u32) -> Result<Self> {
        use windows::core::HSTRING;
        use windows::Win32::Media::MediaFoundation::*;
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_LITE).map_err(|_| "record")?;
            let writer = MFCreateSinkWriterFromURL(&HSTRING::from(path.as_os_str()), None, None)
                .map_err(|_| "record")?;
            let output = MFCreateMediaType().map_err(|_| "record")?;
            output
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(|_| "record")?;
            output
                .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)
                .map_err(|_| "record")?;
            output
                .SetUINT64(&MF_MT_FRAME_SIZE, ((width as u64) << 32) | height as u64)
                .map_err(|_| "record")?;
            output
                .SetUINT64(&MF_MT_FRAME_RATE, (30u64 << 32) | 1)
                .map_err(|_| "record")?;
            output
                .SetUINT32(
                    &MF_MT_AVG_BITRATE,
                    width
                        .saturating_mul(height)
                        .saturating_mul(8)
                        .saturating_mul(quality.max(50))
                        / 100,
                )
                .map_err(|_| "record")?;
            output
                .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                .map_err(|_| "record")?;
            let stream = writer.AddStream(&output).map_err(|_| "record")?;
            let input = MFCreateMediaType().map_err(|_| "record")?;
            input
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(|_| "record")?;
            input
                .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
                .map_err(|_| "record")?;
            input
                .SetUINT64(&MF_MT_FRAME_SIZE, ((width as u64) << 32) | height as u64)
                .map_err(|_| "record")?;
            input
                .SetUINT64(&MF_MT_FRAME_RATE, (30u64 << 32) | 1)
                .map_err(|_| "record")?;
            input
                .SetUINT32(&MF_MT_DEFAULT_STRIDE, (-(width as i32 * 4)) as u32)
                .map_err(|_| "record")?;
            writer
                .SetInputMediaType(stream, &input, None)
                .map_err(|_| "record")?;
            let mut sound = None;
            if audio {
                let output = MFCreateMediaType().map_err(|_| "record")?;
                output
                    .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
                    .map_err(|_| "record")?;
                output
                    .SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC)
                    .map_err(|_| "record")?;
                output
                    .SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)
                    .map_err(|_| "record")?;
                output
                    .SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 48_000)
                    .map_err(|_| "record")?;
                output
                    .SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)
                    .map_err(|_| "record")?;
                output
                    .SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 16_000)
                    .map_err(|_| "record")?;
                let track = writer.AddStream(&output).map_err(|_| "record")?;
                let input = MFCreateMediaType().map_err(|_| "record")?;
                input
                    .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
                    .map_err(|_| "record")?;
                input
                    .SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)
                    .map_err(|_| "record")?;
                input
                    .SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)
                    .map_err(|_| "record")?;
                input
                    .SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 48_000)
                    .map_err(|_| "record")?;
                input
                    .SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)
                    .map_err(|_| "record")?;
                input
                    .SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)
                    .map_err(|_| "record")?;
                input
                    .SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 48_000 * 4)
                    .map_err(|_| "record")?;
                writer
                    .SetInputMediaType(track, &input, None)
                    .map_err(|_| "record")?;
                sound = Some(track);
            }
            writer.BeginWriting().map_err(|_| "record")?;
            Ok(Self {
                writer: Some(writer),
                stream,
                audio: sound,
                width,
                height,
            })
        }
    }

    fn push(&mut self, rgba: &[u8], pts_ms: u64) -> Result<bool> {
        use windows::Win32::Media::MediaFoundation::*;
        let Some(writer) = &self.writer else {
            return Err("record");
        };
        let bytes = self.width as usize * self.height as usize * 4;
        if rgba.len() < bytes {
            return Err("record");
        }
        unsafe {
            let buffer = MFCreateMemoryBuffer(bytes as u32).map_err(|_| "record")?;
            let mut data = std::ptr::null_mut();
            buffer.Lock(&mut data, None, None).map_err(|_| "record")?;
            for y in 0..self.height as usize {
                let src = &rgba[y * self.width as usize * 4..];
                let dst = std::slice::from_raw_parts_mut(
                    data.add(y * self.width as usize * 4),
                    self.width as usize * 4,
                );
                for x in 0..self.width as usize {
                    dst[x * 4] = src[x * 4 + 2];
                    dst[x * 4 + 1] = src[x * 4 + 1];
                    dst[x * 4 + 2] = src[x * 4];
                    dst[x * 4 + 3] = 255;
                }
            }
            buffer.Unlock().map_err(|_| "record")?;
            buffer
                .SetCurrentLength(bytes as u32)
                .map_err(|_| "record")?;
            let sample = MFCreateSample().map_err(|_| "record")?;
            sample.AddBuffer(&buffer).map_err(|_| "record")?;
            sample
                .SetSampleTime((pts_ms as i64).saturating_mul(10_000))
                .map_err(|_| "record")?;
            sample.SetSampleDuration(330_000).map_err(|_| "record")?;
            writer
                .WriteSample(self.stream, &sample)
                .map_err(|_| "record")?;
        }
        Ok(true)
    }

    fn push_pcm(&mut self, pcm: &[i16], pts_ms: u64) -> Result<()> {
        use windows::Win32::Media::MediaFoundation::*;
        let Some(writer) = &self.writer else {
            return Err("record");
        };
        let Some(track) = self.audio else {
            return Ok(());
        };
        if pcm.len() < 2 {
            return Ok(());
        }
        let bytes = pcm.len() * 2;
        unsafe {
            let buffer = MFCreateMemoryBuffer(bytes as u32).map_err(|_| "record")?;
            let mut data = std::ptr::null_mut();
            buffer.Lock(&mut data, None, None).map_err(|_| "record")?;
            std::ptr::copy_nonoverlapping(pcm.as_ptr().cast::<u8>(), data, bytes);
            buffer.Unlock().map_err(|_| "record")?;
            buffer
                .SetCurrentLength(bytes as u32)
                .map_err(|_| "record")?;
            let sample = MFCreateSample().map_err(|_| "record")?;
            sample.AddBuffer(&buffer).map_err(|_| "record")?;
            sample
                .SetSampleTime((pts_ms as i64).saturating_mul(10_000))
                .map_err(|_| "record")?;
            let frames = (pcm.len() / 2) as i64;
            sample
                .SetSampleDuration(frames.saturating_mul(10_000_000) / 48_000)
                .map_err(|_| "record")?;
            writer.WriteSample(track, &sample).map_err(|_| "record")?;
        }
        Ok(())
    }

    fn finish(mut self) -> Result<()> {
        let Some(writer) = self.writer.take() else {
            return Ok(());
        };
        unsafe { writer.Finalize().map_err(|_| "record") }
    }
}

#[cfg(windows)]
struct WinLive {
    origin: (i32, i32),
    region: Region,
    live: Option<crate::wgc::Live>,
}

#[cfg(windows)]
impl WinLive {
    fn open(origin: (i32, i32), region: Region) -> Result<Self> {
        let live = crate::wgc::Live::open(
            origin.0 + region.x as i32,
            origin.1 + region.y as i32,
            region.w,
            region.h,
        )
        .ok();
        Ok(Self {
            origin,
            region,
            live,
        })
    }

    fn pull(&self, into: &mut [u8]) -> Result<()> {
        use std::ptr::{copy_nonoverlapping, null_mut};
        use windows_sys::Win32::Graphics::Gdi::*;
        let region = self.region;
        let bytes = region.w as usize * region.h as usize * 4;
        if into.len() < bytes {
            return Err("record");
        }
        if let Some(live) = &self.live {
            if let Ok(image) = live.pull() {
                if image.as_raw().len() == bytes {
                    into[..bytes].copy_from_slice(image.as_raw());
                    return Ok(());
                }
            }
        }
        unsafe {
            let mut bmp = BITMAPINFO::default();
            bmp.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as _;
            bmp.bmiHeader.biWidth = region.w as i32;
            bmp.bmiHeader.biHeight = -(region.h as i32);
            bmp.bmiHeader.biPlanes = 1;
            bmp.bmiHeader.biBitCount = 32;
            bmp.bmiHeader.biCompression = BI_RGB;
            let dc = GetDC(null_mut());
            if dc.is_null() {
                return Err("record");
            }
            let dest = CreateCompatibleDC(dc);
            let mut data = null_mut();
            let dib = CreateDIBSection(dc, &bmp, DIB_RGB_COLORS, &mut data, null_mut(), 0);
            let mut ok = false;
            if !dest.is_null() && !dib.is_null() && !data.is_null() {
                let old = SelectObject(dest, dib);
                if !old.is_null() {
                    ok = BitBlt(
                        dest,
                        0,
                        0,
                        region.w as i32,
                        region.h as i32,
                        dc,
                        self.origin.0 + region.x as i32,
                        self.origin.1 + region.y as i32,
                        SRCCOPY | CAPTUREBLT,
                    ) != 0;
                    GdiFlush();
                    if ok {
                        copy_nonoverlapping(data.cast::<u8>(), into.as_mut_ptr(), bytes);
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
                return Err("record");
            }
            for pixel in into[..bytes].chunks_exact_mut(4) {
                pixel.swap(0, 2);
                pixel[3] = 255;
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
fn win_chrome(window: &tauri::WebviewWindow, on: bool) -> Result<()> {
    use std::sync::Mutex;
    use windows_sys::Win32::{
        Foundation::{POINT, RECT},
        Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST},
        UI::WindowsAndMessaging::*,
    };
    static FRAME: Mutex<Option<RECT>> = Mutex::new(None);
    let hwnd = window.hwnd().map_err(|_| "window")?.0 as *mut std::ffi::c_void;
    const WDA_EXCLUDEFROMCAPTURE: u32 = 0x11;
    unsafe {
        if on {
            let mut rect = RECT::default();
            if GetWindowRect(hwnd, &mut rect) == 0 {
                return Err("window");
            }
            *FRAME.lock().map_err(|_| "record")? = Some(rect);
            let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..MONITORINFO::default()
            };
            let point = POINT {
                x: rect.left + 20,
                y: rect.top + 20,
            };
            if GetMonitorInfoW(MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST), &mut info) != 0 {
                let width = 560;
                let height = 72;
                let x = info.rcWork.left + (info.rcWork.right - info.rcWork.left - width) / 2;
                let y = info.rcWork.bottom - height - 28;
                SetWindowPos(hwnd, HWND_TOPMOST, x, y, width, height, SWP_SHOWWINDOW);
            }
        } else if let Some(rect) = FRAME.lock().map_err(|_| "record")?.take() {
            let _ = SetWindowDisplayAffinity(hwnd, 0);
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_SHOWWINDOW,
            );
        }
    }
    Ok(())
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn encoder_writes_an_mp4_without_a_screen() {
        let path = std::env::temp_dir().join(format!("glowsnip-movie-{}.mp4", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut movie = Movie::create_audio(&path, 16, 16, Kind::Mp4, false, 100).unwrap();
        let red = [220u8, 30, 40, 255].repeat(16 * 16);
        let blue = [30u8, 50, 210, 255].repeat(16 * 16);
        assert!(movie.push(&red, 0).unwrap());
        assert!(movie.push(&blue, 40).unwrap());
        movie.finish().unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.len() > 32, "encoded file is too small");
        assert!(bytes.windows(4).any(|mark| mark == b"ftyp"));
        std::fs::remove_file(&path).unwrap();
    }
}

#[cfg(test)]
mod gif_tests {
    use super::*;

    #[test]
    fn gif_writes_frames_without_a_screen() {
        let path = std::env::temp_dir().join(format!("glowsnip-movie-{}.gif", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut movie = Movie::create_audio(&path, 16, 16, Kind::Gif, false, 100).unwrap();
        let red = [220u8, 30, 40, 255].repeat(16 * 16);
        let blue = [30u8, 50, 210, 255].repeat(16 * 16);
        assert!(movie.push(&red, 0).unwrap());
        assert!(movie.push(&red, 20).unwrap());
        assert!(movie.push(&blue, 80).unwrap());
        movie.finish().unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.starts_with(b"GIF8"));
        std::fs::remove_file(&path).unwrap();
    }
}
