//! Lógica común de pashot (sin interfaz gráfica): geometría, anotaciones, estado de la captura,
//! historial, guardado y configuración. La usan la interfaz GTK (Linux) y la de egui
//! (Windows/macOS).

/// Identificador de la app (D-Bus, portal, `.desktop`).
pub const APP_ID: &str = "io.github.LuisLuna810.pashot";
/// Nombre visible.
pub const APP_NAME: &str = "Pashot";
/// Nombre del ejecutable y de las carpetas de datos.
pub const BIN_NAME: &str = "pashot";

pub mod annotate {
    pub mod model;
    pub mod tools;
}
pub mod capture {
    pub mod slice;
}
pub mod overlay {
    pub mod state;
}
pub mod config;
pub mod db;
pub mod demo;
pub mod editor_model;
pub mod geometry;
pub mod history_model;
pub mod paths;
pub mod save;

/// Dibuja las anotaciones sobre la imagen (cada interfaz aporta su motor de dibujo).
pub trait Flattener {
    fn flatten(&self, base: &image::RgbaImage, doc: &annotate::model::Document) -> anyhow::Result<image::RgbaImage>;
}

/// Aplanador simplificado para las pruebas del núcleo: contadores como cuadrados rellenos y
/// rectángulos con borde de 4 px; el resto no se dibuja.
#[cfg(test)]
pub struct TestFlattener;

#[cfg(test)]
impl Flattener for TestFlattener {
    fn flatten(&self, base: &image::RgbaImage, doc: &annotate::model::Document) -> anyhow::Result<image::RgbaImage> {
        use annotate::model::{Shape, counter_radius};
        let mut out = base.clone();
        let (w, h) = (out.width() as i64, out.height() as i64);
        let mut put = |x: i64, y: i64, c: [u8; 4]| {
            if x >= 0 && y >= 0 && x < w && y < h {
                out.put_pixel(x as u32, y as u32, image::Rgba(c));
            }
        };
        for a in &doc.items {
            let c = [a.style.color.0, a.style.color.1, a.style.color.2, a.style.color.3];
            match &a.shape {
                Shape::Counter { at, .. } => {
                    let r = counter_radius(&a.style) as i64;
                    for y in at.1 as i64 - r..=at.1 as i64 + r {
                        for x in at.0 as i64 - r..=at.0 as i64 + r {
                            put(x, y, c);
                        }
                    }
                }
                Shape::Rect { r } => {
                    let (x0, y0, x1, y1) = (r.x as i64, r.y as i64, r.right() as i64, r.bottom() as i64);
                    for t in 0..4 {
                        for x in x0..=x1 {
                            put(x, y0 + t, c);
                            put(x, y1 - t, c);
                        }
                        for y in y0..=y1 {
                            put(x0 + t, y, c);
                            put(x1 - t, y, c);
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(out)
    }
}
