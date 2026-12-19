//! Preview-only selection glow. Export never uses this module.
use skia_safe::{
    runtime_effect::RuntimeShaderBuilder, surfaces, AlphaType, ColorType, ImageInfo, Matrix, Paint,
    RuntimeEffect,
};
use std::sync::Mutex;

const SKSL: &str = r#"
uniform float4 hole;
uniform float time;

half4 spectrum(float t) {
    float3 c0 = float3(0.455, 0.980, 1.000);
    float3 c1 = float3(0.275, 0.478, 1.000);
    float3 c2 = float3(0.737, 0.384, 1.000);
    float3 c3 = float3(1.000, 0.412, 0.737);
    float3 c4 = float3(1.000, 0.675, 0.376);
    float3 c5 = float3(1.000, 0.949, 0.659);
    float3 c6 = float3(0.361, 0.980, 0.792);
    float x = fract(t) * 7.0;
    float i = floor(x);
    float f = fract(x);
    float3 a = c0;
    float3 b = c1;
    if (i >= 6.0) { a = c6; b = c0; }
    else if (i >= 5.0) { a = c5; b = c6; }
    else if (i >= 4.0) { a = c4; b = c5; }
    else if (i >= 3.0) { a = c3; b = c4; }
    else if (i >= 2.0) { a = c2; b = c3; }
    else if (i >= 1.0) { a = c1; b = c2; }
    return half4(mix(a, b, f), 1.0);
}

half4 main(float2 p) {
    float2 center = hole.xy + hole.zw * 0.5;
    float2 d = abs(p - center) - hole.zw * 0.5;
    float dist = length(max(d, 0.0)) + min(max(d.x, d.y), 0.0);
    if (dist < 0.0) {
        return half4(0.0);
    }
    float angle = atan(p.y - center.y, p.x - center.x);
    half4 col = spectrum(angle / 6.2831853 + time / 6.0);
    float ring = 1.0 - smoothstep(0.4, 2.2, abs(dist - 1.0));
    float glow = exp(-max(dist, 0.0) / 9.0) * 0.78;
    float alpha = max(ring, glow);
    return half4(col.rgb * alpha, alpha);
}
"#;

const MAX_SIDE: u32 = 8192;
const MAX_PAD: u32 = 64;

#[derive(Clone, Copy)]
pub struct Overlay {
    pub width: u32,
    pub height: u32,
}

struct Gpu {
    context: skia_safe::gpu::DirectContext,
    #[allow(dead_code)]
    keep: Keep,
}

enum Keep {
    #[cfg(target_os = "macos")]
    Metal {
        _backend: skia_safe::gpu::mtl::BackendContext,
        _device: *mut std::ffi::c_void,
        _queue: *mut std::ffi::c_void,
    },
    #[cfg(windows)]
    D3d {
        _adapter: windows_d3d::Win32::Graphics::Dxgi::IDXGIAdapter1,
        _device: windows_d3d::Win32::Graphics::Direct3D12::ID3D12Device,
        _queue: windows_d3d::Win32::Graphics::Direct3D12::ID3D12CommandQueue,
    },
}

struct Renderer {
    effect: RuntimeEffect,
    gpu: Option<Gpu>,
}

// Skia GPU handles stay on the mutex; preview frames never share a context concurrently.
unsafe impl Send for Renderer {}

static RENDER: Mutex<Option<Renderer>> = Mutex::new(None);

#[cfg(test)]
pub fn backend() -> &'static str {
    with_renderer(|renderer| {
        Ok(if renderer.gpu.is_some() {
            #[cfg(target_os = "macos")]
            {
                "metal"
            }
            #[cfg(windows)]
            {
                "d3d"
            }
            #[cfg(not(any(target_os = "macos", windows)))]
            {
                "gpu"
            }
        } else {
            "cpu"
        })
    })
    .unwrap_or("cpu")
}

