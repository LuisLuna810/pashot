//! Pintado de anotaciones con Cairo y aplanado a imagen RGBA.
use gtk4::cairo;

use gtk4::pango;

use super::model::{Annotation, Document, Rgba, Shape, counter_radius, marker_width, text_box};
use crate::geometry::Rect;

/// Pinta las anotaciones (no la imagen base) en el contexto, en coordenadas de imagen.
/// `base` se usa para muestrear el pixelado.
pub fn paint(cr: &cairo::Context, base: &image::RgbaImage, doc: &Document) {
    paint_items(cr, base, &doc.items, doc.selected);
}

fn paint_items(cr: &cairo::Context, base: &image::RgbaImage, items: &[Annotation], selected: Option<usize>) {
    for (i, a) in items.iter().enumerate() {
        let _ = cr.save();
        paint_one(cr, base, a);
        let _ = cr.restore();
        if selected == Some(i) {
            paint_selection_hint(cr, a);
        }
    }
}

fn set_color(cr: &cairo::Context, c: Rgba, alpha: f64) {
    cr.set_source_rgba(c.0 as f64 / 255.0, c.1 as f64 / 255.0, c.2 as f64 / 255.0, c.3 as f64 / 255.0 * alpha);
}

fn polyline(cr: &cairo::Context, pts: &[(f64, f64)]) {
    if let Some((first, rest)) = pts.split_first() {
        cr.move_to(first.0, first.1);
        if rest.is_empty() {
            cr.line_to(first.0 + 0.01, first.1);
        }
        for p in rest {
            cr.line_to(p.0, p.1);
        }
    }
}

fn text_layout(cr: &cairo::Context, text: &str, font_size: f64) -> pango::Layout {
    let layout = pangocairo::functions::create_layout(cr);
    let mut font = pango::FontDescription::from_string("Sans Bold");
    font.set_absolute_size(font_size * pango::SCALE as f64);
    layout.set_font_description(Some(&font));
    layout.set_text(text);
    layout
}

fn paint_one(cr: &cairo::Context, base: &image::RgbaImage, a: &Annotation) {
    // Trazo limpio: el texto deja un punto actual y un arco posterior se uniría a él con una línea.
    cr.new_path();
    let st = &a.style;
    cr.set_line_width(st.width);
    cr.set_line_cap(cairo::LineCap::Round);
    cr.set_line_join(cairo::LineJoin::Round);
    set_color(cr, st.color, 1.0);
    match &a.shape {
        Shape::Rect { r } => {
            cr.rectangle(r.x, r.y, r.w, r.h);
            let _ = cr.stroke();
        }
        Shape::Ellipse { r } => {
            if r.w > 0.0 && r.h > 0.0 {
                let _ = cr.save();
                cr.translate(r.x + r.w / 2.0, r.y + r.h / 2.0);
                cr.scale(r.w / 2.0, r.h / 2.0);
                cr.arc(0.0, 0.0, 1.0, 0.0, std::f64::consts::TAU);
                let _ = cr.restore();
                let _ = cr.stroke();
            }
        }
        Shape::Line { a, b } => {
            polyline(cr, &[*a, *b]);
            let _ = cr.stroke();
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
            polyline(cr, &[*a, (a.0 + ux * back, a.1 + uy * back)]);
            let _ = cr.stroke();
            let (bx, by) = (b.0 - ux * head, b.1 - uy * head);
            let half = head * 0.5;
            cr.move_to(b.0, b.1);
            cr.line_to(bx - uy * half, by + ux * half);
            cr.line_to(bx + uy * half, by - ux * half);
            cr.close_path();
            let _ = cr.fill();
        }
        Shape::Pen { points } => {
            polyline(cr, points);
            let _ = cr.stroke();
        }
        Shape::Marker { points } => {
            cr.set_line_width(marker_width(st));
            set_color(cr, st.color, 0.35);
            polyline(cr, points);
            let _ = cr.stroke();
        }
        Shape::Text { at, text } => {
            let layout = text_layout(cr, text, st.font_size);
            cr.move_to(at.0, at.1);
            pangocairo::functions::show_layout(cr, &layout);
        }
        Shape::Counter { at, n } => {
            let radius = counter_radius(st);
            cr.arc(at.0, at.1, radius, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();
            cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
            let layout = text_layout(cr, &n.to_string(), st.font_size * 0.8);
            let (w, h) = layout.pixel_size();
            cr.move_to(at.0 - w as f64 / 2.0, at.1 - h as f64 / 2.0);
            pangocairo::functions::show_layout(cr, &layout);
        }
        Shape::Pixelate { r } => paint_pixelate(cr, base, *r),
    }
}

fn paint_pixelate(cr: &cairo::Context, base: &image::RgbaImage, r: Rect) {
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
                    let p = base.get_pixel(x, y);
                    for c in 0..3 {
                        sum[c] += p[c] as u64;
                    }
                }
            }
            let n = (bw * bh) as f64;
            cr.set_source_rgb(sum[0] as f64 / n / 255.0, sum[1] as f64 / n / 255.0, sum[2] as f64 / n / 255.0);
            cr.rectangle(bx as f64, by as f64, bw as f64, bh as f64);
            let _ = cr.fill();
            bx += bw;
        }
        by += bh;
    }
}

