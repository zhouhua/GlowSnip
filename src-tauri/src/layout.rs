//! Content blocks on a frozen frame. Geometry only; no pixels leave this module.
use crate::{ocr::Line, session::Region};
use image::RgbaImage;

const MAX_SIDE: u32 = 240;
const MAX_REGIONS: usize = 64;
const MIN_SIDE: u32 = 12;

pub fn regions(image: &RgbaImage) -> Vec<Region> {
    let (width, height) = image.dimensions();
    if width < MIN_SIDE || height < MIN_SIDE {
        return Vec::new();
    }
    let scale = (MAX_SIDE as f32 / width.max(height) as f32).min(1.0);
    let dw = ((width as f32 * scale).round() as u32).max(1);
    let dh = ((height as f32 * scale).round() as u32).max(1);
    let small = if dw == width && dh == height {
        image.clone()
    } else {
        image::imageops::resize(image, dw, dh, image::imageops::FilterType::Triangle)
    };
    let bg = border_median(&small);
    let mut ink = vec![false; (dw * dh) as usize];
    for y in 0..dh {
        for x in 0..dw {
            ink[(y * dw + x) as usize] = is_ink(&small, x, y, bg);
        }
    }
    dilate(&mut ink, dw, dh);
    let mut boxes = components(&ink, dw, dh);
    boxes.retain(|r| {
        r.w >= 4
            && r.h >= 4
            && u64::from(r.w) * u64::from(r.h) * 100 < u64::from(dw) * u64::from(dh) * 92
    });
    boxes.sort_by_key(|r| r.w * r.h);
    boxes.dedup_by(|a, b| same(*a, *b));
    boxes.truncate(MAX_REGIONS);
    boxes
        .into_iter()
        .filter_map(|r| scale_up(r, dw, dh, width, height))
        .filter(|r| r.inside(width, height) && r.w >= MIN_SIDE && r.h >= MIN_SIDE)
        .collect()
}

pub fn from_ocr(lines: &[Line], width: u32, height: u32) -> Vec<Region> {
    let mut out = paragraphs(lines, width, height);
    out.extend(tables(lines, width, height));
    out.extend(codes(lines, width, height));
    out.extend(formulas(lines, width, height));
    out.retain(|r| r.inside(width, height) && r.w >= MIN_SIDE && r.h >= MIN_SIDE);
    out.sort_by_key(|r| r.w * r.h);
    out.dedup_by(|a, b| same(*a, *b));
    out.truncate(MAX_REGIONS);
    out
}

fn paragraphs(lines: &[Line], width: u32, height: u32) -> Vec<Region> {
    if lines.is_empty() {
        return Vec::new();
    }
    let mut ordered = lines.to_vec();
    ordered.sort_by_key(|line| (line.y, line.x));
    let mut heights: Vec<u32> = ordered.iter().map(|line| line.h.max(1)).collect();
    heights.sort_unstable();
    let median = heights[heights.len() / 2];
    let mut groups: Vec<Vec<&Line>> = Vec::new();
    for line in &ordered {
        if let Some(group) = groups.last_mut() {
            let prev = group[group.len() - 1];
            let gap = line.y.saturating_sub(prev.y + prev.h);
            let overlap = line.x < prev.x + prev.w && prev.x < line.x + line.w;
            if gap <= median.saturating_mul(4) / 5 && overlap {
                group.push(line);
                continue;
            }
        }
        groups.push(vec![line]);
    }
    groups
        .into_iter()
        .filter(|group| group.len() >= 2)
        .filter_map(|group| bound_lines(&group, width, height))
        .collect()
}

fn tables(lines: &[Line], width: u32, height: u32) -> Vec<Region> {
    if lines.len() < 4 {
        return Vec::new();
    }
    let mut ordered = lines.to_vec();
    ordered.sort_by_key(|line| (line.y, line.x));
    let mut heights: Vec<u32> = ordered.iter().map(|line| line.h.max(1)).collect();
    heights.sort_unstable();
    let median = heights[heights.len() / 2];
    let mut rows: Vec<Vec<&Line>> = Vec::new();
    for line in &ordered {
        if let Some(row) = rows.last_mut() {
            if line.y.abs_diff(row[0].y) <= median * 3 / 5 {
                row.push(line);
                continue;
            }
        }
        rows.push(vec![line]);
    }
    if rows.len() < 2 || rows.iter().filter(|row| row.len() >= 2).count() < 2 {
        return Vec::new();
    }
    let flat: Vec<&Line> = rows.into_iter().flatten().collect();
    bound_lines(&flat, width, height).into_iter().collect()
}

