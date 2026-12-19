use crate::session::Result;
use image::RgbaImage;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Word {
    pub text: String,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    #[serde(default)]
    pub words: Vec<Word>,
}

fn opaque(image: &RgbaImage) -> Vec<u8> {
    let mut raw = Vec::with_capacity(image.as_raw().len());
    for pixel in image.pixels() {
        let alpha = u32::from(pixel[3]);
        for channel in 0..3 {
            let value = u32::from(pixel[channel]) * alpha + 255 * (255 - alpha);
            raw.push(((value + 127) / 255) as u8);
        }
        raw.push(255);
    }
    raw
}

pub fn recognize(image: &RgbaImage) -> Result<Vec<Line>> {
    if image.width() == 0 || image.height() == 0 {
        return Err("empty");
    }
    if image.width() > 8192 || image.height() > 8192 {
        return Err("ocr");
    }
    #[cfg(target_os = "macos")]
    {
        recognize_mac(&opaque(image), image.width(), image.height())
    }
    #[cfg(windows)]
    {
        recognize_windows(image)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = opaque(image);
        Err("ocr")
    }
}

#[cfg(target_os = "macos")]
fn recognize_mac(pixels: &[u8], width: u32, height: u32) -> Result<Vec<Line>> {
    use std::ffi::{c_char, c_void, CStr};
    extern "C" {
        fn gs_recognize(pixels: *const u8, width: u32, height: u32) -> *mut c_char;
        fn free(ptr: *mut c_void);
    }
    let ptr = unsafe { gs_recognize(pixels.as_ptr(), width, height) };
    if ptr.is_null() {
        return Err("ocr");
    }
    let json = unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .map_err(|_| "ocr")?
        .to_string();
    unsafe { free(ptr.cast()) };
    serde_json::from_str(&json).map_err(|_| "ocr")
}

#[cfg(windows)]
fn recognize_windows(image: &RgbaImage) -> Result<Vec<Line>> {
    use windows::Graphics::Imaging::BitmapDecoder;
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};

    let flat = RgbaImage::from_raw(image.width(), image.height(), opaque(image)).ok_or("ocr")?;
    let png = crate::session::png(&flat)?;
    let stream = InMemoryRandomAccessStream::new().map_err(|_| "ocr")?;
    let writer = DataWriter::CreateDataWriter(&stream).map_err(|_| "ocr")?;
    writer.WriteBytes(&png).map_err(|_| "ocr")?;
    writer
        .StoreAsync()
        .map_err(|_| "ocr")?
        .get()
        .map_err(|_| "ocr")?;
    writer.DetachStream().map_err(|_| "ocr")?;
    stream.Seek(0).map_err(|_| "ocr")?;
    let decoder = BitmapDecoder::CreateAsync(&stream)
        .map_err(|_| "ocr")?
        .get()
        .map_err(|_| "ocr")?;
    let bitmap = decoder
        .GetSoftwareBitmapAsync()
        .map_err(|_| "ocr")?
        .get()
        .map_err(|_| "ocr")?;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| "ocr")?;
    let result = engine
        .RecognizeAsync(&bitmap)
        .map_err(|_| "ocr")?
        .get()
        .map_err(|_| "ocr")?;
    let mut lines = Vec::new();
    for line in result.Lines().map_err(|_| "ocr")? {
        let text = line.Text().map_err(|_| "ocr")?.to_string();
        if text.is_empty() {
            continue;
        }
        let mut left = f32::MAX;
        let mut top = f32::MAX;
        let mut right = 0f32;
        let mut bottom = 0f32;
        for word in line.Words().map_err(|_| "ocr")? {
            let rect = word.BoundingRect().map_err(|_| "ocr")?;
            left = left.min(rect.X);
            top = top.min(rect.Y);
            right = right.max(rect.X + rect.Width);
            bottom = bottom.max(rect.Y + rect.Height);
        }
        if left == f32::MAX {
            continue;
        }
        let mut words = Vec::new();
        for word in line.Words().map_err(|_| "ocr")? {
            let text = word.Text().map_err(|_| "ocr")?.to_string();
            if text.is_empty() {
                continue;
            }
            let rect = word.BoundingRect().map_err(|_| "ocr")?;
            words.push(Word {
                text,
                x: rect.X.max(0.) as u32,
                y: rect.Y.max(0.) as u32,
                w: rect.Width.max(1.) as u32,
                h: rect.Height.max(1.) as u32,
            });
        }
        lines.push(Line {
            text,
            x: left.max(0.) as u32,
            y: top.max(0.) as u32,
            w: (right - left).max(1.) as u32,
            h: (bottom - top).max(1.) as u32,
            words,
        });
        if lines.len() == 200 {
            break;
        }
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_json_roundtrip_keeps_text_and_boxes() {
        let lines = vec![Line {
            text: "Glow 12".into(),
            x: 4,
            y: 6,
            w: 40,
            h: 12,
            words: vec![Word {
                text: "Glow".into(),
                x: 4,
                y: 6,
                w: 22,
                h: 12,
            }],
        }];
        let parsed: Vec<Line> =
            serde_json::from_str(&serde_json::to_string(&lines).unwrap()).unwrap();
        assert_eq!(parsed, lines);
        let old: Vec<Line> =
            serde_json::from_str(r#"[{"text":"Glow 12","x":4,"y":6,"w":40,"h":12}]"#).unwrap();
        assert!(old[0].words.is_empty());
    }

    #[test]
    fn opaque_pixels_composite_straight_alpha_onto_white() {
        let image = RgbaImage::from_pixel(1, 1, image::Rgba([10, 20, 30, 128]));
        assert_eq!(opaque(&image), vec![132, 137, 142, 255]);
    }
}
