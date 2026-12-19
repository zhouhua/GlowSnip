use crate::session::Result;
use image::RgbaImage;

const MAX_SIDE: u32 = 16384;
const MAX_PIXELS: u64 = 24_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

#[derive(Debug, PartialEq)]
pub enum Push {
    Grew {
        added: u32,
        axis: Axis,
        forward: bool,
    },
    Still,
    Unsure {
        axis: Axis,
        forward: bool,
        guess: u32,
    },
}

#[derive(Clone)]
struct Snap {
    image: RgbaImage,
    last: RgbaImage,
    head: u32,
    tail: u32,
    axis: Option<Axis>,
}

pub struct Roll {
    image: RgbaImage,
    last: RgbaImage,
    head: u32,
    tail: u32,
    axis: Option<Axis>,
    undo: Vec<Snap>,
}

struct Hit {
    axis: Axis,
    pos: i32,
    score: f64,
    unique: bool,
    head: u32,
    tail: u32,
    middle: u32,
    content: u32,
}

impl Roll {
    pub fn start(frame: RgbaImage) -> Result<Self> {
        check_viewport(&frame)?;
        Ok(Self {
            last: frame.clone(),
            image: frame,
            head: 0,
            tail: 0,
            axis: None,
            undo: Vec::new(),
        })
    }

    pub fn image(&self) -> &RgbaImage {
        &self.image
    }

    pub fn axis_name(&self) -> &'static str {
        match self.axis {
            Some(Axis::X) => "x",
            Some(Axis::Y) => "y",
            None => "",
        }
    }

    pub fn push(&mut self, frame: &RgbaImage) -> Result<Push> {
        self.same(frame)?;
        if nearly_same(&self.last, frame) {
            // A repeated period can look unchanged after a real scroll. That is not the bottom.
            let axes = match self.axis {
                Some(axis) => [axis, axis],
                None => [Axis::Y, Axis::X],
            };
            let mut seen = None;
            for axis in axes {
                if seen == Some(axis) {
                    continue;
                }
                seen = Some(axis);
                if let Some(period) = period_of(frame, axis) {
                    return Ok(Push::Unsure {
                        axis,
                        forward: true,
                        guess: period,
                    });
                }
            }
            return Ok(Push::Still);
        }
        let Some(hit) = self.align(frame) else {
            return Ok(Push::Unsure {
                axis: self.axis.unwrap_or(Axis::Y),
                forward: true,
                guess: 16,
            });
        };
        let (forward, guess) = proposal(&hit);
        if !hit.unique || hit.score > 8.0 {
            return Ok(Push::Unsure {
                axis: hit.axis,
                forward,
                guess,
            });
        }
        self.apply(frame, &hit)
    }

    /// Insert an explicit number of new lines when automatic alignment is unsure.
    pub fn force(&mut self, frame: &RgbaImage, forward: bool, shift: u32) -> Result<u32> {
        self.same(frame)?;
        if shift == 0 {
            return Err("scroll");
        }
        let axis = self.axis.unwrap_or(Axis::Y);
        let (head, tail) = if self.axis.is_some() {
            (self.head, self.tail)
        } else {
            bars(&self.last, frame, axis)
        };
        let middle = along(frame, axis)
            .checked_sub(head + tail)
            .ok_or("scroll")?;
        if shift >= middle {
            return Err("scroll");
        }
        let content = along(&self.image, axis)
            .checked_sub(head + tail)
            .ok_or("scroll")?;
        let hit = if forward {
            Hit {
                axis,
                pos: (content + shift) as i32 - middle as i32,
                score: 0.0,
                unique: true,
                head,
                tail,
                middle,
                content,
            }
        } else {
            Hit {
                axis,
                pos: -(shift as i32),
                score: 0.0,
                unique: true,
                head,
                tail,
                middle,
                content,
            }
        };
        match self.apply(frame, &hit)? {
            Push::Grew { added, .. } => Ok(added),
            _ => Err("scroll"),
        }
    }

    pub fn undo(&mut self) -> Result<()> {
        let snap = self.undo.pop().ok_or("empty")?;
        self.image = snap.image;
        self.last = snap.last;
        self.head = snap.head;
        self.tail = snap.tail;
        self.axis = snap.axis;
        Ok(())
    }

    fn same(&self, frame: &RgbaImage) -> Result<()> {
        if frame.dimensions() != self.last.dimensions() {
            Err("scroll")
        } else {
            Ok(())
        }
    }

    fn align(&self, frame: &RgbaImage) -> Option<Hit> {
        let axes = match self.axis {
            Some(axis) => [axis, axis],
            None => [Axis::Y, Axis::X],
        };
        let mut best: Option<Hit> = None;
        for axis in axes {
            let (head, tail) = if self.axis == Some(axis) {
                (self.head, self.tail)
            } else if self.axis.is_some() {
                continue;
            } else {
                bars(&self.last, frame, axis)
            };
            let Some(hit) = align_axis(&self.image, frame, axis, head, tail) else {
                continue;
            };
            if best.as_ref().is_none_or(|old| hit.score < old.score) {
                best = Some(hit);
            }
        }
        best
    }

    fn apply(&mut self, frame: &RgbaImage, hit: &Hit) -> Result<Push> {
        let end = hit.pos + hit.middle as i32 - hit.content as i32;
        let prepend = if hit.pos < 0 { (-hit.pos) as u32 } else { 0 };
        let append = if end > 0 { end as u32 } else { 0 };
        if prepend == 0 && append == 0 {
            self.axis = Some(hit.axis);
            self.head = hit.head;
            self.tail = hit.tail;
            self.last = frame.clone();
            return Ok(Push::Still);
        }
        let grown = insert(&self.image, frame, hit, prepend, append)?;
        self.undo.push(Snap {
            image: std::mem::replace(&mut self.image, grown),
            last: std::mem::replace(&mut self.last, frame.clone()),
            head: self.head,
            tail: self.tail,
            axis: self.axis,
        });
        if self.undo.len() > 24 {
            self.undo.remove(0);
        }
        self.axis = Some(hit.axis);
        self.head = hit.head;
        self.tail = hit.tail;
        Ok(Push::Grew {
            added: prepend + append,
            axis: hit.axis,
            forward: append > 0,
        })
    }
}

