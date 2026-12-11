//! Instancia única: la primera ejecución escucha en un socket local; las siguientes
//! (`pashot capture`, `pashot history`, o abrir la app otra vez) le envían la orden y terminan.
use std::io::{BufRead, BufReader, Write};

use interprocess::local_socket::{GenericNamespaced, ListenerOptions, Stream, prelude::*};

use crate::Command;

/// Nombre del socket para este usuario.
pub fn socket_name() -> String {
    let user = std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_else(|_| "usuario".into());
    format!("io.github.LuisLuna810.pashot-{user}.sock")
}

pub fn encode(cmd: Command) -> &'static str {
    match cmd {
        Command::Capture => "capture",
        Command::History => "history",
        Command::Daemon => "show",
    }
}

pub fn decode(line: &str) -> Option<Command> {
    match line.trim() {
        "capture" => Some(Command::Capture),
        "history" => Some(Command::History),
        "show" => Some(Command::Daemon),
        _ => None,
    }
}

/// Envía la orden a la instancia que ya está en marcha. `false` si no hay ninguna.
pub fn send(name: &str, cmd: Command) -> bool {
    let Ok(ns) = name.to_ns_name::<GenericNamespaced>() else { return false };
    match Stream::connect(ns) {
        Ok(mut stream) => stream.write_all(format!("{}\n", encode(cmd)).as_bytes()).is_ok(),
        Err(_) => false,
    }
}

/// Empieza a escuchar en un hilo; cada orden recibida se pasa a `on_command`.
pub fn listen(name: &str, on_command: impl Fn(Command) + Send + 'static) -> anyhow::Result<()> {
    let ns = name.to_ns_name::<GenericNamespaced>()?;
    let listener = ListenerOptions::new().name(ns).create_sync()?;
    std::thread::spawn(move || {
        for conn in listener.incoming().filter_map(Result::ok) {
            let mut line = String::new();
            if BufReader::new(conn).read_line(&mut line).is_ok() {
                if let Some(cmd) = decode(&line) {
                    on_command(cmd);
                }
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol() {
        for cmd in [Command::Capture, Command::History, Command::Daemon] {
            assert_eq!(decode(&format!("{}\n", encode(cmd))), Some(cmd));
        }
        assert_eq!(decode("rm -rf /\n"), None);
    }

    #[test]
    fn second_instance_forwards_command() {
        let name = format!("pashot-test-{}.sock", std::process::id());
        assert!(!send(&name, Command::Capture), "sin instancia viva no se envía nada");
        let (tx, rx) = std::sync::mpsc::channel();
        listen(&name, move |c| tx.send(c).unwrap()).unwrap();
        assert!(send(&name, Command::Capture));
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap(), Command::Capture);
        assert!(send(&name, Command::History));
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap(), Command::History);
    }
}
