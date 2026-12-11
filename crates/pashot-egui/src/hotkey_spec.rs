//! Convertir una pulsación (tecla + modificadores de egui) en un atajo global con el formato de
//! `global-hotkey` (`ctrl+alt+KeyS`, `super+shift+Digit2`, `F5`).
use eframe::egui::{Key, Modifiers};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpecError {
    /// Tecla no admitida para un atajo global.
    UnsupportedKey,
    /// Una letra o número necesita algún modificador.
    NeedsModifier,
}

impl std::fmt::Display for SpecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            SpecError::UnsupportedKey => "Usa una letra, un número o una tecla F",
            SpecError::NeedsModifier => "Añade Ctrl, Alt o Mayús (⌘ en Mac)",
        })
    }
}

pub fn from_egui(key: Key, mods: Modifiers) -> Result<String, SpecError> {
    let name = key.name();
    let code = if name.len() == 1 && name.chars().all(|c| c.is_ascii_uppercase()) {
        format!("Key{name}")
    } else if name.len() == 1 && name.chars().all(|c| c.is_ascii_digit()) {
        format!("Digit{name}")
    } else if name.starts_with('F') && name[1..].parse::<u8>().is_ok_and(|n| (1..=12).contains(&n)) {
        name.to_string()
    } else {
        return Err(SpecError::UnsupportedKey);
    };
    let mut parts: Vec<&str> = Vec::new();
    // En macOS `mac_cmd` es ⌘ (Super para global-hotkey); en el resto `ctrl` es Control.
    if mods.ctrl && !mods.mac_cmd {
        parts.push("ctrl");
    }
    if mods.mac_cmd {
        parts.push("super");
    }
    if mods.alt {
        parts.push("alt");
    }
    if mods.shift {
        parts.push("shift");
    }
    if parts.is_empty() && !code.starts_with('F') {
        return Err(SpecError::NeedsModifier);
    }
    parts.push(&code);
    Ok(parts.join("+"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTRL_ALT: Modifiers = Modifiers { alt: true, ctrl: true, shift: false, mac_cmd: false, command: true };
    const CMD_SHIFT_MAC: Modifiers = Modifiers { alt: false, ctrl: false, shift: true, mac_cmd: true, command: true };
    const SHIFT: Modifiers = Modifiers { alt: false, ctrl: false, shift: true, mac_cmd: false, command: false };

    #[test]
    fn letters_digits_and_function_keys() {
        assert_eq!(from_egui(Key::S, CTRL_ALT).unwrap(), "ctrl+alt+KeyS");
        assert_eq!(from_egui(Key::Num2, CMD_SHIFT_MAC).unwrap(), "super+shift+Digit2");
        assert_eq!(from_egui(Key::H, SHIFT).unwrap(), "shift+KeyH");
        assert_eq!(from_egui(Key::F5, Modifiers::NONE).unwrap(), "F5");
    }

    #[test]
    fn rejects_bare_letters_and_other_keys() {
        assert_eq!(from_egui(Key::A, Modifiers::NONE), Err(SpecError::NeedsModifier));
        assert_eq!(from_egui(Key::Enter, CTRL_ALT), Err(SpecError::UnsupportedKey));
    }

    #[test]
    fn roundtrips_through_display() {
        let spec = from_egui(Key::S, CTRL_ALT).unwrap();
        assert_eq!(crate::platform::desktop::display_hotkey(&spec), if cfg!(target_os = "macos") { "Ctrl+⌥+S" } else { "Ctrl+Alt+S" });
    }
}
