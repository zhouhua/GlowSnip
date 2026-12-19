use crate::session::Result;
use base64::prelude::*;
use image::{ImageFormat, ImageReader, Limits};
use serde::{Deserialize, Serialize};
use skia_safe::{images, AlphaType, ColorType, Data, Image, ImageInfo};
use std::io::Cursor;

// Editable text belongs to the session or encrypted pin. The glyph layer is
// produced at capture resolution by the host WebView, including font fallback.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Text {
    pub value: String,
    pub bold: bool,
    pub background: Option<u32>,
    pub raster: String,
}

impl Text {
    pub fn valid(&self, points: &[[u32; 2]]) -> bool {
        !self.value.trim().is_empty()
            && self.value.encode_utf16().count() <= 2048
            && self.background.is_none_or(|rgb| rgb <= 0xffffff)
            && self.image(points).is_ok()
    }
    pub fn image(&self, points: &[[u32; 2]]) -> Result<Image> {
        let &[[x, y], [a, b]] = points else {
            return Err("invalid");
        };
        let (w, h) = (a.saturating_sub(x), b.saturating_sub(y));
        if w == 0
            || h == 0
            || w > 8192
            || h > 8192
            || w * h > 4_194_304
            || self.raster.len() > 2_097_152
        {
            return Err("invalid");
        }
        let bytes = BASE64_STANDARD
            .decode(&self.raster)
            .map_err(|_| "invalid")?;
        let mut reader = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Png);
        let mut limits = Limits::default();
        limits.max_image_width = Some(w);
        limits.max_image_height = Some(h);
        limits.max_alloc = Some(32 * 1024 * 1024);
        reader.limits(limits);
        let png = reader.decode().map_err(|_| "invalid")?;
        if png.width() != w || png.height() != h {
            return Err("invalid");
        }
        let pixels = png.into_rgba8();
        let info = ImageInfo::new(
            (w as i32, h as i32),
            ColorType::RGBA8888,
            AlphaType::Unpremul,
            None,
        );
        images::raster_from_data(&info, Data::new_copy(pixels.as_raw()), 4 * w as usize)
            .ok_or("render")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{png, Action, Mark, Region, Session, Tool};
    use image::{Rgba, RgbaImage};

    fn sample() -> Mark {
        let raster = RgbaImage::from_fn(8, 8, |x, y| {
            if x == y {
                Rgba([255, 0, 0, 255])
            } else {
                Rgba([0; 4])
            }
        });
        Mark {
            tool: Tool::Text,
            color: 0xff0000,
            weight: 8,
            breaks: vec![],
            points: vec![[4, 4], [12, 12]],
            fill: None,
            text: Some(Text {
                value: "标注".into(),
                bold: false,
                background: None,
                raster: BASE64_STANDARD.encode(png(&raster).unwrap()),
            }),
        }
    }

    #[test]
    fn text_blends_without_carrying_source_pixels_or_undo_state_into_png() {
        let mut s = Session::new(3, RgbaImage::from_pixel(16, 16, Rgba([240, 250, 255, 255])));
        s.apply(
            0,
            Action::Select(Region {
                x: 2,
                y: 2,
                w: 12,
                h: 12,
            }),
        )
        .unwrap();
        s.apply(1, Action::Draw(sample())).unwrap();
        let mut moved = sample();
        moved.points = vec![[5, 4], [13, 12]];
        moved.text.as_mut().unwrap().value = "新文字".into();
        s.apply(
            2,
            Action::Replace {
                index: 0,
                mark: moved,
            },
        )
        .unwrap();
        s.apply(3, Action::Undo).unwrap();
        assert_eq!(s.edit.marks, vec![sample()]);
        s.apply(4, Action::Redo).unwrap();
        s.apply(
            5,
            Action::Select(Region {
                x: 7,
                y: 6,
                w: 5,
                h: 5,
            }),
        )
        .unwrap();
        let image = s.render(6).unwrap();
        for (x, y, p) in image.enumerate_pixels() {
            assert_eq!(
                p.0,
                if x == y {
                    [255, 0, 0, 255]
                } else {
                    [240, 250, 255, 255]
                }
            );
        }
        let bytes = png(&image).unwrap();
        for value in ["标注", "新文字"] {
            assert!(!bytes.windows(value.len()).any(|s| s == value.as_bytes()));
        }
    }

    #[test]
    fn rejects_invalid_text_pixels_sizes_and_payloads_before_committing() {
        let mut s = Session::new(4, RgbaImage::new(16, 16));
        s.apply(
            0,
            Action::Select(Region {
                x: 0,
                y: 0,
                w: 16,
                h: 16,
            }),
        )
        .unwrap();
        let mut wrong_size = sample();
        wrong_size.points[1] = [11, 12];
        let mut corrupt = sample();
        corrupt.text.as_mut().unwrap().raster = "AAAA".into();
        let mut long = sample();
        long.text.as_mut().unwrap().value = "🙂".repeat(1025);
        let mut wrong_tool = sample();
        wrong_tool.tool = Tool::Box;
        for mark in [
            wrong_size,
            corrupt,
            long,
            wrong_tool,
            Mark {
                text: None,
                ..sample()
            },
        ] {
            assert_eq!(s.apply(1, Action::Draw(mark)).unwrap_err(), "invalid");
        }
        assert!(s.edit.marks.is_empty());
        assert_eq!(s.edit.revision, 1);
    }
}
