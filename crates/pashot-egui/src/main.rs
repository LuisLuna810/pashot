//! pashot para Windows y macOS (interfaz egui). También compila en Linux para desarrollo, usando
//! una captura de demostración (`PASHOT_DEMO_BACKGROUND`).
// Sin consola en Windows al abrir la app.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod hotkey_spec;
mod keys;
mod overlay;
mod platform;
mod render;
mod ui;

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

/// Registro en `<datos>/pashot.log` (se reinicia en cada arranque); en Windows la app no tiene
/// consola, así que es la única forma de ver qué pasa. También incluye los mensajes de eframe.
fn init_logging() {
    let file = pashot_core::paths::data_dir().ok().and_then(|dir| {
        std::fs::create_dir_all(&dir).ok()?;
        std::fs::File::create(dir.join("pashot.log")).ok()
    });
    let builder = tracing_subscriber::fmt().with_max_level(tracing::Level::DEBUG).with_target(true).with_ansi(false);
    match file {
        Some(f) => builder.with_writer(std::sync::Mutex::new(f)).init(),
        None => builder.init(),
    }
    tracing::info!("pashot {} ({})", env!("CARGO_PKG_VERSION"), std::env::consts::OS);
    // Sin consola en Windows: los fallos internos se escriben en el registro.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!("fallo interno: {info}\n{}", std::backtrace::Backtrace::force_capture());
        default_hook(info);
    }));
}

fn main() -> eframe::Result {
    init_logging();
    let args: Vec<String> = std::env::args().collect();
    let command = parse_command(&args);
    // Instancia única: si ya hay un pashot en marcha, se le pasa la orden y se termina.
    if platform::ipc::send(&platform::ipc::socket_name(), command) {
        return Ok(());
    }
    let options = eframe::NativeOptions {
        // Ventana raíz invisible: eframe la muestra tras el primer fotograma aunque se pida oculta
        // (evita un destello blanco), así que además es diminuta, sin bordes y fuera de la pantalla,
        // y la app la vuelve a ocultar en cuanto aparece.
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_app_id(APP_ID)
            .with_visible(false)
            .with_taskbar(false)
            .with_decorations(false)
            .with_transparent(true)
            .with_inner_size([1.0, 1.0])
            .with_position([-32000.0, -32000.0]),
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
