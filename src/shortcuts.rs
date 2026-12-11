//! Atajos de teclado: convertir una pulsación en formato GNOME, validarla y detectar conflictos.
//! La parte pura no usa funciones de GTK que exijan inicialización (se puede probar sin pantalla).
use gtk4::gdk;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccelError {
    OnlyModifiers,
    NeedsModifier,
}

impl std::fmt::Display for AccelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            AccelError::OnlyModifiers => "Pulsa también una tecla",
            AccelError::NeedsModifier => "Añade Ctrl, Alt, Mayús o Super",
        })
    }
}

fn is_modifier(key: gdk::Key) -> bool {
    use gdk::Key as K;
    matches!(
        key,
        K::Shift_L | K::Shift_R | K::Control_L | K::Control_R | K::Alt_L | K::Alt_R | K::Super_L | K::Super_R
            | K::Meta_L | K::Meta_R | K::Hyper_L | K::Hyper_R | K::ISO_Level3_Shift | K::Caps_Lock
    )
}

fn allowed_alone(key: gdk::Key) -> bool {
    key == gdk::Key::Print || (gdk::Key::F1..=gdk::Key::F12).contains(&key)
}

/// Convierte una pulsación al formato de GNOME (`<Shift><Super>s`).
pub fn accel_from_key(key: gdk::Key, mods: gdk::ModifierType) -> Result<String, AccelError> {
    if is_modifier(key) {
        return Err(AccelError::OnlyModifiers);
    }
    let (shift, ctrl, alt, sup) = (
        mods.contains(gdk::ModifierType::SHIFT_MASK),
        mods.contains(gdk::ModifierType::CONTROL_MASK),
        mods.contains(gdk::ModifierType::ALT_MASK),
        mods.contains(gdk::ModifierType::SUPER_MASK),
    );
    let key = key.to_lower();
    if !(shift || ctrl || alt || sup) && !allowed_alone(key) {
        return Err(AccelError::NeedsModifier);
    }
    let name = key.name().map(|n| n.to_string()).ok_or(AccelError::OnlyModifiers)?;
    let mut out = String::new();
    for (on, m) in [(shift, "<Shift>"), (ctrl, "<Control>"), (alt, "<Alt>"), (sup, "<Super>")] {
        if on {
            out.push_str(m);
        }
    }
    out.push_str(&name);
    Ok(out)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Binding {
    /// "gnome" (atajo propio de GNOME) o "custom" (atajo personalizado).
    pub source: String,
    pub schema: String,
    /// Clave de gsettings, o ruta del atajo personalizado.
    pub key: String,
    pub name: String,
    pub accels: Vec<String>,
}

/// Forma canónica para comparar: (shift, ctrl, alt, super, tecla en minúsculas).
fn canonical(accel: &str) -> Option<(bool, bool, bool, bool, String)> {
    let mut rest = accel.trim();
    let (mut shift, mut ctrl, mut alt, mut sup) = (false, false, false, false);
    while let Some(stripped) = rest.strip_prefix('<') {
        let end = stripped.find('>')?;
        match stripped[..end].to_lowercase().as_str() {
            "shift" => shift = true,
            "control" | "ctrl" | "primary" => ctrl = true,
            "alt" | "mod1" => alt = true,
            "super" | "mod4" | "meta" | "hyper" => sup = true,
            _ => {}
        }
        rest = &stripped[end + 1..];
    }
    if rest.is_empty() {
        return None;
    }
    Some((shift, ctrl, alt, sup, rest.to_lowercase()))
}

/// Atajos (ajenos a `own_paths`) que ya usan la misma combinación.
pub fn find_conflicts(accel: &str, bindings: &[Binding], own_paths: &[&str]) -> Vec<Binding> {
    let Some(target) = canonical(accel) else { return Vec::new() };
    bindings
        .iter()
        .filter(|b| !own_paths.contains(&b.key.as_str()))
        .filter(|b| b.accels.iter().any(|a| canonical(a).as_ref() == Some(&target)))
        .cloned()
        .collect()
}

/// Texto legible: `<Shift><Super>s` → `Mayús+Super+S`.
pub fn display_accel(accel: &str) -> String {
    let Some((shift, ctrl, alt, sup, key)) = canonical(accel) else { return "Desactivado".into() };
    let mut parts: Vec<String> = Vec::new();
    for (on, label) in [(ctrl, "Ctrl"), (alt, "Alt"), (shift, "Mayús"), (sup, "Super")] {
        if on {
            parts.push(label.into());
        }
    }
    // Nombre original de la tecla (tras el último '>'), sin pasar a minúsculas.
    let original = accel.rsplit('>').next().unwrap_or(&key).trim();
    let mut chars = original.chars();
    let label = match (chars.next(), chars.as_str()) {
        (Some(c), "") => c.to_uppercase().to_string(),
        _ => original.to_string(),
    };
    parts.push(label);
    parts.join("+")
}

const GNOME_SCHEMAS: [&str; 3] =
    ["org.gnome.shell.keybindings", "org.gnome.desktop.wm.keybindings", "org.gnome.settings-daemon.plugins.media-keys"];
const MEDIA_KEYS: &str = "org.gnome.settings-daemon.plugins.media-keys";
const CUSTOM_SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding";

fn gsettings(args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("gsettings").args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Cadenas de un valor GVariant `'x'`, `['x', 'y']` o `@as []`.
fn parse_strings(value: &str) -> Vec<String> {
    value
        .trim()
        .trim_start_matches("@as")
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(|s| s.trim().trim_matches('\'').to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Lee los atajos de GNOME y los personalizados (impuro: llama a `gsettings`).
pub fn read_bindings() -> Vec<Binding> {
    let mut out = Vec::new();
    for schema in GNOME_SCHEMAS {
        let Some(text) = gsettings(&["list-recursively", schema]) else { continue };
        for line in text.lines() {
            let mut it = line.splitn(3, ' ');
            let (Some(_), Some(key), Some(value)) = (it.next(), it.next(), it.next()) else { continue };
            let value = value.trim();
            if key == "custom-keybindings" || !(value.starts_with('[') || value.starts_with('\'') || value.starts_with("@as")) {
                continue;
            }
            let accels: Vec<String> = parse_strings(value).into_iter().filter(|a| canonical(a).is_some()).collect();
            if !accels.is_empty() {
                out.push(Binding { source: "gnome".into(), schema: schema.into(), key: key.into(), name: key.into(), accels });
            }
        }
    }
    if let Some(list) = gsettings(&["get", MEDIA_KEYS, "custom-keybindings"]) {
        for path in parse_strings(&list) {
            let schema = format!("{CUSTOM_SCHEMA}:{path}");
            let name = gsettings(&["get", &schema, "name"]).map(|n| n.trim_matches('\'').to_string()).unwrap_or_default();
            let binding = gsettings(&["get", &schema, "binding"]).map(|b| b.trim_matches('\'').to_string()).unwrap_or_default();
            out.push(Binding { source: "custom".into(), schema: CUSTOM_SCHEMA.into(), key: path, name, accels: vec![binding] });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use gdk::ModifierType as M;

    #[test]
    fn accel_conversion_and_validation() {
        assert_eq!(accel_from_key(gdk::Key::S, M::SHIFT_MASK | M::SUPER_MASK).unwrap(), "<Shift><Super>s");
        assert_eq!(accel_from_key(gdk::Key::h, M::CONTROL_MASK | M::ALT_MASK).unwrap(), "<Control><Alt>h");
        assert_eq!(accel_from_key(gdk::Key::Print, M::empty()).unwrap(), "Print");
        assert_eq!(accel_from_key(gdk::Key::F5, M::empty()).unwrap(), "F5");
        assert_eq!(accel_from_key(gdk::Key::a, M::empty()), Err(AccelError::NeedsModifier));
        assert_eq!(accel_from_key(gdk::Key::Shift_L, M::SHIFT_MASK), Err(AccelError::OnlyModifiers));
        assert_eq!(accel_from_key(gdk::Key::Super_L, M::SUPER_MASK), Err(AccelError::OnlyModifiers));
    }

    #[test]
    fn conflicts_normalized_and_skip_own() {
        let b = |key: &str, a: &str| Binding {
            source: "custom".into(),
            schema: "s".into(),
            key: key.into(),
            name: key.into(),
            accels: vec![a.into()],
        };
        let all = vec![b("/x/custom0/", "<Super><Shift>S"), b("/x/pashot/", "<Shift><Super>s"), b("/x/custom1/", "<Control>t")];
        let c = find_conflicts("<Shift><Super>s", &all, &["/x/pashot/"]);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].key, "/x/custom0/");
        assert!(find_conflicts("<Primary>t", &all, &[]).iter().any(|x| x.key == "/x/custom1/"));
        assert!(find_conflicts("<Ctrl>T", &all, &[]).iter().any(|x| x.key == "/x/custom1/"));
        assert!(find_conflicts("<Control><Shift>t", &all, &[]).is_empty());
        assert!(find_conflicts("", &all, &[]).is_empty());
    }

    #[test]
    fn readable_labels() {
        assert_eq!(display_accel("<Shift><Super>s"), "Mayús+Super+S");
        assert_eq!(display_accel("<Primary><Alt>Print"), "Ctrl+Alt+Print");
        assert_eq!(display_accel(""), "Desactivado");
    }
}
