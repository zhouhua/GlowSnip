use crate::session::{Mark, Region, Result, Tool};
use image::{Rgba, RgbaImage};
use skia_safe::{
    paint, Canvas, Color, Font, FontMgr, FontStyle, Paint, PaintStyle, PathBuilder, Rect, Typeface,
};

impl Tool {
    pub fn can_change_to(self, next: Self) -> bool {
        use Tool::*;
        self == next
            || (self.is_mask() && next.is_mask())
            || matches!(
                (self, next),
                (Line | Arrow, Line | Arrow)
                    | (Highlighter | Pen, Highlighter | Pen)
                    | (Number | SquareNumber, Number | SquareNumber)
            )
    }
}

// Composite the whole gesture once, so repeated samples and self-crossings
// don't accumulate extra opacity. Each re-entry starts a separate contour.
pub fn highlighter(canvas: &Canvas, mark: &Mark, paint: &mut Paint) {
    let mut path = PathBuilder::new();
    let mut gaps = mark.breaks.iter().copied().peekable();
    for (index, &[x, y]) in mark.points.iter().enumerate() {
        let point = (x as f32, y as f32);
        if index == 0 || gaps.next_if_eq(&index).is_some() {
            path.move_to(point);
        } else {
            path.line_to(point);
        }
    }
    paint.set_alpha(102).set_stroke_join(paint::Join::Round);
    canvas.draw_path(&path.detach(), paint);
}

pub const LOUPE_BORDER: u32 = 2;

// Nearest-neighbor zoom around the lens center. `base` is the flattened crop,
// so a loupe cannot reconstruct pixels removed by a cover, mosaic, or blur.
pub fn loupe(out: &mut RgbaImage, base: &RgbaImage, crop: Region, mark: &Mark) {
    let [x, y] = mark.points[0];
    let [a, b] = mark.points[1];
    let (x0, x1) = (x.min(a), x.max(a));
    let (y0, y1) = (y.min(b), y.max(b));
    let mag = mark.weight;
    let left = x0.max(crop.x);
    let top = y0.max(crop.y);
    let right = x1.min(crop.x + crop.w);
    let bottom = y1.min(crop.y + crop.h);
    let [_, red, green, blue] = mark.color.to_be_bytes();
    let border = [red, green, blue, 255];
    let thin = x1 - x0 <= LOUPE_BORDER * 2 || y1 - y0 <= LOUPE_BORDER * 2;
    for fy in top..bottom {
        for fx in left..right {
            let edge = thin
                || fx < x0 + LOUPE_BORDER
                || fy < y0 + LOUPE_BORDER
                || fx >= x1 - LOUPE_BORDER
                || fy >= y1 - LOUPE_BORDER;
            let pixel = if edge {
                border
            } else {
                let sx = ((x0 + x1) * (mag - 1) + 2 * fx + 1) / (2 * mag);
                let sy = ((y0 + y1) * (mag - 1) + 2 * fy + 1) / (2 * mag);
                let lx = sx.clamp(crop.x, crop.x + crop.w - 1) - crop.x;
                let ly = sy.clamp(crop.y, crop.y + crop.h - 1) - crop.y;
                base.get_pixel(lx, ly).0
            };
            out.put_pixel(fx - crop.x, fy - crop.y, Rgba(pixel));
        }
    }
}

