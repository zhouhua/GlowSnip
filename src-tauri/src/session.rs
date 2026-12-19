use image::{codecs::png::PngEncoder, ImageEncoder, RgbaImage};
use serde::{Deserialize, Serialize};
use skia_safe::{surfaces, AlphaType, Color, ColorType, ImageInfo, Paint, PaintStyle, Rect};

pub type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(C)]
pub struct Region {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl Region {
    pub fn inside(self, width: u32, height: u32) -> bool {
        self.w > 0
            && self.h > 0
            && self.x.checked_add(self.w).is_some_and(|r| r <= width)
            && self.y.checked_add(self.h).is_some_and(|b| b <= height)
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    Arrow,
    Line,
    Pen,
    Highlighter,
    Highlight,
    Loupe,
    Number,
    #[serde(rename = "squareNumber")]
    SquareNumber,
    Box,
    Ellipse,
    Text,
    Cover,
    Mosaic,
    Blur,
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq)]
pub struct Mark {
    pub tool: Tool,
    pub color: u32,
    pub weight: u32,
    pub points: Vec<[u32; 2]>,
    #[serde(default)]
    pub breaks: Vec<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<crate::text::Text>,
    /// Solid fill for rectangles and ellipses. Absent means stroke only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<u32>,
}

impl Mark {
    pub(crate) fn valid(&self, width: u32, height: u32) -> bool {
        self.color <= 0xffffff
            && match self.tool {
                Tool::Text => (6..=256).contains(&self.weight),
                Tool::Number | Tool::SquareNumber => (1..=256).contains(&self.weight),
                Tool::Highlight => matches!(self.weight, 20 | 35 | 55),
                Tool::Loupe => matches!(self.weight, 2..=4),
                Tool::Highlighter => (1..=128).contains(&self.weight),
                _ => (1..=96).contains(&self.weight),
            }
            && (2..=32768).contains(&self.points.len())
            && (!matches!(self.tool, Tool::Mosaic | Tool::Blur) || self.weight >= 2)
            && match (self.tool, self.points.as_slice()) {
                (Tool::Pen | Tool::Highlighter, _) => true,
                (Tool::Number | Tool::SquareNumber, [[x, y], [a, b]]) => {
                    self.breaks.is_empty()
                        && a.checked_sub(*x) == Some(self.weight)
                        && b.checked_sub(*y) == Some(self.weight)
                }
                (Tool::Arrow | Tool::Line, [a, b]) => self.breaks.is_empty() && a != b,
                (_, [[x, y], [a, b]]) => self.breaks.is_empty() && x != a && y != b,
                _ => false,
            }
            && self.breaks.iter().all(|&i| i > 0 && i < self.points.len())
            && self.breaks.windows(2).all(|w| w[0] < w[1])
            && self.points.iter().all(|[x, y]| *x <= width && *y <= height)
            && self.fill.is_none_or(|color| {
                matches!(self.tool, Tool::Box | Tool::Ellipse) && color <= 0xffffff
            })
            && match (self.tool, &self.text) {
                (Tool::Text, Some(text)) => text.valid(&self.points),
                (Tool::Text, None) | (_, Some(_)) => false,
                (_, None) => true,
            }
    }
}

#[derive(Serialize, Clone, Default, Debug)]
pub struct Edit {
    pub region: Option<Region>,
    pub marks: Vec<Mark>,
    pub revision: u64,
    pub redo: bool,
}

#[derive(Deserialize)]
#[serde(tag = "op", content = "value", rename_all = "lowercase")]
pub enum Action {
    Select(Region),
    Draw(Mark),
    Replace { index: usize, mark: Mark },
    Delete(usize),
    Undo,
    Redo,
}

// Each operation stores its inverse. Indices are stable at the matching revision,
// including when an undo restores an object underneath another one.
enum Step {
    Crop(Option<Region>),
    Insert(usize, Mark),
    Replace(usize, Mark),
    Remove(usize),
}

impl Step {
    fn apply(self, edit: &mut Edit) -> Self {
        match self {
            Self::Crop(region) => Self::Crop(std::mem::replace(&mut edit.region, region)),
            Self::Insert(index, mark) => {
                edit.marks.insert(index, mark);
                Self::Remove(index)
            }
            Self::Remove(index) => Self::Insert(index, edit.marks.remove(index)),
            Self::Replace(index, mark) => {
                Self::Replace(index, std::mem::replace(&mut edit.marks[index], mark))
            }
        }
    }
}

pub struct Session {
    pub id: u64,
    pub image: RgbaImage,
    pub edit: Edit,
    steps: Vec<Step>,
    future: Vec<Step>,
}

impl Session {
    pub fn new(id: u64, image: RgbaImage) -> Self {
        Self {
            id,
            image,
            edit: Edit::default(),
            steps: vec![],
            future: vec![],
        }
    }

