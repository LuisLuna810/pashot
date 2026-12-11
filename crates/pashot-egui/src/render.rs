//! Aplanado de anotaciones con tiny-skia (Windows/macOS), con el mismo aspecto que el de Cairo en
//! Linux. El texto usa DejaVu Sans Bold incluida en el binario.
use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use pashot_core::annotate::model::{Annotation, Document, Rgba, Shape, counter_radius, marker_width};
use pashot_core::geometry::Rect;
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

static FONT_BYTES: &[u8] = include_bytes!("../assets/DejaVuSans-Bold.ttf");

fn font() -> FontRef<'static> {
    FontRef::try_from_slice(FONT_BYTES).expect("fuente incluida válida")
}

pub struct SkiaFlattener;

impl pashot_core::Flattener for SkiaFlattener {
    fn flatten(&self, base: &image::RgbaImage, doc: &Document) -> anyhow::Result<image::RgbaImage> {
        let (w, h) = base.dimensions();
        let mut data = Vec::with_capacity((w * h * 4) as usize);
        for p in base.pixels() {
            let a = p[3] as u32;
            let pm = |c: u8| ((c as u32 * a + 127) / 255) as u8;
            data.extend_from_slice(&[pm(p[0]), pm(p[1]), pm(p[2]), p[3]]);
        }
        let size = tiny_skia::IntSize::from_wh(w.max(1), h.max(1)).ok_or_else(|| anyhow::anyhow!("tamaño de imagen inválido"))?;
        let mut pixmap = Pixmap::from_vec(data, size).ok_or_else(|| anyhow::anyhow!("no se pudo crear el lienzo"))?;
        let font = font();
        for a in &doc.items {
            paint_one(&mut pixmap, base, &font, a);
        }
        let mut out = image::RgbaImage::new(w, h);
        for (dst, src) in out.pixels_mut().zip(pixmap.pixels()) {
            let c = src.demultiply();
            *dst = image::Rgba([c.red(), c.green(), c.blue(), c.alpha()]);
        }
        Ok(out)
    }
}

fn paint_for(c: Rgba, alpha: f64) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c.0, c.1, c.2, (c.3 as f64 * alpha).round().clamp(0.0, 255.0) as u8);
    p.anti_alias = true;
    p
}

fn stroke(width: f64) -> Stroke {
    Stroke { width: width as f32, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() }
}

fn polyline(points: &[(f64, f64)]) -> Option<tiny_skia::Path> {
    let (first, rest) = points.split_first()?;
    let mut pb = PathBuilder::new();
    pb.move_to(first.0 as f32, first.1 as f32);
    if rest.is_empty() {
        pb.line_to(first.0 as f32 + 0.01, first.1 as f32);
    }
    for p in rest {
        pb.line_to(p.0 as f32, p.1 as f32);
    }
    pb.finish()
}

fn paint_one(pm: &mut Pixmap, base: &image::RgbaImage, font: &FontRef<'static>, a: &Annotation) {
    let st = &a.style;
    let paint = paint_for(st.color, 1.0);
    let id = Transform::identity();
    match &a.shape {
        Shape::Rect { r } => {
            if let Some(rect) = tiny_skia::Rect::from_xywh(r.x as f32, r.y as f32, r.w as f32, r.h as f32) {
                let path = PathBuilder::from_rect(rect);
                pm.stroke_path(&path, &paint, &stroke(st.width), id, None);
            }
        }
        Shape::Ellipse { r } => {
            if let Some(path) = tiny_skia::Rect::from_xywh(r.x as f32, r.y as f32, r.w as f32, r.h as f32)
                .and_then(PathBuilder::from_oval)
            {
                pm.stroke_path(&path, &paint, &stroke(st.width), id, None);
            }
        }
        Shape::Line { a, b } => {
            if let Some(path) = polyline(&[*a, *b]) {
                pm.stroke_path(&path, &paint, &stroke(st.width), id, None);
            }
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
            if let Some(path) = polyline(&[*a, (a.0 + ux * back, a.1 + uy * back)]) {
                pm.stroke_path(&path, &paint, &stroke(st.width), id, None);
            }
            let (bx, by) = (b.0 - ux * head, b.1 - uy * head);
            let half = head * 0.5;
            let mut pb = PathBuilder::new();
            pb.move_to(b.0 as f32, b.1 as f32);
            pb.line_to((bx - uy * half) as f32, (by + ux * half) as f32);
            pb.line_to((bx + uy * half) as f32, (by - ux * half) as f32);
            pb.close();
            if let Some(path) = pb.finish() {
                pm.fill_path(&path, &paint, FillRule::Winding, id, None);
            }
        }
        Shape::Pen { points } => {
            if let Some(path) = polyline(points) {
                pm.stroke_path(&path, &paint, &stroke(st.width), id, None);
            }
        }
        Shape::Marker { points } => {
            if let Some(path) = polyline(points) {
                pm.stroke_path(&path, &paint_for(st.color, 0.35), &stroke(marker_width(st)), id, None);
            }
        }
        Shape::Text { at, text } => draw_text(pm, font, text, *at, st.font_size, st.color),
        Shape::Counter { at, n } => {
            let radius = counter_radius(st);
            if let Some(path) = PathBuilder::from_circle(at.0 as f32, at.1 as f32, radius as f32) {
                pm.fill_path(&path, &paint, FillRule::Winding, id, None);
            }
            let label = n.to_string();
            let size = st.font_size * 0.8;
            let (tw, th) = text_size(font, &label, size);
            draw_text(pm, font, &label, (at.0 - tw / 2.0, at.1 - th / 2.0), size, Rgba(255, 255, 255, 255));
        }
        Shape::Pixelate { r } => pixelate(pm, base, *r),
    }
}

