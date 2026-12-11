//! pashot para Windows y macOS (interfaz egui). También compila en Linux para desarrollo, usando
//! una captura de demostración (`PASHOT_DEMO_BACKGROUND`).
// Sin consola en Windows al abrir la app.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod keys;
mod overlay;
mod platform;
mod render;

pub use pashot_core::{APP_ID, APP_NAME, BIN_NAME};

/// Orden pedida en la línea de comandos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Quedar residente (por defecto).
    Daemon,
    Capture,
    History,
}

fn parse_command(args: &[String]) -> Command {
    match args.get(1).map(String::as_str) {
        Some("capture") => Command::Capture,
        Some("history") => Command::History,
        _ => Command::Daemon,
    }
}

fn main() -> eframe::Result {
    tracing_subscriber::fmt().with_max_level(tracing::Level::INFO).with_target(false).init();
    let args: Vec<String> = std::env::args().collect();
    let command = parse_command(&args);
    // Instancia única: si ya hay un pashot en marcha, se le pasa la orden y se termina.
    if platform::ipc::send(&platform::ipc::socket_name(), command) {
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_app_id(APP_ID)
            .with_visible(false)
            .with_taskbar(false),
        ..Default::default()
    };
    eframe::run_native(APP_NAME, options, Box::new(move |cc| Ok(Box::new(app::PashotApp::new(cc, command)))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_line() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(parse_command(&a(&["pashot"])), Command::Daemon);
        assert_eq!(parse_command(&a(&["pashot", "capture"])), Command::Capture);
        assert_eq!(parse_command(&a(&["pashot", "history"])), Command::History);
    }
}
