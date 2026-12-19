use crate::session::{png, Result};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::webp::WebPEncoder;
use image::{imageops::FilterType, ExtendedColorType, RgbaImage};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

#[derive(serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    #[default]
    Png,
    Jpeg,
    Webp,
    Pdf,
}
impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Pdf => "pdf",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::Webp => "WebP",
            Self::Pdf => "PDF",
        }
    }
}

fn one() -> f64 {
    1.0
}
fn quality_default() -> u8 {
    90
}

#[derive(serde::Deserialize, Clone, Copy, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Output {
    #[serde(default)]
    pub format: Format,
    #[serde(default)]
    pub scale: u16,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default = "quality_default")]
    pub quality: u8,
    #[serde(default = "one")]
    pub pixel_scale: f64,
}
impl Default for Output {
    fn default() -> Self {
        Self {
            format: Format::Png,
            scale: 0,
            width: 0,
            height: 0,
            quality: 90,
            pixel_scale: 1.0,
        }
    }
}

// Percentages are of the logical size. Never enlarge past the captured pixels.
pub fn dimensions(width: u32, height: u32, output: Output) -> Result<(u32, u32)> {
    if width == 0 || height == 0 {
        return Err("output");
    }
    if output.width > 0 || output.height > 0 {
        if output.width == 0 || output.height == 0 || output.width > width || output.height > height
        {
            return Err("output");
        }
        return Ok((output.width, output.height));
    }
    if output.scale == 0 {
        return Ok((width, height));
    }
    if !matches!(output.scale, 100 | 125 | 150 | 175 | 200) {
        return Err("output");
    }
    let pixel_scale = if output.pixel_scale == 0.0 {
        1.0
    } else if output.pixel_scale.is_finite() && (1.0..=8.0).contains(&output.pixel_scale) {
        output.pixel_scale
    } else {
        return Err("output");
    };
    let factor = (f64::from(output.scale) / 100.0 / pixel_scale).min(1.0);
    Ok((
        ((f64::from(width) * factor).round() as u32).clamp(1, width),
        ((f64::from(height) * factor).round() as u32).clamp(1, height),
    ))
}

fn quality(output: Output) -> Result<u8> {
    match output.quality {
        60 | 80 | 90 => Ok(output.quality),
        _ => Err("output"),
    }
}

pub fn scaled(image: &RgbaImage, output: Output) -> Result<RgbaImage> {
    let (width, height) = dimensions(image.width(), image.height(), output)?;
    if width == image.width() && height == image.height() {
        return Ok(image.clone());
    }
    Ok(image::imageops::resize(
        image,
        width,
        height,
        FilterType::Lanczos3,
    ))
}

fn on_white(image: &RgbaImage) -> Vec<u8> {
    let mut rgb = Vec::with_capacity((image.width() * image.height() * 3) as usize);
    for pixel in image.pixels() {
        let alpha = u32::from(pixel[3]);
        for channel in 0..3 {
            let value = u32::from(pixel[channel]) * alpha + 255 * (255 - alpha);
            rgb.push(((value + 127) / 255) as u8);
        }
    }
    rgb
}

fn jpeg(image: &RgbaImage, quality: u8) -> Result<Vec<u8>> {
    let rgb = on_white(image);
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, quality)
        .encode(&rgb, image.width(), image.height(), ExtendedColorType::Rgb8)
        .map_err(|_| "output")?;
    Ok(bytes)
}

fn pdf(jpeg: &[u8], width: u32, height: u32) -> Vec<u8> {
    let content = format!("q\n{width} 0 0 {height} 0 0 cm\n/Im Do\nQ\n");
    let mut objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] /Contents 4 0 R /Resources << /XObject << /Im 5 0 R >> >> >>").into_bytes(),
    ];
    let mut stream = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
    stream.extend(content.as_bytes());
    stream.extend(b"endstream");
    objects.push(stream);
    let mut image = format!("<< /Type /XObject /Subtype /Image /Width {width} /Height {height} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n", jpeg.len()).into_bytes();
    image.extend(jpeg);
    image.extend(b"\nendstream");
    objects.push(image);
    let mut body = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(body.len());
        body.extend(format!("{} 0 obj\n", index + 1).as_bytes());
        body.extend(object);
        body.extend(b"\nendobj\n");
    }
    let xref = body.len();
    body.extend(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    body.extend(b"0000000000 65535 f \n");
    for offset in offsets {
        body.extend(format!("{offset:010} 00000 n \n").as_bytes());
    }
    body.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF",
            objects.len() + 1
        )
        .as_bytes(),
    );
    body
}

pub fn encode(image: &RgbaImage, output: Output) -> Result<Vec<u8>> {
    let image = scaled(image, output)?;
    match output.format {
        Format::Png => png(&image),
        Format::Jpeg => jpeg(&image, quality(output)?),
        Format::Webp => {
            let mut bytes = Vec::new();
            WebPEncoder::new_lossless(&mut bytes)
                .encode(
                    image.as_raw(),
                    image.width(),
                    image.height(),
                    ExtendedColorType::Rgba8,
                )
                .map_err(|_| "output")?;
            Ok(bytes)
        }
        Format::Pdf => {
            let encoded = jpeg(&image, quality(output)?)?;
            Ok(pdf(&encoded, image.width(), image.height()))
        }
    }
}

