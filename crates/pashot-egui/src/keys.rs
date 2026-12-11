//! Traducción de eventos de teclado de egui a acciones de la superposición (mismas teclas que en
//! Linux; en macOS `⌘` hace de `Ctrl`, porque egui lo reporta como `command`).
use eframe::egui::{Event, Key as EKey, Modifiers};
use pashot_core::annotate::tools::Key;
use pashot_core::overlay::state::OverlayKey;

/// Acciones para un evento de egui (puede no haber ninguna, o varias si es un texto).
pub fn map_event(event: &Event) -> Vec<OverlayKey> {
    match event {
        Event::Copy => vec![OverlayKey::Copy],
        Event::Text(text) => text.chars().filter(|c| !c.is_control()).map(|c| OverlayKey::Tool(Key::Char(c))).collect(),
        Event::Key { key, pressed: true, modifiers, .. } => map_key(*key, *modifiers).into_iter().collect(),
        _ => Vec::new(),
    }
}

fn map_key(key: EKey, m: Modifiers) -> Option<OverlayKey> {
    let step = if m.shift { 10.0 } else { 1.0 };
    Some(match key {
        EKey::Escape => OverlayKey::Cancel,
        EKey::Enter => OverlayKey::Copy,
        EKey::Delete => OverlayKey::Tool(Key::Delete),
        EKey::Backspace => OverlayKey::Tool(Key::Backspace),
        EKey::ArrowLeft => OverlayKey::Nudge { dx: -step, dy: 0.0 },
        EKey::ArrowRight => OverlayKey::Nudge { dx: step, dy: 0.0 },
        EKey::ArrowUp => OverlayKey::Nudge { dx: 0.0, dy: -step },
        EKey::ArrowDown => OverlayKey::Nudge { dx: 0.0, dy: step },
        EKey::S if m.command && m.shift => OverlayKey::SaveAs,
        EKey::S if m.command => OverlayKey::SaveOnly,
        EKey::C if m.command => OverlayKey::Copy,
        EKey::Z if m.command && m.shift => OverlayKey::Tool(Key::Redo),
        EKey::Z if m.command => OverlayKey::Tool(Key::Undo),
        EKey::Y if m.command => OverlayKey::Tool(Key::Redo),
        // Las letras sin modificadores llegan como `Event::Text`.
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(k: EKey, m: Modifiers) -> Event {
        Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: m }
    }

    const CMD: Modifiers = Modifiers { alt: false, ctrl: true, shift: false, mac_cmd: false, command: true };
    const CMD_SHIFT: Modifiers = Modifiers { alt: false, ctrl: true, shift: true, mac_cmd: false, command: true };
    const SHIFT: Modifiers = Modifiers { alt: false, ctrl: false, shift: true, mac_cmd: false, command: false };

    #[test]
    fn finish_and_cancel() {
        assert_eq!(map_event(&key(EKey::Enter, Modifiers::NONE)), vec![OverlayKey::Copy]);
        assert_eq!(map_event(&Event::Copy), vec![OverlayKey::Copy]);
        assert_eq!(map_event(&key(EKey::S, CMD)), vec![OverlayKey::SaveOnly]);
        assert_eq!(map_event(&key(EKey::S, CMD_SHIFT)), vec![OverlayKey::SaveAs]);
        assert_eq!(map_event(&key(EKey::Escape, Modifiers::NONE)), vec![OverlayKey::Cancel]);
    }

    #[test]
    fn editing_keys() {
        assert_eq!(map_event(&key(EKey::Z, CMD)), vec![OverlayKey::Tool(Key::Undo)]);
        assert_eq!(map_event(&key(EKey::Z, CMD_SHIFT)), vec![OverlayKey::Tool(Key::Redo)]);
        assert_eq!(map_event(&key(EKey::Y, CMD)), vec![OverlayKey::Tool(Key::Redo)]);
        assert_eq!(map_event(&key(EKey::Delete, Modifiers::NONE)), vec![OverlayKey::Tool(Key::Delete)]);
        assert_eq!(map_event(&key(EKey::Backspace, Modifiers::NONE)), vec![OverlayKey::Tool(Key::Backspace)]);
    }

    #[test]
    fn text_becomes_chars_and_letters_keys_are_ignored() {
        assert_eq!(map_event(&Event::Text("rñ".into())), vec![OverlayKey::Tool(Key::Char('r')), OverlayKey::Tool(Key::Char('ñ'))]);
        assert!(map_event(&key(EKey::R, Modifiers::NONE)).is_empty(), "la letra llega como Text");
        assert!(map_event(&key(EKey::Q, CMD)).is_empty());
        let released = Event::Key { key: EKey::Enter, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE };
        assert!(map_event(&released).is_empty());
    }

    #[test]
    fn arrows_nudge() {
        assert_eq!(map_event(&key(EKey::ArrowLeft, Modifiers::NONE)), vec![OverlayKey::Nudge { dx: -1., dy: 0. }]);
        assert_eq!(map_event(&key(EKey::ArrowDown, SHIFT)), vec![OverlayKey::Nudge { dx: 0., dy: 10. }]);
    }
}
