//! Pintado de la superposición de un monitor: captura congelada, oscurecido, selección y anotaciones.
use gtk4::{cairo, pango};

use super::state::{HANDLE_REACH, OverlayState};
use crate::annotate::model::{Document, Shape, text_box};
use crate::annotate::tools::ToolState;
use crate::annotate::render;

/// Color de acento (#0D9488).
pub const ACCENT: (f64, f64, f64) = (13.0 / 255.0, 148.0 / 255.0, 136.0 / 255.0);
/// Opacidad del oscurecido fuera de la selección.
pub const DIM_ALPHA: f64 = 0.4;

pub struct Frame<'a> {
    /// Captura del monitor como superficie Cairo (en píxeles de imagen).
    pub surface: &'a cairo::ImageSurface,
    /// Píxeles de imagen por píxel lógico.
    pub k: f64,
    pub state: &'a OverlayState,
    pub mon: usize,
    /// Imagen del monitor (el pixelado la muestrea; las anotaciones están en sus coordenadas).
    pub image: &'a image::RgbaImage,
}

pub fn draw(cr: &cairo::Context, f: &Frame, width: f64, height: f64) {
    // Captura congelada, a escala lógica.
    let _ = cr.save();
    cr.scale(1.0 / f.k, 1.0 / f.k);
    let _ = cr.set_source_surface(f.surface, 0.0, 0.0);
    cr.source().set_filter(cairo::Filter::Good);
    let _ = cr.paint();
    let _ = cr.restore();

    let sel = f.state.selection.filter(|_| f.state.active == Some(f.mon));

    // Oscurecido fuera de la selección.
    cr.set_fill_rule(cairo::FillRule::EvenOdd);
    cr.rectangle(0.0, 0.0, width, height);
    if let Some(s) = sel {
        cr.rectangle(s.x, s.y, s.w, s.h);
    }
    cr.set_source_rgba(0.0, 0.0, 0.0, DIM_ALPHA);
    let _ = cr.fill();
    cr.set_fill_rule(cairo::FillRule::Winding);

    let Some(s) = sel else { return };

    // Anotaciones, recortadas a la selección.
    let _ = cr.save();
    cr.rectangle(s.x, s.y, s.w, s.h);
    cr.clip();
    cr.scale(1.0 / f.k, 1.0 / f.k);
    render::paint(cr, f.image, &f.state.doc);
    draw_text_caret(cr, &f.state.doc, &f.state.tools);
    let _ = cr.restore();

    // Borde y tiradores.
    cr.set_source_rgb(ACCENT.0, ACCENT.1, ACCENT.2);
    cr.set_line_width(2.0);
    cr.rectangle(s.x, s.y, s.w, s.h);
    let _ = cr.stroke();
    let hs = HANDLE_REACH;
    for (hx, hy) in [
        (s.x, s.y),
        (s.x + s.w / 2.0, s.y),
        (s.right(), s.y),
        (s.right(), s.y + s.h / 2.0),
        (s.right(), s.bottom()),
        (s.x + s.w / 2.0, s.bottom()),
        (s.x, s.bottom()),
        (s.x, s.y + s.h / 2.0),
    ] {
        cr.rectangle(hx - hs / 2.0, hy - hs / 2.0, hs, hs);
        cr.set_source_rgb(1.0, 1.0, 1.0);
        let _ = cr.fill_preserve();
        cr.set_source_rgb(ACCENT.0, ACCENT.1, ACCENT.2);
        cr.set_line_width(1.5);
        let _ = cr.stroke();
    }

    draw_size_label(cr, s, f.k, width);
}

/// Cursor de texto al final del texto que se está escribiendo (en coordenadas del documento).
pub fn draw_text_caret(cr: &cairo::Context, doc: &Document, tools: &ToolState) {
    let Some(idx) = tools.editing_text else { return };
    let Some(item) = doc.items.get(idx) else { return };
    let Shape::Text { at, text } = &item.shape else { return };
    let size = item.style.font_size;
    let b = text_box(*at, text, size);
    let last_line = text.rsplit('\n').next().unwrap_or("");
    let x = at.0 + last_line.chars().count() as f64 * size * 0.6 + 2.0;
    let y = b.bottom() - size * 1.2;
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.9);
    cr.rectangle(x, y + size * 0.1, 2.0, size * 1.05);
    let _ = cr.fill_preserve();
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.6);
    cr.set_line_width(1.0);
    let _ = cr.stroke();
}

/// Etiqueta "ancho × alto" en píxeles reales, encima de la selección (o dentro si no cabe).
fn draw_size_label(cr: &cairo::Context, s: crate::geometry::Rect, k: f64, width: f64) {
    let text = format!("{} × {}", (s.w * k).round() as i64, (s.h * k).round() as i64);
    let layout = pangocairo::functions::create_layout(cr);
    let mut font = pango::FontDescription::from_string("Sans");
    font.set_absolute_size(12.0 * pango::SCALE as f64);
    layout.set_font_description(Some(&font));
    layout.set_text(&text);
    let (tw, th) = layout.pixel_size();
    let (pw, ph) = (tw as f64 + 12.0, th as f64 + 6.0);
    let x = s.x.min(width - pw).max(0.0);
    let y = if s.y - ph - 6.0 >= 0.0 { s.y - ph - 6.0 } else { s.y + 6.0 };
    cr.set_source_rgba(0.14, 0.14, 0.14, 0.92);
    rounded_rect(cr, x, y, pw, ph, 6.0);
    let _ = cr.fill();
    cr.set_source_rgb(0.95, 0.95, 0.95);
    cr.move_to(x + 6.0, y + 3.0);
    pangocairo::functions::show_layout(cr, &layout);
}

fn rounded_rect(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    use std::f64::consts::{FRAC_PI_2, PI};
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -FRAC_PI_2, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, FRAC_PI_2);
    cr.arc(x + r, y + h - r, r, FRAC_PI_2, PI);
    cr.arc(x + r, y + r, r, PI, 3.0 * FRAC_PI_2);
    cr.close_path();
}
