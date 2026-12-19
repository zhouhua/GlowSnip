//! Local capture history. A committed index references only complete, encrypted
//! pairs. No caller supplies a path or receives the desktop capture.
use super::*;
use tauri::Manager;
pub mod files;
use crate::pin_store::{now, remove, write};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf, sync::MutexGuard};

const DAY: u64 = 86_400_000;
const MB: u64 = 1_000_000;
const HISTORY_KEY: u64 = 1 << 63;
const INDEX_TAG: &[u8] = b"GlowSnip history 1\0";

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Policy {
    enabled: bool,
    days: u32,
    mb: u32,
    #[serde(default)]
    exclude: Vec<String>,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            enabled: true,
            days: 7,
            mb: 500,
            exclude: Vec::new(),
        }
    }
}
impl Policy {
    fn valid(&self) -> bool {
        matches!(self.days, 1 | 7 | 14 | 30 | 90)
            && matches!(self.mb, 100 | 500 | 1000 | 2000)
            && self.exclude.len() <= 32
            && self.exclude.iter().all(|app| {
                let name = app.trim();
                !name.is_empty()
                    && name.chars().count() <= 200
                    && !name.chars().any(char::is_control)
            })
    }
    pub fn excludes(&self, app: &str) -> bool {
        let app = app.trim();
        !app.is_empty()
            && self
                .exclude
                .iter()
                .any(|item| item.trim().eq_ignore_ascii_case(app))
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Entry {
    id: u64,
    created: u64,
    width: u32,
    height: u32,
    bytes: u64,
    favorite: bool,
    title: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    ocr: String,
    #[serde(default)]
    ocr_ready: bool,
    kind: Kind,
    #[serde(default)]
    source: String,
}
#[derive(Clone, Copy, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Copy,
    Save,
    Edit,
    Import,
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Catalog {
    #[serde(default)]
    colors: Vec<(u32, bool)>,
    policy: Policy,
    items: Vec<Entry>,
}
impl Catalog {
    fn get(&self, id: u64) -> Result<&Entry> {
        self.items.iter().find(|i| i.id == id).ok_or("stale")
    }
    fn prune(&mut self, time: u64) {
        let mut used = 0;
        let mut over = false;
        self.items
            .sort_by_key(|e| std::cmp::Reverse((e.created, e.id)));
        self.items.retain(|e| {
            if e.favorite {
                return true;
            }
            if time.saturating_sub(e.created) >= u64::from(self.policy.days) * DAY {
                return false;
            }
            used += e.bytes;
            over |= used > u64::from(self.policy.mb) * MB;
            !over
        });
    }
}

pub struct Library {
    root: PathBuf,
    catalog: Catalog,
    draft: Option<(Option<u64>, Session)>,
}
impl Library {
    fn open(root: PathBuf) -> Result<Self> {
        fs::create_dir_all(&root).map_err(|_| "storage")?;
        let catalog: Catalog = match fs::read(root.join("catalog.enc")) {
            Ok(bytes) => {
                let data = vault::protect(&bytes, false)?;
                serde_json::from_slice(data.strip_prefix(INDEX_TAG).ok_or("storage")?)
                    .map_err(|_| "storage")?
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Catalog::default(),
            Err(_) => return Err("storage"),
        };
        if !catalog.policy.valid() {
            return Err("storage");
        }
        let mut lib = Self {
            root,
            catalog,
            draft: None,
        };
        lib.prune(now())?;
        lib.index_missing()?;
        Ok(lib)
    }
    fn index_text(image: &image::RgbaImage) -> String {
        if cfg!(feature = "smoke-test") {
            return String::new();
        }
        crate::ocr::recognize(image)
            .unwrap_or_default()
            .into_iter()
            .map(|line| line.text)
            .collect::<Vec<_>>()
            .join("\n")
            .chars()
            .take(20_000)
            .collect()
    }
    fn index_missing(&mut self) -> Result<()> {
        let pending = self
            .catalog
            .items
            .iter()
            .filter(|item| !item.ocr_ready)
            .map(|item| item.id)
            .collect::<Vec<_>>();
        if pending.is_empty() {
            return Ok(());
        }
        let mut next = self.catalog.clone();
        for id in pending {
            let Ok(doc) = self.load(id, id) else {
                continue;
            };
            let Ok(rendered) = doc.render(doc.edit.revision) else {
                continue;
            };
            if let Some(entry) = next.items.iter_mut().find(|item| item.id == id) {
                entry.ocr = Self::index_text(&rendered);
                entry.ocr_ready = true;
            }
        }
        self.publish(next)
    }
    fn file(&self, id: u64, ext: &str) -> PathBuf {
        self.root.join(format!("{id}.{ext}"))
    }
    fn erase(&self, id: u64) -> Result<()> {
        remove(&self.file(id, "thumb"))?;
        remove(&self.file(id, "image"))
    }
    fn publish(&mut self, next: Catalog) -> Result<()> {
        let mut data = INDEX_TAG.to_vec();
        serde_json::to_writer(&mut data, &next).map_err(|_| "storage")?;
        write(
            &self.root.join("catalog.enc"),
            &vault::protect(&data, true)?,
        )?;
        let previous = std::mem::replace(&mut self.catalog, next);
        let live = self
            .catalog
            .items
            .iter()
            .map(|e| e.id)
            .collect::<std::collections::HashSet<_>>();
        if self
            .draft
            .as_ref()
            .is_some_and(|(id, _)| id.is_some_and(|key| !live.contains(&key)))
        {
            self.draft = None
        }
        for item in previous.items {
            if !live.contains(&item.id) {
                self.erase(item.id)?;
            }
        }
        Ok(())
    }
    fn prune(&mut self, time: u64) -> Result<()> {
        let mut next = self.catalog.clone();
        next.prune(time);
        if next.items.len() != self.catalog.items.len() {
            self.publish(next)?
        }
        Ok(())
    }
    fn insert(&mut self, doc: &Session, kind: Kind, time: u64) -> Result<()> {
        self.insert_from(doc, kind, time, "").map(|_| ())
    }
    fn insert_id(&mut self, doc: &Session, kind: Kind, time: u64) -> Result<u64> {
        self.insert_from(doc, kind, time, "")
    }
    fn insert_from(&mut self, doc: &Session, kind: Kind, time: u64, source: &str) -> Result<u64> {
        if !self.catalog.policy.enabled && !matches!(kind, Kind::Edit | Kind::Import) {
            return Ok(0);
        }
        let mut id = time * 1000;
        while self.file(id, "image").exists() || self.catalog.get(id).is_ok() {
            id += 1
        }
        let (width, height) = doc.image.dimensions();
        let content = vault::encode_doc(id | HISTORY_KEY, doc)?;
        let rendered = doc.render(doc.edit.revision)?;
        let ratio = (512. / width as f64).min(320. / height as f64).min(1.);
        let thumb = image::imageops::thumbnail(
            &rendered,
            ((width as f64 * ratio).round() as u32).max(1),
            ((height as f64 * ratio).round() as u32).max(1),
        );
        let mut data = id.to_le_bytes().to_vec();
        data.extend(session::png(&thumb)?);
        let preview = vault::protect(&data, true)?;
        let bytes = (content.len() + preview.len()) as u64;
        if bytes > u64::from(self.catalog.policy.mb) * MB {
            return Err("historyFull");
        }
        let mut next = self.catalog.clone();
        next.items.push(Entry {
            id,
            created: time,
            width,
            height,
            bytes,
            kind,
            favorite: false,
            title: String::new(),
            tags: vec![],
            ocr: Self::index_text(&rendered),
            ocr_ready: true,
            source: source.trim().chars().take(200).collect(),
        });
        next.prune(time);
        if next.get(id).is_err() {
            return Err("historyFull");
        }
        let result = (|| {
            write(&self.file(id, "image"), &content)?;
            write(&self.file(id, "thumb"), &preview)?;
            self.publish(next)
        })();
        if result.is_err() && self.catalog.get(id).is_err() {
            let _ = self.erase(id);
        }
        result.map(|_| id)
    }
    fn load(&self, id: u64, session: u64) -> Result<Session> {
        let item = self.catalog.get(id)?;
        let bytes = fs::read(self.file(id, "image")).map_err(|_| "storage")?;
        let s = vault::decode_doc(id | HISTORY_KEY, session, &bytes)?;
        if s.image.dimensions() != (item.width, item.height) {
            return Err("storage");
        }
        Ok(s)
    }
    fn thumbnail(&self, id: u64) -> Result<Vec<u8>> {
        self.catalog.get(id)?;
        let bytes = fs::read(self.file(id, "thumb")).map_err(|_| "storage")?;
        let decrypted = vault::protect(&bytes, false)?;
        Ok(decrypted
            .strip_prefix(&id.to_le_bytes())
            .ok_or("storage")?
            .to_vec())
    }
    fn update(&mut self, action: Change) -> Result<Catalog> {
        let mut next = self.catalog.clone();
        match action {
            Change::Batch { ids, action, .. } => files::batch(&mut next, &ids, action)?,

            Change::List => {
                self.prune(now())?;
                self.index_missing()?;
                return Ok(self.catalog.clone());
            }
            Change::Settings { policy } if policy.valid() => next.policy = policy,
            Change::Delete { id, .. } => {
                next.get(id)?;
                next.items.retain(|e| e.id != id);
            }
            Change::Clear => next.items.retain(|e| e.favorite),
            Change::Favorite { id, value } => {
                next.items
                    .iter_mut()
                    .find(|e| e.id == id)
                    .ok_or("stale")?
                    .favorite = value
            }
            Change::Rename { id, title } if title.chars().count() <= 100 => {
                next.items
                    .iter_mut()
                    .find(|e| e.id == id)
                    .ok_or("stale")?
                    .title = title.trim().to_owned()
            }
            _ => return Err("invalid"),
        }
        next.prune(now());
        self.publish(next)?;
        Ok(self.catalog.clone())
    }
}

#[derive(Default)]
pub struct History(Mutex<Option<Library>>);
impl History {
    fn library(&self, app: &AppHandle) -> Result<MutexGuard<'_, Option<Library>>> {
        let mut lock = self.0.lock().map_err(|_| "storage")?;
        if lock.is_none() {
            if cfg!(feature = "smoke-test") {
                return Err("denied");
            }
            let root = app
                .path()
                .app_local_data_dir()
                .map_err(|_| "storage")?
                .join("history-v1");
            *lock = Some(Library::open(root)?);
        }
        Ok(lock)
    }
    pub fn paused(&self) -> bool {
        self.0
            .try_lock()
            .is_ok_and(|slot| slot.as_ref().is_some_and(|l| !l.catalog.policy.enabled))
    }
    pub fn edit(&self, id: u64, revision: u64, action: Action) -> Result<Edit> {
        if matches!(action, Action::Select(_)) {
            return Err("invalid");
        }
        let mut lock = self.0.lock().map_err(|_| "storage")?;
        let (_, doc) = lock
            .as_mut()
            .and_then(|l| l.draft.as_mut())
            .filter(|(_, doc)| doc.id == id)
            .ok_or("stale")?;
        doc.apply(revision, action)
    }
}
pub(crate) fn rendered(app: &AppHandle, id: u64, revision: u64) -> Result<image::RgbaImage> {
    with(app, |lib| {
        let (_, doc) = lib
            .draft
            .as_ref()
            .filter(|(_, doc)| doc.id == id)
            .ok_or("stale")?;
        doc.render(revision)
    })
}
fn with<T>(app: &AppHandle, f: impl FnOnce(&mut Library) -> Result<T>) -> Result<T> {
    let state = app.state::<History>();
    let mut slot = state.library(app)?;
    f(slot.as_mut().ok_or("storage")?)
}
#[derive(serde::Serialize)]
pub struct ShotMeta {
    id: u64,
    created: u64,
    width: u32,
    height: u32,
    favorite: bool,
    title: String,
    source: String,
}
pub fn mcp_shots(app: &AppHandle, query: &str, limit: usize) -> Result<Vec<ShotMeta>> {
    with(app, |lib| {
        lib.index_missing()?;
        let needle = query.trim().to_lowercase();
        let mut items = Vec::new();
        for item in &lib.catalog.items {
            if !needle.is_empty()
                && !item.title.to_lowercase().contains(&needle)
                && !item.source.to_lowercase().contains(&needle)
                && !item.ocr.to_lowercase().contains(&needle)
            {
                continue;
            }
            items.push(ShotMeta {
                id: item.id,
                created: item.created,
                width: item.width,
                height: item.height,
                favorite: item.favorite,
                title: item.title.clone(),
                source: item.source.clone(),
            });
            if items.len() >= limit {
                break;
            }
        }
        Ok(items)
    })
}
pub fn mcp_png(app: &AppHandle, id: u64) -> Result<Vec<u8>> {
    with(app, |lib| {
        let doc = lib.load(id, 0)?;
        session::png(&doc.render(0)?)
    })
}
pub fn keep_favorite(app: &AppHandle, doc: Session) -> Result<()> {
    with(app, |lib| {
        let id = lib.insert_id(&doc, Kind::Import, now())?;
        if id == 0 {
            return Err("historyWrite");
        }
        lib.update(Change::Favorite { id, value: true })
    })?;
    let _ = app.emit_to("main", "history-changed", ());
    Ok(())
}
pub fn excluded(app: &AppHandle, source: &str) -> bool {
    with(app, |lib| Ok(lib.catalog.policy.excludes(source))).unwrap_or(false)
}
pub fn completed(app: &AppHandle, doc: Session, kind: Kind, source: &str) -> u64 {
    let result = with(app, |lib| lib.insert_from(&doc, kind, now(), source));
    let _ = app.emit_to("main", "history-changed", ());
    match result {
        Ok(id) => id,
        Err(e) => {
            let _ = app.emit_to(
                "main",
                "failure",
                if e == "historyFull" {
                    e
                } else {
                    "historyWrite"
                },
            );
            0
        }
    }
}
pub(crate) fn draft_origin(app: &AppHandle, id: u64) -> Option<u64> {
    with(app, |lib| {
        let (origin, _) = lib
            .draft
            .as_ref()
            .filter(|(_, doc)| doc.id == id)
            .ok_or("stale")?;
        Ok(*origin)
    })
    .ok()
    .flatten()
}
pub fn cleanup(app: &AppHandle) {
    std::thread::spawn({
        let app = app.clone();
        move || loop {
            std::thread::sleep(std::time::Duration::from_secs(60));
            // Never retry a refused keychain prompt on a background timer.
            let state = app.state::<History>();
            let changed = {
                let Ok(mut slot) = state.0.lock() else { return };
                let Some(lib) = slot.as_mut() else { continue };
                let n = lib.catalog.items.len();
                let _ = lib.prune(now());
                n != lib.catalog.items.len()
            };
            if changed {
                let _ = app.emit_to("main", "history-changed", ());
            }
        }
    });
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Change {
    Batch {
        ids: Vec<u64>,
        action: files::Batch,
        #[serde(default)]
        drop_ai: bool,
    },
    List,
    Clear,
    Settings {
        policy: Policy,
    },
    Favorite {
        id: u64,
        value: bool,
    },
    Delete {
        id: u64,
        #[serde(default)]
        drop_ai: bool,
    },
    Rename {
        id: u64,
        title: String,
    },
}
#[tauri::command]
pub async fn history(window: WebviewWindow, change: Change) -> Result<Catalog> {
    home(&window)?;
    let drop = match &change {
        Change::Delete { id, drop_ai: true } => vec![*id],
        Change::Batch {
            ids,
            action: files::Batch::Delete,
            drop_ai: true,
        } => ids.clone(),
        _ => Vec::new(),
    };
    let app = window.app_handle().clone();
    let catalog = with(&app, |lib| lib.update(change))?;
    if !drop.is_empty() {
        if let Ok(dir) = crate::ai::store_dir(&app) {
            for id in drop {
                if catalog.get(id).is_err() {
                    let _ = crate::ai::delete_history(&dir, id);
                }
            }
        }
    }
    Ok(catalog)
}
#[derive(serde::Serialize)]
pub struct HistoryText {
    id: u64,
    title: String,
    text: String,
}
#[tauri::command]
pub async fn history_texts(window: WebviewWindow, ids: Vec<u64>) -> Result<Vec<HistoryText>> {
    home(&window)?;
    if ids.is_empty() || ids.len() > 50 {
        return Err("ocr");
    }
    with(window.app_handle(), |lib| {
        lib.index_missing()?;
        ids.into_iter()
            .map(|id| {
                let entry = lib.catalog.get(id)?;
                Ok(HistoryText {
                    id,
                    title: entry.title.clone(),
                    text: entry.ocr.clone(),
                })
            })
            .collect()
    })
}
#[tauri::command]
pub async fn history_image(window: WebviewWindow, id: u64, thumbnail: bool) -> Result<Response> {
    home(&window)?;
    with(window.app_handle(), |lib| {
        if thumbnail {
            return lib.thumbnail(id).map(Response::new);
        }
        let doc = lib.load(id, 0)?;
        Ok(Response::new(session::png(&doc.render(0)?)?))
    })
}
#[tauri::command]
pub async fn history_drag(window: WebviewWindow, id: u64) -> Result<()> {
    home(&window)?;
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let png = with(window.app_handle(), |lib| {
        let doc = lib.load(id, 0)?;
        session::png(&doc.render(0)?)
    })?;
    let dir = window
        .app_handle()
        .path()
        .app_cache_dir()
        .map_err(|_| "storage")?
        .join("drag");
    fs::create_dir_all(&dir).map_err(|_| "storage")?;
    let path = dir.join(format!("{id}.png"));
    fs::write(&path, png).map_err(|_| "storage")?;
    crate::dragout::start(&window, &path)
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Output {
    Copy,
    Save,
    Pin,
}
#[tauri::command]
pub async fn history_output(window: WebviewWindow, id: u64, action: Output) -> Result<()> {
    home(&window)?;
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let app = window.app_handle();
    let doc = with(app, |l| {
        l.load(
            id,
            app.state::<Desktop>().next.fetch_add(1, Ordering::Relaxed) + 1,
        )
    })?;
    match action {
        Output::Copy => copy_image(&doc.render(0)?),
        Output::Pin => pin::from_history(app, doc).await,
        Output::Save => {
            let path = crate::output::choose_path(&window, crate::output::Format::Png).await?;
            let png = session::png(&doc.render(0)?)?;
            with(app, |l| {
                l.catalog.get(id)?;
                fs::write(&path, png).map_err(|_| "save")
            })?;
            crate::output::remember(app, &path);
            Ok(())
        }
    }
}

#[derive(Serialize)]
pub struct Draft {
    id: u64,
    edit: Edit,
}
#[tauri::command]
pub async fn history_begin(window: WebviewWindow, id: u64) -> Result<Draft> {
    home(&window)?;
    let app = window.app_handle();
    with(app, |lib| {
        let token = app.state::<Desktop>().next.fetch_add(1, Ordering::Relaxed) + 1;
        let doc = lib.load(id, token)?;
        let edit = doc.edit.clone();
        lib.draft = Some((Some(id), doc));
        Ok(Draft { id: token, edit })
    })
}
#[tauri::command]
pub async fn history_pixels(window: WebviewWindow, id: u64) -> Result<Response> {
    home(&window)?;
    with(window.app_handle(), |lib| {
        let (_, doc) = lib
            .draft
            .as_ref()
            .filter(|(_, d)| d.id == id)
            .ok_or("stale")?;
        Ok(Response::new(doc.image.as_raw().clone()))
    })
}
#[tauri::command]
pub async fn history_finish(window: WebviewWindow, id: u64, revision: Option<u64>) -> Result<()> {
    home(&window)?;
    with(window.app_handle(), |lib| {
        if revision.is_none() && lib.draft.is_none() {
            return Ok(());
        }
        let (origin, doc) = lib
            .draft
            .as_ref()
            .filter(|(_, d)| d.id == id)
            .ok_or("stale")?;
        if let Some(rev) = revision {
            let safe = pin::snapshot(doc, rev)?;
            lib.insert(
                &safe,
                if origin.is_none() {
                    Kind::Import
                } else {
                    Kind::Edit
                },
                now(),
            )?;
        }
        lib.draft = None;
        Ok(())
    })
}

#[cfg(feature = "smoke-test")]
pub fn fixture_init(app: &AppHandle) -> Result<()> {
    let dir = std::env::temp_dir().join(format!(
        "glowsnip-test-history-{}-{}",
        std::process::id(),
        now()
    ));
    fs::create_dir(&dir).map_err(|_| "storage")?;
    *app.state::<History>().0.lock().map_err(|_| "storage")? = Some(Library::open(dir)?);
    Ok(())
}

#[cfg(feature = "smoke-test")]
pub fn fixture_check(app: &AppHandle) -> Result<()> {
    with(app, |lib| {
        let [item] = lib.catalog.items.as_slice() else {
            return Err("invalid");
        };
        let doc = lib.load(item.id, 88)?;
        if Library::open(lib.root.clone())?.catalog.colors != [(0xd5e4ff, true)]
            || !item.favorite
            || item.tags != ["QA"]
            || !doc.edit.marks.is_empty()
            || doc.image.get_pixel(270, 130).0 != [26, 29, 44, 255]
        {
            return Err("invalid");
        }
        fs::remove_dir_all(&lib.root).map_err(|_| "storage")
    })
}

pub fn color_change(app: &AppHandle, c: u32, action: &str) -> Result<()> {
    with(app, |lib| {
        let mut next = lib.catalog.clone();
        let colors = &mut next.colors;
        let index = colors.iter().position(|v| v.0 == c);
        match action {
            "pick" => {
                let fav = index.map(|i| colors.remove(i).1).unwrap_or(false);
                if !next.policy.enabled && !fav {
                    return Ok(());
                }
                colors.insert(0, (c, fav));
            }
            "star" => {
                let i = index.ok_or("stale")?;
                colors[i].1 = !colors[i].1
            }
            "remove" => {
                colors.remove(index.ok_or("stale")?);
            }
            "copy" => return index.map(|_| ()).ok_or("stale"),
            _ => return Err("invalid"),
        }
        let mut count = 0;
        colors.retain(|(_, star)| {
            if *star {
                return true;
            }
            count += 1;
            count <= 24
        });
        lib.publish(next)
    })?;
    if action != "copy" {
        let _ = app.emit_to("main", "history-changed", ());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{Mark, Tool};
    use image::{Rgba, RgbaImage};
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "history-fixture-{}-{}",
                std::process::id(),
                std::thread::current().name().unwrap().replace(':', "_")
            ));
            fs::create_dir(&path).unwrap();
            Temp(path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn safe_doc() -> Session {
        let mut source = Session::new(1, RgbaImage::from_pixel(32, 32, Rgba([1, 2, 3, 255])));
        source
            .apply(
                0,
                Action::Select(Region {
                    x: 4,
                    y: 4,
                    w: 24,
                    h: 24,
                }),
            )
            .unwrap();
        for (tool, pts) in [
            (Tool::Cover, [[6, 6], [14, 14]]),
            (Tool::Box, [[16, 16], [25, 25]]),
        ] {
            source
                .apply(
                    source.edit.revision,
                    Action::Draw(Mark {
                        tool,
                        points: pts.to_vec(),
                        weight: 2,
                        color: 0x334455,
                        text: None,
                        fill: None,
                        breaks: vec![],
                    }),
                )
                .unwrap();
        }
        pin::snapshot(&source, source.edit.revision).unwrap()
    }
    fn item(id: u64, age: u64, mb: u64, favorite: bool) -> Entry {
        Entry {
            id,
            created: 100 * DAY - age,
            width: 1,
            height: 1,
            title: String::new(),
            tags: vec![],
            ocr: String::new(),
            ocr_ready: true,
            bytes: mb * MB,
            kind: Kind::Save,
            favorite,
            source: String::new(),
        }
    }
    #[test]
    fn quota_is_oldest_first_and_favorites_are_exempt_from_both_limits() {
        let mut c = Catalog {
            colors: vec![],
            policy: Policy::default(),
            items: vec![
                item(1, DAY, 1, false),
                item(4, 80 * DAY, 900, true),
                item(2, 1000, 450, false),
                item(3, 0, 60, false),
            ],
        };
        c.prune(100 * DAY);
        assert_eq!(c.items.iter().map(|e| e.id).collect::<Vec<_>>(), [3, 4]);
        c.items = vec![item(5, 7 * DAY, 1, false), item(6, 7 * DAY - 1, 500, false)];
        c.prune(100 * DAY);
        assert_eq!(c.items.len(), 1);
        assert_eq!(c.items[0].id, 6);
    }
    #[test]
    fn reopen_only_contains_redacted_crop_and_editable_shapes() {
        let tmp = Temp::new();
        let mut lib = Library::open(tmp.0.clone()).unwrap();
        lib.insert(&safe_doc(), Kind::Copy, now()).unwrap();
        let id = lib.catalog.items[0].id;
        let secret = "synthetic-private-title";
        lib.update(Change::Rename {
            id,
            title: secret.into(),
        })
        .unwrap();
        for path in [
            tmp.0.join("catalog.enc"),
            lib.file(id, "image"),
            lib.file(id, "thumb"),
        ] {
            let data = fs::read(path).unwrap();
            assert!(!data.windows(secret.len()).any(|p| p == secret.as_bytes()));
            assert!(!data.starts_with(b"\x89PNG"));
        }
        drop(lib);
        let lib = Library::open(tmp.0.clone()).unwrap();
        assert_eq!(lib.catalog.get(id).unwrap().title, secret);
        let mut d = lib.load(id, 9).unwrap();
        assert_eq!(d.image.dimensions(), (24, 24));
        assert_eq!(d.edit.marks.len(), 1);
        assert_eq!(d.edit.marks[0].tool, Tool::Box);
        assert_eq!(d.apply(0, Action::Undo).unwrap_err(), "empty");
        let preview = image::load_from_memory(&lib.thumbnail(id).unwrap())
            .unwrap()
            .into_rgba8();
        assert_eq!(preview, d.render(0).unwrap());
        d.apply(0, Action::Delete(0)).unwrap();
        assert_eq!(d.render(1).unwrap().get_pixel(4, 4).0, [51, 68, 85, 255]);
    }
    #[test]
    fn clear_spares_favorites_and_separate_files_pause_survives_restart() {
        let tmp = Temp::new();
        let mut lib = Library::open(tmp.0.clone()).unwrap();
        let other = tmp.0.join("saved.png");
        fs::write(&other, b"fixture").unwrap();
        for kind in [Kind::Copy, Kind::Save] {
            lib.insert(&safe_doc(), kind, now()).unwrap();
        }
        let id = lib.catalog.items[0].id;
        let stale = lib.catalog.items[1].id;
        lib.draft = Some((Some(stale), lib.load(stale, 44).unwrap()));
        lib.update(Change::Favorite { id, value: true }).unwrap();
        lib.update(Change::Clear).unwrap();
        assert!(lib.draft.is_none());
        assert_eq!(lib.catalog.items.len(), 1);
        assert!(lib.catalog.items[0].favorite);
        assert!(!lib.file(stale, "thumb").exists() && !lib.file(stale, "image").exists());
        assert!(lib.load(stale, 4).is_err());
        lib.update(Change::Settings {
            policy: Policy {
                enabled: false,
                ..Policy::default()
            },
        })
        .unwrap();
        let mut lib = Library::open(tmp.0.clone()).unwrap();
        lib.insert(&safe_doc(), Kind::Copy, now()).unwrap();
        assert_eq!(lib.catalog.items.len(), 1);
        lib.update(Change::Delete { id, drop_ai: false }).unwrap();
        assert!(lib.catalog.items.is_empty());
        assert_eq!(fs::read(other).unwrap(), b"fixture");
    }
    #[test]
    fn tampered_index_never_replaces_history_with_empty_state() {
        let tmp = Temp::new();
        let mut lib = Library::open(tmp.0.clone()).unwrap();
        lib.insert(&safe_doc(), Kind::Save, now()).unwrap();
        let file = lib.file(lib.catalog.items[0].id, "image");
        fs::write(tmp.0.join("catalog.enc"), b"corrupt").unwrap();
        assert!(Library::open(tmp.0.clone()).is_err());
        assert!(file.exists());
    }
    #[test]
    fn ocr_index_is_encrypted_backfilled_and_removed_with_the_record() {
        let tmp = Temp::new();
        let mut lib = Library::open(tmp.0.clone()).unwrap();
        lib.insert(&safe_doc(), Kind::Save, now()).unwrap();
        let id = lib.catalog.items[0].id;
        let secret = "fixture-ocr-secret";
        let mut next = lib.catalog.clone();
        next.items[0].ocr = secret.into();
        next.items[0].ocr_ready = false;
        lib.publish(next).unwrap();
        let data = fs::read(tmp.0.join("catalog.enc")).unwrap();
        assert!(!data.windows(secret.len()).any(|p| p == secret.as_bytes()));
        drop(lib);
        let lib = Library::open(tmp.0.clone()).unwrap();
        assert!(lib.catalog.items[0].ocr_ready);
        assert_ne!(lib.catalog.items[0].ocr, secret);
        let mut lib = lib;
        lib.update(Change::Delete { id, drop_ai: false }).unwrap();
        assert!(lib.catalog.items.is_empty());
        assert!(!lib.file(id, "image").exists() && !lib.file(id, "thumb").exists());
        let leftover = tmp.0.join(format!("{id}.ocr"));
        assert!(!leftover.exists());
    }

    #[test]
    fn excluded_apps_are_remembered_and_matched_without_case() {
        let mut policy = Policy::default();
        policy.exclude.push("com.example.Secret".into());
        assert!(policy.valid());
        assert!(policy.excludes("com.example.secret"));
        assert!(!policy.excludes("com.example.other"));
        policy.exclude.push("\n".into());
        assert!(!policy.valid());
    }

    #[test]
    fn source_app_roundtrips_and_old_records_stay_blank() {
        let old = r#"{"id":1,"created":1000,"width":20,"height":10,"bytes":42,"favorite":false,"title":"fixture","kind":"copy"}"#;
        let item: Entry = serde_json::from_str(old).unwrap();
        assert!(item.source.is_empty());
        let tmp = Temp::new();
        let mut lib = Library::open(tmp.0.clone()).unwrap();
        lib.insert_from(&safe_doc(), Kind::Copy, now(), "ChatApp")
            .unwrap();
        let id = lib.catalog.items[0].id;
        assert_eq!(lib.catalog.items[0].source, "ChatApp");
        drop(lib);
        let lib = Library::open(tmp.0.clone()).unwrap();
        assert_eq!(lib.catalog.get(id).unwrap().source, "ChatApp");
    }
}