fn looks_like_code(text: &str) -> bool {
    let value = text.trim();
    if value.len() < 4 || value.len() > 200 {
        return false;
    }
    if value.contains("://") || value.contains('@') {
        return false;
    }
    value.contains('{')
        || value.contains('}')
        || value.contains(';')
        || value.contains("=>")
        || value.contains("::")
        || [
            "function", "const", "let", "var", "import", "return", "class", "def", "fn", "pub",
        ]
        .iter()
        .any(|word| {
            value
                .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
                .any(|part| part == *word)
        })
}

fn looks_like_formula(text: &str) -> bool {
    let value = text.trim();
    if value.chars().count() < 3 || value.chars().count() > 240 {
        return false;
    }
    if value.contains("://") || value.contains('@') {
        return false;
    }
    value.contains('=')
        || value.contains('^')
        || value.contains('_')
        || value.contains('×')
        || value.contains('÷')
        || value.contains('±')
        || value.contains('≤')
        || value.contains('≥')
        || value.contains('≠')
        || value.contains('∞')
        || value.contains('∑')
        || value.contains('∫')
        || value.contains('√')
        || value.contains("\\frac")
        || value.chars().any(|ch| {
            matches!(
                ch,
                'α' | 'β'
                    | 'γ'
                    | 'δ'
                    | 'θ'
                    | 'λ'
                    | 'μ'
                    | 'π'
                    | 'σ'
                    | 'φ'
                    | 'ω'
                    | 'Δ'
                    | 'Σ'
                    | 'Ω'
            )
        })
}

fn grouped(lines: &[Line], width: u32, height: u32, keep: fn(&str) -> bool) -> Vec<Region> {
    if lines.is_empty() {
        return Vec::new();
    }
    let mut ordered: Vec<&Line> = lines.iter().filter(|line| keep(&line.text)).collect();
    if ordered.is_empty() {
        return Vec::new();
    }
    ordered.sort_by_key(|line| (line.y, line.x));
    let mut heights: Vec<u32> = ordered.iter().map(|line| line.h.max(1)).collect();
    heights.sort_unstable();
    let median = heights[heights.len() / 2];
    let mut groups: Vec<Vec<&Line>> = Vec::new();
    for line in ordered {
        if let Some(group) = groups.last_mut() {
            let prev = group[group.len() - 1];
            let gap = line.y.saturating_sub(prev.y + prev.h);
            let overlap = line.x < prev.x + prev.w && prev.x < line.x + line.w;
            if gap <= median.saturating_mul(4) / 5 && overlap {
                group.push(line);
                continue;
            }
        }
        groups.push(vec![line]);
    }
    groups
        .into_iter()
        .filter_map(|group| bound_lines(&group, width, height))
        .collect()
}

fn codes(lines: &[Line], width: u32, height: u32) -> Vec<Region> {
    grouped(lines, width, height, looks_like_code)
}

fn formulas(lines: &[Line], width: u32, height: u32) -> Vec<Region> {
    grouped(lines, width, height, looks_like_formula)
}

fn bound_lines(lines: &[&Line], width: u32, height: u32) -> Option<Region> {
    let mut x0 = width;
    let mut y0 = height;
    let mut x1 = 0;
    let mut y1 = 0;
    for line in lines {
        x0 = x0.min(line.x);
        y0 = y0.min(line.y);
        x1 = x1.max(line.x.saturating_add(line.w));
        y1 = y1.max(line.y.saturating_add(line.h));
    }
    let pad = 4;
    let x = x0.saturating_sub(pad);
    let y = y0.saturating_sub(pad);
    let right = x1.saturating_add(pad).min(width);
    let bottom = y1.saturating_add(pad).min(height);
    let w = right.saturating_sub(x);
    let h = bottom.saturating_sub(y);
    (w > 0 && h > 0).then_some(Region { x, y, w, h })
}