pub fn render(
    width: u32,
    height: u32,
    hole_x: f32,
    hole_y: f32,
    hole_w: f32,
    hole_h: f32,
    time: f32,
) -> Result<(Overlay, Vec<u8>), &'static str> {
    if width == 0
        || height == 0
        || width > MAX_SIDE
        || height > MAX_SIDE
        || !hole_x.is_finite()
        || !hole_y.is_finite()
        || !hole_w.is_finite()
        || !hole_h.is_finite()
        || !time.is_finite()
        || hole_w < 1.0
        || hole_h < 1.0
    {
        return Err("invalid");
    }
    with_renderer(|renderer| {
        renderer.draw(Frame {
            width,
            height,
            hole_x,
            hole_y,
            hole_w,
            hole_h,
            time,
        })
    })
}

struct Frame {
    width: u32,
    height: u32,
    hole_x: f32,
    hole_y: f32,
    hole_w: f32,
    hole_h: f32,
    time: f32,
}

pub fn pack(overlay: Overlay, pixels: Vec<u8>) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + pixels.len());
    out.extend_from_slice(&overlay.width.to_le_bytes());
    out.extend_from_slice(&overlay.height.to_le_bytes());
    out.extend(pixels);
    out
}

fn with_renderer<T>(
    f: impl FnOnce(&mut Renderer) -> Result<T, &'static str>,
) -> Result<T, &'static str> {
    let mut slot = RENDER.lock().map_err(|_| "glow")?;
    if slot.is_none() {
        *slot = Some(Renderer::new()?);
    }
    f(slot.as_mut().ok_or("glow")?)
}

impl Renderer {
    fn new() -> Result<Self, &'static str> {
        let effect = RuntimeEffect::make_for_shader(SKSL, None).map_err(|_| "glow")?;
        Ok(Self {
            effect,
            gpu: gpu_context(),
        })
    }

    fn draw(&mut self, frame: Frame) -> Result<(Overlay, Vec<u8>), &'static str> {
        let Frame {
            width,
            height,
            hole_x,
            hole_y,
            hole_w,
            hole_h,
            time,
        } = frame;
        let info = ImageInfo::new(
            (width as i32, height as i32),
            ColorType::RGBA8888,
            AlphaType::Unpremul,
            None,
        );
        let mut surface = if let Some(gpu) = self.gpu.as_mut() {
            skia_safe::gpu::surfaces::render_target(
                &mut gpu.context,
                skia_safe::gpu::Budgeted::Yes,
                &info,
                0,
                skia_safe::gpu::SurfaceOrigin::TopLeft,
                None,
                None,
                None,
            )
            .or_else(|| surfaces::raster(&info, None, None))
        } else {
            surfaces::raster(&info, None, None)
        }
        .ok_or("glow")?;
        let mut builder = RuntimeShaderBuilder::new(self.effect.clone());
        builder
            .set_uniform_float("hole", &[hole_x, hole_y, hole_w, hole_h])
            .map_err(|_| "glow")?;
        builder
            .set_uniform_float("time", &[time])
            .map_err(|_| "glow")?;
        let shader = builder.make_shader(Matrix::i()).ok_or("glow")?;
        let mut paint = Paint::default();
        paint.set_shader(shader);
        surface.canvas().clear(skia_safe::Color::TRANSPARENT);
        surface.canvas().draw_paint(&paint);
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.context
                .flush_submit_and_sync_cpu()
                .map_err(|_| "glow")?;
        }
        let mut pixels = vec![0; (width * height * 4) as usize];
        if !surface.read_pixels(&info, &mut pixels, (width * 4) as usize, (0, 0)) {
            return Err("glow");
        }
        Ok((Overlay { width, height }, pixels))
    }
}

fn gpu_context() -> Option<Gpu> {
    #[cfg(target_os = "macos")]
    {
        metal_context()
    }
    #[cfg(windows)]
    {
        d3d_context()
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        None
    }
}

#[cfg(target_os = "macos")]
fn metal_context() -> Option<Gpu> {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use std::ffi::c_void;

    #[link(name = "Metal", kind = "framework")]
    unsafe extern "C" {
        fn MTLCreateSystemDefaultDevice() -> *mut AnyObject;
    }

    unsafe {
        let device = MTLCreateSystemDefaultDevice();
        if device.is_null() {
            return None;
        }
        let queue: *mut AnyObject = msg_send![device, newCommandQueue];
        if queue.is_null() {
            return None;
        }
        let backend =
            skia_safe::gpu::mtl::BackendContext::new(device as *mut c_void, queue as *mut c_void);
        let context = skia_safe::gpu::direct_contexts::make_metal(&backend, None)?;
        Some(Gpu {
            context,
            keep: Keep::Metal {
                _backend: backend,
                _device: device as *mut c_void,
                _queue: queue as *mut c_void,
            },
        })
    }
}

