//! `capturador setup`: lanzador, autoarranque y atajo de teclado de GNOME.
use std::path::Path;

pub const KEYBINDING_PATH: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/pashot/";
/// Atajo para abrir la interfaz.
pub const HISTORY_KEYBINDING_PATH: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/pashot-history/";
pub const DEFAULT_HISTORY_HOTKEY: &str = "<Shift><Super>h";
/// Atajo de la versión anterior (cuando la app se llamaba "capturador").
pub const LEGACY_KEYBINDING_PATH: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/capturador/";
const LEGACY_APP_ID: &str = "io.github.capturador";

use crate::{APP_ID, APP_NAME, BIN_NAME};

const MEDIA_KEYS: &str = "org.gnome.settings-daemon.plugins.media-keys";
const CUSTOM_SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding";
const PERMISSION_STORE: &str = "org.freedesktop.impl.portal.PermissionStore";
const PERMISSION_STORE_PATH: &str = "/org/freedesktop/impl/portal/PermissionStore";

/// Lanzador (también da al portal el ID de aplicación para recordar el permiso de captura).
/// Ruta del ejecutable sin el sufijo " (deleted)" que pone Linux si se reinstaló mientras corría.
pub fn clean_exe_path(p: &Path) -> std::path::PathBuf {
    let s = p.to_string_lossy();
    std::path::PathBuf::from(s.strip_suffix(" (deleted)").unwrap_or(&s))
}

/// Ruta del ejecutable de pashot, válida aunque se haya reinstalado mientras el servicio corre.
pub fn exe() -> anyhow::Result<std::path::PathBuf> {
    Ok(clean_exe_path(&std::env::current_exe()?))
}

/// Orden para un atajo de GNOME: ruta (entre comillas si hace falta) + subcomando.
pub fn command_for(exe: &Path, sub: &str) -> String {
    let path = exe.to_string_lossy();
    if path.chars().any(|c| c.is_whitespace() || "'\"\\$`".contains(c)) {
        format!("'{}' {sub}", path.replace('\'', "'\\''"))
    } else {
        format!("{path} {sub}")
    }
}

/// Lanzador: abre la interfaz; la acción "Capturar" hace una captura.
pub fn desktop_entry(exec: &Path) -> String {
    let exe = exec.display();
    format!(
        "[Desktop Entry]\nType=Application\nName={APP_NAME}\nComment=Capturas de pantalla multi-monitor con historial\n\
         Exec={exe} history\nIcon=applets-screenshooter-symbolic\nTerminal=false\nCategories=Utility;Graphics;\n\
         Actions=capture;\n\n[Desktop Action capture]\nName=Capturar\nExec={exe} capture\n"
    )
}

/// Arranque residente al iniciar sesión.
pub fn autostart_entry(exec: &Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName={APP_NAME}\nExec={}\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n",
        exec.display()
    )
}

fn parse_list(existing: &str) -> Vec<String> {
    let inner = existing.trim().trim_start_matches("@as").trim().trim_start_matches('[').trim_end_matches(']');
    inner.split(',').map(|s| s.trim().trim_matches('\'').to_string()).filter(|s| !s.is_empty()).collect()
}

fn format_list(items: &[String]) -> String {
    if items.is_empty() {
        return "@as []".to_string();
    }
    let quoted: Vec<String> = items.iter().map(|s| format!("'{s}'")).collect();
    format!("[{}]", quoted.join(", "))
}

/// Anota en la configuración que se quitó a GNOME `schema key` (sin duplicar).
pub fn record_taken(schema: &str, key: &str, cfg: &mut crate::config::Config) {
    let entry = format!("{schema} {key}");
    if !cfg.restore_gnome.contains(&entry) {
        cfg.restore_gnome.push(entry);
    }
}

/// Quita una combinación a un atajo propio de GNOME y lo anota para poder devolvérselo.
pub fn take_from_gnome(schema: &str, key: &str, cfg: &mut crate::config::Config) -> anyhow::Result<()> {
    gsettings(&["set", schema, key, "[]"])?;
    record_taken(schema, key, cfg);
    cfg.save()
}

/// Devuelve a GNOME un atajo quitado antes (`entry` = "esquema clave").
pub fn give_back_to_gnome(entry: &str, cfg: &mut crate::config::Config) -> anyhow::Result<()> {
    let (schema, key) = entry.split_once(' ').ok_or_else(|| anyhow::anyhow!("entrada inválida: {entry}"))?;
    gsettings(&["reset", schema, key])?;
    cfg.restore_gnome.retain(|e| e != entry);
    cfg.save()
}

