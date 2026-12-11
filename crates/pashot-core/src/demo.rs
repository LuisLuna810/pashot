//! Modo de demostración (solo para desarrollo y documentación).
//!
//! Con `PASHOT_DEMO_BACKGROUND=<png>` la captura usa esa imagen en lugar de pedir la pantalla al
//! portal (sirve para hacer capturas de pantalla de pashot sin mostrar el escritorio real). Con
//! `PASHOT_DEMO_SCENE=<json>` además se aplica una selección y unas anotaciones de ejemplo.
//! Sin esas variables, este módulo no hace nada.
use serde::Deserialize;

use crate::annotate::model::Annotation;
use crate::geometry::Rect;

#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct Scene {
    /// Índice del monitor (orden de GDK).
    pub monitor: usize,
    /// Selección en coordenadas lógicas locales al monitor.
    pub selection: Rect,
    /// Herramienta activa: "rect", "arrow"… (tecla de la herramienta).
    #[serde(default)]
    pub tool: Option<char>,
    /// Anotaciones en píxeles de la imagen del monitor.
    #[serde(default)]
    pub items: Vec<Annotation>,
}

pub fn parse_scene(json: &str) -> anyhow::Result<Scene> {
    Ok(serde_json::from_str(json)?)
}

/// Imagen de fondo de demostración, si está configurada.
pub fn background() -> Option<std::path::PathBuf> {
    std::env::var_os("PASHOT_DEMO_BACKGROUND").map(Into::into)
}

/// Escena de demostración, si está configurada.
pub fn scene() -> Option<anyhow::Result<Scene>> {
    let path = std::env::var_os("PASHOT_DEMO_SCENE")?;
    Some(std::fs::read_to_string(path).map_err(Into::into).and_then(|s| parse_scene(&s)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotate::model::Shape;

    #[test]
    fn parses_scene() {
        let json = r#"{"monitor":1,"selection":{"x":10,"y":20,"w":300,"h":200},"tool":"a",
            "items":[{"shape":{"kind":"Arrow","a":[1,2],"b":[3,4]},"style":{"color":[229,57,53,255],"width":4.0,"font_size":24.0}}]}"#;
        let s = parse_scene(json).unwrap();
        assert_eq!(s.monitor, 1);
        assert_eq!(s.selection, Rect { x: 10., y: 20., w: 300., h: 200. });
        assert_eq!(s.tool, Some('a'));
        assert!(matches!(s.items[0].shape, Shape::Arrow { .. }));
        assert!(parse_scene("{}").is_err());
    }
}
