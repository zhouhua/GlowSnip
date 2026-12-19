use crate::session::Result;
use image::RgbaImage;
use skia_safe::{surfaces, AlphaType, Color, ColorType, Font, FontMgr, FontStyle, ImageInfo, Paint};

pub fn overlay(image: &RgbaImage, text: &str) -> Result<RgbaImage> {
    let text = text.trim();
    if text.is_empty() {
        return Err("empty");
    }
    if text.chars().count() > 100_000 {
        return Err("translate");
    }
    let mut out = image.clone();
    let width = out.width();
    let height = out.height();
    let info = ImageInfo::new(
        (width as i32, height as i32),
        ColorType::RGBA8888,
        AlphaType::Unpremul,
        None,
    );
    let mut surface = surfaces::wrap_pixels(&info, out.as_mut(), None, None).ok_or("render")?;
    let canvas = surface.canvas();
    let mut fill = Paint::default();
    fill.set_color(Color::from_argb(242, 255, 255, 255));
    canvas.draw_paint(&fill);
    let mgr = FontMgr::new();
    let face = mgr
        .match_family_style("PingFang SC", FontStyle::normal())
        .or_else(|| mgr.match_family_style("Microsoft YaHei", FontStyle::normal()))
        .or_else(|| mgr.legacy_make_typeface(None, FontStyle::normal()))
        .ok_or("render")?;
    let size = (width.min(height) as f32 / 18.).clamp(12., 28.);
    let font = Font::from_typeface(face, size);
    let mut ink = Paint::default();
    ink.set_anti_alias(true);
    ink.set_color(Color::from_rgb(17, 17, 17));
    let max_width = (width as f32 - 16.).max(8.);
    let mut y = 8. + size;
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for ch in paragraph.chars() {
            let mut next = line.clone();
            next.push(ch);
            let (line_width, _) = font.measure_str(&next, None);
            if line_width > max_width && !line.is_empty() {
                canvas.draw_str(&line, (8., y), &font, &ink);
                y += size * 1.35;
                line.clear();
                if y > height as f32 {
                    drop(surface);
                    return Ok(out);
                }
            }
            line.push(ch);
        }
        canvas.draw_str(&line, (8., y), &font, &ink);
        y += size * 1.35;
        if y > height as f32 + size {
            break;
        }
    }
    drop(surface);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn translated_bitmap_covers_the_source_and_keeps_size() {
        let source = RgbaImage::from_pixel(80, 48, Rgba([12, 34, 56, 255]));
        let out = overlay(&source, "Hello").unwrap();
        assert_eq!(out.dimensions(), (80, 48));
        assert_ne!(out.get_pixel(0, 0), source.get_pixel(0, 0));
        assert_eq!(overlay(&source, "   "), Err("empty"));
    }
}
