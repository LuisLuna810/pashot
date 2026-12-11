//! Modelo de anotaciones editables y serializables (compartido por la superposición y el historial).
//! Coordenadas en píxeles de la imagen original recortada, origen arriba-izquierda.
use serde::{Deserialize, Serialize};

use crate::geometry::Rect;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Style {
    pub color: Rgba,
    pub width: f64,
    pub font_size: f64,
}

impl Default for Style {
    fn default() -> Self {
        Style { color: Rgba(229, 57, 53, 255), width: 4.0, font_size: 24.0 }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(tag = "kind")]
pub enum Shape {
    Rect { r: Rect },
    Ellipse { r: Rect },
    Arrow { a: (f64, f64), b: (f64, f64) },
    Line { a: (f64, f64), b: (f64, f64) },
    Pen { points: Vec<(f64, f64)> },
    Marker { points: Vec<(f64, f64)> },
    Text { at: (f64, f64), text: String },
    Pixelate { r: Rect },
    Counter { at: (f64, f64), n: u32 },
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Annotation {
    pub shape: Shape,
    pub style: Style,
}

#[derive(Default, Debug)]
pub struct Document {
    pub items: Vec<Annotation>,
    pub selected: Option<usize>,
    undo: Vec<Vec<Annotation>>,
    redo: Vec<Vec<Annotation>>,
}

#[derive(Serialize, Deserialize)]
struct DocumentFile {
    version: u32,
    items: Vec<Annotation>,
}

const FORMAT_VERSION: u32 = 1;

impl Document {
    fn snapshot(&mut self) {
        self.undo.push(self.items.clone());
        self.redo.clear();
    }

    pub fn push(&mut self, a: Annotation) {
        self.snapshot();
        self.items.push(a);
    }

    /// Sustituye una anotación (con deshacer). Índices fuera de rango se ignoran.
    pub fn update(&mut self, idx: usize, a: Annotation) {
        if idx < self.items.len() {
            self.snapshot();
            self.items[idx] = a;
        }
    }

    /// Sustituye sin guardar paso de deshacer (para actualizar una forma mientras se arrastra).
    pub fn update_live(&mut self, idx: usize, a: Annotation) {
        if let Some(slot) = self.items.get_mut(idx) {
            *slot = a;
        }
    }

    /// Guarda un paso de deshacer antes de una serie de cambios en vivo (arrastre).
    pub fn begin_change(&mut self) {
        self.snapshot();
    }

    /// Descarta el último paso de deshacer (un cambio empezado que al final no cambió nada).
    pub fn abandon_change(&mut self) {
        if let Some(prev) = self.undo.pop() {
            self.items = prev;
        }
    }

    pub fn remove_selected(&mut self) -> bool {
        match self.selected.take() {
            Some(i) if i < self.items.len() => {
                self.snapshot();
                self.items.remove(i);
                true
            }
            _ => false,
        }
    }

    #[cfg_attr(not(test), allow(dead_code))] // usado por el editor del historial (fase 2)
    pub fn translate(&mut self, idx: usize, dx: f64, dy: f64) {
        if idx < self.items.len() {
            self.snapshot();
            self.translate_live(idx, dx, dy);
        }
    }

    /// Traslada sin guardar paso de deshacer.
    pub fn translate_live(&mut self, idx: usize, dx: f64, dy: f64) {
        if let Some(a) = self.items.get_mut(idx) {
            a.shape.translate(dx, dy);
        }
    }

