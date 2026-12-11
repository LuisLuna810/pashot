//! Integración con el escritorio de Windows/macOS: atajos globales, icono en la bandeja y arranque
//! automático. En Linux (compilación de desarrollo) no hace nada.
use std::sync::{Arc, Mutex};

use eframe::egui;

use crate::Command;

/// Acciones que llegan desde fuera del bucle de egui (atajos, bandeja, otra instancia).
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Run(Command),
    OpenFolder,
    ToggleAutostart,
    Quit,
}

/// Cola compartida de acciones; quien empuja despierta a egui.
#[derive(Clone)]
pub struct Inbox {
    queue: Arc<Mutex<Vec<Action>>>,
    ctx: egui::Context,
}

impl Inbox {
    pub fn new(ctx: egui::Context) -> Inbox {
        Inbox { queue: Arc::new(Mutex::new(Vec::new())), ctx }
    }

    pub fn push(&self, a: Action) {
        if let Ok(mut q) = self.queue.lock() {
            q.push(a);
        }
        self.ctx.request_repaint();
    }

    pub fn take(&self) -> Vec<Action> {
        self.queue.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default()
    }
}

/// Atajo de captura por defecto (formato `global-hotkey`).
pub fn default_capture_hotkey() -> &'static str {
    if cfg!(target_os = "macos") { "super+shift+Digit2" } else { "ctrl+alt+KeyS" }
}

/// Atajo de la interfaz por defecto.
pub fn default_history_hotkey() -> &'static str {
    if cfg!(target_os = "macos") { "super+shift+Digit1" } else { "ctrl+alt+KeyH" }
}

