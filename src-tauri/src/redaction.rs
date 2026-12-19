//! Work only on the exported crop, in physical pixels. All rectangles are half-open.
use crate::session::{Mark, Region, Tool};
use image::RgbaImage;

impl Tool {
    pub fn is_mask(self) -> bool {
        matches!(self, Self::Mosaic | Self::Blur | Self::Cover)
    }
}

fn clipped(mark: &Mark, crop: Region) -> Option<Region> {
    let [x, y] = mark.points[0];
    let [a, b] = mark.points[1];
    let left = x.min(a).max(crop.x);
    let top = y.min(b).max(crop.y);
    let w = x.max(a).min(crop.x + crop.w).saturating_sub(left);
    let h = y.max(b).min(crop.y + crop.h).saturating_sub(top);
    (w > 0 && h > 0).then_some(Region {
        x: left - crop.x,
        y: top - crop.y,
        w,
        h,
    })
}

fn fill(img: &mut RgbaImage, r: Region, color: [u8; 4]) {
    let stride = img.width() as usize * 4;
    for y in r.y..r.y + r.h {
        let start = y as usize * stride + r.x as usize * 4;
        for p in img.as_mut()[start..start + r.w as usize * 4].chunks_exact_mut(4) {
            p.copy_from_slice(&color);
        }
    }
}

fn mosaic(img: &mut RgbaImage, r: Region, size: u32) {
    // Distribute the remainder across all cells, avoiding a thin unmasked edge.
    let nx = (r.w / size).max(1);
    let ny = (r.h / size).max(1);
    let edge = |i: u32, length: u32, count: u32| {
        (u64::from(i) * u64::from(length) / u64::from(count)) as u32
    };
    for row in 0..ny {
        let y = r.y + edge(row, r.h, ny);
        let bottom = r.y + edge(row + 1, r.h, ny);
        for col in 0..nx {
            let x = r.x + edge(col, r.w, nx);
            let right = r.x + edge(col + 1, r.w, nx);
            let mut sum = [0u32; 3];
            for j in y..bottom {
                for i in x..right {
                    let p = img.get_pixel(i, j);
                    for c in 0..3 {
                        sum[c] += u32::from(p[c]);
                    }
                }
            }
            let cell = Region {
                x,
                y,
                w: right - x,
                h: bottom - y,
            };
            let n = cell.w * cell.h;
            let [red, green, blue] = sum.map(|v| ((v + n / 2) / n) as u8);
            fill(img, cell, [red, green, blue, 255]);
        }
    }
}

// Separable box blur. A sliding sum makes the work independent of radius.
// Read each whole line before writing it so edges never sample another region.
fn blur(img: &mut RgbaImage, r: Region, radius: u32) {
    let stride = img.width() as usize;
    let base = r.y as usize * stride + r.x as usize;
    let bytes = img.as_mut();
    let mut line = vec![[0u8; 3]; r.w.max(r.h) as usize];
    let radius = radius as usize;
    for (length, count, step, jump) in [
        (r.w as usize, r.h as usize, 1, stride),
        (r.h as usize, r.w as usize, stride, 1),
    ] {
        for n in 0..count {
            let offset = |i: usize| 4 * (base + n * jump + i * step);
            for (i, p) in line[..length].iter_mut().enumerate() {
                p.copy_from_slice(&bytes[offset(i)..offset(i) + 3]);
            }
            let mut sum = [0u32; 3];
            let (mut lo, mut hi) = (0, 0);
            for i in 0..length {
                while hi < (i + radius + 1).min(length) {
                    for (s, v) in sum.iter_mut().zip(line[hi]) {
                        *s += u32::from(v);
                    }
                    hi += 1;
                }
                if i > radius {
                    for (s, v) in sum.iter_mut().zip(line[lo]) {
                        *s -= u32::from(v);
                    }
                    lo += 1;
                }
                let size = (hi - lo) as u32;
                let dst = offset(i);
                for c in 0..3 {
                    bytes[dst + c] = ((sum[c] + size / 2) / size) as u8;
                }
                bytes[dst + 3] = 255;
            }
        }
    }
}

