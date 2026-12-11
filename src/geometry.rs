//! Geometría: rectángulos, mapeo lógico→píxel y colocación de la barra de herramientas.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Orientation {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub rect: Rect,
    pub orientation: Orientation,
    pub inside: bool,
}

impl Rect {
    pub fn right(&self) -> f64 { self.x + self.w }
    pub fn bottom(&self) -> f64 { self.y + self.h }

    /// Rectángulo normalizado (ancho y alto positivos) entre dos puntos.
    pub fn from_points(a: (f64, f64), b: (f64, f64)) -> Rect {
        Rect { x: a.0.min(b.0), y: a.1.min(b.1), w: (a.0 - b.0).abs(), h: (a.1 - b.1).abs() }
    }

    pub fn contains(&self, p: (f64, f64)) -> bool {
        p.0 >= self.x && p.0 <= self.right() && p.1 >= self.y && p.1 <= self.bottom()
    }

    /// Desplaza (sin redimensionar, salvo que no quepa) para quedar dentro de `bounds`.
    pub fn clamp_to(&self, bounds: Rect) -> Rect {
        let w = self.w.min(bounds.w);
        let h = self.h.min(bounds.h);
        let x = self.x.max(bounds.x).min(bounds.right() - w);
        let y = self.y.max(bounds.y).min(bounds.bottom() - h);
        Rect { x, y, w, h }
    }

    pub fn inset(&self, m: f64) -> Rect {
        Rect { x: self.x + m, y: self.y + m, w: (self.w - 2.0 * m).max(0.0), h: (self.h - 2.0 * m).max(0.0) }
    }

    fn fits_in(&self, bounds: Rect) -> bool {
        self.x >= bounds.x && self.y >= bounds.y && self.right() <= bounds.right() && self.bottom() <= bounds.bottom()
    }
}

/// Coloca la barra de herramientas para que siempre sea visible y pulsable.
///
/// Orden: debajo, encima, derecha (vertical), izquierda (vertical) y, si nada cabe, dentro de la
/// selección pegada a su borde inferior. El resultado siempre queda dentro de `monitor` (con margen).
pub fn place_toolbar(sel: Rect, bar_h: Size, bar_v: Size, monitor: Rect, margin: f64) -> Placement {
    let area = monitor.inset(margin);
    // Desplaza a lo largo del eje libre para caber; el eje fijado debe caber por sí mismo.
    let slide_x = |r: Rect| Rect { x: r.x.max(area.x).min(area.right() - r.w), ..r };
    let slide_y = |r: Rect| Rect { y: r.y.max(area.y).min(area.bottom() - r.h), ..r };

    let below = slide_x(Rect { x: sel.x, y: sel.bottom() + margin, w: bar_h.w, h: bar_h.h });
    let above = slide_x(Rect { x: sel.x, y: sel.y - margin - bar_h.h, w: bar_h.w, h: bar_h.h });
    let right = slide_y(Rect { x: sel.right() + margin, y: sel.y, w: bar_v.w, h: bar_v.h });
    let left = slide_y(Rect { x: sel.x - margin - bar_v.w, y: sel.y, w: bar_v.w, h: bar_v.h });

    let candidates = [
        (below, Orientation::Horizontal),
        (above, Orientation::Horizontal),
        (right, Orientation::Vertical),
        (left, Orientation::Vertical),
    ];
    for (rect, orientation) in candidates {
        if rect.fits_in(area) {
            return Placement { rect, orientation, inside: false };
        }
    }
    let inside = Rect { x: sel.x, y: sel.bottom() - margin - bar_h.h, w: bar_h.w, h: bar_h.h }.clamp_to(area);
    Placement { rect: inside, orientation: Orientation::Horizontal, inside: true }
}

/// Convierte la geometría lógica de un monitor en un rectángulo de píxeles de la imagen del portal.
///
/// `layout` es la unión lógica de todos los monitores; la escala se deduce del tamaño de la imagen.
pub fn monitor_pixel_rect(logical: Rect, layout: Rect, image_w: u32, image_h: u32) -> (u32, u32, u32, u32) {
    let sx = image_w as f64 / layout.w;
    let sy = image_h as f64 / layout.h;
    let x = (((logical.x - layout.x) * sx).round().max(0.0) as u32).min(image_w);
    let y = (((logical.y - layout.y) * sy).round().max(0.0) as u32).min(image_h);
    let w = ((logical.w * sx).round() as u32).min(image_w - x);
    let h = ((logical.h * sy).round() as u32).min(image_h - y);
    (x, y, w, h)
}