fn same(a: Region, b: Region) -> bool {
    a.x.abs_diff(b.x) <= 1
        && a.y.abs_diff(b.y) <= 1
        && a.w.abs_diff(b.w) <= 2
        && a.h.abs_diff(b.h) <= 2
}

fn scale_up(r: Region, dw: u32, dh: u32, width: u32, height: u32) -> Option<Region> {
    let x = r.x.saturating_mul(width) / dw;
    let y = r.y.saturating_mul(height) / dh;
    let right = (r.x + r.w).saturating_mul(width).div_ceil(dw);
    let bottom = (r.y + r.h).saturating_mul(height).div_ceil(dh);
    let w = right.saturating_sub(x).min(width.saturating_sub(x));
    let h = bottom.saturating_sub(y).min(height.saturating_sub(y));
    (w > 0 && h > 0).then_some(Region { x, y, w, h })
}

fn border_median(image: &RgbaImage) -> [u8; 3] {
    let (w, h) = image.dimensions();
    let mut samples = Vec::new();
    let push = |x, y, samples: &mut Vec<[u8; 3]>| {
        let p = image.get_pixel(x, y).0;
        samples.push([p[0], p[1], p[2]]);
    };
    for x in 0..w {
        push(x, 0, &mut samples);
        if h > 1 {
            push(x, h - 1, &mut samples);
        }
    }
    for y in 1..h.saturating_sub(1) {
        push(0, y, &mut samples);
        if w > 1 {
            push(w - 1, y, &mut samples);
        }
    }
    if samples.is_empty() {
        return [0, 0, 0];
    }
    let mut out = [0u8; 3];
    for c in 0..3 {
        let mut vals: Vec<u8> = samples.iter().map(|p| p[c]).collect();
        vals.sort_unstable();
        out[c] = vals[vals.len() / 2];
    }
    out
}

fn dist(p: [u8; 4], bg: [u8; 3]) -> u32 {
    p[0].abs_diff(bg[0]) as u32 + p[1].abs_diff(bg[1]) as u32 + p[2].abs_diff(bg[2]) as u32
}

fn is_ink(image: &RgbaImage, x: u32, y: u32, bg: [u8; 3]) -> bool {
    let p = image.get_pixel(x, y).0;
    if dist(p, bg) >= 48 {
        return true;
    }
    let (w, h) = image.dimensions();
    let mut contrast = 0u32;
    if x > 0 {
        contrast = contrast.max(dist(p, rgb(image.get_pixel(x - 1, y).0)));
    }
    if y > 0 {
        contrast = contrast.max(dist(p, rgb(image.get_pixel(x, y - 1).0)));
    }
    if x + 1 < w {
        contrast = contrast.max(dist(p, rgb(image.get_pixel(x + 1, y).0)));
    }
    if y + 1 < h {
        contrast = contrast.max(dist(p, rgb(image.get_pixel(x, y + 1).0)));
    }
    contrast >= 36
}

fn rgb(p: [u8; 4]) -> [u8; 3] {
    [p[0], p[1], p[2]]
}

fn dilate(ink: &mut [bool], w: u32, h: u32) {
    let src = ink.to_vec();
    for y in 0..h {
        for x in 0..w {
            if src[(y * w + x) as usize] {
                continue;
            }
            let mut hit = false;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx >= 0 && ny >= 0 && nx < w as i32 && ny < h as i32 {
                        hit |= src[(ny as u32 * w + nx as u32) as usize];
                    }
                }
            }
            ink[(y * w + x) as usize] = hit;
        }
    }
}

