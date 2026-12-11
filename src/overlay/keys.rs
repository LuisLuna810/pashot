//! Traducción de pulsaciones de teclado de GDK a acciones de la superposición.
use gtk4::gdk;

use super::state::OverlayKey;
use crate::annotate::tools::Key;

/// Devuelve la acción para una tecla con modificadores, o `None` si se ignora.
pub fn map_key(key: gdk::Key, mods: gdk::ModifierType) -> Option<OverlayKey> {
    let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
    let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
    let alt = mods.contains(gdk::ModifierType::ALT_MASK);
    let step = if shift { 10.0 } else { 1.0 };
    let action = match key {
        gdk::Key::Escape => OverlayKey::Cancel,
        gdk::Key::Return | gdk::Key::KP_Enter => OverlayKey::Copy,
        gdk::Key::Delete | gdk::Key::KP_Delete => OverlayKey::Tool(Key::Delete),
        gdk::Key::BackSpace => OverlayKey::Tool(Key::Backspace),
        gdk::Key::Left => OverlayKey::Nudge { dx: -step, dy: 0.0 },
        gdk::Key::Right => OverlayKey::Nudge { dx: step, dy: 0.0 },
        gdk::Key::Up => OverlayKey::Nudge { dx: 0.0, dy: -step },
        gdk::Key::Down => OverlayKey::Nudge { dx: 0.0, dy: step },
        _ if ctrl => match key.to_lower() {
            gdk::Key::c => OverlayKey::Copy,
            gdk::Key::s if shift => OverlayKey::SaveAs,
            gdk::Key::s => OverlayKey::SaveOnly,
            gdk::Key::z if shift => OverlayKey::Tool(Key::Redo),
            gdk::Key::z => OverlayKey::Tool(Key::Undo),
            gdk::Key::y => OverlayKey::Tool(Key::Redo),
            _ => return None,
        },
        _ if alt => return None,
        _ => OverlayKey::Tool(Key::Char(key.to_unicode().filter(|c| !c.is_control())?)),
    };
    Some(action)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gdk::ModifierType as M;

    #[test]
    fn finish_and_cancel_keys() {
        assert_eq!(map_key(gdk::Key::Return, M::empty()), Some(OverlayKey::Copy));
        assert_eq!(map_key(gdk::Key::KP_Enter, M::empty()), Some(OverlayKey::Copy));
        assert_eq!(map_key(gdk::Key::c, M::CONTROL_MASK), Some(OverlayKey::Copy));
        assert_eq!(map_key(gdk::Key::s, M::CONTROL_MASK), Some(OverlayKey::SaveOnly));
        assert_eq!(map_key(gdk::Key::S, M::CONTROL_MASK | M::SHIFT_MASK), Some(OverlayKey::SaveAs));
        assert_eq!(map_key(gdk::Key::Escape, M::empty()), Some(OverlayKey::Cancel));
    }

    #[test]
    fn editing_keys() {
        assert_eq!(map_key(gdk::Key::z, M::CONTROL_MASK), Some(OverlayKey::Tool(Key::Undo)));
        assert_eq!(map_key(gdk::Key::Z, M::CONTROL_MASK | M::SHIFT_MASK), Some(OverlayKey::Tool(Key::Redo)));
        assert_eq!(map_key(gdk::Key::y, M::CONTROL_MASK), Some(OverlayKey::Tool(Key::Redo)));
        assert_eq!(map_key(gdk::Key::Delete, M::empty()), Some(OverlayKey::Tool(Key::Delete)));
        assert_eq!(map_key(gdk::Key::BackSpace, M::empty()), Some(OverlayKey::Tool(Key::Backspace)));
    }

    #[test]
    fn letters_become_chars_including_accents_and_shift() {
        assert_eq!(map_key(gdk::Key::r, M::empty()), Some(OverlayKey::Tool(Key::Char('r'))));
        assert_eq!(map_key(gdk::Key::R, M::SHIFT_MASK), Some(OverlayKey::Tool(Key::Char('R'))));
        assert_eq!(map_key(gdk::Key::ntilde, M::empty()), Some(OverlayKey::Tool(Key::Char('ñ'))));
        assert_eq!(map_key(gdk::Key::space, M::empty()), Some(OverlayKey::Tool(Key::Char(' '))));
        assert_eq!(map_key(gdk::Key::q, M::CONTROL_MASK), None);
        assert_eq!(map_key(gdk::Key::Shift_L, M::empty()), None);
    }

    #[test]
    fn arrows_nudge() {
        assert_eq!(map_key(gdk::Key::Left, M::empty()), Some(OverlayKey::Nudge { dx: -1., dy: 0. }));
        assert_eq!(map_key(gdk::Key::Down, M::SHIFT_MASK), Some(OverlayKey::Nudge { dx: 0., dy: 10. }));
    }
}
