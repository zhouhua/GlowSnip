use super::*;
use image::{ImageDecoder, ImageFormat, ImageReader, Limits};
use std::{
    collections::HashSet,
    io::{Cursor, Write},
    path::Path,
};

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Batch {
    Star,
    Delete,
    Add { tag: String },
    Remove { tag: String },
}

fn checked(catalog: &Catalog, ids: &[u64]) -> Result<HashSet<u64>> {
    let selected: HashSet<_> = ids.iter().copied().collect();
    if selected.is_empty() || selected.len() != ids.len() {
        return Err("invalid");
    }
    if catalog
        .items
        .iter()
        .filter(|e| selected.contains(&e.id))
        .count()
        != selected.len()
    {
        return Err("stale");
    }
    Ok(selected)
}
pub(super) fn batch(catalog: &mut Catalog, ids: &[u64], action: Batch) -> Result<()> {
    let selected = checked(catalog, ids)?;
    if matches!(action, Batch::Delete) {
        catalog
            .items
            .retain(|e| e.favorite || !selected.contains(&e.id));
        return Ok(());
    }
    for entry in catalog
        .items
        .iter_mut()
        .filter(|e| selected.contains(&e.id))
    {
        match &action {
            Batch::Star => entry.favorite = true,
            Batch::Add { tag } => {
                let tag = tag.trim();
                if tag.is_empty() || tag.chars().count() > 32 || tag.chars().any(char::is_control) {
                    return Err("tag");
                }
                if !entry.tags.iter().any(|s| s == tag) {
                    if entry.tags.len() >= 16 {
                        return Err("tag");
                    }
                    entry.tags.push(tag.to_owned());
                }
            }
            Batch::Remove { tag } => entry.tags.retain(|s| s != tag),
            Batch::Delete => unreachable!(),
        }
    }
    Ok(())
}

fn decode(bytes: &[u8], token: u64) -> Result<Session> {
    if bytes.len() > 64 * 1024 * 1024 {
        return Err("largeImage");
    }
    let format = image::guess_format(bytes).map_err(|_| "format")?;
    if !matches!(format, ImageFormat::Png | ImageFormat::Jpeg) {
        return Err("format");
    }
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(32768);
    limits.max_image_height = Some(32768);
    limits.max_alloc = Some(384 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|_| "format")?;
    let (w, h) = decoder.dimensions();
    if w == 0 || h == 0 || w > 64_000_000 / h {
        return Err("largeImage");
    }
    let orientation = decoder.orientation().map_err(|_| "format")?;
    let mut picture = image::DynamicImage::from_decoder(decoder).map_err(|_| "format")?;
    picture.apply_orientation(orientation);
    let mut s = Session::new(token, picture.into_rgba8());
    s.edit.region = Some(Region {
        x: 0,
        y: 0,
        w: s.image.width(),
        h: s.image.height(),
    });
    Ok(s)
}
#[tauri::command]
pub async fn import_image(
    window: WebviewWindow,
    request: tauri::ipc::Request<'_>,
) -> Result<Draft> {
    home(&window)?;
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("format");
    };
    let app = window.app_handle();
    let id = app.state::<Desktop>().next.fetch_add(1, Ordering::Relaxed) + 1;
    let doc = decode(bytes, id)?;
    with(app, |lib| {
        if lib.draft.is_some() {
            return Err("busy");
        }
        let edit = doc.edit.clone();
        lib.draft = Some((None, doc));
        Ok(Draft { id, edit })
    })
}

fn new_file(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                "exists"
            } else {
                "save"
            }
        })?;
    if file.write_all(bytes).is_err() {
        drop(file);
        let _ = fs::remove_file(path);
        return Err("save");
    }
    Ok(())
}
fn write_unique(root: &Path, id: u64, data: &[u8]) -> Result<()> {
    for i in 0..1000 {
        let suffix = if i == 0 {
            String::new()
        } else {
            format!("-{i}")
        };
        let path = root.join(format!("GlowSnip-{id}{suffix}.png"));
        match new_file(&path, data) {
            Err("exists") => continue,
            status => return status,
        }
    }
    Err("save")
}
#[derive(Serialize)]
pub struct Report {
    written: usize,
    failed: usize,
}
#[tauri::command]
pub async fn export_many(window: WebviewWindow, ids: Vec<u64>) -> Result<Report> {
    home(&window)?;
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let app = window.app_handle();
    with(app, |l| checked(&l.catalog, &ids))?;
    let folder = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .pick_folder()
        .await
        .ok_or("dismissed")?;
    let mut report = Report {
        written: 0,
        failed: 0,
    };
    for id in ids {
        let result = with(app, |l| {
            let doc = l.load(id, 0)?;
            write_unique(folder.path(), id, &session::png(&doc.render(0)?)?)
        });
        if result.is_ok() {
            report.written += 1
        } else {
            report.failed += 1
        }
    }
    Ok(report)
}

