//! Ajustes: atajos (con "pulsa la nueva combinación"), abrir tras capturar, inicio con el sistema
//! y carpeta de capturas.
use eframe::egui;
use pashot_core::config::Config;

use super::{Env, Interface};
use crate::Command;
use crate::hotkey_spec;
use crate::platform::desktop;

#[derive(Default)]
pub struct SettingsState {
    pub open: bool,
    /// Atajo que se está cambiando (esperando la pulsación).
    capturing: Option<Command>,
    message: Option<String>,
}

fn current(cfg: &Config, cmd: Command) -> String {
    let (value, default) = match cmd {
        Command::History => (&cfg.history_hotkey, desktop::default_history_hotkey()),
        _ => (&cfg.capture_hotkey, desktop::default_capture_hotkey()),
    };
    if value.is_empty() { default.to_string() } else { value.clone() }
}

pub fn show(iface: &mut Interface, ctx: &egui::Context, env: &mut Env) {
    if !iface.settings.open {
        return;
    }
    let mut cfg = Config::load();
    let mut open = true;

    // Esperando la nueva combinación: se toma la siguiente pulsación con modificadores.
    if let Some(cmd) = iface.settings.capturing {
        let events = ctx.input(|i| i.events.clone());
        for ev in events {
            if let egui::Event::Key { key, pressed: true, modifiers, .. } = ev {
                if key == egui::Key::Escape && modifiers.is_none() {
                    iface.settings.capturing = None;
                    iface.settings.message = None;
                    break;
                }
                let spec = if key == egui::Key::Backspace && modifiers.is_none() {
                    Ok(String::new())
                } else {
                    hotkey_spec::from_egui(key, modifiers).map_err(|e| e.to_string())
                };
                match spec {
                    Ok(spec) => {
                        let result = env.desktop.map(|d| d.rebind(cmd, &spec)).unwrap_or(Ok(()));
                        match result {
                            Ok(()) => {
                                match cmd {
                                    Command::History => cfg.history_hotkey = spec,
                                    _ => cfg.capture_hotkey = spec,
                                }
                                let _ = cfg.save();
                                iface.settings.message = None;
                                iface.settings.capturing = None;
                            }
                            Err(e) => iface.settings.message = Some(e),
                        }
                    }
                    Err(e) => iface.settings.message = Some(e),
                }
                break;
            }
        }
    }

    egui::Window::new("Ajustes")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_min_width(460.0);
            ui.heading("Atajos de teclado");
            for (cmd, label) in [(Command::Capture, "Atajo de captura"), (Command::History, "Atajo de la interfaz")] {
                ui.horizontal(|ui| {
                    ui.label(label);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if iface.settings.capturing == Some(cmd) {
                            if ui.button("Cancelar").clicked() {
                                iface.settings.capturing = None;
                                iface.settings.message = None;
                            }
                            ui.label(egui::RichText::new("Pulsa la nueva combinación…").italics());
                        } else {
                            if ui.button("Cambiar").clicked() {
                                iface.settings.capturing = Some(cmd);
                                iface.settings.message = None;
                            }
                            let spec = current(&cfg, cmd);
                            let shown = if spec.is_empty() { "Desactivado".to_string() } else { desktop::display_hotkey(&spec) };
                            ui.label(egui::RichText::new(shown).monospace());
                        }
                    });
                });
            }
            if iface.settings.capturing.is_some() {
                ui.label(egui::RichText::new("Esc para cancelar · Retroceso para desactivar").weak().small());
            }
            if let Some(msg) = &iface.settings.message {
                ui.colored_label(egui::Color32::from_rgb(224, 27, 36), msg);
            }

            ui.separator();
            ui.heading("Comportamiento");
            let mut auto_open = cfg.open_editor_after_capture;
            if ui.checkbox(&mut auto_open, "Abrir la interfaz tras capturar").on_hover_text("Abre la captura en el Editor al terminar").changed() {
                cfg.open_editor_after_capture = auto_open;
                let _ = cfg.save();
            }
            let mut autostart = cfg.autostart;
            if ui.checkbox(&mut autostart, "Iniciar con el sistema").changed() {
                match desktop::set_autostart(autostart) {
                    Ok(()) => {
                        cfg.autostart = autostart;
                        let _ = cfg.save();
                        if let Some(d) = env.desktop {
                            d.set_autostart_checked(autostart);
                        }
                    }
                    Err(e) => iface.settings.message = Some(format!("No se pudo cambiar: {e:#}")),
                }
            }

            ui.separator();
            ui.heading("Almacenamiento");
            ui.horizontal(|ui| {
                ui.label("Carpeta de capturas:");
                ui.label(egui::RichText::new(env.services.root.display().to_string()).monospace());
                if ui.button("Abrir").clicked() {
                    desktop::open_folder(&env.services.root);
                }
            });
        });
    if !open {
        iface.settings.open = false;
        iface.settings.capturing = None;
        iface.settings.message = None;
    }
}
