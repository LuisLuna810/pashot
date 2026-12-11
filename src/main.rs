mod annotate;
mod capture;
mod db;
mod geometry;
mod overlay;
mod paths;
mod save;
mod setup;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "capturador", version, about = "Capturas de pantalla multi-monitor con historial")]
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
    },
}

fn main() {
    let cmd = Cli::parse().cmd.unwrap_or(Cmd::Daemon);
    if let Cmd::Setup { hotkey } = &cmd {
        if let Err(e) = setup::run(hotkey) {
            eprintln!("error: {e:#}");
            std::process::exit(1);
        }
        return;
    }
    println!("{cmd:?}");
}