// Recompute labels in document order. Cropping never renumbers a hidden step.
#[derive(Default)]
pub struct Numbers {
    count: usize,
    face: Option<Typeface>,
}
impl Numbers {
    pub fn draw(
        &mut self,
        canvas: &Canvas,
        rect: Rect,
        mark: &Mark,
        paint: &mut Paint,
    ) -> Result<()> {
        self.count += 1;
        let size = rect.width();
        let (x, y) = (rect.left + size / 2., rect.top + size / 2.);
        paint.set_style(PaintStyle::Fill);
        if mark.tool == Tool::SquareNumber {
            canvas.draw_round_rect(rect, size * 0.2, size * 0.2, paint);
        } else {
            canvas.draw_circle((x, y), size / 2., paint);
        }
        let [_, r, g, b] = mark.color.to_be_bytes();
        let light = 299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b) > 155000;
        paint.set_color(if light {
            Color::from_rgb(26, 29, 44)
        } else {
            Color::WHITE
        });
        if self.face.is_none() {
            let mgr = FontMgr::new();
            self.face = mgr
                .match_family_style("Arial", FontStyle::bold())
                .or_else(|| mgr.legacy_make_typeface(None, FontStyle::bold()));
        }
        let factor = match self.count {
            1..=9 => 0.62,
            10..=99 => 0.54,
            _ => 0.39,
        };
        let font = Font::from_typeface(self.face.clone().ok_or("render")?, size * factor);
        let label = self.count.to_string();
        let (_, ink) = font.measure_str(&label, None);
        canvas.draw_str(
            &label,
            (
                x - (ink.left + ink.right) / 2.,
                y - (ink.top + ink.bottom) / 2.,
            ),
            &font,
            paint,
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{Action, Region, Session};
    use image::{Rgba, RgbaImage};

    fn paper() -> Session {
        let mut s = Session::new(1, RgbaImage::from_pixel(180, 140, Rgba([255; 4])));
        s.apply(
            0,
            Action::Select(Region {
                x: 10,
                y: 10,
                w: 160,
                h: 120,
            }),
        )
        .unwrap();
        s
    }
    fn mark(tool: Tool, weight: u32, points: Vec<[u32; 2]>) -> Mark {
        Mark {
            tool,
            weight,
            points,
            color: 0xff0000,
            breaks: vec![],
            text: None,
            fill: None,
        }
    }

    #[test]
    fn closed_shapes_fill_the_interior_and_keep_the_stroke() {
        let mut s = paper();
        let mut rect = mark(Tool::Box, 8, vec![[40, 40], [100, 100]]);
        rect.color = 0xff0000;
        rect.fill = Some(0x0000ff);
        s.apply(1, Action::Draw(rect)).unwrap();
        let out = s.render(2).unwrap();
        assert_eq!(out.get_pixel(60, 60).0, [0, 0, 255, 255]);
        assert_eq!(out.get_pixel(60, 30).0, [255, 0, 0, 255]);
        let mut oval = mark(Tool::Ellipse, 8, vec![[110, 50], [150, 90]]);
        oval.fill = Some(0x00ff00);
        s.apply(2, Action::Draw(oval)).unwrap();
        let both = s.render(3).unwrap();
        assert_eq!(both.get_pixel(120, 60).0, [0, 255, 0, 255]);
        assert_eq!(both.get_pixel(120, 40).0, [255, 0, 0, 255]);
        assert_eq!(both.get_pixel(98, 38).0, [255, 255, 255, 255]);
        let mut line = mark(Tool::Line, 4, vec![[20, 20], [80, 20]]);
        line.fill = Some(0x0000ff);
        assert_eq!(s.apply(3, Action::Draw(line)).unwrap_err(), "invalid");
        let old = r#"{"tool":"box","color":255,"weight":2,"points":[[12,12],[40,40]]}"#;
        let decoded: Mark = serde_json::from_str(old).unwrap();
        assert_eq!(decoded.fill, None);
    }

    #[test]
    fn highlighter_is_uniform_on_retrace_and_has_no_bridge_after_reentry() {
        let mut s = paper();
        let mut m = mark(
            Tool::Highlighter,
            12,
            vec![[20, 40], [20, 40], [100, 40], [60, 40], [60, 80], [140, 80]],
        );
        m.breaks = vec![4];
        s.apply(1, Action::Draw(m)).unwrap();
        let out = s.render(2).unwrap();
        assert_eq!(out.get_pixel(30, 30).0, [255, 153, 153, 255]);
        assert_eq!(out.get_pixel(67, 30), out.get_pixel(30, 30));
        assert_eq!(out.get_pixel(50, 50).0, [255; 4]);
        assert_eq!(out.get_pixel(86, 70), out.get_pixel(30, 30));
        s.apply(2, Action::Undo).unwrap();
        assert!(s.render(3).unwrap().pixels().all(|p| p.0 == [255; 4]));
    }

    #[test]
    fn straight_line_supports_axis_aligned_geometry_and_conversion_without_moving_endpoints() {
        let mut s = paper();
        let mut m = mark(Tool::Line, 6, vec![[80, 30], [80, 90]]);
        s.apply(1, Action::Draw(m.clone())).unwrap();
        let line = s.render(2).unwrap();
        assert_eq!(line.get_pixel(70, 40).0, [255, 0, 0, 255]);
        assert_eq!(line.get_pixel(77, 67).0, [255; 4]);
        m.tool = Tool::Arrow;
        s.apply(2, Action::Replace { index: 0, mark: m }).unwrap();
        assert_eq!(s.render(3).unwrap().get_pixel(77, 67).0, [255, 0, 0, 255]);
        s.apply(3, Action::Undo).unwrap();
        assert_eq!(s.render(4).unwrap(), line);
    }

    #[test]
    fn region_highlight_is_translucent_clipped_and_has_exact_edges() {
        let mut s = paper();
        for invalid in [0, 1, 36, 100, 255] {
            assert_eq!(
                s.apply(
                    1,
                    Action::Draw(mark(Tool::Highlight, invalid, vec![[30, 45], [0, 0]]))
                )
                .unwrap_err(),
                "invalid"
            );
        }
        s.apply(
            1,
            Action::Draw(mark(Tool::Highlight, 20, vec![[30, 45], [0, 0]])),
        )
        .unwrap();
        let out = s.render(2).unwrap();
        for (x, y, pixel) in out.enumerate_pixels() {
            let expected = if x < 20 && y < 35 {
                [255, 204, 204, 255]
            } else {
                [255; 4]
            };
            assert_eq!(pixel.0, expected)
        }
    }

    #[test]
    fn numbers_follow_creation_order_through_crop_delete_and_undo() {
        let mut s = paper();
        let first = mark(Tool::Number, 40, vec![[20, 20], [60, 60]]);
        let second = mark(Tool::SquareNumber, 40, vec![[90, 20], [130, 60]]);
        s.apply(1, Action::Draw(first)).unwrap();
        s.apply(2, Action::Draw(second.clone())).unwrap();
        let two = s.render(3).unwrap();
        let crop = Region {
            x: 90,
            y: 20,
            w: 40,
            h: 40,
        };
        s.apply(3, Action::Select(crop)).unwrap();
        let label_two = s.render(4).unwrap();
        assert_eq!(
            label_two,
            image::imageops::crop_imm(&two, 80, 10, 40, 40).to_image()
        );
        s.apply(4, Action::Delete(0)).unwrap();
        let label_one = s.render(5).unwrap();
        assert_ne!(label_two, label_one);
        let mut reference = paper();
        reference.apply(1, Action::Draw(second)).unwrap();
        reference.apply(2, Action::Select(crop)).unwrap();
        assert_eq!(label_one, reference.render(3).unwrap());
        s.apply(5, Action::Undo).unwrap();
        assert_eq!(s.render(6).unwrap(), label_two);
        let bad = mark(Tool::Number, 32, vec![[20, 20], [52, 53]]);
        assert_eq!(s.apply(6, Action::Draw(bad)).unwrap_err(), "invalid");
    }

    #[test]
    fn loupe_magnifies_flattened_pixels_and_hides_covered_samples() {
        let mut image = RgbaImage::from_pixel(24, 24, Rgba([255; 4]));
        image.put_pixel(11, 11, Rgba([0, 0, 255, 255]));
        image.put_pixel(9, 11, Rgba([255, 0, 0, 255]));
        let mut s = Session::new(1, image);
        s.apply(
            0,
            Action::Select(Region {
                x: 0,
                y: 0,
                w: 24,
                h: 24,
            }),
        )
        .unwrap();
        let mut lens = mark(Tool::Loupe, 2, vec![[4, 4], [20, 20]]);
        lens.color = 0xff00ff;
        s.apply(1, Action::Draw(lens)).unwrap();
        let open = s.render(2).unwrap();
        assert_eq!(open.get_pixel(10, 10).0, [0, 0, 255, 255]);
        assert_eq!(open.get_pixel(6, 10).0, [255, 0, 0, 255]);
        assert_eq!(open.get_pixel(4, 10).0, [255, 0, 255, 255]);
        assert_eq!(open.get_pixel(3, 10).0, [255; 4]);
        let mut cover = mark(Tool::Cover, 2, vec![[9, 11], [10, 12]]);
        cover.color = 0x112233;
        s.apply(2, Action::Draw(cover)).unwrap();
        let hidden = s.render(3).unwrap();
        assert_eq!(hidden.get_pixel(6, 10).0, [0x11, 0x22, 0x33, 255]);
        assert!(hidden.pixels().all(|p| p.0 != [255, 0, 0, 255]));
        s.apply(3, Action::Undo).unwrap();
        assert_eq!(s.render(4).unwrap(), open);
        for weight in [0, 1, 5, 8] {
            assert_eq!(
                s.apply(
                    4,
                    Action::Draw(mark(Tool::Loupe, weight, vec![[4, 4], [12, 12]]))
                )
                .unwrap_err(),
                "invalid"
            );
        }
    }

    #[test]
    fn loupe_clamps_to_the_crop_instead_of_reading_outside_it() {
        let mut image = RgbaImage::from_pixel(32, 32, Rgba([255; 4]));
        image.put_pixel(10, 12, Rgba([255, 0, 0, 255]));
        image.put_pixel(12, 12, Rgba([0, 255, 0, 255]));
        let mut s = Session::new(1, image);
        s.apply(
            0,
            Action::Select(Region {
                x: 12,
                y: 12,
                w: 12,
                h: 12,
            }),
        )
        .unwrap();
        let mut lens = mark(Tool::Loupe, 2, vec![[0, 0], [16, 16]]);
        lens.color = 0x0000ff;
        s.apply(1, Action::Draw(lens)).unwrap();
        let out = s.render(2).unwrap();
        assert_eq!(out.dimensions(), (12, 12));
        assert_eq!(out.get_pixel(0, 0).0, [0, 255, 0, 255]);
        assert!(out.pixels().all(|p| p.0 != [255, 0, 0, 255]));
    }
}
