//! Accessibility boxes on a frozen display. Missing permission yields no boxes.
use crate::session::Region;

const MAX: usize = 96;

pub fn regions(display: u32, origin: (i32, i32), width: u32, height: u32) -> Vec<Region> {
    #[cfg(target_os = "macos")]
    let mut out = {
        let _ = origin;
        if !crate::platform::accessibility() {
            Vec::new()
        } else {
            extern "C" {
                fn gs_ax_regions(
                    display: u32,
                    width: u32,
                    height: u32,
                    out: *mut Region,
                    cap: usize,
                ) -> usize;
            }
            let mut buf = vec![
                Region {
                    x: 0,
                    y: 0,
                    w: 0,
                    h: 0,
                };
                MAX
            ];
            let n = unsafe { gs_ax_regions(display, width, height, buf.as_mut_ptr(), buf.len()) };
            buf.truncate(n.min(MAX));
            buf
        }
    };
    #[cfg(windows)]
    let mut out = {
        let _ = display;
        windows_regions(origin, width, height)
    };
    #[cfg(not(any(target_os = "macos", windows)))]
    let mut out = {
        let _ = (display, origin, width, height);
        Vec::new()
    };
    out.retain(|r| r.inside(width, height) && r.w >= 12 && r.h >= 12);
    out.truncate(MAX);
    out
}

pub fn merge(mut contents: Vec<Region>, extra: Vec<Region>) -> Vec<Region> {
    for item in extra {
        if contents.iter().any(|r| {
            r.x.abs_diff(item.x) <= 2
                && r.y.abs_diff(item.y) <= 2
                && r.w.abs_diff(item.w) <= 4
                && r.h.abs_diff(item.h) <= 4
        }) {
            continue;
        }
        contents.push(item);
    }
    contents.sort_by_key(|r| r.w.saturating_mul(r.h));
    contents.truncate(96);
    contents
}

#[cfg(windows)]
fn windows_regions(origin: (i32, i32), width: u32, height: u32) -> Vec<Region> {
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    };
    use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation, TreeScope_Descendants};
    let mut out = Vec::new();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(automation) = CoCreateInstance::<_, IUIAutomation>(
            &CUIAutomation,
            None,
            CLSCTX_INPROC_SERVER,
        ) else {
            return out;
        };
        let Ok(root) = automation.GetRootElement() else {
            return out;
        };
        let Ok(cond) = automation.CreateTrueCondition() else {
            return out;
        };
        let Ok(found) = root.FindAll(TreeScope_Descendants, &cond) else {
            return out;
        };
        let Ok(count) = found.Length() else {
            return out;
        };
        for i in 0..count.min(400) {
            let Ok(node) = found.GetElement(i) else {
                continue;
            };
            let Ok(rect) = node.CurrentBoundingRectangle() else {
                continue;
            };
            let left = rect.left.max(origin.0);
            let top = rect.top.max(origin.1);
            let right = rect.right.min(origin.0 + width as i32);
            let bottom = rect.bottom.min(origin.1 + height as i32);
            if right - left < 12 || bottom - top < 12 {
                continue;
            }
            if (right - left) as u32 >= width && (bottom - top) as u32 >= height {
                continue;
            }
            out.push(Region {
                x: (left - origin.0) as u32,
                y: (top - origin.1) as u32,
                w: (right - left) as u32,
                h: (bottom - top) as u32,
            });
            if out.len() >= MAX {
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_keeps_smaller_unique_boxes() {
        let a = Region {
            x: 10,
            y: 10,
            w: 40,
            h: 20,
        };
        let b = Region {
            x: 11,
            y: 10,
            w: 40,
            h: 20,
        };
        let c = Region {
            x: 80,
            y: 40,
            w: 30,
            h: 30,
        };
        let merged = merge(vec![a], vec![b, c]);
        assert_eq!(merged.len(), 2);
        assert!(merged.iter().any(|r| r.x == 80 && r.y == 40));
    }
}
