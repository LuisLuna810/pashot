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
    pub fn save(&mut self, db: &Db, thumbs: &Path, now: DateTime<Local>, flattener: &dyn crate::Flattener) -> anyhow::Result<()> {
        let image = self.current_image(flattener)?;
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
    pub fn current_image(&self, flattener: &dyn crate::Flattener) -> anyhow::Result<image::RgbaImage> {
        flattener.flatten(&self.original, &self.doc)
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

/// Zoom máximo del editor (800 %).
pub const MAX_ZOOM: f64 = 8.0;

/// Vista del lienzo: escala y desplazamiento de la imagen dentro del área visible.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub scale: f64,
    pub ox: f64,
    pub oy: f64,
    /// Ajustada a la ventana (se reajusta si cambia el tamaño).
    pub fitted: bool,
}

impl View {
    pub fn fitted(img: (u32, u32), area: (f64, f64)) -> View {
        let (scale, ox, oy) = fit(img, area);
        View { scale, ox, oy, fitted: true }
    }

    /// Escala mínima permitida: la de la vista ajustada.
    pub fn min_scale(img: (u32, u32), area: (f64, f64)) -> f64 {
        fit(img, area).0
    }

    /// Multiplica el zoom manteniendo fijo el punto de la imagen bajo `anchor`.
    pub fn zoom_at(&mut self, factor: f64, anchor: (f64, f64), img: (u32, u32), area: (f64, f64)) {
        self.set_scale(self.scale * factor, anchor, img, area);
    }

    /// Pone una escala concreta manteniendo fijo el punto de la imagen bajo `anchor`.
    pub fn set_scale(&mut self, scale: f64, anchor: (f64, f64), img: (u32, u32), area: (f64, f64)) {
        let min = Self::min_scale(img, area);
        let new = scale.clamp(min, MAX_ZOOM.max(min));
        if (new - min).abs() < 1e-9 {
            *self = View::fitted(img, area);
            return;
        }
        let (ix, iy) = widget_to_image(anchor, self.transform());
        self.scale = new;
        self.ox = anchor.0 - ix * new;
        self.oy = anchor.1 - iy * new;
        self.fitted = false;
        self.clamp(img, area);
    }

    /// Desplaza la imagen (en píxeles de pantalla).
    pub fn pan(&mut self, dx: f64, dy: f64, img: (u32, u32), area: (f64, f64)) {
        if self.fitted {
            return;
        }
        self.ox += dx;
        self.oy += dy;
        self.clamp(img, area);
    }

    /// Reajusta tras cambiar el tamaño del área.
    pub fn update(&mut self, img: (u32, u32), area: (f64, f64)) {
        if self.fitted || self.scale < Self::min_scale(img, area) {
            *self = View::fitted(img, area);
        } else {
            self.clamp(img, area);
        }
    }

    /// En cada eje: si la imagen cabe, centrada; si no, sin dejar huecos a los lados.
    fn clamp(&mut self, img: (u32, u32), area: (f64, f64)) {
        let axis = |offset: f64, size: f64, avail: f64| {
            if size <= avail { (avail - size) / 2.0 } else { offset.clamp(avail - size, 0.0) }
        };
        self.ox = axis(self.ox, img.0 as f64 * self.scale, area.0);
        self.oy = axis(self.oy, img.1 as f64 * self.scale, area.1);
    }

    pub fn transform(&self) -> (f64, f64, f64) {
        (self.scale, self.ox, self.oy)
    }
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
        let s = save_capture(&db, dir.path(), &dir.path().join("t"), &img, &doc, "DP-1", now(), &crate::TestFlattener).unwrap();
        let mut ed = EditorSession::load(db.get(s.id).unwrap()).unwrap();
        assert_eq!(ed.doc.items, doc.items);
        assert!(!ed.is_dirty());
        ed.doc.push(Annotation { shape: Shape::Counter { at: (150., 50.), n: 1 }, style: Style::default() });
        assert!(ed.is_dirty());
        let orig_before = std::fs::read(&ed.row.original_path).unwrap();
        ed.save(&db, &dir.path().join("t"), now(), &crate::TestFlattener).unwrap();
        assert!(!ed.is_dirty());
        assert_eq!(std::fs::read(&ed.row.original_path).unwrap(), orig_before);
        let row = db.get(s.id).unwrap();
        assert_eq!(Document::from_json(row.annotations.as_deref().unwrap()).unwrap().items.len(), 2);
        assert!(row.edited_at_ms.is_some());
        assert_eq!(ed.row.edited_at_ms, row.edited_at_ms);
        assert_ne!(image::open(&row.path).unwrap().to_rgba8().get_pixel(163, 50), &image::Rgba([255, 255, 255, 255]));
        assert!(ed.current_image(&crate::TestFlattener).unwrap().get_pixel(163, 50) != &image::Rgba([255, 255, 255, 255]));
    }

    #[test]
    fn undo_only_covers_this_session() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open_in_memory().unwrap();
        let img = image::RgbaImage::new(50, 50);
        let mut doc = Document::default();
        doc.push(Annotation { shape: Shape::Counter { at: (5., 5.), n: 1 }, style: Style::default() });
        let s = save_capture(&db, dir.path(), &dir.path().join("t"), &img, &doc, "DP-1", now(), &crate::TestFlattener).unwrap();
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

    const IMG: (u32, u32) = (2000, 1000);
    const AREA: (f64, f64) = (1000., 1000.);

    #[test]
    fn fitted_view_matches_fit() {
        let v = View::fitted(IMG, AREA);
        assert_eq!(v.transform(), (0.5, 0., 250.));
        assert!(v.fitted);
        assert_eq!(View::min_scale(IMG, AREA), 0.5);
        assert_eq!(View::min_scale((100, 50), AREA), 1.0);
    }

    #[test]
    fn zoom_keeps_point_under_cursor() {
        let mut v = View::fitted(IMG, AREA);
        let anchor = (300., 400.);
        let before = widget_to_image(anchor, v.transform());
        v.zoom_at(4.0, anchor, IMG, AREA); // 2.0: la imagen desborda el área en ambos ejes
        assert_eq!(v.scale, 2.0);
        assert!(!v.fitted);
        let after = widget_to_image(anchor, v.transform());
        assert!((before.0 - after.0).abs() < 1e-9 && (before.1 - after.1).abs() < 1e-9, "{before:?} vs {after:?}");
    }

    #[test]
    fn zoom_is_clamped() {
        let mut v = View::fitted(IMG, AREA);
        v.zoom_at(1000.0, (500., 500.), IMG, AREA);
        assert_eq!(v.scale, MAX_ZOOM);
        v.zoom_at(0.0001, (500., 500.), IMG, AREA);
        assert_eq!(v.scale, 0.5);
        assert!(v.fitted, "volver a la escala mínima es la vista ajustada");
        assert_eq!(v.transform(), (0.5, 0., 250.));
    }

    #[test]
    fn pan_stays_within_image_and_centers_small_axis() {
        let mut v = View::fitted(IMG, AREA);
        v.set_scale(1.0, (500., 500.), IMG, AREA); // imagen 2000×1000 en área 1000×1000
        v.pan(10_000., 0., IMG, AREA);
        assert_eq!(v.ox, 0.); // no se puede ir más allá del borde izquierdo
        v.pan(-10_000., 0., IMG, AREA);
        assert_eq!(v.ox, -1000.); // ni del derecho
        v.pan(0., 500., IMG, AREA);
        assert_eq!(v.oy, 0.); // alto = área: sin margen para desplazar
    }

    #[test]
    fn resize_refits_only_when_fitted() {
        let mut v = View::fitted(IMG, AREA);
        v.update(IMG, (500., 500.));
        assert_eq!(v.scale, 0.25);
        v.set_scale(1.0, (250., 250.), IMG, (500., 500.));
        v.update(IMG, (800., 800.));
        assert_eq!(v.scale, 1.0);
    }

    #[test]
    fn fit_never_upscales_and_centers() {
        assert_eq!(fit((100, 50), (400., 400.)), (1.0, 150., 175.));
        assert_eq!(fit((2000, 1000), (1000., 1000.)), (0.5, 0., 250.));
        assert_eq!(widget_to_image((100., 300.), (0.5, 0., 250.)), (200., 100.));
    }
}
