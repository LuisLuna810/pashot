//! Diálogo "Pulsa la nueva combinación".
use std::rc::Rc;

use gtk4 as gtk;
use gtk4::prelude::*;
use gtk4::{gdk, glib};
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::shortcuts::accel_from_key;

/// Pide un atajo. `on_done(None)` = cancelado, `Some("")` = desactivar, `Some(accel)` = nuevo atajo.
pub fn ask(parent: &impl IsA<gtk::Widget>, title: &str, on_done: impl Fn(Option<String>) + 'static) {
    let dialog = adw::Dialog::builder().title(title).content_width(420).build();
    let bx = gtk::Box::new(gtk::Orientation::Vertical, 12);
    bx.set_margin_start(24);
    bx.set_margin_end(24);
    bx.set_margin_top(24);
    bx.set_margin_bottom(24);
    let icon = gtk::Image::from_icon_name("preferences-desktop-keyboard-shortcuts-symbolic");
    icon.set_pixel_size(64);
    icon.add_css_class("dim-label");
    let heading = gtk::Label::new(Some("Pulsa la nueva combinación"));
    heading.add_css_class("title-2");
    let hint = gtk::Label::new(Some("Esc para cancelar · Retroceso para desactivar"));
    hint.add_css_class("dim-label");
    let error = gtk::Label::new(None);
    error.add_css_class("error");
    error.set_visible(false);
    for w in [icon.upcast_ref::<gtk::Widget>(), heading.upcast_ref(), hint.upcast_ref(), error.upcast_ref()] {
        bx.append(w);
    }
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&adw::HeaderBar::new());
    toolbar.set_content(Some(&bx));
    dialog.set_child(Some(&toolbar));

    let on_done = Rc::new(on_done);
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let done = on_done.clone();
    keys.connect_key_pressed(move |c, key, _, mods| {
        // El diálogo se obtiene del controlador (capturarlo formaría un ciclo y no se liberaría).
        let Some(d) = c.widget().and_downcast::<adw::Dialog>() else { return glib::Propagation::Proceed };
        let mods = mods & (gdk::ModifierType::SHIFT_MASK
            | gdk::ModifierType::CONTROL_MASK
            | gdk::ModifierType::ALT_MASK
            | gdk::ModifierType::SUPER_MASK);
        if mods.is_empty() && key == gdk::Key::Escape {
            d.close();
            done(None);
            return glib::Propagation::Stop;
        }
        if mods.is_empty() && key == gdk::Key::BackSpace {
            d.close();
            done(Some(String::new()));
            return glib::Propagation::Stop;
        }
        match accel_from_key(key, mods) {
            Ok(accel) => {
                d.close();
                done(Some(accel));
            }
            Err(crate::shortcuts::AccelError::OnlyModifiers) => {} // esperando la tecla
            Err(e) => {
                error.set_text(&e.to_string());
                error.set_visible(true);
            }
        }
        glib::Propagation::Stop
    });
    dialog.add_controller(keys);

    // Mientras se espera la combinación, que GNOME no ejecute sus atajos (si no, pulsar p. ej. el
    // atajo de captura actual haría una captura en vez de llegar aquí).
    let toplevel = parent
        .root()
        .and_then(|r| r.surface())
        .and_then(|s| s.downcast::<gdk::Toplevel>().ok());
    if let Some(t) = &toplevel {
        t.inhibit_system_shortcuts(None::<&gdk::Event>);
    }
    dialog.connect_closed(move |_| {
        if let Some(t) = &toplevel {
            t.restore_system_shortcuts();
        }
    });
    dialog.present(Some(parent));
}