fn proposal(hit: &Hit) -> (bool, u32) {
    let end = hit.pos + hit.middle as i32 - hit.content as i32;
    if hit.pos < 0 && end <= 0 {
        (false, (-hit.pos) as u32)
    } else if end > 0 {
        (true, end as u32)
    } else {
        (true, 0)
    }
}

fn check_viewport(frame: &RgbaImage) -> Result<()> {
    let (w, h) = frame.dimensions();
    if w == 0 || h == 0 || w > 8192 || h > 8192 {
        Err("scroll")
    } else {
        Ok(())
    }
}

fn along(image: &RgbaImage, axis: Axis) -> u32 {
    match axis {
        Axis::Y => image.height(),
        Axis::X => image.width(),
    }
}

fn nearly_same(a: &RgbaImage, b: &RgbaImage) -> bool {
    if a.dimensions() != b.dimensions() {
        return false;
    }
    let lines = a.height().max(a.width());
    let step = (lines / 48).max(1);
    let mut seen = 0u32;
    let mut sum = 0.0;
    let mut line = 0;
    while line < a.height() {
        sum += line_diff(a, line, b, line, Axis::Y);
        seen += 1;
        line += step;
    }
    sum / f64::from(seen) < 1.5
}

fn bars(a: &RgbaImage, b: &RgbaImage, axis: Axis) -> (u32, u32) {
    let n = along(a, axis);
    let mut head = 0;
    while head < n / 3 && line_diff(a, head, b, head, axis) <= 3.0 {
        head += 1;
    }
    let mut tail = 0;
    while tail < n / 3
        && head + tail + 16 < n
        && line_diff(a, n - 1 - tail, b, n - 1 - tail, axis) <= 3.0
    {
        tail += 1;
    }
    (head, tail)
}

