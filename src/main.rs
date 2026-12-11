mod annotate;
mod app;
mod capture;
mod config;
mod db;
mod demo;
mod editor_model;
mod geometry;
mod history_model;
mod overlay;
mod paths;
mod save;
mod setup;
mod shortcuts;
mod ui;

use clap::{Parser, Subcommand};

/// Identificador de la app (D-Bus, portal, `.desktop`).
pub const APP_ID: &str = "io.github.LuisLuna810.pashot";
/// Nombre visible.
pub const APP_NAME: &str = "Pashot";
/// Nombre del ejecutable y de las carpetas de datos.
pub const BIN_NAME: &str = "pashot";

#[derive(Parser)]
#[command(name = "pashot", version, about = "Capturas de pantalla multi-monitor con historial")]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand, Debug, Clone)]
pub enum Cmd {
    /// Queda residente en segundo plano (por defecto).
    Daemon,
    /// Abre la superposición de captura.
    Capture,
    /// Abre la interfaz (historial y editor).
    History,
    /// Instala autoarranque, lanzador y atajo de teclado de GNOME.
    Setup {
        /// Atajo en formato de GNOME, p. ej. "Print" o "<Control><Shift>s".
        #[arg(long, default_value = "Print")]
        hotkey: String,
        /// Atajo para abrir la interfaz.
        #[arg(long, default_value = setup::DEFAULT_HISTORY_HOTKEY)]
        history_hotkey: String,
        /// Obsoleta: el permiso de captura ya se concede siempre. Se acepta por compatibilidad.
        #[arg(long, hide = true)]
        allow_screenshots: bool,
    },
}

fn main() {
    tracing_subscriber::fmt().with_max_level(tracing::Level::INFO).with_target(false).init();
    let cmd = Cli::parse().cmd.unwrap_or(Cmd::Daemon);
    if let Cmd::Setup { hotkey, history_hotkey, .. } = &cmd {
        if let Err(e) = setup::run(hotkey, history_hotkey) {
            eprintln!("error: {e:#}");
            std::process::exit(1);
        }
        return;
    }
    app::run(cmd);
}