fn components(ink: &[bool], w: u32, h: u32) -> Vec<Region> {
    let mut seen = vec![false; ink.len()];
    let mut out = Vec::new();
    let mut stack = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let start = (y * w + x) as usize;
            if !ink[start] || seen[start] {
                continue;
            }
            seen[start] = true;
            stack.push((x, y));
            let mut min_x = x;
            let mut min_y = y;
            let mut max_x = x;
            let mut max_y = y;
            let mut area = 0u32;
            while let Some((cx, cy)) = stack.pop() {
                area += 1;
                min_x = min_x.min(cx);
                min_y = min_y.min(cy);
                max_x = max_x.max(cx);
                max_y = max_y.max(cy);
                for (nx, ny) in [
                    (cx.wrapping_sub(1), cy),
                    (cx + 1, cy),
                    (cx, cy.wrapping_sub(1)),
                    (cx, cy + 1),
                ] {
                    if nx < w && ny < h {
                        let i = (ny * w + nx) as usize;
                        if ink[i] && !seen[i] {
                            seen[i] = true;
                            stack.push((nx, ny));
                        }
                    }
                }
            }
            if area >= 8 {
                out.push(Region {
                    x: min_x,
                    y: min_y,
                    w: max_x - min_x + 1,
                    h: max_y - min_y + 1,
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn fill(image: &mut RgbaImage, x: u32, y: u32, w: u32, h: u32, color: [u8; 4]) {
        for py in y..y + h {
            for px in x..x + w {
                image.put_pixel(px, py, Rgba(color));
            }
        }
    }

    fn covers(found: &[Region], x: u32, y: u32, w: u32, h: u32) -> bool {
        found.iter().any(|r| {
            let left = r.x.max(x);
            let top = r.y.max(y);
            let right = (r.x + r.w).min(x + w);
            let bottom = (r.y + r.h).min(y + h);
            if right <= left || bottom <= top {
                return false;
            }
            let overlap = u64::from(right - left) * u64::from(bottom - top);
            overlap * 10 >= u64::from(w) * u64::from(h) * 7
        })
    }

    #[test]
    fn flat_frame_has_no_content_block() {
        let image = RgbaImage::from_pixel(80, 60, Rgba([240, 240, 240, 255]));
        assert!(regions(&image).is_empty());
    }

    #[test]
    fn two_separated_blocks_are_found_and_stay_inside() {
        let mut image = RgbaImage::from_pixel(200, 160, Rgba([255, 255, 255, 255]));
        fill(&mut image, 20, 20, 40, 30, [20, 20, 20, 255]);
        fill(&mut image, 120, 90, 50, 40, [30, 80, 180, 255]);
        let found = regions(&image);
        assert!(covers(&found, 20, 20, 40, 30), "{found:?}");
        assert!(covers(&found, 120, 90, 50, 40), "{found:?}");
        assert!(found.iter().all(|r| r.inside(200, 160)));
        assert!(found.iter().all(|r| r.w < 200 || r.h < 160));
    }

    #[test]
    fn nested_block_keeps_the_inner_rectangle() {
        let mut image = RgbaImage::from_pixel(160, 120, Rgba([250, 250, 250, 255]));
        fill(&mut image, 16, 16, 120, 88, [40, 40, 40, 255]);
        fill(&mut image, 40, 36, 48, 32, [220, 40, 40, 255]);
        let found = regions(&image);
        assert!(covers(&found, 40, 36, 48, 32), "{found:?}");
        assert!(found.iter().all(|r| r.inside(160, 120)));
    }

    fn line(text: &str, x: u32, y: u32, w: u32, h: u32) -> crate::ocr::Line {
        crate::ocr::Line {
            text: text.into(),
            x,
            y,
            w,
            h,
            words: vec![],
        }
    }

    #[test]
    fn stacked_lines_become_a_paragraph_box() {
        let found = from_ocr(
            &[
                line("Capture the", 20, 20, 80, 16),
                line("screen now", 22, 40, 78, 16),
            ],
            200,
            120,
        );
        assert!(covers(&found, 20, 20, 80, 36), "{found:?}");
    }

    #[test]
    fn aligned_cells_become_a_table_box() {
        let found = from_ocr(
            &[
                line("Name", 10, 10, 40, 16),
                line("Size", 80, 12, 36, 16),
                line("Glow", 12, 36, 40, 16),
                line("12", 82, 38, 20, 16),
            ],
            200,
            120,
        );
        assert!(covers(&found, 10, 10, 106, 44), "{found:?}");
    }

    #[test]
    fn code_like_lines_become_a_code_box() {
        let found = from_ocr(
            &[
                line("fn main() {", 16, 18, 90, 16),
                line("return 1;", 28, 38, 70, 16),
            ],
            200,
            120,
        );
        assert!(covers(&found, 16, 18, 90, 36), "{found:?}");
    }

    #[test]
    fn formula_like_lines_become_a_formula_box() {
        let found = from_ocr(&[line("E = mc^2", 24, 30, 72, 18)], 200, 120);
        assert!(covers(&found, 24, 30, 72, 18), "{found:?}");
    }
}
