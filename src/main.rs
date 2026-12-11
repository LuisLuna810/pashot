mod annotate;
mod app;
mod capture;
mod db;
mod geometry;
mod overlay;
mod paths;
mod save;
mod setup;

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
    /// Instala autoarranque, lanzador y atajo de teclado de GNOME.
    Setup {
        /// Atajo en formato de GNOME, p. ej. "Print" o "<Control><Shift>s".
        #[arg(long, default_value = "Print")]
        hotkey: String,
        /// Concede sin preguntar el permiso de captura de pantalla del portal de GNOME.
        #[arg(long)]
        allow_screenshots: bool,
    },
}

fn main() {
    tracing_subscriber::fmt().with_max_level(tracing::Level::INFO).with_target(false).init();
    let cmd = Cli::parse().cmd.unwrap_or(Cmd::Daemon);
    if let Cmd::Setup { hotkey, allow_screenshots } = &cmd {
        if let Err(e) = setup::run(hotkey, *allow_screenshots) {
            eprintln!("error: {e:#}");
            std::process::exit(1);
        }
        return;
    }
    app::run(cmd);
}