#[cfg(windows)]
fn d3d_context() -> Option<Gpu> {
    use windows_d3d::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
    use windows_d3d::Win32::Graphics::Direct3D12::{
        D3D12CreateDevice, ID3D12CommandQueue, ID3D12Device, D3D12_COMMAND_LIST_TYPE_DIRECT,
        D3D12_COMMAND_QUEUE_DESC,
    };
    use windows_d3d::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory1};

    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let adapter: IDXGIAdapter1 = factory.EnumAdapters1(0).ok()?;
        let mut device: Option<ID3D12Device> = None;
        D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut device).ok()?;
        let device = device?;
        let queue: ID3D12CommandQueue = device
            .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                ..Default::default()
            })
            .ok()?;
        let backend = skia_safe::gpu::d3d::BackendContext {
            adapter: std::mem::transmute_copy(&adapter),
            device: std::mem::transmute_copy(&device),
            queue: std::mem::transmute_copy(&queue),
            memory_allocator: None,
            protected_context: skia_safe::gpu::Protected::No,
        };
        let context = skia_safe::gpu::direct_contexts::make_d3d(&backend, None)?;
        Some(Gpu {
            context,
            keep: Keep::D3d {
                _adapter: adapter,
                _device: device,
                _queue: queue,
            },
        })
    }
}

pub fn layout(
    view_w: f32,
    view_h: f32,
    pad: f32,
) -> Result<(u32, u32, f32, f32, f32, f32), &'static str> {
    if !view_w.is_finite() || !view_h.is_finite() || !pad.is_finite() {
        return Err("invalid");
    }
    let pad = pad.round().clamp(0.0, MAX_PAD as f32);
    let hole_w = view_w.round().max(1.0);
    let hole_h = view_h.round().max(1.0);
    let width = (hole_w + pad * 2.0) as u32;
    let height = (hole_h + pad * 2.0) as u32;
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err("invalid");
    }
    Ok((width, height, pad, pad, hole_w, hole_h))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(pixels: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * width + x) * 4) as usize;
        [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
    }

    #[test]
    fn shader_compiles_and_hollow_ring_leaves_the_selection_clear() {
        let (overlay, pixels) = render(80, 60, 20.0, 16.0, 40.0, 28.0, 0.0).unwrap();
        assert_eq!((overlay.width, overlay.height), (80, 60));
        assert_eq!(pixel(&pixels, 80, 40, 30), [0, 0, 0, 0]);
        assert_eq!(pixel(&pixels, 80, 22, 18), [0, 0, 0, 0]);
        let edge = pixel(&pixels, 80, 20, 8);
        assert!(edge[3] > 0, "outer glow should be visible");
        let rim = pixel(&pixels, 80, 19, 16);
        assert!(rim[3] > 0, "outline should be visible");
    }

    #[test]
    fn layout_pads_the_selection_without_using_the_frozen_frame() {
        let (w, h, x, y, hw, hh) = layout(40.2, 27.6, 24.0).unwrap();
        assert_eq!((w, h, x, y, hw, hh), (88, 76, 24.0, 24.0, 40.0, 28.0));
        assert!(layout(9000.0, 10.0, 24.0).is_err());
    }

    #[test]
    fn preview_backend_prefers_gpu_when_the_device_is_available() {
        let name = backend();
        #[cfg(target_os = "macos")]
        assert_eq!(name, "metal");
        #[cfg(windows)]
        assert!(name == "d3d" || name == "cpu");
        let (_, pixels) = render(32, 24, 8.0, 6.0, 16.0, 12.0, 1.5).unwrap();
        assert_eq!(pixel(&pixels, 32, 16, 12), [0, 0, 0, 0]);
    }
}
