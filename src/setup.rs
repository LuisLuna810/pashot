//! `capturador setup`: lanzador, autoarranque y atajo de teclado de GNOME.
use std::path::Path;

pub const KEYBINDING_PATH: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/capturador/";

const APP_ID: &str = "io.github.capturador";
const MEDIA_KEYS: &str = "org.gnome.settings-daemon.plugins.media-keys";
const CUSTOM_SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding";

/// Lanzador (también da al portal el ID de aplicación para recordar el permiso de captura).
pub fn desktop_entry(exec: &Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Capturador\nComment=Capturas de pantalla multi-monitor con historial\n\
         Exec={} capture\nIcon=applets-screenshooter-symbolic\nTerminal=false\nCategories=Utility;Graphics;\n",
        exec.display()
    )
}

/// Arranque residente al iniciar sesión.
pub fn autostart_entry(exec: &Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Capturador\nExec={}\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n",
        exec.display()
    )
}

/// Añade `path` a una lista GVariant de cadenas (salida de `gsettings get`) sin duplicar.
pub fn merge_keybinding_list(existing: &str, path: &str) -> String {
    let inner = existing.trim().trim_start_matches("@as").trim().trim_start_matches('[').trim_end_matches(']');
    let mut items: Vec<String> = inner
        .split(',')
        .map(|s| s.trim().trim_matches('\'').to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if !items.iter().any(|s| s == path) {
        items.push(path.to_string());
    }
    let quoted: Vec<String> = items.iter().map(|s| format!("'{s}'")).collect();
    format!("[{}]", quoted.join(", "))
}

fn gsettings(args: &[&str]) -> anyhow::Result<String> {
    let out = std::process::Command::new("gsettings").args(args).output()?;
    anyhow::ensure!(out.status.success(), "gsettings {:?}: {}", args, String::from_utf8_lossy(&out.stderr).trim());
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn write_file(path: &Path, contents: &str) -> anyhow::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, contents)?;
    println!("  escrito {}", path.display());
    Ok(())
}

fn ask_yes_no(question: &str) -> bool {
    use std::io::Write;
    print!("{question} [s/N] ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).is_ok() && matches!(line.trim().to_lowercase().as_str(), "s" | "si" | "sí" | "y" | "yes")
}

/// Instala lanzador y autoarranque y registra el atajo personalizado de GNOME.
pub fn run(hotkey: &str) -> anyhow::Result<()> {
    let exe = std::env::current_exe()?;
    let dirs = directories::BaseDirs::new().ok_or_else(|| anyhow::anyhow!("sin directorio personal"))?;
    println!("Instalando Capturador ({})", exe.display());
    write_file(&dirs.data_dir().join(format!("applications/{APP_ID}.desktop")), &desktop_entry(&exe))?;
    write_file(&dirs.config_dir().join(format!("autostart/{APP_ID}.desktop")), &autostart_entry(&exe))?;

    let manual = format!(
        "Para ponerlo a mano: Ajustes → Teclado → Ver y personalizar atajos → Atajos personalizados → +\n  \
         Nombre: Capturador · Orden: {} capture · Atajo: {hotkey}",
        exe.display()
    );

    if hotkey == "Print" {
        if let Ok(gnome) = gsettings(&["get", "org.gnome.shell.keybindings", "show-screenshot-ui"]) {
            if gnome.contains("'Print'") {
                println!("GNOME usa ahora «Impr Pant» para su propia captura ({gnome}).");
                if ask_yes_no("¿Quitárselo a GNOME para que lo use Capturador?") {
                    gsettings(&["set", "org.gnome.shell.keybindings", "show-screenshot-ui", "[]"])?;
                    println!("  atajo de captura de GNOME desactivado (se restaura con: gsettings reset org.gnome.shell.keybindings show-screenshot-ui)");
                } else {
                    println!("No he tocado el atajo de GNOME; «Impr Pant» seguirá abriendo la captura de GNOME.");
                    println!("Elige otro atajo con: capturador setup --hotkey '<Control><Shift>s'");
                }
            }
        }
    }

    let result = (|| -> anyhow::Result<()> {
        let list = gsettings(&["get", MEDIA_KEYS, "custom-keybindings"])?;
        gsettings(&["set", MEDIA_KEYS, "custom-keybindings", &merge_keybinding_list(&list, KEYBINDING_PATH)])?;
        let schema = format!("{CUSTOM_SCHEMA}:{KEYBINDING_PATH}");
        gsettings(&["set", &schema, "name", "Capturador"])?;
        gsettings(&["set", &schema, "command", &format!("{} capture", exe.display())])?;
        gsettings(&["set", &schema, "binding", hotkey])?;
        Ok(())
    })();
    match result {
        Ok(()) => println!("Atajo «{hotkey}» registrado en GNOME."),
        Err(e) => println!("No se pudo registrar el atajo automáticamente: {e}"),
    }
    println!("{manual}");
    println!("Para que el servicio arranque ya sin cerrar sesión: {} &", exe.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_point_to_exe() {
        let e = Path::new("/home/u/.cargo/bin/capturador");
        let d = desktop_entry(e);
        assert!(d.contains("Exec=/home/u/.cargo/bin/capturador capture\n"));
        assert!(d.starts_with("[Desktop Entry]"));
        let a = autostart_entry(e);
        assert!(a.contains("Exec=/home/u/.cargo/bin/capturador\n"));
        assert!(a.contains("X-GNOME-Autostart-enabled=true"));
    }

    #[test]
    fn keybinding_list_merge() {
        let me = KEYBINDING_PATH;
        assert_eq!(merge_keybinding_list("@as []", me), format!("['{me}']"));
        let other = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/custom0/";
        assert_eq!(merge_keybinding_list(&format!("['{other}']"), me), format!("['{other}', '{me}']"));
        assert_eq!(merge_keybinding_list(&format!("['{me}']"), me), format!("['{me}']"));
        assert_eq!(merge_keybinding_list(&format!("['{other}', '{me}']\n"), me), format!("['{other}', '{me}']"));
    }
}