/// Crea o actualiza un atajo personalizado de GNOME (lo añade a la lista si falta).
pub fn set_custom_binding(path: &str, name: &str, command: &str, binding: &str) -> anyhow::Result<()> {
    let list = gsettings(&["get", MEDIA_KEYS, "custom-keybindings"])?;
    let merged = merge_keybinding_list(&list, path);
    if merged != format_list(&parse_list(&list)) {
        gsettings(&["set", MEDIA_KEYS, "custom-keybindings", &merged])?;
    }
    let schema = format!("{CUSTOM_SCHEMA}:{path}");
    gsettings(&["set", &schema, "name", name])?;
    gsettings(&["set", &schema, "command", command])?;
    gsettings(&["set", &schema, "binding", binding])?;
    Ok(())
}

/// Combinación actual de un atajo personalizado (`None` si no está registrado; `""` = desactivado).
pub fn get_custom_binding(path: &str) -> Option<String> {
    let list = gsettings(&["get", MEDIA_KEYS, "custom-keybindings"]).ok()?;
    if !parse_list(&list).iter().any(|p| p == path) {
        return None;
    }
    let schema = format!("{CUSTOM_SCHEMA}:{path}");
    gsettings(&["get", &schema, "binding"]).ok().map(|b| b.trim_matches('\'').to_string())
}

/// Registra el atajo de la interfaz si no existe (migración desde la fase 1). Si la combinación
/// por defecto ya está ocupada, lo crea desactivado. Devuelve `true` si lo ha creado.
pub fn ensure_history_shortcut() -> anyhow::Result<bool> {
    if get_custom_binding(HISTORY_KEYBINDING_PATH).is_some() {
        return Ok(false);
    }
    let conflicts = crate::shortcuts::find_conflicts(
        DEFAULT_HISTORY_HOTKEY,
        &crate::shortcuts::read_bindings(),
        &[KEYBINDING_PATH, HISTORY_KEYBINDING_PATH],
    );
    let binding = if conflicts.is_empty() { DEFAULT_HISTORY_HOTKEY } else {
        tracing::warn!("{DEFAULT_HISTORY_HOTKEY} ya está en uso ({}); el atajo de la interfaz queda desactivado", conflicts[0].name);
        ""
    };
    let exe = exe()?;
    set_custom_binding(HISTORY_KEYBINDING_PATH, &format!("{APP_NAME} (interfaz)"), &command_for(&exe, "history"), binding)?;
    Ok(true)
}

/// Quita `path` de una lista GVariant de cadenas (salida de `gsettings get`).
pub fn remove_from_keybinding_list(existing: &str, path: &str) -> String {
    let items: Vec<String> = parse_list(existing).into_iter().filter(|s| s != path).collect();
    format_list(&items)
}

