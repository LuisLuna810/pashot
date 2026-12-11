//! Configuración persistente en `~/.config/pashot/config.toml`.
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Tab {
    History,
    Editor,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Config {
    pub open_editor_after_capture: bool,
    pub last_tab: Tab,
    pub window_width: i32,
    pub window_height: i32,
    /// Atajos quitados a GNOME (`"esquema clave"`), para poder devolvérselos.
    pub restore_gnome: Vec<String>,
    /// Windows/macOS: atajo de captura en formato `global-hotkey` (vacío = el de cada sistema).
    pub capture_hotkey: String,
    /// Windows/macOS: atajo de la interfaz (vacío = el de cada sistema).
    pub history_hotkey: String,
    /// Windows/macOS: iniciar pashot con el sistema.
    pub autostart: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            open_editor_after_capture: false,
            last_tab: Tab::History,
            window_width: 1100,
            window_height: 720,
            restore_gnome: Vec::new(),
            capture_hotkey: String::new(),
            history_hotkey: String::new(),
            autostart: true,
        }
    }
}

impl Config {
    /// Lee la configuración; si falta o es inválida, devuelve los valores por defecto.
    pub fn load_from(path: &Path) -> Config {
        match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).unwrap_or_else(|e| {
                tracing::warn!("configuración inválida en {} (uso valores por defecto): {e}", path.display());
                Config::default()
            }),
            Err(_) => Config::default(),
        }
    }

    /// Guarda de forma atómica (fichero temporal + renombrado).
    pub fn save_to(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, toml::to_string_pretty(self)?)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    /// Lee la configuración del usuario.
    pub fn load() -> Config {
        path().map(|p| Config::load_from(&p)).unwrap_or_default()
    }

    /// Guarda la configuración del usuario.
    pub fn save(&self) -> anyhow::Result<()> {
        self.save_to(&path()?)
    }
}

/// `~/.config/pashot/config.toml`.
pub fn path() -> anyhow::Result<PathBuf> {
    let dirs = directories::ProjectDirs::from("io.github", "LuisLuna810", crate::BIN_NAME)
        .ok_or_else(|| anyhow::anyhow!("no se pudo determinar el directorio personal"))?;
    Ok(dirs.config_dir().join("config.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_when_missing() {
        let d = tempfile::tempdir().unwrap();
        let c = Config::load_from(&d.path().join("nope.toml"));
        assert_eq!(c, Config::default());
        assert!(!c.open_editor_after_capture);
        assert_eq!((c.window_width, c.window_height, c.last_tab), (1100, 720, Tab::History));
        assert!(c.autostart && c.capture_hotkey.is_empty());
    }

    #[test]
    fn roundtrip_and_partial_file() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a/config.toml");
        let mut c = Config::default();
        c.open_editor_after_capture = true;
        c.last_tab = Tab::Editor;
        c.restore_gnome = vec!["org.gnome.shell.keybindings show-screenshot-ui".into()];
        c.save_to(&p).unwrap();
        assert_eq!(Config::load_from(&p), c);
        std::fs::write(&p, "open_editor_after_capture = true\n").unwrap();
        let partial = Config::load_from(&p);
        assert!(partial.open_editor_after_capture);
        assert_eq!(partial.window_width, 1100);
    }

    #[test]
    fn invalid_file_gives_defaults() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("c.toml");
        std::fs::write(&p, "esto no es toml = = =").unwrap();
        assert_eq!(Config::load_from(&p), Config::default());
    }
}
