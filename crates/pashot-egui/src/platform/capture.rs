//! Monitores y captura de pantalla. En Windows/macOS con `xcap`; en Linux (solo desarrollo) con la
//! imagen de `PASHOT_DEMO_BACKGROUND`.
use pashot_core::geometry::Rect;

/// Un monitor con su posición en el escritorio (píxeles físicos), tamaño en píxeles y escala.
#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub name: String,
    pub origin_px: (i32, i32),
    pub size_px: (u32, u32),
    /// Píxeles físicos por punto lógico.
    pub scale: f64,
}

impl Monitor {
    /// Tamaño lógico (local al monitor), el que usa el estado de la superposición.
    pub fn logical(&self) -> Rect {
        Rect { x: 0.0, y: 0.0, w: self.size_px.0 as f64 / self.scale, h: self.size_px.1 as f64 / self.scale }
    }
}

/// Datos tal como los da el sistema: nombre, x, y, ancho, alto, escala.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub type RawMonitor = (String, i32, i32, u32, u32, f32);

/// Normaliza los monitores: en Windows `xcap` da píxeles físicos; en macOS da puntos (y la imagen
/// sale en píxeles físicos), así que allí se multiplica por la escala.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub fn monitors_from_raw(raw: &[RawMonitor], coords_in_points: bool) -> Vec<Monitor> {
    raw.iter()
        .map(|(name, x, y, w, h, scale)| {
            let scale = if scale.is_finite() && *scale > 0.0 { *scale as f64 } else { 1.0 };
            let k = if coords_in_points { scale } else { 1.0 };
            Monitor {
                name: name.clone(),
                origin_px: ((*x as f64 * k).round() as i32, (*y as f64 * k).round() as i32),
                size_px: ((*w as f64 * k).round() as u32, (*h as f64 * k).round() as u32),
                scale,
            }
        })
        .collect()
}

/// Un monitor capturado.
pub struct Shot {
    pub monitor: Monitor,
    pub image: image::RgbaImage,
}

/// Captura todos los monitores.
#[cfg(any(windows, target_os = "macos"))]
pub fn capture_all() -> anyhow::Result<Vec<Shot>> {
    let monitors = xcap::Monitor::all()?;
    let mut raw = Vec::new();
    let mut images = Vec::new();
    for m in &monitors {
        raw.push((m.name()?, m.x()?, m.y()?, m.width()?, m.height()?, m.scale_factor()?));
        images.push(m.capture_image()?);
    }
    anyhow::ensure!(!raw.is_empty(), "no se encontraron monitores");
    // Unidades deducidas de los datos: si el ancho informado no coincide con el de la imagen,
    // las coordenadas están en puntos (macOS) y la imagen en píxeles físicos.
    let coords_in_points = images[0].width() != raw[0].3;
    let monitors = monitors_from_raw(&raw, coords_in_points);
    Ok(monitors.into_iter().zip(images).map(|(monitor, image)| Shot { monitor, image }).collect())
}

/// En Linux (solo desarrollo): la imagen de `PASHOT_DEMO_BACKGROUND`, troceada en monitores de
/// 1920×1080 colocados uno junto a otro.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn capture_all() -> anyhow::Result<Vec<Shot>> {
    let path = pashot_core::demo::background()
        .ok_or_else(|| anyhow::anyhow!("en Linux esta versión solo funciona con PASHOT_DEMO_BACKGROUND"))?;
    let full = image::open(path)?.to_rgba8();
    let count = (full.width() / 1920).max(1);
    Ok((0..count)
        .map(|i| {
            let w = full.width() / count;
            let image = image::imageops::crop_imm(&full, i * w, 0, w, full.height()).to_image();
            let monitor = Monitor { name: format!("DEMO-{i}"), origin_px: ((i * w) as i32, 0), size_px: (w, full.height()), scale: 1.0 };
            Shot { monitor, image }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_mixed_scaling() {
        let raw = vec![
            ("DISPLAY1".to_string(), 0, 0, 1920, 1080, 1.0),
            ("DISPLAY2".to_string(), 1920, 0, 2560, 1440, 1.25),
        ];
        let m = monitors_from_raw(&raw, false);
        assert_eq!(m[1].origin_px, (1920, 0));
        assert_eq!(m[1].size_px, (2560, 1440));
        assert_eq!(m[1].logical(), Rect { x: 0., y: 0., w: 2048., h: 1152. });
        assert_eq!(m[0].logical(), Rect { x: 0., y: 0., w: 1920., h: 1080. });
    }

    #[test]
    fn windows_monitor_left_of_primary() {
        let raw = vec![("DISPLAY2".to_string(), -1920, 0, 1920, 1080, 1.0), ("DISPLAY1".to_string(), 0, 0, 1920, 1080, 1.0)];
        let m = monitors_from_raw(&raw, false);
        assert_eq!(m[0].origin_px, (-1920, 0));
        assert_eq!(m[0].name, "DISPLAY2");
    }

    #[test]
    fn macos_retina_points() {
        let raw = vec![("Built-in".to_string(), 0, 0, 1512, 982, 2.0), ("External".to_string(), 1512, 0, 1920, 1080, 1.0)];
        let m = monitors_from_raw(&raw, true);
        assert_eq!(m[0].size_px, (3024, 1964));
        assert_eq!(m[0].logical(), Rect { x: 0., y: 0., w: 1512., h: 982. });
        assert_eq!(m[1].origin_px, (1512, 0));
        assert_eq!(m[1].size_px, (1920, 1080));
    }

    #[test]
    fn invalid_scale_is_treated_as_one() {
        let m = monitors_from_raw(&[("X".to_string(), 0, 0, 800, 600, 0.0)], false);
        assert_eq!(m[0].scale, 1.0);
    }
}