pub fn flatten(img: &mut RgbaImage, crop: Region, marks: &[Mark]) {
    let masks: Vec<_> = marks
        .iter()
        .filter(|m| m.tool.is_mask())
        .filter_map(|m| clipped(m, crop).map(|r| (m, r)))
        .collect();
    // Remove secrets before sampling, then restore hard edges above soft masks.
    let covers = |img: &mut RgbaImage| {
        for &(m, r) in &masks {
            if m.tool == Tool::Cover {
                let [_, red, green, blue] = m.color.to_be_bytes();
                fill(img, r, [red, green, blue, 255]);
            }
        }
    };
    covers(img);
    let mut filtered = false;
    for &(m, r) in &masks {
        match m.tool {
            Tool::Mosaic => mosaic(img, r, m.weight),
            Tool::Blur => blur(img, r, m.weight),
            _ => continue,
        }
        filtered = true;
    }
    if filtered {
        covers(img);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{png, Action, Session};
    use image::Rgba;

    const CROP: Region = Region {
        x: 4,
        y: 2,
        w: 12,
        h: 8,
    };
    fn mask(tool: Tool, points: [[u32; 2]; 2]) -> Mark {
        Mark {
            tool,
            points: points.to_vec(),
            weight: 3,
            color: 0x172030,
            text: None,
            fill: None,
            breaks: vec![],
        }
    }
    fn export(image: RgbaImage, marks: Vec<Mark>) -> RgbaImage {
        let mut s = Session::new(42, image);
        s.apply(0, Action::Select(CROP)).unwrap();
        for m in marks {
            s.apply(s.edit.revision, Action::Draw(m)).unwrap();
        }
        let bytes = png(&s.render(s.edit.revision).unwrap()).unwrap();
        image::load_from_memory(&bytes).unwrap().into_rgba8()
    }

    #[test]
    fn changing_only_covered_pixels_cannot_change_any_exported_pixel() {
        let cover = mask(Tool::Cover, [[8, 4], [12, 8]]);
        let first = RgbaImage::from_pixel(20, 14, Rgba([255; 4]));
        let second = RgbaImage::from_fn(20, 14, |x, y| {
            if (8..12).contains(&x) && (4..8).contains(&y) {
                Rgba([255, 0, 0, 255])
            } else {
                Rgba([255; 4])
            }
        });
        for kind in [Tool::Blur, Tool::Mosaic] {
            let filter = mask(kind, [[15, 9], [5, 3]]);
            for masks in [
                vec![filter.clone(), cover.clone()],
                vec![cover.clone(), filter],
            ] {
                let a = export(first.clone(), masks.clone());
                let b = export(second.clone(), masks);
                assert_eq!(a, b);
                for y in 2..6 {
                    for x in 4..8 {
                        assert_eq!(a.get_pixel(x, y).0, [23, 32, 48, 255]);
                    }
                }
                assert_eq!(a.get_pixel(0, 0).0, [255; 4]);
            }
        }
    }

    #[test]
    fn clipped_and_reversed_filters_ignore_pixels_outside_the_crop() {
        for kind in [Tool::Blur, Tool::Mosaic] {
            let frame = RgbaImage::from_fn(20, 14, |x, y| {
                if (4..16).contains(&x) && (2..10).contains(&y) {
                    Rgba([10, 20, 30, 255])
                } else {
                    Rgba([250, 160, 90, 255])
                }
            });
            let out = export(
                frame,
                vec![mask(kind, [[18, 12], [0, 0]]), mask(kind, [[0, 0], [4, 2]])],
            );
            assert_eq!(out.dimensions(), (12, 8));
            assert!(out.pixels().all(|p| p.0 == [10, 20, 30, 255]));
        }
    }

    #[test]
    fn cannot_replace_an_annotation_with_a_mask_or_use_identity_mosaic() {
        let mut s = Session::new(1, RgbaImage::new(20, 14));
        s.apply(0, Action::Select(CROP)).unwrap();
        let mut mark = mask(Tool::Mosaic, [[4, 2], [14, 7]]);
        mark.weight = 1;
        assert_eq!(
            s.apply(1, Action::Draw(mark.clone())).unwrap_err(),
            "invalid"
        );
        mark.weight = 3;
        s.apply(1, Action::Draw(mark.clone())).unwrap();
        mark.tool = Tool::Box;
        assert_eq!(
            s.apply(2, Action::Replace { index: 0, mark }).unwrap_err(),
            "invalid"
        );
    }
}
