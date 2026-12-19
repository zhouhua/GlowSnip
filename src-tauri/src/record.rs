use crate::session::{Region, Result};

pub const FPS: u32 = 30;
pub const GIF_FPS: u32 = 15;
pub const GIF_MAX_MS: u64 = 60 * 1000;
const MAX_EDGE: u32 = 3840;
const MAX_PIXELS: u64 = 8_294_400;
pub const MAX_MS: u64 = 10 * 60 * 1000;

/// H.264 wants even edges. The origin stays; only the far edge is trimmed.
pub fn frame_size(region: Region) -> Result<Region> {
    let w = region.w - region.w % 2;
    let h = region.h - region.h % 2;
    if w < 2 || h < 2 || w > MAX_EDGE || h > MAX_EDGE || u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err("recordLarge");
    }
    Ok(Region {
        x: region.x,
        y: region.y,
        w,
        h,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clock {
    now: u64,
    started: u64,
    paused_at: Option<u64>,
    parked: u64,
}

impl Clock {
    pub fn start(now: u64) -> Self {
        Self {
            now,
            started: now,
            paused_at: None,
            parked: 0,
        }
    }

    pub fn seek(&mut self, now: u64) {
        if now >= self.now {
            self.now = now;
        }
    }

    pub fn pause(&mut self, now: u64) {
        self.seek(now);
        if self.paused_at.is_none() {
            self.paused_at = Some(self.now);
        }
    }

    pub fn resume(&mut self, now: u64) {
        self.seek(now);
        if let Some(at) = self.paused_at.take() {
            self.parked = self.parked.saturating_add(self.now.saturating_sub(at));
        }
    }

    pub fn paused(&self) -> bool {
        self.paused_at.is_some()
    }

    pub fn elapsed(&self) -> u64 {
        let live = self
            .paused_at
            .map(|at| self.now.saturating_sub(at))
            .unwrap_or(0);
        self.now
            .saturating_sub(self.started)
            .saturating_sub(self.parked.saturating_add(live))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odd_edges_shrink_and_huge_selections_are_rejected() {
        assert_eq!(
            frame_size(Region {
                x: 5,
                y: 7,
                w: 101,
                h: 80
            }),
            Ok(Region {
                x: 5,
                y: 7,
                w: 100,
                h: 80
            })
        );
        assert_eq!(
            frame_size(Region {
                x: 0,
                y: 0,
                w: 1,
                h: 80
            }),
            Err("recordLarge")
        );
        assert_eq!(
            frame_size(Region {
                x: 0,
                y: 0,
                w: 4000,
                h: 3000
            }),
            Err("recordLarge")
        );
    }

    #[test]
    fn pause_freezes_the_timeline_and_resume_continues() {
        let mut clock = Clock::start(1_000);
        clock.seek(1_500);
        assert_eq!(clock.elapsed(), 500);
        clock.pause(1_500);
        clock.seek(1_900);
        assert!(clock.paused());
        assert_eq!(clock.elapsed(), 500);
        clock.pause(1_950);
        assert_eq!(clock.elapsed(), 500);
        clock.resume(2_000);
        clock.seek(2_250);
        assert!(!clock.paused());
        assert_eq!(clock.elapsed(), 750);
    }
}