/// Ancho y alto (una línea por cada salto) del texto en píxeles.
fn text_size(font: &FontRef<'static>, text: &str, size: f64) -> (f64, f64) {
    let scaled = font.as_scaled(PxScale::from(size as f32));
    let width = text
        .split('\n')
        .map(|line| line.chars().map(|c| scaled.h_advance(font.glyph_id(c)) as f64).sum::<f64>())
        .fold(0.0, f64::max);
    let lines = text.split('\n').count().max(1) as f64;
    (width, lines * size * 1.2)
}

/// Texto con la esquina superior izquierda en `at`; interlineado 1,2 em (como `text_box`).
fn draw_text(pm: &mut Pixmap, font: &FontRef<'static>, text: &str, at: (f64, f64), size: f64, color: Rgba) {
    let scale = PxScale::from(size as f32);
    let scaled = font.as_scaled(scale);
    let (w, h) = (pm.width() as i64, pm.height() as i64);
    let pixels = pm.pixels_mut();
    for (i, line) in text.split('\n').enumerate() {
        let baseline = at.1 + i as f64 * size * 1.2 + size * 0.1 + scaled.ascent() as f64;
        let mut x = at.0;
        let mut prev = None;
        for c in line.chars() {
            let gid = font.glyph_id(c);
            if let Some(p) = prev {
                x += scaled.kern(p, gid) as f64;
            }
            let glyph = gid.with_scale_and_position(scale, ab_glyph::point(x as f32, baseline as f32));
            if let Some(outlined) = font.outline_glyph(glyph) {
                let bounds = outlined.px_bounds();
                outlined.draw(|gx, gy, coverage| {
                    let px = bounds.min.x as i64 + gx as i64;
                    let py = bounds.min.y as i64 + gy as i64;
                    if px < 0 || py < 0 || px >= w || py >= h {
                        return;
                    }
                    let alpha = coverage.clamp(0.0, 1.0) * color.3 as f32 / 255.0;
                    let dst = &mut pixels[(py * w + px) as usize];
                    let blend = |s: u8, d: u8| (s as f32 * alpha + d as f32 * (1.0 - alpha)).round() as u8;
                    // Píxeles premultiplicados: el color de origen se premultiplica con su alfa.
                    let (r, g, b, a) = (dst.red(), dst.green(), dst.blue(), dst.alpha());
                    let na = (255.0 * alpha + a as f32 * (1.0 - alpha)).round() as u8;
                    if let Some(p) = tiny_skia::PremultipliedColorU8::from_rgba(
                        blend(color.0, r).min(na),
                        blend(color.1, g).min(na),
                        blend(color.2, b).min(na),
                        na,
                    ) {
                        *dst = p;
                    }
                });
            }
            x += scaled.h_advance(gid) as f64;
            prev = Some(gid);
        }
    }
}