fn align_axis(
    image: &RgbaImage,
    frame: &RgbaImage,
    axis: Axis,
    head: u32,
    tail: u32,
) -> Option<Hit> {
    let frame_len = along(frame, axis);
    let image_len = along(image, axis);
    let middle = frame_len.checked_sub(head + tail)?;
    let content = image_len.checked_sub(head + tail)?;
    if middle < 24 || content < 24 {
        return None;
    }
    let m = middle as i32;
    let c = content as i32;
    let mut hits = Vec::new();
    let mut pos = -(m - 16);
    while pos <= c - 16 {
        let overlap = (pos + m).min(c) - pos.max(0);
        if overlap >= 16 {
            let mut sum = 0.0;
            let mut i = 0;
            while i < m {
                let src = pos + i;
                if src >= 0 && src < c {
                    sum += line_diff(image, head + src as u32, frame, head + i as u32, axis);
                }
                i += 1;
            }
            hits.push((pos, sum / f64::from(overlap)));
        }
        pos += 1;
    }
    let (best_pos, best_score) = hits.iter().copied().min_by(|p, q| p.1.total_cmp(&q.1))?;
    // A smooth image stays similar a few pixels away. Only a second basin counts as ambiguous.
    let mut unique = !hits
        .iter()
        .any(|(pos, score)| (pos - best_pos).abs() >= 8 && *score <= best_score + 2.0);
    if unique && !alignment_holds(&hits, best_pos, best_score, frame, axis, head, middle) {
        unique = false;
    }
    Some(Hit {
        axis,
        pos: best_pos,
        score: best_score,
        unique,
        head,
        tail,
        middle,
        content,
    })
}

fn content_step(frame: &RgbaImage, axis: Axis, head: u32, middle: u32) -> f64 {
    if middle < 2 {
        return 0.0;
    }
    let stride = (middle / 24).max(1);
    let mut sum = 0.0;
    let mut seen = 0u32;
    let mut line = stride;
    while line < middle {
        sum += line_diff(frame, head + line - 1, frame, head + line, axis);
        seen += 1;
        line += stride;
    }
    if seen == 0 {
        0.0
    } else {
        sum / f64::from(seen)
    }
}

/// Rank alone is not a seam. The winner has to beat the frame's own texture,
/// and a winner parked on the minimum-overlap edge still has to be a real lock.
fn alignment_holds(
    hits: &[(i32, f64)],
    best_pos: i32,
    best_score: f64,
    frame: &RgbaImage,
    axis: Axis,
    head: u32,
    middle: u32,
) -> bool {
    let step = content_step(frame, axis, head, middle);
    let lo = hits.iter().map(|hit| hit.0).fold(best_pos, i32::min);
    let hi = hits.iter().map(|hit| hit.0).fold(best_pos, i32::max);
    let on_edge = best_pos == lo || best_pos == hi;
    if best_score > 0.5 && best_score > step * 0.85 {
        return false;
    }
    if on_edge && best_score > 0.12 && best_score > step * 0.45 {
        return false;
    }
    true
}

fn period_of(frame: &RgbaImage, axis: Axis) -> Option<u32> {
    let n = along(frame, axis);
    if n < 48 {
        return None;
    }
    let stride = (n / 32).max(1);
    let mut neighbor = 0.0;
    let mut seen_n = 0u32;
    let mut line = 1u32;
    while line < n {
        neighbor += line_diff(frame, line - 1, frame, line, axis);
        seen_n += 1;
        line += stride;
    }
    if seen_n == 0 {
        return None;
    }
    let neighbor = neighbor / f64::from(seen_n);
    if neighbor <= 0.25 {
        return None;
    }
    let mut lag = 8u32;
    let max_lag = n / 3;
    while lag <= max_lag {
        let mut seen = 0u32;
        let mut close = 0u32;
        let mut sum = 0.0;
        let mut i = 0u32;
        while i + lag < n {
            let diff = line_diff(frame, i, frame, i + lag, axis);
            sum += diff;
            seen += 1;
            if diff <= 1.5 {
                close += 1;
            }
            i += stride;
        }
        if seen >= 8 {
            let mean = sum / f64::from(seen);
            if close * 5 >= seen * 4 && neighbor > mean + 0.25 {
                return Some(lag);
            }
        }
        lag += 1;
    }
    None
}

