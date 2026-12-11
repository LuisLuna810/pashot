//! Pintado de la superposición con `egui::Painter`: captura congelada, oscurecido, selección,
//! tiradores, anotaciones y etiqueta de tamaño.
use eframe::egui::{self, Color32, FontId, Pos2, Rect as ERect, Shape as EShape, Stroke, StrokeKind, Vec2};
use pashot_core::annotate::model::{Annotation, Document, Rgba, Shape, counter_radius, marker_width, text_box};
use pashot_core::annotate::tools::ToolState;
use pashot_core::geometry::Rect;
use pashot_core::overlay::state::HANDLE_REACH;

pub const ACCENT: Color32 = Color32::from_rgb(13, 148, 136);
pub const DIM: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 102); // 40 %

/// Transformación de coordenadas de imagen (píxeles) a pantalla (puntos).
#[derive(Clone, Copy)]
pub struct ToScreen {
    pub origin: Pos2,
    /// Píxeles de imagen por punto.
    pub k: f32,
}

impl ToScreen {
    pub fn pos(&self, p: (f64, f64)) -> Pos2 {
        self.origin + Vec2::new(p.0 as f32 / self.k, p.1 as f32 / self.k)
    }
    pub fn len(&self, v: f64) -> f32 {
        v as f32 / self.k
    }
    pub fn rect(&self, r: Rect) -> ERect {
        ERect::from_min_max(self.pos((r.x, r.y)), self.pos((r.right(), r.bottom())))
    }
}

pub fn color(c: Rgba, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.0, c.1, c.2, (c.3 as f32 * alpha).round() as u8)
}

pub fn local_rect(origin: Pos2, r: Rect) -> ERect {
    ERect::from_min_size(origin + Vec2::new(r.x as f32, r.y as f32), Vec2::new(r.w as f32, r.h as f32))
}

/// Oscurece todo menos `hole` (si lo hay).
pub fn dim_outside(p: &egui::Painter, area: ERect, hole: Option<ERect>) {
    let Some(h) = hole else {
        p.rect_filled(area, 0.0, DIM);
        return;
    };
    let h = h.intersect(area);
    p.rect_filled(ERect::from_min_max(area.min, Pos2::new(area.max.x, h.min.y)), 0.0, DIM);
    p.rect_filled(ERect::from_min_max(Pos2::new(area.min.x, h.max.y), area.max), 0.0, DIM);
    p.rect_filled(ERect::from_min_max(Pos2::new(area.min.x, h.min.y), Pos2::new(h.min.x, h.max.y)), 0.0, DIM);
    p.rect_filled(ERect::from_min_max(Pos2::new(h.max.x, h.min.y), Pos2::new(area.max.x, h.max.y)), 0.0, DIM);
}

pub fn selection_frame(p: &egui::Painter, sel: ERect, size_px: (i64, i64)) {
    p.rect_stroke(sel, 0.0, Stroke::new(2.0, ACCENT), StrokeKind::Middle);
    let hs = HANDLE_REACH as f32;
    for c in [
        sel.left_top(),
        sel.center_top(),
        sel.right_top(),
        sel.right_center(),
        sel.right_bottom(),
        sel.center_bottom(),
        sel.left_bottom(),
        sel.left_center(),
    ] {
        let r = ERect::from_center_size(c, Vec2::splat(hs));
        p.rect_filled(r, 0.0, Color32::WHITE);
        p.rect_stroke(r, 0.0, Stroke::new(1.5, ACCENT), StrokeKind::Middle);
    }
    let label = format!("{} × {}", size_px.0, size_px.1);
    let galley = p.layout_no_wrap(label, FontId::proportional(12.0), Color32::from_gray(242));
    let size = galley.size() + Vec2::new(12.0, 6.0);
    let mut at = Pos2::new(sel.min.x, sel.min.y - size.y - 6.0);
    if at.y < p.clip_rect().min.y {
        at.y = sel.min.y + 6.0;
    }
    let bg = ERect::from_min_size(at, size);
    p.rect_filled(bg, 6.0, Color32::from_rgba_unmultiplied(36, 36, 36, 235));
    p.galley(at + Vec2::new(6.0, 3.0), galley, Color32::from_gray(242));
}

/// Pinta las anotaciones (coordenadas de imagen) recortadas a `clip`.
pub fn annotations(p: &egui::Painter, t: ToScreen, base: &image::RgbaImage, doc: &Document, tools: &ToolState) {
    for (i, a) in doc.items.iter().enumerate() {
        one(p, t, base, a);
        if doc.selected == Some(i) {
            if let Some(r) = bounds(a) {
                let pad = t.len(a.style.width / 2.0 + 4.0);
                let rr = t.rect(r).expand(pad);
                let pts = [rr.left_top(), rr.right_top(), rr.right_bottom(), rr.left_bottom(), rr.left_top()];
                p.extend(EShape::dashed_line(&pts, Stroke::new(1.5, ACCENT), 6.0, 4.0));
            }
        }
    }
    // Cursor de texto.
    if let Some(Annotation { shape: Shape::Text { at, text }, style }) = tools.editing_text.and_then(|i| doc.items.get(i)) {
        let last = text.rsplit('\n').next().unwrap_or("");
        let lines = text.split('\n').count().max(1) as f64;
        let x = at.0 + last.chars().count() as f64 * style.font_size * 0.6 + 2.0;
        let y = at.1 + (lines - 1.0) * style.font_size * 1.2;
        let r = ERect::from_min_size(t.pos((x, y + style.font_size * 0.1)), Vec2::new(2.0, t.len(style.font_size * 1.05)));
        p.rect_filled(r, 0.0, Color32::WHITE);
    }
}