    pub fn undo(&mut self) -> bool {
        match self.undo.pop() {
            Some(prev) => {
                self.redo.push(std::mem::replace(&mut self.items, prev));
                self.selected = None;
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.redo.pop() {
            Some(next) => {
                self.undo.push(std::mem::replace(&mut self.items, next));
                self.selected = None;
                true
            }
            None => false,
        }
    }

    /// Índice de la anotación bajo el punto (la última dibujada gana).
    pub fn hit_test(&self, p: (f64, f64), tolerance: f64) -> Option<usize> {
        self.items.iter().rposition(|a| a.hit(p, tolerance))
    }

    pub fn next_counter(&self) -> u32 {
        self.items
            .iter()
            .filter_map(|a| match a.shape {
                Shape::Counter { n, .. } => Some(n),
                _ => None,
            })
            .max()
            .unwrap_or(0)
            + 1
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(&DocumentFile { version: FORMAT_VERSION, items: self.items.clone() })
            .expect("las anotaciones siempre se pueden serializar")
    }

    #[cfg_attr(not(test), allow(dead_code))] // usado por el editor del historial (fase 2)
    pub fn from_json(s: &str) -> anyhow::Result<Document> {
        let file: DocumentFile = serde_json::from_str(s)?;
        anyhow::ensure!(file.version <= FORMAT_VERSION, "formato de anotaciones v{} no soportado", file.version);
        Ok(Document { items: file.items, ..Default::default() })
    }
}

impl Shape {
    pub fn translate(&mut self, dx: f64, dy: f64) {
        let mv = |p: &mut (f64, f64)| {
            p.0 += dx;
            p.1 += dy;
        };
        match self {
            Shape::Rect { r } | Shape::Ellipse { r } | Shape::Pixelate { r } => {
                r.x += dx;
                r.y += dy;
            }
            Shape::Arrow { a, b } | Shape::Line { a, b } => {
                mv(a);
                mv(b);
            }
            Shape::Pen { points } | Shape::Marker { points } => points.iter_mut().for_each(mv),
            Shape::Text { at, .. } | Shape::Counter { at, .. } => mv(at),
        }
    }
}

/// Caja aproximada del texto (sin Pango): 0,6 em por carácter, 1,2 em por línea.
pub fn text_box(at: (f64, f64), text: &str, font_size: f64) -> Rect {
    let lines = text.split('\n').count().max(1) as f64;
    let cols = text.split('\n').map(|l| l.chars().count()).max().unwrap_or(0).max(1) as f64;
    Rect { x: at.0, y: at.1, w: cols * font_size * 0.6, h: lines * font_size * 1.2 }
}

fn dist_to_segment(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (vx, vy) = (b.0 - a.0, b.1 - a.1);
    let len2 = vx * vx + vy * vy;
    let t = if len2 == 0.0 { 0.0 } else { (((p.0 - a.0) * vx + (p.1 - a.1) * vy) / len2).clamp(0.0, 1.0) };
    let (cx, cy) = (a.0 + t * vx, a.1 + t * vy);
    ((p.0 - cx).powi(2) + (p.1 - cy).powi(2)).sqrt()
}

fn dist_to_polyline(p: (f64, f64), pts: &[(f64, f64)]) -> f64 {
    match pts {
        [] => f64::MAX,
        [only] => dist_to_segment(p, *only, *only),
        _ => pts.windows(2).map(|w| dist_to_segment(p, w[0], w[1])).fold(f64::MAX, f64::min),
    }
}

impl Annotation {
    fn hit(&self, p: (f64, f64), tolerance: f64) -> bool {
        let reach = tolerance + self.style.width / 2.0;
        match &self.shape {
            Shape::Rect { r } => {
                let corners = [(r.x, r.y), (r.right(), r.y), (r.right(), r.bottom()), (r.x, r.bottom()), (r.x, r.y)];
                dist_to_polyline(p, &corners) <= reach
            }
            Shape::Ellipse { r } => {
                let (rx, ry) = (r.w / 2.0, r.h / 2.0);
                if rx <= 0.0 || ry <= 0.0 {
                    return false;
                }
                let (cx, cy) = (r.x + rx, r.y + ry);
                let k = (((p.0 - cx) / rx).powi(2) + ((p.1 - cy) / ry).powi(2)).sqrt();
                (k - 1.0).abs() * rx.min(ry) <= reach
            }
            Shape::Arrow { a, b } | Shape::Line { a, b } => dist_to_segment(p, *a, *b) <= reach,
            Shape::Pen { points } => dist_to_polyline(p, points) <= reach,
            Shape::Marker { points } => dist_to_polyline(p, points) <= tolerance + marker_width(&self.style) / 2.0,
            Shape::Text { at, text } => text_box(*at, text, self.style.font_size).contains(p),
            Shape::Counter { at, .. } => {
                ((p.0 - at.0).powi(2) + (p.1 - at.1).powi(2)).sqrt() <= counter_radius(&self.style) + tolerance
            }
            Shape::Pixelate { r } => r.contains(p),
        }
    }
}

pub fn marker_width(style: &Style) -> f64 {
    (4.0 * style.width).max(16.0)
}

pub fn counter_radius(style: &Style) -> f64 {
    style.font_size * 0.75
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Annotation {
        Annotation { shape: Shape::Rect { r: Rect { x, y, w, h } }, style: Style::default() }
    }

    #[test]
    fn undo_redo_roundtrip() {
        let mut d = Document::default();
        d.push(rect(0., 0., 10., 10.));
        d.push(rect(5., 5., 10., 10.));
        assert!(d.undo());
        assert_eq!(d.items.len(), 1);
        assert!(d.redo());
        assert_eq!(d.items.len(), 2);
        d.undo();
        d.push(rect(1., 1., 1., 1.));
        assert!(!d.redo());
    }

    #[test]
    fn hit_test_topmost_and_stroke() {
        let mut d = Document::default();
        d.push(rect(0., 0., 100., 100.));
        d.push(rect(50., 50., 100., 100.));
        assert_eq!(d.hit_test((50., 60.), 4.), Some(1));
        assert_eq!(d.hit_test((2., 30.), 4.), Some(0));
        assert_eq!(d.hit_test((300., 300.), 4.), None);
    }

    #[test]
    fn hit_test_line_and_pen() {
        let mut d = Document::default();
        d.push(Annotation { shape: Shape::Arrow { a: (0., 0.), b: (100., 0.) }, style: Style::default() });
        d.push(Annotation { shape: Shape::Pen { points: vec![(0., 50.), (50., 50.), (50., 100.)] }, style: Style::default() });
        assert_eq!(d.hit_test((50., 2.), 4.), Some(0));
        assert_eq!(d.hit_test((52., 80.), 4.), Some(1));
        assert_eq!(d.hit_test((80., 80.), 4.), None);
    }

    #[test]
    fn remove_and_translate_are_undoable() {
        let mut d = Document::default();
        d.push(rect(0., 0., 10., 10.));
        d.translate(0, 5., 7.);
        assert!(matches!(d.items[0].shape, Shape::Rect { r } if r.x == 5. && r.y == 7.));
        d.selected = Some(0);
        assert!(d.remove_selected());
        assert!(d.items.is_empty() && d.selected.is_none());
        assert!(d.undo());
        assert_eq!(d.items.len(), 1);
        assert!(d.undo());
        assert!(matches!(d.items[0].shape, Shape::Rect { r } if r.x == 0.));
    }

    #[test]
    fn counter_increments() {
        let mut d = Document::default();
        assert_eq!(d.next_counter(), 1);
        d.push(Annotation { shape: Shape::Counter { at: (1., 1.), n: 1 }, style: Style::default() });
        assert_eq!(d.next_counter(), 2);
    }

    #[test]
    fn json_roundtrip() {
        let mut d = Document::default();
        d.push(rect(1., 2., 3., 4.));
        d.push(Annotation { shape: Shape::Text { at: (5., 5.), text: "hola ñ".into() }, style: Style::default() });
        let back = Document::from_json(&d.to_json()).unwrap();
        assert_eq!(back.items, d.items);
        assert!(d.to_json().contains("\"version\":1"));
    }
}