#[tauri::command]
pub async fn draft_output(
    window: WebviewWindow,
    id: u64,
    revision: u64,
    save: bool,
    quick: bool,
    output: Option<crate::output::Output>,
) -> Result<()> {
    home(&window)?;
    if cfg!(feature = "smoke-test") {
        return Err("denied");
    }
    let settings = output.unwrap_or_default();
    let destination = if save {
        Some(crate::output::destination(&window, settings.format, quick).await?)
    } else {
        None
    };
    let written = with(window.app_handle(), |l| {
        let (_, doc) = l
            .draft
            .as_ref()
            .filter(|(_, d)| d.id == id)
            .ok_or("stale")?;
        let out = doc.render(revision)?;
        if destination.is_some() {
            Ok(crate::output::encode(&out, settings)?)
        } else {
            copy_image(&crate::output::scaled(&out, settings)?)?;
            Ok(Vec::new())
        }
    })?;
    if let Some(file) = destination {
        new_file(&file, &written)?;
        crate::output::remember(window.app_handle(), &file);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};
    fn row(id: u64) -> Entry {
        Entry {
            id,
            created: now(),
            width: 20,
            height: 30,
            bytes: 150,
            favorite: id == 2,
            title: String::new(),
            kind: Kind::Copy,
            tags: vec![],
            ocr: String::new(),
            ocr_ready: true,
            source: String::new(),
        }
    }
    #[test]
    fn old_catalog_defaults_to_no_tags_and_rejects_stale_batches() {
        let old = r#"{"id":1,"created":1000,"width":20,"height":10,"bytes":42,"favorite":false,"title":"fixture","kind":"copy"}"#;
        let item: Entry = serde_json::from_str(old).unwrap();
        assert!(item.tags.is_empty());
        assert!(item.ocr.is_empty());
        assert!(!item.ocr_ready);
        assert!(item.source.is_empty());
        let mut catalog = Catalog {
            items: vec![item, row(2), row(3)],
            ..Default::default()
        };
        assert_eq!(batch(&mut catalog, &[1, 77], Batch::Star), Err("stale"));
        assert!(!catalog.items[0].favorite);
        assert_eq!(batch(&mut catalog, &[1, 1], Batch::Delete), Err("invalid"));
        batch(&mut catalog, &[1, 2], Batch::Delete).unwrap();
        assert_eq!(
            catalog.items.iter().map(|i| i.id).collect::<Vec<_>>(),
            [2, 3]
        );
    }
    #[test]
    fn tags_are_trimmed_deduplicated_and_scoped() {
        let mut c = Catalog {
            items: vec![row(1), row(2), row(3)],
            ..Default::default()
        };
        for tag in [" 项目 ", "项目"] {
            batch(&mut c, &[1, 2], Batch::Add { tag: tag.into() }).unwrap();
        }
        batch(
            &mut c,
            &[1],
            Batch::Remove {
                tag: "项目".into()
            },
        )
        .unwrap();
        assert_eq!(c.items[1].tags, ["项目"]);
        assert!(c.items[0].tags.is_empty() && c.items[2].tags.is_empty());
        assert_eq!(
            batch(&mut c, &[1], Batch::Add { tag: " ".into() }),
            Err("tag")
        );
    }
    #[test]
    fn batch_export_never_overwrites() {
        let root =
            std::env::temp_dir().join(format!("glowsnip-export-{}-{}", std::process::id(), now()));
        fs::create_dir(&root).unwrap();
        write_unique(&root, 42, b"first").unwrap();
        write_unique(&root, 42, b"second").unwrap();
        assert_eq!(fs::read(root.join("GlowSnip-42.png")).unwrap(), b"first");
        assert_eq!(fs::read(root.join("GlowSnip-42-1.png")).unwrap(), b"second");
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn decodes_local_png_and_jpeg_without_writing_history() {
        let pixels = RgbaImage::from_pixel(24, 16, Rgba([110, 40, 32, 255]));
        let png = session::png(&pixels).unwrap();
        let image = decode(&png, 7).unwrap();
        assert_eq!(image.render(0).unwrap(), pixels);
        let mut data = Cursor::new(vec![]);
        image::DynamicImage::ImageRgba8(pixels)
            .write_to(&mut data, ImageFormat::Jpeg)
            .unwrap();
        assert_eq!(
            decode(data.get_ref(), 9).unwrap().image.dimensions(),
            (24, 16)
        );
        assert!(matches!(decode(b"not an image", 8), Err("format")));
    }
    #[test]
    fn transparent_pixels_survive_opaque_annotation() {
        let pixels = RgbaImage::from_pixel(16, 16, Rgba([100, 60, 40, 128]));
        let mut doc = decode(&session::png(&pixels).unwrap(), 1).unwrap();
        doc.apply(
            0,
            Action::Draw(session::Mark {
                tool: session::Tool::Line,
                weight: 2,
                color: 0xff0000,
                points: vec![[1, 4], [13, 4]],
                text: None,
                fill: None,
                breaks: vec![],
            }),
        )
        .unwrap();
        let out = doc.render(1).unwrap();
        assert_eq!(out.get_pixel(5, 4).0, [255, 0, 0, 255]);
        assert_eq!(out.get_pixel(5, 12), pixels.get_pixel(5, 12));
    }
    #[test]
    fn translucent_highlight_on_transparent_png_uses_straight_alpha() {
        let png = session::png(&RgbaImage::new(16, 16)).unwrap();
        let mut doc = decode(&png, 1).unwrap();
        doc.apply(
            0,
            Action::Draw(session::Mark {
                tool: session::Tool::Highlight,
                weight: 20,
                color: 0xff0000,
                points: vec![[1, 1], [14, 14]],
                text: None,
                fill: None,
                breaks: vec![],
            }),
        )
        .unwrap();
        let out = doc.render(1).unwrap();
        assert_eq!(out.get_pixel(5, 4).0, [255, 0, 0, 51]);
        assert_eq!(out.get_pixel(0, 0).0, [0; 4]);
    }
}