fn insert(
    image: &RgbaImage,
    frame: &RgbaImage,
    hit: &Hit,
    prepend: u32,
    append: u32,
) -> Result<RgbaImage> {
    let extra = prepend + append;
    let (w, h) = image.dimensions();
    let (nw, nh) = match hit.axis {
        Axis::Y => (w, h + extra),
        Axis::X => (w + extra, h),
    };
    if nw > MAX_SIDE || nh > MAX_SIDE || u64::from(nw) * u64::from(nh) > MAX_PIXELS {
        return Err("large");
    }
    let mut out = RgbaImage::new(nw, nh);
    let old_along = along(image, hit.axis);
    let mut cursor = 0u32;
    for line in 0..hit.head {
        copy_line(&mut out, cursor, image, line, hit.axis);
        cursor += 1;
    }
    for line in 0..prepend {
        copy_line(&mut out, cursor, frame, hit.head + line, hit.axis);
        cursor += 1;
    }
    let body_end = old_along - hit.tail;
    for line in hit.head..body_end {
        copy_line(&mut out, cursor, image, line, hit.axis);
        cursor += 1;
    }
    let middle = hit.middle;
    for line in middle - append..middle {
        copy_line(&mut out, cursor, frame, hit.head + line, hit.axis);
        cursor += 1;
    }
    for line in body_end..old_along {
        copy_line(&mut out, cursor, image, line, hit.axis);
        cursor += 1;
    }
    if cursor != along(&out, hit.axis) {
        return Err("scroll");
    }
    Ok(out)
}

fn copy_line(dst: &mut RgbaImage, di: u32, src: &RgbaImage, si: u32, axis: Axis) {
    let cross = match axis {
        Axis::Y => src.width(),
        Axis::X => src.height(),
    };
    for c in 0..cross {
        let (sx, sy, dx, dy) = match axis {
            Axis::Y => (c, si, c, di),
            Axis::X => (si, c, di, c),
        };
        dst.put_pixel(dx, dy, *src.get_pixel(sx, sy));
    }
}

fn line_diff(a: &RgbaImage, ai: u32, b: &RgbaImage, bi: u32, axis: Axis) -> f64 {
    let cross = match axis {
        Axis::Y => a.width().min(b.width()),
        Axis::X => a.height().min(b.height()),
    };
    let step = if cross <= 160 {
        1
    } else {
        (cross / 160).max(1)
    };
    let mut sum = 0u64;
    let mut n = 0u64;
    let mut c = 0;
    while c < cross {
        let (ax, ay, bx, by) = match axis {
            Axis::Y => (c, ai, c, bi),
            Axis::X => (ai, c, bi, c),
        };
        let p = a.get_pixel(ax, ay).0;
        let q = b.get_pixel(bx, by).0;
        for channel in 0..3 {
            sum += u64::from(p[channel].abs_diff(q[channel]));
        }
        n += 3;
        c += step;
    }
    sum as f64 / n as f64
}

#[cfg(test)]
fn rgba(r: u32, g: u32, b: u32, x: u32) -> image::Rgba<u8> {
    image::Rgba([
        (r % 251) as u8,
        (g % 241) as u8,
        (b.wrapping_add(x) % 251) as u8,
        255,
    ])
}

#[cfg(test)]
fn rows(start: u32, height: u32, width: u32) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, y| rgba(start + y, 20, 0, x))
}