/// Texto legible de un atajo: `ctrl+alt+KeyS` → `Ctrl+Alt+S`.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub fn display_hotkey(spec: &str) -> String {
    spec.split('+')
        .map(|part| {
            let p = part.trim();
            match p.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => "Ctrl".to_string(),
                "alt" | "option" => if cfg!(target_os = "macos") { "⌥".into() } else { "Alt".into() },
                "shift" => if cfg!(target_os = "macos") { "⇧".into() } else { "Mayús".into() },
                "super" | "cmd" | "command" | "meta" => if cfg!(target_os = "macos") { "⌘".into() } else { "Win".into() },
                _ => p.trim_start_matches("Key").trim_start_matches("Digit").to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Icono de la bandeja (32×32): cuadrado turquesa con esquinas de visor blancas.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub fn icon_rgba() -> (Vec<u8>, u32, u32) {
    const N: u32 = 32;
    let mut px = vec![0u8; (N * N * 4) as usize];
    for y in 0..N {
        for x in 0..N {
            let i = ((y * N + x) * 4) as usize;
            let (dx, dy) = ((x as i32 - 15).abs().max((x as i32 - 16).abs()), (y as i32 - 15).abs().max((y as i32 - 16).abs()));
            let inside = dx <= 15 && dy <= 15 && !(dx > 12 && dy > 12 && (dx - 12).pow(2) + (dy - 12).pow(2) > 9);
            if !inside {
                continue;
            }
            let corner = (x < 11 || x > 20) && (y < 11 || y > 20);
            let frame = (5..=8).contains(&x.min(31 - x)) || (5..=8).contains(&y.min(31 - y));
            let white = corner && frame && x.min(31 - x) >= 5 && y.min(31 - y) >= 5;
            let c = if white { [255, 255, 255, 255] } else { [13, 148, 136, 255] };
            px[i..i + 4].copy_from_slice(&c);
        }
    }
    (px, N, N)
}

#[cfg(any(windows, target_os = "macos"))]
mod imp {
    use std::str::FromStr;

    use global_hotkey::hotkey::HotKey;
    use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
    use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{TrayIcon, TrayIconBuilder};

    use super::*;

    type Bindings = std::sync::Arc<std::sync::Mutex<Vec<(Command, HotKey)>>>;

    /// Lo que debe seguir vivo mientras corre la app.
    pub struct Desktop {
        manager: Option<GlobalHotKeyManager>,
        bindings: Bindings,
        _tray: Option<TrayIcon>,
        autostart_item: Option<CheckMenuItem>,
        /// Avisos para mostrar al usuario (p. ej. atajo ocupado).
        pub warnings: Vec<String>,
    }

    impl Desktop {
        pub fn start(inbox: Inbox, capture: &str, history: &str, autostart: bool) -> Desktop {
            let mut warnings = Vec::new();
            let manager = GlobalHotKeyManager::new().map_err(|e| warnings.push(format!("No se pudieron registrar atajos: {e}"))).ok();
            let bindings: Bindings = Default::default();
            if let Some(m) = &manager {
                for (spec, cmd) in [(capture, Command::Capture), (history, Command::History)] {
                    match HotKey::from_str(spec) {
                        Ok(hk) => match m.register(hk) {
                            Ok(()) => bindings.lock().expect("atajos").push((cmd, hk)),
                            Err(e) => warnings.push(format!("El atajo {} ya está en uso ({e}).", display_hotkey(spec))),
                        },
                        Err(e) => warnings.push(format!("Atajo no válido «{spec}»: {e}")),
                    }
                }
            }
            let (hk_inbox, hk_bindings) = (inbox.clone(), bindings.clone());
            GlobalHotKeyEvent::set_event_handler(Some(move |ev: GlobalHotKeyEvent| {
                if ev.state == HotKeyState::Pressed {
                    let cmd = hk_bindings.lock().ok().and_then(|b| b.iter().find(|(_, hk)| hk.id() == ev.id).map(|(c, _)| *c));
                    if let Some(cmd) = cmd {
                        hk_inbox.push(Action::Run(cmd));
                    }
                }
            }));

            let menu = Menu::new();
            let capture_item = MenuItem::new(format!("Capturar\t{}", display_hotkey(capture)), true, None);
            let window_item = MenuItem::new(format!("Abrir pashot\t{}", display_hotkey(history)), true, None);
            let folder_item = MenuItem::new("Abrir carpeta de capturas", true, None);
            let autostart_item = CheckMenuItem::new("Iniciar con el sistema", true, autostart, None);
            let quit_item = MenuItem::new("Salir", true, None);
            let _ = menu.append_items(&[
                &capture_item,
                &window_item,
                &PredefinedMenuItem::separator(),
                &folder_item,
                &autostart_item,
                &PredefinedMenuItem::separator(),
                &quit_item,
            ]);
            let (rgba, w, h) = icon_rgba();
            let tray = tray_icon::Icon::from_rgba(rgba, w, h)
                .map_err(|e| e.to_string())
                .and_then(|icon| {
                    TrayIconBuilder::new()
                        .with_tooltip(crate::APP_NAME)
                        .with_icon(icon)
                        .with_menu(Box::new(menu))
                        .build()
                        .map_err(|e| e.to_string())
                })
                .map_err(|e| warnings.push(format!("No se pudo crear el icono de la bandeja: {e}")))
                .ok();
            let ids = [
                (capture_item.id().clone(), Action::Run(Command::Capture)),
                (window_item.id().clone(), Action::Run(Command::History)),
                (folder_item.id().clone(), Action::OpenFolder),
                (autostart_item.id().clone(), Action::ToggleAutostart),
                (quit_item.id().clone(), Action::Quit),
            ];
            // muda espera el manejador como `Arc<dyn Fn(MenuEvent) + Send + Sync>`.
            let handler: std::sync::Arc<dyn Fn(MenuEvent) + Send + Sync> = std::sync::Arc::new(move |ev: MenuEvent| {
                if let Some((_, a)) = ids.iter().find(|(id, _)| *id == ev.id) {
                    inbox.push(*a);
                }
            });
            MenuEvent::set_event_handler(Some(handler));
            Desktop { manager, bindings, _tray: tray, autostart_item: Some(autostart_item), warnings }
        }

        /// Cambia el atajo de una orden. Si la combinación nueva está ocupada, se conserva la
        /// anterior y se devuelve el motivo. `spec` vacío = sin atajo.
        pub fn rebind(&self, cmd: Command, spec: &str) -> Result<(), String> {
            let Some(m) = &self.manager else { return Err("los atajos globales no están disponibles".into()) };
            let new = if spec.is_empty() { None } else { Some(HotKey::from_str(spec).map_err(|e| e.to_string())?) };
            if let Some(hk) = new {
                m.register(hk).map_err(|_| "Esa combinación ya está en uso".to_string())?;
            }
            let mut b = self.bindings.lock().map_err(|_| "error interno".to_string())?;
            if let Some(pos) = b.iter().position(|(c, _)| *c == cmd) {
                let (_, old) = b.remove(pos);
                if Some(old) != new {
                    let _ = m.unregister(old);
                }
            }
            if let Some(hk) = new {
                b.push((cmd, hk));
            }
            Ok(())
        }

        pub fn set_autostart_checked(&self, on: bool) {
            if let Some(item) = &self.autostart_item {
                item.set_checked(on);
            }
        }
    }

    /// Activa o desactiva el inicio automático.
    pub fn set_autostart(on: bool) -> anyhow::Result<()> {
        let exe = std::env::current_exe()?;
        let launcher = auto_launch::AutoLaunchBuilder::new()
            .set_app_name(crate::APP_NAME)
            .set_app_path(&exe.to_string_lossy())
            .set_macos_launch_mode(auto_launch::MacOSLaunchMode::LaunchAgent)
            .build()?;
        if on && !launcher.is_enabled()? {
            launcher.enable()?;
        } else if !on && launcher.is_enabled()? {
            launcher.disable()?;
        }
        Ok(())
    }

    /// Abre una carpeta en el explorador de archivos del sistema.
    pub fn open_folder(path: &std::path::Path) {
        let _ = std::fs::create_dir_all(path);
        let program = if cfg!(windows) { "explorer" } else { "open" };
        if let Err(e) = std::process::Command::new(program).arg(path).spawn() {
            tracing::warn!("no se pudo abrir {}: {e}", path.display());
        }
    }

    /// Abre un archivo con la aplicación predeterminada.
    pub fn open_file(path: &std::path::Path) {
        let result = if cfg!(windows) {
            std::process::Command::new("cmd").args(["/C", "start", ""]).arg(path).spawn()
        } else {
            std::process::Command::new("open").arg(path).spawn()
        };
        if let Err(e) = result {
            tracing::warn!("no se pudo abrir {}: {e}", path.display());
        }
    }

    /// Muestra un archivo seleccionado en su carpeta.
    pub fn reveal_file(path: &std::path::Path) {
        let result = if cfg!(windows) {
            std::process::Command::new("explorer").arg(format!("/select,{}", path.display())).spawn()
        } else {
            std::process::Command::new("open").arg("-R").arg(path).spawn()
        };
        if let Err(e) = result {
            tracing::warn!("no se pudo mostrar {}: {e}", path.display());
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod imp {
    use super::*;

    pub struct Desktop {
        pub warnings: Vec<String>,
    }

    impl Desktop {
        pub fn start(_inbox: Inbox, _capture: &str, _history: &str, _autostart: bool) -> Desktop {
            Desktop { warnings: Vec::new() }
        }
        pub fn set_autostart_checked(&self, _on: bool) {}
        pub fn rebind(&self, _cmd: Command, _spec: &str) -> Result<(), String> {
            Ok(())
        }
    }

    pub fn open_file(path: &std::path::Path) {
        tracing::info!("abrir archivo: {}", path.display());
    }

    pub fn reveal_file(path: &std::path::Path) {
        tracing::info!("mostrar archivo: {}", path.display());
    }

    pub fn set_autostart(_on: bool) -> anyhow::Result<()> {
        Ok(())
    }

    pub fn open_folder(path: &std::path::Path) {
        tracing::info!("abrir carpeta: {}", path.display());
    }
}

pub use imp::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readable_hotkeys() {
        if cfg!(target_os = "macos") {
            assert_eq!(display_hotkey("super+shift+Digit2"), "⌘+⇧+2");
        } else {
            assert_eq!(display_hotkey("ctrl+alt+KeyS"), "Ctrl+Alt+S");
            assert_eq!(display_hotkey("ctrl+shift+KeyH"), "Ctrl+Mayús+H");
        }
    }

    #[test]
    fn icon_is_32x32_and_not_empty() {
        let (px, w, h) = icon_rgba();
        assert_eq!((w, h, px.len()), (32, 32, 32 * 32 * 4));
        assert!(px.chunks(4).any(|p| p == [255, 255, 255, 255]));
        assert!(px.chunks(4).any(|p| p == [13, 148, 136, 255]));
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn default_hotkeys_parse() {
        use std::str::FromStr;
        assert!(global_hotkey::hotkey::HotKey::from_str(default_capture_hotkey()).is_ok());
        assert!(global_hotkey::hotkey::HotKey::from_str(default_history_hotkey()).is_ok());
    }
}
