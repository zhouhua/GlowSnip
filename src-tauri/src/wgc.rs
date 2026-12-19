//! Windows Graphics Capture for one monitor. Falls back to the caller on failure.
#![cfg(windows)]

use crate::session::Result;
use image::RgbaImage;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::Interface;
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_CPU_ACCESS_READ,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromRect, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

pub fn capture_monitor(left: i32, top: i32, right: i32, bottom: i32) -> Result<RgbaImage> {
    let session = Session::open(left, top, right, bottom).map_err(|_| "capture")?;
    session
        .grab(Duration::from_millis(800))
        .map_err(|_| "capture")
}

pub fn crop(image: &RgbaImage, x: u32, y: u32, w: u32, h: u32) -> Result<RgbaImage> {
    if w == 0
        || h == 0
        || x.checked_add(w).is_none_or(|r| r > image.width())
        || y.checked_add(h).is_none_or(|b| b > image.height())
    {
        return Err("capture");
    }
    Ok(image::imageops::crop_imm(image, x, y, w, h).to_image())
}

pub struct Live {
    session: Session,
    crop: (u32, u32, u32, u32),
    last: Mutex<Option<RgbaImage>>,
}

impl Live {
    pub fn open(left: i32, top: i32, width: u32, height: u32) -> Result<Self> {
        if width == 0 || height == 0 {
            return Err("record");
        }
        let screen = monitor_rect(left, top, width, height).ok_or("record")?;
        let session =
            Session::open(screen.0, screen.1, screen.2, screen.3).map_err(|_| "record")?;
        let x = (left - screen.0) as u32;
        let y = (top - screen.1) as u32;
        Ok(Self {
            session,
            crop: (x, y, width, height),
            last: Mutex::new(None),
        })
    }

    pub fn pull(&self) -> Result<RgbaImage> {
        match self.session.grab(Duration::from_millis(40)) {
            Ok(full) => {
                let image = crop(&full, self.crop.0, self.crop.1, self.crop.2, self.crop.3)
                    .map_err(|_| "record")?;
                if let Ok(mut last) = self.last.lock() {
                    *last = Some(image.clone());
                }
                Ok(image)
            }
            Err(_) => self
                .last
                .lock()
                .ok()
                .and_then(|last| last.clone())
                .ok_or("record"),
        }
    }
}

fn monitor_rect(left: i32, top: i32, width: u32, height: u32) -> Option<(i32, i32, i32, i32)> {
    unsafe {
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as _,
            ..Default::default()
        };
        let monitor = MonitorFromRect(
            &RECT {
                left,
                top,
                right: left + width as i32,
                bottom: top + height as i32,
            },
            MONITOR_DEFAULTTONEAREST,
        );
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            let screen = info.rcMonitor;
            Some((screen.left, screen.top, screen.right, screen.bottom))
        } else {
            None
        }
    }
}

struct Session {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    pool: Direct3D11CaptureFramePool,
    capture: GraphicsCaptureSession,
}

impl Session {
    fn open(left: i32, top: i32, right: i32, bottom: i32) -> windows::core::Result<Self> {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
            if !GraphicsCaptureSession::IsSupported()? {
                return Err(windows::core::Error::empty());
            }
            if right <= left || bottom <= top {
                return Err(windows::core::Error::empty());
            }
            let monitor = MonitorFromRect(
                &RECT {
                    left,
                    top,
                    right,
                    bottom,
                },
                MONITOR_DEFAULTTONEAREST,
            );
            let mut device = None;
            let mut context = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                7,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let device = device.ok_or_else(windows::core::Error::empty)?;
            let context = context.ok_or_else(windows::core::Error::empty)?;
            let dxgi: IDXGIDevice = device.cast()?;
            let inspectable = CreateDirect3D11DeviceFromDXGIDevice(&dxgi)?;
            let winrt: IDirect3DDevice = inspectable.cast()?;
            let interop: IGraphicsCaptureItemInterop =
                windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
            let item: GraphicsCaptureItem = interop.CreateForMonitor(monitor)?;
            let size = item.Size()?;
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
                &winrt,
                DirectXPixelFormat::B8G8R8A8UIntNormalized,
                2,
                SizeInt32 {
                    Width: size.Width,
                    Height: size.Height,
                },
            )?;
            let capture = pool.CreateCaptureSession(&item)?;
            let _ = capture.SetIsCursorCaptureEnabled(false);
            let _ = capture.SetIsBorderRequired(false);
            capture.StartCapture()?;
            Ok(Self {
                device,
                context,
                pool,
                capture,
            })
        }
    }

    fn grab(&self, wait: Duration) -> windows::core::Result<RgbaImage> {
        let frame = wait_frame(&self.pool, wait)?;
        let image = copy_frame(&self.device, &self.context, &frame)?;
        let _ = frame.Close();
        if image.width() == 0 || image.height() == 0 {
            return Err(windows::core::Error::empty());
        }
        Ok(image)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.capture.Close();
        let _ = self.pool.Close();
    }
}

fn wait_frame(
    pool: &Direct3D11CaptureFramePool,
    wait: Duration,
) -> windows::core::Result<Direct3D11CaptureFrame> {
    let start = Instant::now();
    loop {
        if let Ok(frame) = pool.TryGetNextFrame() {
            return Ok(frame);
        }
        if start.elapsed() > wait {
            return Err(windows::core::Error::empty());
        }
        std::thread::sleep(Duration::from_millis(8));
    }
}

fn copy_frame(
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
    frame: &Direct3D11CaptureFrame,
) -> windows::core::Result<RgbaImage> {
    unsafe {
        let surface = frame.Surface()?;
        let access: IDirect3DDxgiInterfaceAccess = surface.cast()?;
        let texture: ID3D11Texture2D = access.GetInterface()?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        texture.GetDesc(&mut desc);
        let staging_desc = D3D11_TEXTURE2D_DESC {
            Width: desc.Width,
            Height: desc.Height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let mut staging = None;
        device.CreateTexture2D(&staging_desc, None, Some(&mut staging))?;
        let staging = staging.ok_or_else(windows::core::Error::empty)?;
        context.CopyResource(&staging, &texture);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
        let width = desc.Width;
        let height = desc.Height;
        let mut image = RgbaImage::new(width, height);
        let pitch = mapped.RowPitch as usize;
        let src = mapped.pData as *const u8;
        for y in 0..height as usize {
            let row = std::slice::from_raw_parts(src.add(y * pitch), width as usize * 4);
            for x in 0..width as usize {
                let i = x * 4;
                image.put_pixel(
                    x as u32,
                    y as u32,
                    image::Rgba([row[i + 2], row[i + 1], row[i], 255]),
                );
            }
        }
        context.Unmap(&staging, 0);
        Ok(image)
    }
}
