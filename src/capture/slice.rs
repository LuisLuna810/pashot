//! Carga la captura del portal y la trocea por monitor.
use std::path::Path;

use anyhow::Context;

use crate::geometry::{Rect, monitor_pixel_rect};

pub struct MonitorShot {
    pub connector: String,
    pub logical: Rect,
    pub image: image::RgbaImage,
}

/// Recorta la imagen completa del escritorio en un trozo por monitor (geometría lógica de GDK).
pub fn slice_by_monitors(full: &image::RgbaImage, monitors: &[(String, Rect)]) -> Vec<MonitorShot> {
    let layout = union(monitors.iter().map(|(_, r)| *r));
    monitors
        .iter()
        .map(|(connector, logical)| {
            let (x, y, w, h) = monitor_pixel_rect(*logical, layout, full.width(), full.height());
            MonitorShot {
                connector: connector.clone(),
                logical: *logical,
                image: image::imageops::crop_imm(full, x, y, w, h).to_image(),
            }
        })
        .collect()
}

fn union(rects: impl Iterator<Item = Rect>) -> Rect {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for r in rects {
        x0 = x0.min(r.x);
        y0 = y0.min(r.y);
        x1 = x1.max(r.right());
        y1 = y1.max(r.bottom());
    }
    Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
}

/// Decodifica el PNG que deja el portal y lo borra (es temporal).
pub fn load_and_delete(path: &Path) -> anyhow::Result<image::RgbaImage> {
    let img = image::open(path)
        .with_context(|| format!("no se pudo leer la captura {}", path.display()))?
        .to_rgba8();
    if let Err(e) = std::fs::remove_file(path) {
        tracing::warn!("no se pudo borrar {}: {e}", path.display());
    }
    Ok(img)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn right_monitor_gets_right_half() {
        let mut full = image::RgbaImage::new(3840, 1080);
        for (x, _, px) in full.enumerate_pixels_mut() {
            *px = if x < 1920 { image::Rgba([255, 0, 0, 255]) } else { image::Rgba([0, 0, 255, 255]) };
        }
        let mons = vec![
            ("HDMI-1".to_string(), Rect { x: 0., y: 0., w: 1920., h: 1080. }),
            ("DP-1".to_string(), Rect { x: 1920., y: 0., w: 1920., h: 1080. }),
        ];
        let shots = slice_by_monitors(&full, &mons);
        assert_eq!(shots[1].connector, "DP-1");
        assert_eq!(shots[1].image.dimensions(), (1920, 1080));
        assert_eq!(shots[1].image.get_pixel(0, 0), &image::Rgba([0, 0, 255, 255]));
        assert_eq!(shots[0].image.get_pixel(1919, 1079), &image::Rgba([255, 0, 0, 255]));
    }

    #[test]
    fn load_and_delete_removes_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("shot.png");
        image::RgbaImage::from_pixel(4, 3, image::Rgba([9, 9, 9, 255])).save(&p).unwrap();
        let img = load_and_delete(&p).unwrap();
        assert_eq!(img.dimensions(), (4, 3));
        assert!(!p.exists());
    }
}