    pub fn apply(&mut self, revision: u64, action: Action) -> Result<Edit> {
        if self.edit.revision != revision {
            return Err("stale");
        }
        let (w, h) = self.image.dimensions();
        let s = &mut self.edit;
        match action {
            Action::Undo => {
                let step = self.steps.pop().ok_or("empty")?;
                self.future.push(step.apply(s))
            }
            Action::Redo => {
                let step = self.future.pop().ok_or("empty")?;
                self.steps.push(step.apply(s))
            }
            other => {
                let step = match other {
                    Action::Select(r) if r.inside(w, h) => {
                        if Some(r) == s.region {
                            return Ok(s.clone());
                        }
                        Step::Crop(Some(r))
                    }
                    Action::Draw(m)
                        if s.region.is_some() && m.valid(w, h) && s.marks.len() < 512 =>
                    {
                        Step::Insert(s.marks.len(), m)
                    }
                    Action::Replace { index, mark } if s.region.is_some() && mark.valid(w, h) => {
                        let old = s.marks.get(index).ok_or("invalid")?;
                        if !old.tool.can_change_to(mark.tool)
                            || old.breaks != mark.breaks
                            || old.points.len() != mark.points.len()
                        {
                            return Err("invalid");
                        }
                        if old == &mark {
                            return Ok(s.clone());
                        }
                        Step::Replace(index, mark)
                    }
                    Action::Delete(i) if s.region.is_some() && i < s.marks.len() => Step::Remove(i),
                    _ => return Err("invalid"),
                };
                self.steps.push(step.apply(s));
                self.future.clear();
            }
        }
        s.redo = !self.future.is_empty();
        s.revision += 1;
        Ok(s.clone())
    }

    /// Replace the frozen screen with a stitched scroll image. Marks were already flattened.
    pub fn adopt(&mut self, image: RgbaImage) -> Result<Edit> {
        let (w, h) = image.dimensions();
        if w == 0 || h == 0 || w > 16384 || h > 16384 || u64::from(w) * u64::from(h) > 24_000_000 {
            return Err("large");
        }
        self.image = image;
        self.steps.clear();
        self.future.clear();
        self.edit.marks.clear();
        self.edit.region = Some(Region { x: 0, y: 0, w, h });
        self.edit.redo = false;
        self.edit.revision = self.edit.revision.saturating_add(1);
        Ok(self.edit.clone())
    }