/// Argumentos de `gdbus` que guardan el permiso de captura del portal para `app_id`.
pub fn grant_permission_args(app_id: &str) -> Vec<String> {
    let method = format!("{PERMISSION_STORE}.SetPermission");
    ["call", "--session", "--dest", PERMISSION_STORE, "--object-path", PERMISSION_STORE_PATH, "--method", &method,
     "screenshot", "true", "screenshot", app_id, "['yes']"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

/// Añade `path` a una lista GVariant de cadenas (salida de `gsettings get`) sin duplicar.
pub fn merge_keybinding_list(existing: &str, path: &str) -> String {
    let mut items = parse_list(existing);
    if !items.iter().any(|s| s == path) {
        items.push(path.to_string());
    }
    format_list(&items)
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
    use std::io::{IsTerminal, Write};
    if !std::io::stdin().is_terminal() {
        return false;
    }
    print!("{question} [s/N] ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).is_ok() && matches!(line.trim().to_lowercase().as_str(), "s" | "si" | "sí" | "y" | "yes")
}

/// ¿Dice la salida de `PermissionStore.Lookup` que `app_id` tiene permiso de captura?
pub fn permission_granted(lookup_output: &str, app_id: &str) -> bool {
    lookup_output.contains(&format!("'{app_id}': ['yes']"))
}

/// ¿Tiene ya la app permiso de captura en el almacén de permisos del portal?
fn has_screenshot_permission() -> bool {
    let out = std::process::Command::new("gdbus")
        .args(["call", "--session", "--dest", PERMISSION_STORE, "--object-path", PERMISSION_STORE_PATH,
               "--method", &format!("{PERMISSION_STORE}.Lookup"), "screenshot", "screenshot"])
        .output();
    matches!(out, Ok(o) if o.status.success() && permission_granted(&String::from_utf8_lossy(&o.stdout), APP_ID))
}

fn launcher_path() -> anyhow::Result<std::path::PathBuf> {
    let dirs = directories::BaseDirs::new().ok_or_else(|| anyhow::anyhow!("sin directorio personal"))?;
    Ok(dirs.data_dir().join(format!("applications/{APP_ID}.desktop")))
}

/// Crea el lanzador si falta. El portal lo necesita para reconocer el ID de la app.
/// Devuelve `true` si lo ha creado ahora.
pub fn ensure_launcher() -> anyhow::Result<bool> {
    let path = launcher_path()?;
    let exe = exe()?;
    let wanted = desktop_entry(&exe);
    if std::fs::read_to_string(&path).is_ok_and(|current| current == wanted) {
        return Ok(false);
    }
    write_file(&path, &wanted)?;
    Ok(true)
}

/// Concede el permiso de captura del portal si falta. Sin él, GNOME intenta preguntar con un
/// diálogo que no puede mostrar (pashot corre en segundo plano) y deniega todas las capturas.
/// Devuelve `true` si lo ha concedido ahora.
pub fn ensure_screenshot_permission() -> anyhow::Result<bool> {
    if has_screenshot_permission() {
        return Ok(false);
    }
    let out = std::process::Command::new("gdbus").args(grant_permission_args(APP_ID)).output()?;
    anyhow::ensure!(out.status.success(), "no se pudo guardar el permiso: {}", String::from_utf8_lossy(&out.stderr).trim());
    Ok(true)
}

/// Quita lanzadores y atajo de la versión anterior ("capturador").
fn remove_legacy(dirs: &directories::BaseDirs) {
    for path in [
        dirs.data_dir().join(format!("applications/{LEGACY_APP_ID}.desktop")),
        dirs.config_dir().join(format!("autostart/{LEGACY_APP_ID}.desktop")),
    ] {
        if path.exists() && std::fs::remove_file(&path).is_ok() {
            println!("  eliminado {} (versión anterior)", path.display());
        }
    }
    if let Ok(list) = gsettings(&["get", MEDIA_KEYS, "custom-keybindings"]) {
        if list.contains(LEGACY_KEYBINDING_PATH) {
            let cleaned = remove_from_keybinding_list(&list, LEGACY_KEYBINDING_PATH);
            if gsettings(&["set", MEDIA_KEYS, "custom-keybindings", &cleaned]).is_ok() {
                let schema = format!("{CUSTOM_SCHEMA}:{LEGACY_KEYBINDING_PATH}");
                for key in ["name", "command", "binding"] {
                    let _ = gsettings(&["reset", &schema, key]);
                }
                println!("  eliminado el atajo de la versión anterior");
            }
        }
    }
}

/// Instala lanzador y autoarranque, registra el atajo de GNOME y, si se acepta, el permiso de captura.
pub fn run(hotkey: &str, history_hotkey: &str) -> anyhow::Result<()> {
    let exe = exe()?;
    let dirs = directories::BaseDirs::new().ok_or_else(|| anyhow::anyhow!("sin directorio personal"))?;
    println!("Instalando {APP_NAME} ({})", exe.display());
    ensure_launcher()?;
    write_file(&dirs.config_dir().join(format!("autostart/{APP_ID}.desktop")), &autostart_entry(&exe))?;
    remove_legacy(&dirs);

    if hotkey == "Print" {
        if let Ok(gnome) = gsettings(&["get", "org.gnome.shell.keybindings", "show-screenshot-ui"]) {
            if gnome.contains("'Print'") {
                println!("GNOME usa ahora «Impr Pant» para su propia captura ({gnome}).");
                if ask_yes_no(&format!("¿Quitárselo a GNOME para que lo use {APP_NAME}?")) {
                    let mut cfg = crate::config::Config::load();
                    take_from_gnome("org.gnome.shell.keybindings", "show-screenshot-ui", &mut cfg)?;
                    println!("  atajo de GNOME desactivado (se restaura con: gsettings reset org.gnome.shell.keybindings show-screenshot-ui)");
                } else {
                    println!("No he tocado el atajo de GNOME; «Impr Pant» seguirá abriendo la captura de GNOME.");
                    println!("Elige otro atajo con: {BIN_NAME} setup --hotkey '<Shift><Super>s'");
                }
            }
        }
    }

    let result = set_custom_binding(KEYBINDING_PATH, APP_NAME, &command_for(&exe, "capture"), hotkey).and_then(|_| {
        set_custom_binding(
            HISTORY_KEYBINDING_PATH,
            &format!("{APP_NAME} (interfaz)"),
            &command_for(&exe, "history"),
            history_hotkey,
        )
    });
    match result {
        Ok(()) => println!("Atajos registrados en GNOME: captura «{hotkey}», interfaz «{history_hotkey}»."),
        Err(e) => {
            println!("No se pudo registrar el atajo automáticamente: {e}");
            println!(
                "Ponlo a mano: Ajustes → Teclado → Ver y personalizar atajos → Atajos personalizados → +\n  \
                 Nombre: {APP_NAME} · Orden: {} capture · Atajo: {hotkey}",
                exe.display()
            );
        }
    }

    match ensure_screenshot_permission() {
        Ok(true) => println!("Permiso de captura de pantalla concedido."),
        Ok(false) => println!("Permiso de captura de pantalla: ya concedido."),
        Err(e) => println!("No se pudo conceder el permiso de captura: {e:#}"),
    }

    println!("Para arrancar el servicio sin cerrar sesión: {} &", exe.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_point_to_exe() {
        let e = Path::new("/home/u/.cargo/bin/pashot");
        let d = desktop_entry(e);
        assert!(d.contains("Exec=/home/u/.cargo/bin/pashot capture\n"));
        assert!(d.contains("Name=Pashot\n"));
        assert!(d.starts_with("[Desktop Entry]"));
        let a = autostart_entry(e);
        assert!(a.contains("Exec=/home/u/.cargo/bin/pashot\n"));
        assert!(a.contains("X-GNOME-Autostart-enabled=true"));
    }

    #[test]
    fn exe_path_survives_reinstall_and_spaces() {
        assert_eq!(clean_exe_path(Path::new("/h/.cargo/bin/pashot (deleted)")), Path::new("/h/.cargo/bin/pashot"));
        assert_eq!(clean_exe_path(Path::new("/h/.cargo/bin/pashot")), Path::new("/h/.cargo/bin/pashot"));
        assert_eq!(command_for(Path::new("/h/.cargo/bin/pashot"), "capture"), "/h/.cargo/bin/pashot capture");
        assert_eq!(command_for(Path::new("/h/mis apps/pashot"), "history"), "'/h/mis apps/pashot' history");
    }

    #[test]
    fn desktop_entry_opens_interface_with_capture_action() {
        let d = desktop_entry(Path::new("/b/pashot"));
        assert!(d.contains("Exec=/b/pashot history\n"), "{d}");
        assert!(d.contains("Actions=capture;\n"));
        assert!(d.contains("[Desktop Action capture]\nName=Capturar\nExec=/b/pashot capture\n"));
    }

    #[test]
    fn restore_entry_format() {
        let mut c = crate::config::Config::default();
        record_taken("org.gnome.shell.keybindings", "show-screenshot-ui", &mut c);
        record_taken("org.gnome.shell.keybindings", "show-screenshot-ui", &mut c);
        assert_eq!(c.restore_gnome, vec!["org.gnome.shell.keybindings show-screenshot-ui".to_string()]);
    }

    #[test]
    fn keybinding_list_remove() {
        let old = LEGACY_KEYBINDING_PATH;
        let other = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/custom0/";
        assert_eq!(remove_from_keybinding_list(&format!("['{other}', '{old}']"), old), format!("['{other}']"));
        assert_eq!(remove_from_keybinding_list(&format!("['{old}']"), old), "@as []");
        assert_eq!(remove_from_keybinding_list(&format!("['{other}']"), old), format!("['{other}']"));
    }

    #[test]
    fn parses_permission_lookup() {
        let id = "io.github.LuisLuna810.pashot";
        let granted = "({'': ['yes'], 'io.github.LuisLuna810.pashot': ['yes']}, <byte 0x00>)";
        let denied = "({'io.github.LuisLuna810.pashot': ['no']}, <byte 0x00>)";
        let other = "({'': ['yes'], 'io.github.capturador': ['yes']}, <byte 0x00>)";
        assert!(permission_granted(granted, id));
        assert!(!permission_granted(denied, id));
        assert!(!permission_granted(other, id));
        assert!(!permission_granted("", id));
    }

    #[test]
    fn grant_permission_command() {
        assert_eq!(
            grant_permission_args("io.github.LuisLuna810.pashot"),
            [
                "call", "--session",
                "--dest", "org.freedesktop.impl.portal.PermissionStore",
                "--object-path", "/org/freedesktop/impl/portal/PermissionStore",
                "--method", "org.freedesktop.impl.portal.PermissionStore.SetPermission",
                "screenshot", "true", "screenshot", "io.github.LuisLuna810.pashot", "['yes']",
            ]
        );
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