fn pixelate(pm: &mut Pixmap, base: &image::RgbaImage, r: Rect) {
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
            let n = (bw * bh) as u64;
            let mut paint = Paint::default();
            paint.set_color_rgba8((sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8, 255);
            paint.anti_alias = false;
            if let Some(rect) = tiny_skia::Rect::from_xywh(bx as f32, by as f32, bw as f32, bh as f32) {
                pm.fill_rect(rect, &paint, Transform::identity(), None);
            }
            bx += bw;
        }
        by += bh;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pashot_core::Flattener;
    use pashot_core::annotate::model::{Annotation, Rgba, Shape, Style};
    use pashot_core::geometry::Rect;

    fn white(w: u32, h: u32) -> image::RgbaImage {
        image::RgbaImage::from_pixel(w, h, image::Rgba([255, 255, 255, 255]))
    }

    fn flat(base: &image::RgbaImage, d: &Document) -> image::RgbaImage {
        SkiaFlattener.flatten(base, d).unwrap()
    }

    #[test]
    fn rect_border_only() {
        let mut d = Document::default();
        d.push(Annotation {
            shape: Shape::Rect { r: Rect { x: 10., y: 10., w: 50., h: 50. } },
            style: Style { color: Rgba(0, 0, 255, 255), width: 4.0, font_size: 24.0 },
        });
        let out = flat(&white(100, 100), &d);
        assert_eq!(out.get_pixel(10, 30), &image::Rgba([0, 0, 255, 255]));
        assert_eq!(out.get_pixel(35, 35), &image::Rgba([255, 255, 255, 255]));
    }

    #[test]
    fn base_colors_exact() {
        let base = image::RgbaImage::from_pixel(8, 8, image::Rgba([12, 200, 99, 255]));
        assert_eq!(flat(&base, &Document::default()).get_pixel(3, 3), &image::Rgba([12, 200, 99, 255]));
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
        let out = flat(&base, &d);
        assert_eq!(out.get_pixel(0, 0), out.get_pixel(1, 0));
        let v = out.get_pixel(0, 0)[0];
        assert!((100..=155).contains(&v), "gris medio esperado, fue {v}");
    }

    #[test]
    fn marker_translucent() {
        let mut d = Document::default();
        d.push(Annotation {
            shape: Shape::Marker { points: vec![(0., 50.), (100., 50.)] },
            style: Style { color: Rgba(255, 0, 0, 255), width: 4.0, font_size: 24.0 },
        });
        let m = *flat(&white(100, 100), &d).get_pixel(50, 50);
        assert!(m[0] == 255 && m[1] > 100 && m[1] < 255, "marcador translúcido, fue {m:?}");
    }

    fn dark_pixels(img: &image::RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32) -> usize {
        (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).filter(|&(x, y)| img.get_pixel(x, y)[0] < 128).count()
    }

    #[test]
    fn text_with_accents_and_newline() {
        let mut d = Document::default();
        d.push(Annotation {
            shape: Shape::Text { at: (10., 5.), text: "canción ñ\nsegunda".into() },
            style: Style { color: Rgba(0, 0, 0, 255), width: 4.0, font_size: 24.0 },
        });
        let out = flat(&white(240, 80), &d);
        assert!(dark_pixels(&out, 10, 5, 200, 33) > 40, "primera línea");
        assert!(dark_pixels(&out, 10, 34, 200, 63) > 40, "segunda línea");
    }

    #[test]
    fn counter_and_ellipse_not_joined() {
        let mut d = Document::default();
        d.push(Annotation { shape: Shape::Counter { at: (20., 20.), n: 1 }, style: Style::default() });
        d.push(Annotation { shape: Shape::Ellipse { r: Rect { x: 140., y: 140., w: 40., h: 40. } }, style: Style::default() });
        let out = flat(&white(200, 200), &d);
        assert_ne!(out.get_pixel(20 + 12, 20), &image::Rgba([255, 255, 255, 255]), "disco del contador");
        assert_ne!(out.get_pixel(180, 160), &image::Rgba([255, 255, 255, 255]), "borde de la elipse");
        for y in 60..120 {
            assert_eq!(out.get_pixel(100, y), &image::Rgba([255, 255, 255, 255]), "píxel (100, {y})");
        }
    }

    #[test]
    fn arrow_has_filled_head() {
        let mut d = Document::default();
        d.push(Annotation { shape: Shape::Arrow { a: (10., 50.), b: (90., 50.) }, style: Style::default() });
        let out = flat(&white(100, 100), &d);
        assert_ne!(out.get_pixel(85, 50), &image::Rgba([255, 255, 255, 255]));
        assert_ne!(out.get_pixel(80, 54), &image::Rgba([255, 255, 255, 255]), "cabeza más ancha que la línea");
    }
}