    pub fn render(&self, revision: u64) -> Result<RgbaImage> {
        if self.edit.revision != revision {
            return Err("stale");
        }
        let r = self.edit.region.ok_or("empty")?;
        let mut out = image::imageops::crop_imm(&self.image, r.x, r.y, r.w, r.h).to_image();
        if self.edit.marks.is_empty() {
            return Ok(out);
        }
        crate::redaction::flatten(&mut out, r, &self.edit.marks);
        if self.edit.marks.iter().all(|m| m.tool.is_mask()) {
            return Ok(out);
        }
        // Imported PNG pixels and PNG output both use straight alpha.
        let alpha = if out.pixels().any(|p| p[3] != 255) {
            AlphaType::Unpremul
        } else {
            AlphaType::Premul
        };
        // Sample this copy for every loupe. Later strokes never enter the lens,
        // and redactions already baked in above cannot be magnified away.
        let loupe_base = self
            .edit
            .marks
            .iter()
            .any(|m| m.tool == Tool::Loupe)
            .then(|| out.clone());
        let mut numbers = crate::annotation::Numbers::default();
        let marks = &self.edit.marks;
        let mut cursor = 0;
        while cursor < marks.len() {
            if marks[cursor].tool == Tool::Loupe {
                crate::annotation::loupe(
                    &mut out,
                    loupe_base.as_ref().ok_or("render")?,
                    r,
                    &marks[cursor],
                );
                cursor += 1;
                continue;
            }
            let end = marks[cursor..]
                .iter()
                .position(|m| m.tool == Tool::Loupe)
                .map(|offset| cursor + offset)
                .unwrap_or(marks.len());
            if !marks[cursor..end].iter().all(|m| m.tool.is_mask()) {
                paint_shapes(&mut out, r, alpha, &marks[cursor..end], &mut numbers)?;
            }
            cursor = end;
        }
        Ok(out)
    }
}

pub(crate) fn paint_ink(out: &mut RgbaImage, marks: &[Mark]) -> Result<()> {
    if marks.is_empty() {
        return Ok(());
    }
    let crop = Region {
        x: 0,
        y: 0,
        w: out.width(),
        h: out.height(),
    };
    crate::redaction::flatten(out, crop, marks);
    if marks.iter().all(|m| m.tool.is_mask()) {
        return Ok(());
    }
    let mut numbers = crate::annotation::Numbers::default();
    paint_shapes(out, crop, AlphaType::Premul, marks, &mut numbers)
}

fn paint_shapes(
    out: &mut RgbaImage,
    crop: Region,
    alpha: AlphaType,
    marks: &[Mark],
    numbers: &mut crate::annotation::Numbers,
) -> Result<()> {
    let info = ImageInfo::new(
        (crop.w as i32, crop.h as i32),
        ColorType::RGBA8888,
        alpha,
        None,
    );
    let mut surface = surfaces::wrap_pixels(&info, out.as_mut(), None, None).ok_or("render")?;
    let canvas = surface.canvas();
    canvas.translate((-(crop.x as f32), -(crop.y as f32)));
    for m in marks {
        let mut paint = Paint::default();
        let color = m.color;
        let width = m.weight as f32;
        paint
            .set_anti_alias(true)
            .set_color(Color::from_rgb(
                (color >> 16) as u8,
                (color >> 8) as u8,
                color as u8,
            ))
            .set_style(PaintStyle::Stroke)
            .set_stroke_width(width)
            .set_stroke_cap(skia_safe::paint::Cap::Round);
        let xy = |[x, y]: [u32; 2]| (x as f32, y as f32);
        let (x, y) = xy(m.points[0]);
        let (a, b) = xy(*m.points.last().ok_or("invalid")?);
        let rect = Rect::new(x.min(a), y.min(b), x.max(a), y.max(b));
        match m.tool {
            Tool::Number | Tool::SquareNumber => {
                // Skia can antialias rounded corners just outside the nominal
                // bounds. Keep badge pixels inside their editable rectangle.
                canvas.save();
                canvas.clip_rect(rect, None, false);
                numbers.draw(canvas, rect, m, &mut paint)?;
                canvas.restore();
            }
            Tool::Line => {
                canvas.draw_line((x, y), (a, b), &paint);
            }
            Tool::Highlight => {
                paint
                    .set_style(PaintStyle::Fill)
                    .set_alpha(((m.weight * 255 + 50) / 100) as u8);
                canvas.draw_rect(rect, &paint);
            }
            Tool::Highlighter => {
                crate::annotation::highlighter(canvas, m, &mut paint);
            }
            Tool::Text => {
                let layer = m.text.as_ref().ok_or("invalid")?.image(&m.points)?;
                canvas.draw_image(&layer, (x, y), None);
            }
            Tool::Box | Tool::Ellipse => {
                if let Some(color) = m.fill {
                    let mut filled = Paint::default();
                    filled
                        .set_anti_alias(true)
                        .set_style(PaintStyle::Fill)
                        .set_color(Color::from_rgb(
                            (color >> 16) as u8,
                            (color >> 8) as u8,
                            color as u8,
                        ));
                    if m.tool == Tool::Box {
                        canvas.draw_rect(rect, &filled);
                    } else {
                        canvas.draw_oval(rect, &filled);
                    }
                }
                if m.tool == Tool::Box {
                    canvas.draw_rect(rect, &paint);
                } else {
                    canvas.draw_oval(rect, &paint);
                }
            }
            Tool::Cover | Tool::Mosaic | Tool::Blur | Tool::Loupe => continue,
            Tool::Pen => {
                for (i, pair) in m.points.windows(2).enumerate() {
                    if m.breaks.binary_search(&(i + 1)).is_ok() {
                        continue;
                    }
                    canvas.draw_line(xy(pair[0]), xy(pair[1]), &paint);
                }
            }
            Tool::Arrow => {
                let angle = (b - y).atan2(a - x);
                let len = (width * 4.5).min((b - y).hypot(a - x) * 0.65);
                canvas.draw_line((x, y), (a, b), &paint);
                for delta in [-0.48, 0.48] {
                    canvas.draw_line(
                        (a, b),
                        (
                            a - len * (angle + delta).cos(),
                            b - len * (angle + delta).sin(),
                        ),
                        &paint,
                    );
                }
            }
        }
    }
    Ok(())
}

pub fn png(img: &RgbaImage) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(
            img.as_raw(),
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|_| "encode")?;
    Ok(bytes)
}