#[cfg(test)]
fn scene(content_start: u32) -> RgbaImage {
    RgbaImage::from_fn(24, 60, |x, y| {
        if y < 8 {
            rgba(1, 2, 3, x)
        } else if y >= 54 {
            rgba(200, 210, 4, x)
        } else {
            rgba(content_start + (y - 8), 40, 5, x)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixels(image: &RgbaImage) -> Vec<u8> {
        image.as_raw().clone()
    }

    #[test]
    fn vertical_scroll_appends_only_the_new_rows() {
        let mut roll = Roll::start(rows(0, 80, 40)).unwrap();
        let grew = roll.push(&rows(25, 80, 40)).unwrap();
        assert_eq!(
            grew,
            Push::Grew {
                added: 25,
                axis: Axis::Y,
                forward: true
            }
        );
        assert_eq!(pixels(roll.image()), pixels(&rows(0, 105, 40)));
    }

    #[test]
    fn fixed_bars_stay_single_and_reverse_reaches_new_content() {
        let mut roll = Roll::start(scene(0)).unwrap();
        assert_eq!(
            roll.push(&scene(20)).unwrap(),
            Push::Grew {
                added: 20,
                axis: Axis::Y,
                forward: true
            }
        );
        let back = roll.image().clone();
        assert_eq!(roll.push(&scene(0)).unwrap(), Push::Still);
        assert_eq!(pixels(roll.image()), pixels(&back));
        assert_eq!(
            roll.push(&scene(40)).unwrap(),
            Push::Grew {
                added: 20,
                axis: Axis::Y,
                forward: true
            }
        );
        let expected = RgbaImage::from_fn(24, 100, |x, y| {
            if y < 8 {
                rgba(1, 2, 3, x)
            } else if y >= 94 {
                rgba(200, 210, 4, x)
            } else {
                rgba(y - 8, 40, 5, x)
            }
        });
        assert_eq!(pixels(roll.image()), pixels(&expected));
    }

    #[test]
    fn reverse_prepends_without_copying_the_overlap() {
        let mut roll = Roll::start(scene(40)).unwrap();
        assert_eq!(
            roll.push(&scene(10)).unwrap(),
            Push::Grew {
                added: 30,
                axis: Axis::Y,
                forward: false
            }
        );
        let expected = RgbaImage::from_fn(24, 90, |x, y| {
            if y < 8 {
                rgba(1, 2, 3, x)
            } else if y >= 84 {
                rgba(200, 210, 4, x)
            } else {
                rgba(10 + (y - 8), 40, 5, x)
            }
        });
        assert_eq!(pixels(roll.image()), pixels(&expected));
        roll.undo().unwrap();
        assert_eq!(pixels(roll.image()), pixels(&scene(40)));
    }

    #[test]
    fn first_motion_can_choose_the_horizontal_axis() {
        let column = |start, width| RgbaImage::from_fn(width, 20, |x, y| rgba(start + x, 7, y, 0));
        let mut roll = Roll::start(column(0, 70)).unwrap();
        assert_eq!(
            roll.push(&column(12, 70)).unwrap(),
            Push::Grew {
                added: 12,
                axis: Axis::X,
                forward: true
            }
        );
        assert_eq!(pixels(roll.image()), pixels(&column(0, 82)));
    }

    #[test]
    fn unrelated_frames_keep_the_image_for_calibration() {
        let mut roll = Roll::start(rows(0, 48, 32)).unwrap();
        let before = pixels(roll.image());
        let noise = RgbaImage::from_fn(32, 48, |x, y| rgba(x * 3 + 9, y * 5 + 1, x + y, 2));
        let push = roll.push(&noise).unwrap();
        assert!(matches!(push, Push::Unsure { .. }));
        assert_eq!(pixels(roll.image()), before);
        let added = roll.force(&noise, true, 10).unwrap();
        assert_eq!(added, 10);
        assert_eq!(roll.image().height(), 58);
        roll.undo().unwrap();
        assert_eq!(pixels(roll.image()), before);
    }

    #[test]
    fn an_unchanged_frame_does_not_grow() {
        let mut roll = Roll::start(scene(0)).unwrap();
        assert_eq!(roll.push(&scene(0)).unwrap(), Push::Still);
        assert_eq!(roll.image().dimensions(), (24, 60));
        assert!(roll.undo().is_err());
    }

    #[test]
    fn shift_past_the_search_window_is_not_forced() {
        // Body is 46 lines, so the search stops at overlap 16 (offset 30).
        // A real move of 40 still has a unique best score at that edge.
        let before = scene(0);
        let mut roll = Roll::start(before.clone()).unwrap();
        let push = roll.push(&scene(40)).unwrap();
        assert!(
            matches!(push, Push::Unsure { .. }),
            "edge rank was applied: {push:?}"
        );
        assert_eq!(pixels(roll.image()), pixels(&before));
        let mut upward = Roll::start(scene(40)).unwrap();
        assert!(matches!(
            upward.push(&scene(0)).unwrap(),
            Push::Unsure { .. }
        ));
        assert_eq!(pixels(upward.image()), pixels(&scene(40)));
    }

    #[test]
    fn one_line_past_the_search_edge_stays_unjoined() {
        // Low-contrast rows differ by one red step, so a miss of one line scores about 1/3.
        // The searched edge is height minus the minimum overlap, not a fixed offset.
        let short = rows(0, 46, 16);
        let mut roll = Roll::start(short.clone()).unwrap();
        let push = roll.push(&rows(31, 46, 16)).unwrap();
        assert!(matches!(push, Push::Unsure { .. }), "{push:?}");
        assert_eq!(pixels(roll.image()), pixels(&short));

        let mut upward = Roll::start(rows(31, 46, 16)).unwrap();
        assert!(matches!(
            upward.push(&rows(0, 46, 16)).unwrap(),
            Push::Unsure { .. }
        ));
        assert_eq!(upward.image().height(), 46);

        let tall = rows(0, 80, 16);
        let mut other = Roll::start(tall.clone()).unwrap();
        assert!(matches!(
            other.push(&rows(65, 80, 16)).unwrap(),
            Push::Unsure { .. }
        ));
        assert_eq!(pixels(other.image()), pixels(&tall));
        assert_eq!(
            other.push(&rows(64, 80, 16)).unwrap(),
            Push::Grew {
                added: 64,
                axis: Axis::Y,
                forward: true
            }
        );
    }

    #[test]
    fn exact_match_on_the_overlap_limit_still_joins() {
        let mut roll = Roll::start(rows(0, 46, 16)).unwrap();
        assert_eq!(
            roll.push(&rows(30, 46, 16)).unwrap(),
            Push::Grew {
                added: 30,
                axis: Axis::Y,
                forward: true
            }
        );
        assert_eq!(pixels(roll.image()), pixels(&rows(0, 76, 16)));
    }

    #[test]
    fn soft_gradient_inside_the_window_still_joins() {
        let mut roll = Roll::start(rows(0, 46, 16)).unwrap();
        assert_eq!(
            roll.push(&rows(18, 46, 16)).unwrap(),
            Push::Grew {
                added: 18,
                axis: Axis::Y,
                forward: true
            }
        );
        assert_eq!(pixels(roll.image()), pixels(&rows(0, 64, 16)));
    }

    #[test]
    fn flat_frames_are_not_a_unique_seam() {
        let flat = |value| RgbaImage::from_pixel(20, 48, image::Rgba([value, value, value, 255]));
        let before = flat(12);
        let mut roll = Roll::start(before.clone()).unwrap();
        assert!(matches!(roll.push(&flat(90)).unwrap(), Push::Unsure { .. }));
        assert_eq!(pixels(roll.image()), pixels(&before));
    }

    #[test]
    fn repeated_texture_does_not_pick_a_period() {
        let phase = |start: u32, height: u32| {
            RgbaImage::from_fn(12, height, |x, y| rgba((start + y) % 16 * 12, 8, 2, x))
        };
        let before = phase(0, 80);
        let mut roll = Roll::start(before.clone()).unwrap();
        assert!(matches!(
            roll.push(&phase(4, 80)).unwrap(),
            Push::Unsure { .. }
        ));
        assert_eq!(pixels(roll.image()), pixels(&before));
    }

    #[test]
    fn identical_period_is_not_the_end_of_the_page() {
        let phase =
            |height: u32| RgbaImage::from_fn(12, height, |x, y| rgba((y % 16) * 12, 8, 2, x));
        let frame = phase(64);
        let mut roll = Roll::start(frame.clone()).unwrap();
        assert_eq!(
            roll.push(&frame).unwrap(),
            Push::Unsure {
                axis: Axis::Y,
                forward: true,
                guess: 16
            }
        );
        assert_eq!(pixels(roll.image()), pixels(&frame));
        assert!(roll.undo().is_err());
    }

    #[test]
    fn content_already_inside_the_strip_does_not_grow() {
        let mut roll = Roll::start(scene(0)).unwrap();
        roll.push(&scene(20)).unwrap();
        let covered = pixels(roll.image());
        assert_eq!(roll.push(&scene(10)).unwrap(), Push::Still);
        assert_eq!(pixels(roll.image()), covered);
        assert_eq!(
            roll.push(&scene(40)).unwrap(),
            Push::Grew {
                added: 20,
                axis: Axis::Y,
                forward: true
            }
        );
    }
}