/// Marco discontinuo alrededor de la anotación seleccionada (solo en pantalla, nunca en el resultado).
fn paint_selection_hint(cr: &cairo::Context, a: &Annotation) {
    let Some(r) = bounds(a) else { return };
    let _ = cr.save();
    cr.set_source_rgba(0.051, 0.580, 0.533, 1.0);
    cr.set_line_width(1.5);
    cr.set_dash(&[6.0, 4.0], 0.0);
    let pad = a.style.width / 2.0 + 4.0;
    cr.rectangle(r.x - pad, r.y - pad, r.w + 2.0 * pad, r.h + 2.0 * pad);
    let _ = cr.stroke();
    let _ = cr.restore();
}

/// Caja envolvente aproximada de una anotación.
pub fn bounds(a: &Annotation) -> Option<Rect> {
    let from_pts = |pts: &[(f64, f64)]| -> Option<Rect> {
        let (first, rest) = pts.split_first()?;
        let (mut x0, mut y0, mut x1, mut y1) = (first.0, first.1, first.0, first.1);
        for p in rest {
            x0 = x0.min(p.0);
            y0 = y0.min(p.1);
            x1 = x1.max(p.0);
            y1 = y1.max(p.1);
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

/// Aplanador de anotaciones con Cairo (el que usa la app de Linux al guardar).
pub struct CairoFlattener;

impl pashot_core::Flattener for CairoFlattener {
    fn flatten(&self, base: &image::RgbaImage, doc: &Document) -> anyhow::Result<image::RgbaImage> {
        flatten(base, doc)
    }
}

/// Crea una superficie Cairo ARGB32 (premultiplicada) con el contenido de la imagen.
pub fn surface_from_rgba(img: &image::RgbaImage) -> anyhow::Result<cairo::ImageSurface> {
    let (w, h) = img.dimensions();
    let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, w as i32, h as i32)?;
    let stride = surface.stride() as usize;
    {
        let mut data = surface.data()?;
        for (x, y, p) in img.enumerate_pixels() {
            let a = p[3] as u32;
            let pm = |c: u8| ((c as u32 * a + 127) / 255) as u8;
            let i = y as usize * stride + x as usize * 4;
            // ARGB32 nativo (little-endian): B, G, R, A, premultiplicado.
            data[i] = pm(p[2]);
            data[i + 1] = pm(p[1]);
            data[i + 2] = pm(p[0]);
            data[i + 3] = p[3];
        }
    }
    surface.mark_dirty();
    Ok(surface)
}

/// Devuelve la imagen base con las anotaciones aplicadas (sin marcas de selección).
pub fn flatten(base: &image::RgbaImage, doc: &Document) -> anyhow::Result<image::RgbaImage> {
    let (w, h) = base.dimensions();
    let mut surface = surface_from_rgba(base)?;
    {
        let cr = cairo::Context::new(&surface)?;
        paint_items(&cr, base, &doc.items, None);
    }
    surface.flush();
    let stride = surface.stride() as usize;
    let data = surface.data()?;
    let mut out = image::RgbaImage::new(w, h);
    for (x, y, p) in out.enumerate_pixels_mut() {
        let i = y as usize * stride + x as usize * 4;
        let a = data[i + 3] as u32;
        let un = |c: u8| if a == 0 { 0 } else { ((c as u32 * 255 + a / 2) / a).min(255) as u8 };
        *p = image::Rgba([un(data[i + 2]), un(data[i + 1]), un(data[i]), data[i + 3]]);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotate::model::{Annotation, Rgba, Shape, Style};
    use crate::geometry::Rect;

    fn white(w: u32, h: u32) -> image::RgbaImage {
        image::RgbaImage::from_pixel(w, h, image::Rgba([255, 255, 255, 255]))
    }

    #[test]
    fn flatten_draws_rect_border_only() {
        let mut d = Document::default();
        d.push(Annotation {
            shape: Shape::Rect { r: Rect { x: 10., y: 10., w: 50., h: 50. } },
            style: Style { color: Rgba(0, 0, 255, 255), width: 4.0, font_size: 24.0 },
        });
        let out = flatten(&white(100, 100), &d).unwrap();
        assert_eq!(out.get_pixel(10, 30), &image::Rgba([0, 0, 255, 255]));
        assert_eq!(out.get_pixel(35, 35), &image::Rgba([255, 255, 255, 255]));
        assert_eq!(out.dimensions(), (100, 100));
    }

    #[test]
    fn shapes_after_text_are_not_joined_by_a_stray_line() {
        let mut d = Document::default();
        d.push(Annotation { shape: Shape::Counter { at: (20., 20.), n: 1 }, style: Style::default() });
        d.push(Annotation { shape: Shape::Ellipse { r: Rect { x: 140., y: 140., w: 40., h: 40. } }, style: Style::default() });
        let out = flatten(&white(200, 200), &d).unwrap();
        // Franja entre el contador y la elipse (por donde pasaría la línea fantasma): toda blanca.
        for y in 60..120 {
            assert_eq!(out.get_pixel(100, y), &image::Rgba([255, 255, 255, 255]), "píxel (100, {y})");
        }
    }

    #[test]
    fn flatten_keeps_base_colors_exact() {
        let base = image::RgbaImage::from_pixel(8, 8, image::Rgba([12, 200, 99, 255]));
        let out = flatten(&base, &Document::default()).unwrap();
        assert_eq!(out.get_pixel(3, 3), &image::Rgba([12, 200, 99, 255]));
    }

    #[test]
    fn pixelate_averages_blocks() {
        let mut base = white(16, 16);
        for (x, _, px) in base.enumerate_pixels_mut() {
            if x % 2 == 0 {
                *px = image::Rgba([0, 0, 0, 255]);
            }
        }
        let mut d = Document::default();
        d.push(Annotation { shape: Shape::Pixelate { r: Rect { x: 0., y: 0., w: 16., h: 16. } }, style: Style::default() });
        let out = flatten(&base, &d).unwrap();
        assert_eq!(out.get_pixel(0, 0), out.get_pixel(1, 0));
        let v = out.get_pixel(0, 0)[0];
        assert!((100..=155).contains(&v), "gris medio esperado, fue {v}");
    }

    #[test]
    fn marker_is_translucent_and_text_draws_pixels() {
        let mut d = Document::default();
        d.push(Annotation {
            shape: Shape::Marker { points: vec![(0., 50.), (100., 50.)] },
            style: Style { color: Rgba(255, 0, 0, 255), width: 4.0, font_size: 24.0 },
        });
        d.push(Annotation {
            shape: Shape::Text { at: (10., 5.), text: "Hola".into() },
            style: Style { color: Rgba(0, 0, 0, 255), width: 4.0, font_size: 24.0 },
        });
        let out = flatten(&white(100, 100), &d).unwrap();
        let m = out.get_pixel(50, 50);
        assert!(m[0] == 255 && m[1] > 100 && m[1] < 255, "marcador translúcido, fue {m:?}");
        let dark = (5..35).flat_map(|y| (10..80).map(move |x| (x, y))).filter(|&(x, y)| out.get_pixel(x, y)[0] < 128).count();
        assert!(dark > 20, "el texto debería dibujar píxeles oscuros ({dark})");
    }
}