#[cfg(any(test, feature = "smoke-test"))]
pub fn calibration() -> RgbaImage {
    RgbaImage::from_fn(1600, 1200, |x, y| {
        let rgb = if x % 100 == 0 || y % 100 == 0 {
            [213, 228, 255]
        } else if x % 20 == 0 || y % 20 == 0 {
            [74, 91, 130]
        } else {
            [
                (x % 217) as u8,
                (y % 211) as u8,
                ((x * 31 + y * 17) % 251) as u8,
            ]
        };
        image::Rgba([rgb[0], rgb[1], rgb[2], 255])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_matches_each_source_pixel() {
        let mut s = Session::new(1, calibration());
        for r in [
            Region {
                x: 200,
                y: 160,
                w: 400,
                h: 200,
            },
            Region {
                x: 1599,
                y: 1199,
                w: 1,
                h: 1,
            },
            Region {
                x: 0,
                y: 0,
                w: 1600,
                h: 1200,
            },
        ] {
            s.apply(s.edit.revision, Action::Select(r)).unwrap();
            let data = png(&s.render(s.edit.revision).unwrap()).unwrap();
            let decoded = image::load_from_memory(&data).unwrap().into_rgba8();
            assert_eq!(decoded.dimensions(), (r.w, r.h));
            for (x, y, p) in decoded.enumerate_pixels() {
                assert_eq!(p, s.image.get_pixel(x + r.x, y + r.y))
            }
        }
    }

    #[test]
    fn rejects_invalid_or_old_edits() {
        let mut s = Session::new(7, RgbaImage::new(100, 100));
        for bad in [
            Region {
                x: u32::MAX,
                y: 0,
                w: 2,
                h: 3,
            },
            Region {
                x: 0,
                y: 0,
                w: 0,
                h: 1,
            },
            Region {
                x: 99,
                y: 0,
                w: 2,
                h: 1,
            },
        ] {
            assert!(s.apply(0, Action::Select(bad)).is_err());
        }
        s.apply(
            0,
            Action::Select(Region {
                x: 0,
                y: 0,
                w: 4,
                h: 4,
            }),
        )
        .unwrap();
        assert_eq!(s.apply(0, Action::Undo).unwrap_err(), "stale");
        assert_eq!(s.render(0).unwrap_err(), "stale");
        s.apply(1, Action::Undo).unwrap();
        assert!(s.render(2).is_err());
    }

    #[test]
    fn cover_stays_anchored_after_crop_and_undo() {
        let mut s = Session::new(1, RgbaImage::from_pixel(32, 32, image::Rgba([255; 4])));
        s.apply(
            0,
            Action::Select(Region {
                x: 0,
                y: 0,
                w: 30,
                h: 30,
            }),
        )
        .unwrap();
        s.apply(
            1,
            Action::Draw(Mark {
                tool: Tool::Cover,
                text: None,
                fill: None,
                breaks: vec![],
                weight: 2,
                color: 0x171925,
                points: vec![[5, 6], [12, 15]],
            }),
        )
        .unwrap();
        s.apply(
            2,
            Action::Select(Region {
                x: 7,
                y: 8,
                w: 10,
                h: 10,
            }),
        )
        .unwrap();
        let cropped = s.render(3).unwrap();
        assert_eq!(cropped.get_pixel(0, 0).0, [23, 25, 37, 255]);
        assert_eq!(cropped.get_pixel(5, 0).0, [255; 4]);
        s.apply(3, Action::Undo).unwrap();
        s.apply(4, Action::Undo).unwrap();
        assert!(s.edit.marks.is_empty());
        s.apply(5, Action::Redo).unwrap();
        assert_eq!(s.render(6).unwrap().get_pixel(5, 6).0, [23, 25, 37, 255]);
    }

    #[test]
    fn pen_reentry_is_one_undoable_mark_with_no_connecting_line() {
        let paper = image::Rgba([255; 4]);
        let mut s = Session::new(9, RgbaImage::from_pixel(50, 50, paper));
        s.apply(
            0,
            Action::Select(Region {
                x: 5,
                y: 5,
                w: 40,
                h: 40,
            }),
        )
        .unwrap();
        s.apply(
            1,
            Action::Draw(Mark {
                tool: Tool::Pen,
                color: 0,
                weight: 4,
                points: vec![[10, 10], [45, 10], [45, 35], [15, 35]],
                text: None,
                fill: None,
                breaks: vec![2],
            }),
        )
        .unwrap();
        let out = s.render(2).unwrap();
        assert_eq!(*out.get_pixel(39, 18), paper);
        assert_eq!(out.get_pixel(20, 5).0, [0, 0, 0, 255]);
        assert_eq!(out.get_pixel(20, 30).0, [0, 0, 0, 255]);
        s.apply(2, Action::Undo).unwrap();
        assert!(s.render(3).unwrap().pixels().all(|color| *color == paper));
    }

    fn layered() -> Session {
        let mut s = Session::new(1, RgbaImage::from_pixel(30, 30, image::Rgba([255; 4])));
        s.apply(
            0,
            Action::Select(Region {
                x: 0,
                y: 0,
                w: 30,
                h: 30,
            }),
        )
        .unwrap();
        for (offset, color) in [(2, 0xff0000), (6, 0x0000ff)] {
            s.apply(
                s.edit.revision,
                Action::Draw(Mark {
                    tool: Tool::Cover,
                    color,
                    weight: 2,
                    points: vec![[offset, offset], [15, 15]],
                    text: None,
                    fill: None,
                    breaks: vec![],
                }),
            )
            .unwrap();
        }
        s
    }

    #[test]
    fn editing_and_restoring_a_lower_layer_keeps_order_and_pixels() {
        let mut s = layered();
        let original = s.render(3).unwrap();
        let mut mark = s.edit.marks[0].clone();
        mark.points = vec![[4, 4], [21, 21]];
        mark.color = 0x00ff00;
        s.apply(3, Action::Replace { index: 0, mark }).unwrap();
        let edited = s.render(4).unwrap();
        assert_eq!(edited.get_pixel(3, 3).0, [255; 4]);
        assert_eq!(edited.get_pixel(17, 17).0, [0, 255, 0, 255]);
        assert_eq!(edited.get_pixel(8, 8).0, [0, 0, 255, 255]);
        s.apply(4, Action::Delete(0)).unwrap();
        let removed = s.render(5).unwrap();
        assert_eq!(removed.get_pixel(17, 17).0, [255; 4]);
        assert_eq!(removed.get_pixel(8, 8).0, [0, 0, 255, 255]);
        for (action, expected) in [
            (Action::Undo, &edited),
            (Action::Undo, &original),
            (Action::Redo, &edited),
            (Action::Redo, &removed),
        ] {
            s.apply(s.edit.revision, action).unwrap();
            assert_eq!(&s.render(s.edit.revision).unwrap(), expected);
        }
    }

    #[test]
    fn bad_edits_and_noops_do_not_erase_redo_or_mutate_layers() {
        let mut s = layered();
        s.apply(3, Action::Undo).unwrap();
        let mark = s.edit.marks[0].clone();
        let replace = |mark| Action::Replace { index: 0, mark };
        assert_eq!(s.apply(3, Action::Delete(0)).unwrap_err(), "stale");
        for bad in [
            Action::Delete(1),
            Action::Replace {
                index: usize::MAX,
                mark: mark.clone(),
            },
            replace(Mark {
                points: vec![[1, 1], [31, 31]],
                ..mark.clone()
            }),
            replace(Mark {
                points: vec![[3, 3], [3, 9]],
                ..mark.clone()
            }),
            replace(Mark {
                weight: 0,
                ..mark.clone()
            }),
            replace(Mark {
                color: 0x1000000,
                ..mark.clone()
            }),
            replace(Mark {
                tool: Tool::Arrow,
                ..mark.clone()
            }),
        ] {
            assert_eq!(s.apply(4, bad).unwrap_err(), "invalid");
        }
        let noop = s.apply(4, replace(mark.clone())).unwrap();
        assert_eq!(noop.revision, 4);
        assert_eq!(noop.marks, vec![mark]);
        assert!(noop.redo);
        assert!(!s.apply(4, Action::Delete(0)).unwrap().redo);
        assert_eq!(s.apply(5, Action::Redo).unwrap_err(), "empty");
    }

    #[test]
    fn live_ink_paints_region_local_marks_onto_the_frame() {
        let mut image = RgbaImage::from_pixel(32, 16, image::Rgba([8, 8, 8, 255]));
        let mark = Mark {
            tool: Tool::Pen,
            color: 0xff0000,
            weight: 3,
            points: vec![[2, 8], [28, 8]],
            breaks: vec![],
            text: None,
            fill: None,
        };
        paint_ink(&mut image, &[mark]).unwrap();
        assert_ne!(image.get_pixel(16, 8).0, [8, 8, 8, 255]);
        assert_eq!(image.get_pixel(16, 0).0, [8, 8, 8, 255]);
    }
}
