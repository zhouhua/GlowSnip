//! Mix 48 kHz stereo PCM for recordings. Capture stays on the native side.
pub const RATE: u32 = 48_000;
pub const CHANNELS: usize = 2;

#[cfg(any(test, windows))]
pub fn mix(into: &mut [i16], extra: &[i16]) {
    let n = into.len().min(extra.len());
    for i in 0..n {
        into[i] = into[i].saturating_add(extra[i]);
    }
}

pub fn silence(frames: usize) -> Vec<i16> {
    vec![0; frames.saturating_mul(CHANNELS)]
}

pub fn frames_for_ms(ms: u64) -> usize {
    ((u64::from(RATE) * ms) / 1000) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mix_adds_and_saturates() {
        let mut left = vec![1000i16, -1000, 32000, -32000];
        mix(&mut left, &[500, -500, 2000, -2000]);
        assert_eq!(left, vec![1500, -1500, 32767, -32768]);
    }

    #[test]
    fn thirty_three_ms_is_about_one_video_frame() {
        assert_eq!(frames_for_ms(33), 1584);
        assert_eq!(silence(2).len(), 4);
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use crate::session::Result;

    extern "C" {
        fn gs_audio_open(system: bool, mic: bool) -> *mut std::ffi::c_void;
        fn gs_audio_pull(handle: *mut std::ffi::c_void, out: *mut i16, frames: u32) -> u32;
        fn gs_audio_mic(handle: *mut std::ffi::c_void, on: bool);
        fn gs_audio_close(handle: *mut std::ffi::c_void);
        fn gs_mic_request() -> bool;
    }

    pub struct Capture {
        raw: *mut std::ffi::c_void,
    }

    unsafe impl Send for Capture {}

    impl Capture {
        pub fn open(system: bool, mic: bool) -> Result<Self> {
            if !system && !mic {
                return Err("record");
            }
            if mic && !request_mic()? {
                return Err("microphone");
            }
            let raw = unsafe { gs_audio_open(system, mic) };
            if raw.is_null() {
                return Err(if mic { "microphone" } else { "record" });
            }
            Ok(Self { raw })
        }

        pub fn pull(&mut self, frames: usize) -> Vec<i16> {
            let mut out = silence(frames);
            if frames == 0 {
                return out;
            }
            unsafe {
                gs_audio_pull(self.raw, out.as_mut_ptr(), frames as u32);
            }
            out
        }

        pub fn set_mic(&mut self, on: bool) {
            unsafe { gs_audio_mic(self.raw, on) }
        }
    }

    impl Drop for Capture {
        fn drop(&mut self) {
            if !self.raw.is_null() {
                unsafe { gs_audio_close(self.raw) }
            }
        }
    }

    pub fn request_mic() -> Result<bool> {
        if cfg!(feature = "smoke-test") {
            return Err("denied");
        }
        Ok(unsafe { gs_mic_request() })
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use crate::session::Result;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use windows::Win32::Media::Audio::*;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    pub struct Capture {
        stop: Arc<AtomicBool>,
        mic_on: Arc<AtomicBool>,
        pcm: Arc<Mutex<Vec<i16>>>,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    impl Capture {
        pub fn open(system: bool, mic: bool) -> Result<Self> {
            if !system && !mic {
                return Err("record");
            }
            if mic && !request_mic()? {
                return Err("microphone");
            }
            let stop = Arc::new(AtomicBool::new(false));
            let mic_on = Arc::new(AtomicBool::new(mic));
            let pcm = Arc::new(Mutex::new(Vec::new()));
            let thread = {
                let stop = stop.clone();
                let mic_on = mic_on.clone();
                let pcm = pcm.clone();
                std::thread::spawn(move || {
                    let _ = capture_loop(system, stop, mic_on, pcm);
                })
            };
            Ok(Self {
                stop,
                mic_on,
                pcm,
                thread: Some(thread),
            })
        }

        pub fn pull(&mut self, frames: usize) -> Vec<i16> {
            let need = frames.saturating_mul(CHANNELS);
            let mut out = silence(frames);
            if let Ok(mut buf) = self.pcm.lock() {
                let take = need.min(buf.len());
                out[..take].copy_from_slice(&buf[..take]);
                buf.drain(..take);
            }
            out
        }

        pub fn set_mic(&mut self, on: bool) {
            self.mic_on.store(on, Ordering::SeqCst);
        }
    }

    impl Drop for Capture {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    pub fn request_mic() -> Result<bool> {
        if cfg!(feature = "smoke-test") {
            return Err("denied");
        }
        Ok(true)
    }

    fn capture_loop(
        system: bool,
        stop: Arc<AtomicBool>,
        mic_on: Arc<AtomicBool>,
        pcm: Arc<Mutex<Vec<i16>>>,
    ) -> Result<()> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|_| "record")?;
            let sys = if system {
                open_client(&enumerator, eRender, true).ok()
            } else {
                None
            };
            let mut mic = open_client(&enumerator, eCapture, false).ok();
            while !stop.load(Ordering::SeqCst) {
                let mut mixed = Vec::new();
                if let Some(client) = &sys {
                    mixed = read_pcm(client);
                }
                if mic_on.load(Ordering::SeqCst) {
                    if mic.is_none() {
                        mic = open_client(&enumerator, eCapture, false).ok();
                    }
                    if let Some(client) = &mic {
                        let extra = read_pcm(client);
                        if mixed.is_empty() {
                            mixed = extra;
                        } else {
                            mix(&mut mixed, &extra);
                        }
                    }
                }
                if !mixed.is_empty() {
                    if let Ok(mut buf) = pcm.lock() {
                        buf.extend_from_slice(&mixed);
                        let cap = RATE as usize * CHANNELS * 2;
                        if buf.len() > cap {
                            let drop = buf.len() - cap;
                            buf.drain(..drop);
                        }
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        Ok(())
    }

    unsafe fn open_client(
        enumerator: &IMMDeviceEnumerator,
        flow: EDataFlow,
        loopback: bool,
    ) -> Result<IAudioClient> {
        let device = enumerator
            .GetDefaultAudioEndpoint(flow, eConsole)
            .map_err(|_| "record")?;
        let client: IAudioClient = device
            .Activate::<IAudioClient>(CLSCTX_ALL, None)
            .map_err(|_| "record")?;
        let format = client.GetMixFormat().map_err(|_| "record")?;
        let flags = if loopback {
            AUDCLNT_STREAMFLAGS_LOOPBACK
        } else {
            0
        };
        client
            .Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 2_000_000, 0, format, None)
            .map_err(|_| "record")?;
        client.Start().map_err(|_| "record")?;
        let _ = format;
        Ok(client)
    }

    unsafe fn to_stereo_i16(data: *mut u8, frames: usize, client: &IAudioClient) -> Vec<i16> {
        let Ok(format) = client.GetMixFormat() else {
            return silence(frames);
        };
        let channels = std::ptr::addr_of!((*format).nChannels).read_unaligned().max(1) as usize;
        let bits = std::ptr::addr_of!((*format).wBitsPerSample).read_unaligned();
        let tag = std::ptr::addr_of!((*format).wFormatTag).read_unaligned();
        let mut out = Vec::with_capacity(frames * 2);
        let float = tag == 3 || (tag == 0xFFFE && bits == 32);
        for i in 0..frames {
            let (left, right) = if float {
                let src = data as *const f32;
                let l = *src.add(i * channels);
                let r = if channels > 1 { *src.add(i * channels + 1) } else { l };
                (l, r)
            } else {
                let src = data as *const i16;
                let l = *src.add(i * channels) as f32 / 32768.0;
                let r = if channels > 1 {
                    *src.add(i * channels + 1) as f32 / 32768.0
                } else {
                    l
                };
                (l, r)
            };
            out.push((left.clamp(-1.0, 1.0) * 32767.0) as i16);
            out.push((right.clamp(-1.0, 1.0) * 32767.0) as i16);
        }
        windows::Win32::System::Com::CoTaskMemFree(Some(format.cast()));
        out
    }

    unsafe fn read_pcm(client: &IAudioClient) -> Vec<i16> {
        let Ok(capture) = client.GetService::<IAudioCaptureClient>() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        loop {
            let mut data = std::ptr::null_mut();
            let mut frames = 0u32;
            let mut flags = 0u32;
            if capture
                .GetBuffer(&mut data, &mut frames, &mut flags, None, None)
                .is_err()
                || frames == 0
            {
                break;
            }
            if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 == 0 && !data.is_null() {
                out.extend(to_stereo_i16(data, frames as usize, client));
            } else {
                out.extend(silence(frames as usize));
            }
            let _ = capture.ReleaseBuffer(frames);
        }
        out
    }
}

#[cfg(target_os = "macos")]
pub use mac::*;
#[cfg(windows)]
pub use win::*;
#[cfg(not(any(target_os = "macos", windows)))]
pub fn request_mic() -> crate::session::Result<bool> {
    Err("denied")
}