fn directory_file(app: &AppHandle) -> Option<PathBuf> {
    Some(app.path().app_data_dir().ok()?.join("output-dir"))
}

pub fn remembered(app: &AppHandle) -> Option<PathBuf> {
    let text = std::fs::read_to_string(directory_file(app)?).ok()?;
    let dir = PathBuf::from(text.trim());
    dir.is_dir().then_some(dir)
}

pub fn remember(app: &AppHandle, file: &Path) {
    let Some(dir) = file.parent().filter(|dir| dir.is_dir()) else {
        return;
    };
    let Some(path) = directory_file(app) else {
        return;
    };
    if let Some(root) = path.parent() {
        let _ = std::fs::create_dir_all(root);
    }
    let _ = std::fs::write(path, dir.to_string_lossy().as_bytes());
}

pub async fn choose_path(
    window: &tauri::WebviewWindow,
    format: Format,
) -> Result<std::path::PathBuf> {
    let extension = format.extension();
    let mut dialog = rfd::AsyncFileDialog::new()
        .set_parent(window)
        .set_file_name(format!("GlowSnip.{extension}"))
        .add_filter(format.label(), &[extension]);
    if let Some(dir) = remembered(window.app_handle()) {
        dialog = dialog.set_directory(dir);
    }
    dialog
        .save_file()
        .await
        .map(|file| file.path().to_path_buf())
        .ok_or("dismissed")
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    fn solid(width: u32, height: u32, pixel: [u8; 4]) -> RgbaImage {
        RgbaImage::from_pixel(width, height, Rgba(pixel))
    }
    fn request(scale: u16, pixel_scale: f64) -> Output {
        Output {
            scale,
            pixel_scale,
            ..Output::default()
        }
    }

    #[test]
    fn logical_percent_never_upsamples_the_captured_pixels() {
        assert_eq!(
            dimensions(1600, 1200, request(150, 2.0)).unwrap(),
            (1200, 900)
        );
        assert_eq!(
            dimensions(1600, 1200, request(200, 2.0)).unwrap(),
            (1600, 1200)
        );
        assert_eq!(dimensions(800, 600, request(150, 1.0)).unwrap(), (800, 600));
        assert_eq!(dimensions(8, 8, request(0, 2.0)).unwrap(), (8, 8));
        let mut custom = request(150, 2.0);
        custom.width = 3;
        custom.height = 5;
        assert_eq!(dimensions(8, 8, custom).unwrap(), (3, 5));
        custom.width = 9;
        assert_eq!(dimensions(8, 8, custom), Err("output"));
        assert_eq!(dimensions(8, 8, request(110, 2.0)), Err("output"));
        assert_eq!(dimensions(8, 8, request(100, 0.0)).unwrap(), (8, 8));
    }

    #[test]
    fn file_bytes_follow_the_flattened_image_and_keep_png_identity() {
        let mut image = solid(6, 4, [0, 0, 0, 0]);
        image.put_pixel(1, 1, Rgba([255, 0, 0, 255]));
        let original = Output::default();
        assert_eq!(encode(&image, original).unwrap(), png(&image).unwrap());
        let webp = Output {
            format: Format::Webp,
            ..Output::default()
        };
        let decoded = image::load_from_memory(&encode(&image, webp).unwrap())
            .unwrap()
            .into_rgba8();
        assert_eq!(decoded, image);
        let mut jpeg_out = Output {
            format: Format::Jpeg,
            ..Output::default()
        };
        let covered = solid(1, 1, [10, 20, 30, 128]);
        assert_eq!(on_white(&covered), vec![132, 137, 142]);
        let jpeg = encode(&solid(4, 4, [10, 20, 30, 128]), jpeg_out).unwrap();
        let flat = image::load_from_memory(&jpeg).unwrap().into_rgb8();
        assert!(flat.pixels().all(|pixel| {
            pixel[0].abs_diff(132) <= 2
                && pixel[1].abs_diff(137) <= 2
                && pixel[2].abs_diff(142) <= 2
        }));
        jpeg_out.format = Format::Pdf;
        jpeg_out.quality = 60;
        let pdf = encode(&solid(4, 4, [255, 0, 0, 255]), jpeg_out).unwrap();
        assert!(pdf.starts_with(b"%PDF-1.4\n"));
        assert!(pdf.windows(2).any(|pair| pair == [0xff, 0xd8]));
        assert!(pdf.ends_with(b"%%EOF"));
        let mut small = Output {
            scale: 100,
            pixel_scale: 2.0,
            ..Output::default()
        };
        let scaled = encode(&solid(8, 4, [0, 255, 0, 255]), small).unwrap();
        let png = image::load_from_memory(&scaled).unwrap().into_rgba8();
        assert_eq!(png.dimensions(), (4, 2));
        assert!(png.pixels().all(|pixel| pixel.0 == [0, 255, 0, 255]));
        small.quality = 40;
        small.format = Format::Jpeg;
        assert_eq!(encode(&image, small), Err("output"));
    }
}
