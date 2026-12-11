//! Edición de una captura guardada, sin GTK: carga, cambios sin guardar, guardado y encaje en pantalla.
use std::path::Path;

use anyhow::Context;
use chrono::{DateTime, Local};

use crate::annotate::model::{Annotation, Document};
use crate::db::{CaptureRow, Db};

pub struct EditorSession {
    pub row: CaptureRow,
    pub original: image::RgbaImage,
    pub doc: Document,
    baseline: Vec<Annotation>,
}

impl EditorSession {
    /// Abre una captura del historial. Falla (sin pánico) si falta el original o el JSON es inválido.
    pub fn load(row: CaptureRow) -> anyhow::Result<EditorSession> {
        let original = image::open(&row.original_path)
            .with_context(|| format!("no se pudo abrir {}", row.original_path.display()))?
            .to_rgba8();
        let doc = match row.annotations.as_deref() {
            Some(json) => Document::from_json(json)?,
            None => Document::default(),
        };
        let baseline = doc.items.clone();
        Ok(EditorSession { row, original, doc, baseline })
    }

    pub fn is_dirty(&self) -> bool {
        self.doc.items != self.baseline
    }

    /// Rehace la imagen final y la miniatura, y guarda las anotaciones. El original no se toca.
    pub fn save(&mut self, db: &Db, thumbs: &Path, now: DateTime<Local>) -> anyhow::Result<()> {
        let image = self.current_image()?;
        let tmp = self.row.path.with_extension("png.tmp");
        image::DynamicImage::ImageRgba8(image.clone())
            .save_with_format(&tmp, image::ImageFormat::Png)
            .with_context(|| format!("no se pudo escribir {}", tmp.display()))?;
        std::fs::rename(&tmp, &self.row.path)?;
        let thumb = self.row.thumb_path.clone().unwrap_or_else(|| thumbs.join(format!("{}.png", self.row.id)));
        match crate::save::write_thumbnail(&image, &thumb) {
            Ok(()) => {
                if self.row.thumb_path.is_none() {
                    db.set_thumb(self.row.id, &thumb)?;
                    self.row.thumb_path = Some(thumb);
                }
            }
            Err(e) => tracing::warn!("no se pudo regenerar la miniatura de {}: {e:#}", self.row.id),
        }
        let json = self.doc.to_json();
        let at = now.timestamp_millis();
        db.update_after_edit(self.row.id, &json, at)?;
        self.row.annotations = Some(json);
        self.row.edited_at_ms = Some(at);
        self.baseline = self.doc.items.clone();
        Ok(())
    }

    /// Imagen con las anotaciones actuales (aunque no estén guardadas), para copiar.
    pub fn current_image(&self) -> anyhow::Result<image::RgbaImage> {
        crate::annotate::render::flatten(&self.original, &self.doc)
    }
}

/// Encaje de la imagen en un área: `(escala, desplazamiento_x, desplazamiento_y)`, centrada y sin
/// ampliar por encima de 1:1.
pub fn fit(img: (u32, u32), area: (f64, f64)) -> (f64, f64, f64) {
    let (w, h) = (img.0.max(1) as f64, img.1.max(1) as f64);
    let k = (area.0 / w).min(area.1 / h).min(1.0).max(0.0);
    (k, (area.0 - w * k) / 2.0, (area.1 - h * k) / 2.0)
}

/// Punto del lienzo → píxeles de imagen.
pub fn widget_to_image(p: (f64, f64), fit: (f64, f64, f64)) -> (f64, f64) {
    let (k, ox, oy) = fit;
    if k <= 0.0 {
        return (0.0, 0.0);
    }
    ((p.0 - ox) / k, (p.1 - oy) / k)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotate::model::{Shape, Style};
    use crate::db::NewCapture;
    use crate::geometry::Rect;
    use crate::save::save_capture;

    fn now() -> DateTime<Local> {
        Local::now()
    }

    #[test]
    fn load_phase1_capture_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open_in_memory().unwrap();
        let img = image::RgbaImage::from_pixel(200, 100, image::Rgba([255, 255, 255, 255]));
        let mut doc = Document::default();
        doc.push(Annotation { shape: Shape::Rect { r: Rect { x: 10., y: 10., w: 50., h: 50. } }, style: Style::default() });
        let s = save_capture(&db, dir.path(), &dir.path().join("t"), &img, &doc, "DP-1", now()).unwrap();
        let mut ed = EditorSession::load(db.get(s.id).unwrap()).unwrap();
        assert_eq!(ed.doc.items, doc.items);
        assert!(!ed.is_dirty());
        ed.doc.push(Annotation { shape: Shape::Counter { at: (150., 50.), n: 1 }, style: Style::default() });
        assert!(ed.is_dirty());
        let orig_before = std::fs::read(&ed.row.original_path).unwrap();
        ed.save(&db, &dir.path().join("t"), now()).unwrap();
        assert!(!ed.is_dirty());
        assert_eq!(std::fs::read(&ed.row.original_path).unwrap(), orig_before);
        let row = db.get(s.id).unwrap();
        assert_eq!(Document::from_json(row.annotations.as_deref().unwrap()).unwrap().items.len(), 2);
        assert!(row.edited_at_ms.is_some());
        assert_eq!(ed.row.edited_at_ms, row.edited_at_ms);
        assert_ne!(image::open(&row.path).unwrap().to_rgba8().get_pixel(163, 50), &image::Rgba([255, 255, 255, 255]));
        assert!(ed.current_image().unwrap().get_pixel(163, 50) != &image::Rgba([255, 255, 255, 255]));
    }

    #[test]
    fn undo_only_covers_this_session() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open_in_memory().unwrap();
        let img = image::RgbaImage::new(50, 50);
        let mut doc = Document::default();
        doc.push(Annotation { shape: Shape::Counter { at: (5., 5.), n: 1 }, style: Style::default() });
        let s = save_capture(&db, dir.path(), &dir.path().join("t"), &img, &doc, "DP-1", now()).unwrap();
        let mut ed = EditorSession::load(db.get(s.id).unwrap()).unwrap();
        assert!(!ed.doc.undo());
        assert_eq!(ed.doc.items.len(), 1);
    }

    #[test]
    fn load_missing_original_is_error_not_panic() {
        let db = Db::open_in_memory().unwrap();
        let id = db
            .insert(&NewCapture {
                path: "/no/a.png".into(),
                original_path: "/no/a.orig.png".into(),
                thumb_path: None,
                created_at_ms: 1,
                width: 1,
                height: 1,
                monitor: "DP-1".into(),
                annotations: "{\"version\":1,\"items\":[]}".into(),
            })
            .unwrap();
        assert!(EditorSession::load(db.get(id).unwrap()).is_err());
    }

    #[test]
    fn fit_never_upscales_and_centers() {
        assert_eq!(fit((100, 50), (400., 400.)), (1.0, 150., 175.));
        assert_eq!(fit((2000, 1000), (1000., 1000.)), (0.5, 0., 250.));
        assert_eq!(widget_to_image((100., 300.), (0.5, 0., 250.)), (200., 100.));
    }
}
