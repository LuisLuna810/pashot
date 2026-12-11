//! Guardado de una captura: original, final con anotaciones, miniatura y fila en el historial.
use std::path::{Path, PathBuf};

use anyhow::Context;

use crate::annotate::model::Document;
use crate::db::{Db, NewCapture};
use crate::paths::capture_paths;

pub struct SavedCapture {
    pub id: i64,
    pub final_png: PathBuf,
    pub image: image::RgbaImage,
}

/// Lado mayor de las miniaturas del historial.
pub const THUMB_SIZE: u32 = 320;

/// Escribe `.orig.png` y `.png` (con anotaciones), registra la captura y genera su miniatura.
/// Los ficheros se escriben antes de insertar la fila, así nunca queda una fila sin imagen.
pub fn save_capture(
    db: &Db,
    root: &Path,
    thumbs: &Path,
    original: &image::RgbaImage,
    doc: &Document,
    monitor: &str,
    now: chrono::DateTime<chrono::Local>,
    flattener: &dyn crate::Flattener,
) -> anyhow::Result<SavedCapture> {
    let paths = capture_paths(root, now.naive_local());
    if let Some(dir) = paths.final_png.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("no se pudo crear {}", dir.display()))?;
    }
    original.save(&paths.original_png).with_context(|| format!("no se pudo guardar {}", paths.original_png.display()))?;
    let image = flattener.flatten(original, doc)?;
    image.save(&paths.final_png).with_context(|| format!("no se pudo guardar {}", paths.final_png.display()))?;

    let id = db.insert(&NewCapture {
        path: paths.final_png.clone(),
        original_path: paths.original_png,
        thumb_path: None,
        created_at_ms: now.timestamp_millis(),
        width: original.width(),
        height: original.height(),
        monitor: monitor.to_string(),
        annotations: doc.to_json(),
    })?;

    // La miniatura no es crítica: si falla, la captura sigue guardada.
    let thumb = thumbs.join(format!("{id}.png"));
    let thumb_result = write_thumbnail(&image, &thumb).and_then(|_| db.set_thumb(id, &thumb));
    if let Err(e) = thumb_result {
        tracing::warn!("no se pudo crear la miniatura de la captura {id}: {e:#}");
    }

    Ok(SavedCapture { id, final_png: paths.final_png, image })
}

/// Escribe la miniatura (lado mayor `THUMB_SIZE`, sin ampliar) creando la carpeta si falta.
pub fn write_thumbnail(image: &image::RgbaImage, path: &Path) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let (w, h) = image.dimensions();
    let k = THUMB_SIZE as f64 / w.max(h) as f64;
    let (tw, th) = if k < 1.0 {
        (((w as f64) * k).round().max(1.0) as u32, ((h as f64) * k).round().max(1.0) as u32)
    } else {
        (w, h)
    };
    image::imageops::thumbnail(image, tw, th).save(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotate::model::{Annotation, Shape, Style};
    use crate::geometry::Rect;
    use chrono::TimeZone;

    fn at() -> chrono::DateTime<chrono::Local> {
        chrono::Local.with_ymd_and_hms(2026, 12, 11, 10, 32, 5).unwrap()
    }

    #[test]
    fn save_writes_all_and_registers() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open_in_memory().unwrap();
        let img = image::RgbaImage::from_pixel(640, 320, image::Rgba([1, 2, 3, 255]));
        let mut doc = Document::default();
        doc.push(Annotation { shape: Shape::Rect { r: Rect { x: 1., y: 1., w: 20., h: 20. } }, style: Style::default() });
        let s = save_capture(&db, &dir.path().join("caps"), &dir.path().join("thumbs"), &img, &doc, "DP-1", at(), &crate::TestFlattener).unwrap();
        let row = db.get(s.id).unwrap();
        assert_eq!(row.path, s.final_png);
        assert!(row.path.exists() && row.original_path.exists());
        assert_eq!(image::open(&row.original_path).unwrap().to_rgba8(), img);
        assert_ne!(image::open(&row.path).unwrap().to_rgba8(), img);
        assert_eq!(image::open(row.thumb_path.unwrap()).unwrap().width(), 320);
        assert_eq!(row.monitor.as_deref(), Some("DP-1"));
        assert_eq!(Document::from_json(row.annotations.as_deref().unwrap()).unwrap().items, doc.items);
        assert_eq!((row.width, row.height), (640, 320));
        assert_eq!(row.created_at_ms, at().timestamp_millis());
    }

    #[test]
    fn two_saves_same_second_keep_both() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open_in_memory().unwrap();
        let img = image::RgbaImage::new(10, 10);
        let doc = Document::default();
        let a = save_capture(&db, dir.path(), &dir.path().join("t"), &img, &doc, "HDMI-1", at(), &crate::TestFlattener).unwrap();
        let b = save_capture(&db, dir.path(), &dir.path().join("t"), &img, &doc, "HDMI-1", at(), &crate::TestFlattener).unwrap();
        assert_ne!(a.final_png, b.final_png);
        assert!(a.final_png.exists() && b.final_png.exists());
        assert_ne!(a.id, b.id);
    }
}
