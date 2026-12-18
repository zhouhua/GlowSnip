// Only committed, cropped documents reach this store. Layout changes never
// rewrite large pixel buffers and no undo or in-progress edits are serialized.
use crate::{
    session::{self, Mark, Region, Result, Session},
    vault,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const WEEK: u64 = 7 * 24 * 60 * 60 * 1000;
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Preferences {
    pub restore: bool,
    pub recent: bool,
    pub snap: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            restore: true,
            recent: true,
            snap: true,
        }
    }
}
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq)]
pub struct Layout {
    pub key: u64,
    pub pos: [i32; 2],
    pub original: [u32; 2],
    pub zoom: f64,
    pub alpha: f64,
    pub top: bool,
    pub locked: bool,
    pub through: bool,
    pub expanded: Option<[i32; 2]>,
    pub closed: Option<u64>,
}
impl Layout {
    pub fn new(pos: [i32; 2], original: [u32; 2]) -> Self {
        Self {
            key: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_micros() as u64,
            pos,
            original,
            zoom: 1.,
            alpha: 1.,
            top: true,
            locked: false,
            through: false,
            expanded: None,
            closed: None,
        }
    }
    fn valid(self) -> bool {
        self.original.iter().all(|n| (1..=65536).contains(n))
            && (0.1..=5.).contains(&self.zoom)
            && (0.2..=1.).contains(&self.alpha)
    }
}
pub struct Archive {
    root: PathBuf,
    pub prefs: Preferences,
}
fn write(path: &Path, data: &[u8]) -> Result<()> {
    let temp = path.with_extension("part");
    if fs::write(&temp, data)
        .and_then(|_| fs::rename(&temp, path))
        .is_err()
    {
        let _ = fs::remove_file(temp);
        return Err("storage");
    }
    Ok(())
}
fn remove(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("storage"),
    }
}
impl Archive {
    pub fn open(root: PathBuf) -> Result<Self> {
        fs::create_dir_all(&root).map_err(|_| "storage")?;
        let prefs = match fs::read(root.join("settings.json")) {
            Ok(data) => serde_json::from_slice(&data).map_err(|_| "storage")?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Preferences::default(),
            Err(_) => return Err("storage"),
        };
        let archive = Self { root, prefs };
        archive.prune(now(), false)?;
        Ok(archive)
    }
    fn file(&self, key: u64, ext: &str) -> PathBuf {
        self.root.join(format!("{key}.{ext}"))
    }
    pub fn configure(&mut self, prefs: Preferences) -> Result<()> {
        write(
            &self.root.join("settings.json"),
            &serde_json::to_vec(&prefs).map_err(|_| "storage")?,
        )?;
        self.prefs = prefs;
        self.prune(now(), false)
    }
    fn erase(&self, key: u64) -> Result<()> {
        remove(&self.file(key, "pin"))?;
        remove(&self.file(key, "json"))
    }
    pub fn record(&self, l: Layout, doc: Option<&Session>) -> Result<()> {
        let enabled = if l.closed.is_some() {
            self.prefs.recent
        } else {
            self.prefs.restore
        };
        if !enabled {
            return self.erase(l.key);
        }
        let content = self.file(l.key, "pin");
        // A close only changes retention if the committed snapshot is already saved.
        if let Some(s) = doc.filter(|_| l.closed.is_none() || !content.is_file()) {
            if s.edit.marks.iter().any(|m| m.tool.is_mask()) {
                return Err("storage");
            }
            let mut payload = serde_json::to_vec(&(l.key, &s.edit.marks)).map_err(|_| "storage")?;
            payload.push(b'\n');
            payload.extend(session::png(&s.image)?);
            write(&content, &vault::protect(&payload, true)?)?;
        }
        if !content.is_file() {
            return Err("storage");
        }
        let metadata = self.file(l.key, "json");
        if write(&metadata, &serde_json::to_vec(&l).map_err(|_| "storage")?).is_err() {
            if !metadata.exists() {
                remove(&content)?
            }
            return Err("storage");
        }
        if l.closed.is_some() {
            self.prune(now(), false)?
        }
        Ok(())
    }
    pub fn read(&self, l: Layout, id: u64) -> Result<Session> {
        use image::{ImageFormat, ImageReader, Limits};
        let path = self.file(l.key, "pin");
        if !l.valid() || fs::metadata(&path).map_err(|_| "storage")?.len() > 512 * 1024 * 1024 {
            return Err("storage");
        }
        let bytes = vault::protect(&fs::read(path).map_err(|_| "storage")?, false)?;
        let line = bytes.iter().position(|&c| c == b'\n').ok_or("storage")?;
        let (key, marks): (u64, Vec<Mark>) =
            serde_json::from_slice(&bytes[..line]).map_err(|_| "storage")?;
        if key != l.key || marks.len() > 512 {
            return Err("storage");
        }
        let mut reader =
            ImageReader::with_format(std::io::Cursor::new(&bytes[line + 1..]), ImageFormat::Png);
        let mut limits = Limits::default();
        limits.max_alloc = Some(320 * 1024 * 1024);
        reader.limits(limits);
        let image = reader.decode().map_err(|_| "storage")?.into_rgba8();
        let (w, h) = image.dimensions();
        if w == 0
            || h == 0
            || w > 64000000 / h
            || marks.iter().any(|m| m.tool.is_mask() || !m.valid(w, h))
        {
            return Err("storage");
        }
        let mut doc = Session::new(id, image);
        doc.edit.region = Some(Region { x: 0, y: 0, w, h });
        doc.edit.marks = marks;
        Ok(doc)
    }
    pub fn list(&self) -> Result<Vec<Layout>> {
        let mut items = vec![];
        for file in fs::read_dir(&self.root).map_err(|_| "storage")? {
            let path = file.map_err(|_| "storage")?.path();
            if path.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            let Some(key) = path
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| s.parse::<u64>().ok())
            else {
                continue;
            };
            if let Some(item) = fs::read(&path)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Layout>(&bytes).ok())
            {
                if item.key == key && item.valid() {
                    items.push(item)
                }
            }
        }
        items.sort_by_key(|r| std::cmp::Reverse((r.closed, r.key)));
        Ok(items)
    }
    pub fn prune(&self, time: u64, clear: bool) -> Result<()> {
        let mut kept = 0;
        for item in self.list()? {
            let discard = match item.closed {
                None => !self.prefs.restore,
                Some(t) => {
                    let expired = time.saturating_sub(t) >= WEEK;
                    if !expired {
                        kept += 1
                    }
                    clear || !self.prefs.recent || expired || kept > 20
                }
            };
            if discard {
                self.erase(item.key)?
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{Action, Tool};
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "glowsnip-test-{}-{}",
                std::process::id(),
                std::thread::current().name().unwrap().replace(':', "_")
            ));
            fs::create_dir(&root).unwrap();
            Temp(root)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn doc() -> Session {
        let mut s = Session::new(
            1,
            image::RgbaImage::from_pixel(16, 12, image::Rgba([15, 20, 25, 255])),
        );
        s.edit.region = Some(Region {
            x: 0,
            y: 0,
            w: 16,
            h: 12,
        });
        s.edit.marks.push(Mark {
            tool: Tool::Box,
            color: 0xff0000,
            weight: 2,
            text: None,
            points: vec![[1, 2], [9, 11]],
            breaks: vec![],
        });
        s
    }
    fn item(key: u64) -> Layout {
        Layout {
            key,
            ..Layout::new([-300, 50], [16, 12])
        }
    }

    #[test]
    fn disk_roundtrip_keeps_marks_and_layout_but_no_edit_history() {
        let tmp = Temp::new();
        let saved = doc();
        let mut l = item(18);
        let store = Archive::open(tmp.0.clone()).unwrap();
        store.record(l, Some(&saved)).unwrap();
        let data = fs::read(store.file(l.key, "pin")).unwrap();
        assert!(!data.windows(4).any(|s| s == b"\x89PNG"));
        l.alpha = 0.55;
        l.top = false;
        l.through = true;
        l.locked = true;
        l.expanded = Some([150, 100]);
        store.record(l, None).unwrap();
        assert_eq!(fs::read(store.file(l.key, "pin")).unwrap(), data);
        drop(store);
        let a = Archive::open(tmp.0.clone()).unwrap();
        assert_eq!(a.list().unwrap(), [l]);
        let mut restored = a.read(l, 44).unwrap();
        assert_eq!(restored.id, 44);
        assert_eq!(restored.image, saved.image);
        assert_eq!(restored.edit.marks, saved.edit.marks);
        assert_eq!(restored.apply(0, Action::Undo).unwrap_err(), "empty");
        assert_eq!(restored.render(0).unwrap(), saved.render(0).unwrap());
    }
    #[test]
    fn retention_prioritizes_open_pins_and_never_touches_user_files() {
        let tmp = Temp::new();
        let a = Archive::open(tmp.0.clone()).unwrap();
        let time = now();
        let saved = doc();
        let user = tmp.0.join("Export.png");
        fs::write(&user, b"test").unwrap();
        a.record(item(40), Some(&saved)).unwrap();
        for key in 1..=23 {
            a.record(
                Layout {
                    closed: Some(time + key),
                    ..item(key)
                },
                Some(&saved),
            )
            .unwrap();
        }
        let items = a.list().unwrap();
        assert_eq!(items.len(), 21);
        assert_eq!(items[0].key, 23);
        assert!(!a.file(3, "pin").exists());
        a.prune(time + WEEK + 20, false).unwrap();
        assert_eq!(
            a.list().unwrap().iter().map(|l| l.key).collect::<Vec<_>>(),
            [23, 22, 21, 40]
        );
        a.prune(time + WEEK + 20, true).unwrap();
        assert_eq!(a.list().unwrap(), [item(40)]);
        assert_eq!(fs::read(user).unwrap(), b"test");
    }
    #[test]
    fn opt_out_removes_only_the_disabled_category_and_survives_restart() {
        let tmp = Temp::new();
        let mut a = Archive::open(tmp.0.clone()).unwrap();
        let closed = Layout {
            closed: Some(now()),
            ..item(4)
        };
        a.record(item(7), Some(&doc())).unwrap();
        a.record(closed, Some(&doc())).unwrap();
        a.configure(Preferences {
            restore: false,
            ..a.prefs
        })
        .unwrap();
        assert_eq!(a.list().unwrap(), [closed]);
        let mut a = Archive::open(tmp.0.clone()).unwrap();
        a.record(item(7), Some(&doc())).unwrap();
        assert!(!a.file(7, "pin").exists());
        a.configure(Preferences {
            recent: false,
            ..a.prefs
        })
        .unwrap();
        a.record(closed, Some(&doc())).unwrap();
        assert!(a.list().unwrap().is_empty());
        assert!(!a.file(4, "pin").exists());
    }
    #[test]
    fn cannot_save_unflattened_masks_or_load_corrupt_and_swapped_files() {
        let tmp = Temp::new();
        let a = Archive::open(tmp.0.clone()).unwrap();
        let mut s = doc();
        a.record(item(7), Some(&s)).unwrap();
        s.edit.marks[0].tool = Tool::Cover;
        assert_eq!(a.record(item(3), Some(&s)), Err("storage"));
        fs::copy(a.file(7, "pin"), a.file(3, "pin")).unwrap();
        assert!(a.read(item(3), 1).is_err());
        fs::write(a.file(7, "pin"), b"bad").unwrap();
        assert!(a.read(item(7), 2).is_err());
    }
}