fn one(p: &egui::Painter, t: ToScreen, base: &image::RgbaImage, a: &Annotation) {
    let st = &a.style;
    let c = color(st.color, 1.0);
    let stroke = Stroke::new(t.len(st.width).max(1.0), c);
    match &a.shape {
        Shape::Rect { r } => {
            p.rect_stroke(t.rect(*r), 0.0, stroke, StrokeKind::Middle);
        }
        Shape::Ellipse { r } => {
            let rr = t.rect(*r);
            p.add(EShape::ellipse_stroke(rr.center(), rr.size() / 2.0, stroke));
        }
        Shape::Line { a, b } => {
            p.line_segment([t.pos(*a), t.pos(*b)], stroke);
        }
        Shape::Arrow { a, b } => {
            let head = (4.0 * st.width).max(12.0);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len = (dx * dx + dy * dy).sqrt();
            if len < 0.5 {
                return;
            }
            let (ux, uy) = (dx / len, dy / len);
            let back = (len - head * 0.8).max(0.0);
            p.line_segment([t.pos(*a), t.pos((a.0 + ux * back, a.1 + uy * back))], stroke);
            let (bx, by) = (b.0 - ux * head, b.1 - uy * head);
            let half = head * 0.5;
            let pts = vec![t.pos(*b), t.pos((bx - uy * half, by + ux * half)), t.pos((bx + uy * half, by - ux * half))];
            p.add(EShape::convex_polygon(pts, c, Stroke::NONE));
        }
        Shape::Pen { points } => {
            p.add(EShape::line(points.iter().map(|q| t.pos(*q)).collect(), stroke));
        }
        Shape::Marker { points } => {
            let s = Stroke::new(t.len(marker_width(st)), color(st.color, 0.35));
            p.add(EShape::line(points.iter().map(|q| t.pos(*q)).collect(), s));
        }
        Shape::Text { at, text } => {
            let size = t.len(st.font_size);
            for (i, line) in text.split('\n').enumerate() {
                let y = at.1 + i as f64 * st.font_size * 1.2;
                p.text(t.pos((at.0, y)), egui::Align2::LEFT_TOP, line, FontId::proportional(size), c);
            }
        }
        Shape::Counter { at, n } => {
            p.circle_filled(t.pos(*at), t.len(counter_radius(st)), c);
            p.text(t.pos(*at), egui::Align2::CENTER_CENTER, n.to_string(), FontId::proportional(t.len(st.font_size * 0.8)), Color32::WHITE);
        }
        Shape::Pixelate { r } => pixelate(p, t, base, *r),
    }
}

fn pixelate(p: &egui::Painter, t: ToScreen, base: &image::RgbaImage, r: Rect) {
    let block = (r.w / 20.0).max(8.0).round() as u32;
    let x0 = r.x.max(0.0).floor() as u32;
    let y0 = r.y.max(0.0).floor() as u32;
    let x1 = (r.right().ceil().max(0.0) as u32).min(base.width());
    let y1 = (r.bottom().ceil().max(0.0) as u32).min(base.height());
    let mut by = y0;
    while by < y1 {
        let bh = block.min(y1 - by);
        let mut bx = x0;
        while bx < x1 {
            let bw = block.min(x1 - bx);
            let mut sum = [0u64; 3];
            for y in by..by + bh {
                for x in bx..bx + bw {
                    let px = base.get_pixel(x, y);
                    for c in 0..3 {
                        sum[c] += px[c] as u64;
                    }
                }
            }
            let n = (bw * bh) as u64;
            let col = Color32::from_rgb((sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8);
            let rect = Rect { x: bx as f64, y: by as f64, w: bw as f64, h: bh as f64 };
            p.rect_filled(t.rect(rect), 0.0, col);
            bx += bw;
        }
        by += bh;
    }
}

/// Caja envolvente aproximada de una anotación.
fn bounds(a: &Annotation) -> Option<Rect> {
    let from_pts = |pts: &[(f64, f64)]| -> Option<Rect> {
        let (first, rest) = pts.split_first()?;
        let (mut x0, mut y0, mut x1, mut y1) = (first.0, first.1, first.0, first.1);
        for q in rest {
            x0 = x0.min(q.0);
            y0 = y0.min(q.1);
            x1 = x1.max(q.0);
            y1 = y1.max(q.1);
        }
        Some(Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 })
    };
    match &a.shape {
        Shape::Rect { r } | Shape::Ellipse { r } | Shape::Pixelate { r } => Some(*r),
        Shape::Arrow { a, b } | Shape::Line { a, b } => from_pts(&[*a, *b]),
        Shape::Pen { points } | Shape::Marker { points } => from_pts(points),
        Shape::Text { at, text } => Some(text_box(*at, text, a.style.font_size)),
        Shape::Counter { at, .. } => {
            let r = counter_radius(&a.style);
            Some(Rect { x: at.0 - r, y: at.1 - r, w: 2.0 * r, h: 2.0 * r })
        }
    }
}