/// Selección lógica (local al monitor) → rectángulo de píxeles de la imagen del monitor.
/// Siempre devuelve al menos 1×1 y dentro de la imagen.
pub fn selection_pixel_rect(sel: Rect, k: f64, img_w: u32, img_h: u32) -> (u32, u32, u32, u32) {
    let x = ((sel.x * k).round().max(0.0) as u32).min(img_w.saturating_sub(1));
    let y = ((sel.y * k).round().max(0.0) as u32).min(img_h.saturating_sub(1));
    let w = ((sel.w * k).round() as u32).clamp(1, img_w - x);
    let h = ((sel.h * k).round() as u32).clamp(1, img_h - y);
    (x, y, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MON: Rect = Rect { x: 0.0, y: 0.0, w: 1920.0, h: 1080.0 };
    const BH: Size = Size { w: 420.0, h: 44.0 };
    const BV: Size = Size { w: 44.0, h: 420.0 };

    fn inside_monitor(r: Rect) -> bool {
        r.x >= 8.0 && r.y >= 8.0 && r.right() <= 1912.0 && r.bottom() <= 1072.0
    }

    #[test]
    fn below_when_room() {
        let p = place_toolbar(Rect { x: 100., y: 100., w: 500., h: 300. }, BH, BV, MON, 8.);
        assert_eq!(p.rect, Rect { x: 100., y: 408., w: 420., h: 44. });
        assert!(!p.inside);
    }

    #[test]
    fn above_when_selection_at_bottom() {
        let p = place_toolbar(Rect { x: 100., y: 700., w: 500., h: 370. }, BH, BV, MON, 8.);
        assert_eq!(p.rect.y, 700. - 8. - 44.);
        assert!(!p.inside);
    }

    #[test]
    fn side_when_full_height() {
        let p = place_toolbar(Rect { x: 200., y: 0., w: 1000., h: 1080. }, BH, BV, MON, 8.);
        assert!(matches!(p.orientation, Orientation::Vertical));
        assert_eq!(p.rect.x, 1208.);
        assert!(inside_monitor(p.rect));
    }

    #[test]
    fn inside_when_fullscreen_selection() {
        let p = place_toolbar(MON, BH, BV, MON, 8.);
        assert!(p.inside);
        assert!(inside_monitor(p.rect));
        assert_eq!(p.rect.bottom(), 1080. - 8.);
    }

    #[test]
    fn shifted_left_at_right_edge() {
        let p = place_toolbar(Rect { x: 1800., y: 100., w: 100., h: 100. }, BH, BV, MON, 8.);
        assert!(inside_monitor(p.rect));
        assert_eq!(p.rect.right(), 1912.);
    }

    #[test]
    fn monitor_pixel_rect_right_monitor() {
        let layout = Rect { x: 0., y: 0., w: 3840., h: 1080. };
        let dp1 = Rect { x: 1920., y: 0., w: 1920., h: 1080. };
        assert_eq!(monitor_pixel_rect(dp1, layout, 3840, 1080), (1920, 0, 1920, 1080));
        assert_eq!(monitor_pixel_rect(dp1, layout, 7680, 2160), (3840, 0, 3840, 2160));
    }

    #[test]
    fn selection_pixels_scaled_and_clamped() {
        let sel = Rect { x: 10.4, y: 20., w: 100., h: 50. };
        assert_eq!(selection_pixel_rect(sel, 1.0, 1920, 1080), (10, 20, 100, 50));
        assert_eq!(selection_pixel_rect(sel, 2.0, 3840, 2160), (21, 40, 200, 100));
        let edge = Rect { x: 1900., y: 1070., w: 20., h: 10. };
        assert_eq!(selection_pixel_rect(edge, 1.0, 1920, 1080), (1900, 1070, 20, 10));
        let tiny = Rect { x: 5., y: 5., w: 0.2, h: 0.2 };
        assert_eq!(selection_pixel_rect(tiny, 1.0, 1920, 1080), (5, 5, 1, 1));
    }

    #[test]
    fn from_points_normalizes() {
        assert_eq!(Rect::from_points((10., 20.), (5., 2.)), Rect { x: 5., y: 2., w: 5., h: 18. });
    }
}
