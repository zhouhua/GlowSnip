use crate::session::Result;
use image::RgbaImage;
use serde::Serialize;

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Code {
    pub kind: String,
    pub text: String,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

fn luma(image: &RgbaImage) -> Vec<u8> {
    image
        .pixels()
        .map(|pixel| {
            let alpha = u32::from(pixel[3]);
            let mut rgb = [0u8; 3];
            for (channel, out) in rgb.iter_mut().enumerate() {
                let value = u32::from(pixel[channel]) * alpha + 255 * (255 - alpha);
                *out = ((value + 127) / 255) as u8;
            }
            ((u32::from(rgb[0]) * 77 + u32::from(rgb[1]) * 150 + u32::from(rgb[2]) * 29) >> 8) as u8
        })
        .collect()
}

fn kind_of(format: &rxing::BarcodeFormat) -> &'static str {
    match format {
        rxing::BarcodeFormat::QR_CODE
        | rxing::BarcodeFormat::DATA_MATRIX
        | rxing::BarcodeFormat::AZTEC
        | rxing::BarcodeFormat::PDF_417
        | rxing::BarcodeFormat::MAXICODE => "qr",
        _ => "barcode",
    }
}

fn bounds(points: &[rxing::Point], width: u32, height: u32) -> (u32, u32, u32, u32) {
    if points.is_empty() {
        return (0, 0, width.max(1), height.max(1));
    }
    let mut left = f32::MAX;
    let mut top = f32::MAX;
    let mut right = 0f32;
    let mut bottom = 0f32;
    for point in points {
        left = left.min(point.x);
        top = top.min(point.y);
        right = right.max(point.x);
        bottom = bottom.max(point.y);
    }
    let x = left.max(0.).floor() as u32;
    let y = top.max(0.).floor() as u32;
    let w = (right - left).ceil().max(1.) as u32;
    let h = (bottom - top).ceil().max(1.) as u32;
    (
        x.min(width.saturating_sub(1)),
        y.min(height.saturating_sub(1)),
        w.min(width.saturating_sub(x).max(1)),
        h.min(height.saturating_sub(y).max(1)),
    )
}

pub fn scan(image: &RgbaImage) -> Result<Vec<Code>> {
    if image.width() == 0 || image.height() == 0 {
        return Err("empty");
    }
    if image.width() > 8192 || image.height() > 8192 {
        return Err("ocr");
    }
    let found = rxing::helpers::detect_multiple_in_luma(luma(image), image.width(), image.height())
        .unwrap_or_default();
    let mut codes = Vec::new();
    for item in found {
        let text = item.getText().trim();
        if text.is_empty() || text.chars().count() > 4096 {
            continue;
        }
        let (x, y, w, h) = bounds(item.getPoints(), image.width(), image.height());
        codes.push(Code {
            kind: kind_of(item.getBarcodeFormat()).into(),
            text: text.to_string(),
            x,
            y,
            w,
            h,
        });
        if codes.len() == 20 {
            break;
        }
    }
    Ok(codes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};
    use rxing::{BarcodeFormat, MultiFormatWriter, Writer};

    fn paint(contents: &str, format: BarcodeFormat, width: i32, height: i32) -> RgbaImage {
        let bits = MultiFormatWriter
            .encode(contents, &format, width, height)
            .unwrap();
        RgbaImage::from_fn(bits.width(), bits.height(), |x, y| {
            if bits.get(x, y) {
                Rgba([0, 0, 0, 255])
            } else {
                Rgba([255, 255, 255, 255])
            }
        })
    }

    #[test]
    fn reads_a_qr_payload_and_keeps_the_box_inside_the_image() {
        let image = paint("https://glow.example/pin", BarcodeFormat::QR_CODE, 160, 160);
        let codes = scan(&image).unwrap();
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].kind, "qr");
        assert_eq!(codes[0].text, "https://glow.example/pin");
        assert!(codes[0].w > 8 && codes[0].h > 8);
        assert!(codes[0].x + codes[0].w <= image.width());
        assert!(codes[0].y + codes[0].h <= image.height());
    }

    #[test]
    fn reads_a_code128_barcode() {
        let image = paint("GLOW1234", BarcodeFormat::CODE_128, 240, 80);
        let codes = scan(&image).unwrap();
        assert_eq!(codes[0].kind, "barcode");
        assert_eq!(codes[0].text, "GLOW1234");
    }

    #[test]
    fn blank_image_returns_no_codes() {
        let image = RgbaImage::from_pixel(32, 32, Rgba([240, 240, 240, 255]));
        assert!(scan(&image).unwrap().is_empty());
    }
}
