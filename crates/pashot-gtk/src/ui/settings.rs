//! Diálogo de Ajustes: atajos, "abrir tras capturar" y carpeta de capturas.
use std::rc::Rc;

use gtk4 as gtk;
use gtk4::prelude::*;
use gtk4::gio;
use libadwaita as adw;
use libadwaita::prelude::*;

use super::shortcut_dialog;
use crate::app::Services;
use crate::config::Config;
use crate::setup::{HISTORY_KEYBINDING_PATH, KEYBINDING_PATH};
use crate::shortcuts::{Binding, display_accel, find_conflicts, read_bindings};

/// Un atajo de pashot configurable.
#[derive(Clone, Copy)]
struct Shortcut {
    path: &'static str,
    title: &'static str,
    subcommand: &'static str,
}

const CAPTURE: Shortcut = Shortcut { path: KEYBINDING_PATH, title: "Atajo de captura", subcommand: "capture" };
const INTERFACE: Shortcut = Shortcut { path: HISTORY_KEYBINDING_PATH, title: "Atajo de la interfaz", subcommand: "history" };

impl Shortcut {
    fn gnome_name(&self) -> String {
        match self.subcommand {
            "capture" => crate::APP_NAME.to_string(),
            _ => format!("{} (interfaz)", crate::APP_NAME),
        }
    }
}

pub fn show(parent: &impl IsA<gtk::Widget>, services: Rc<Services>) {
    let dialog = adw::PreferencesDialog::new();
    dialog.set_title("Ajustes");
    let page = adw::PreferencesPage::builder().title("General").icon_name("emblem-system-symbolic").build();

    let shortcuts = adw::PreferencesGroup::builder()
        .title("Atajos de teclado")
        .description("Se guardan como atajos personalizados de GNOME.")
        .build();
    for sc in [CAPTURE, INTERFACE] {
        shortcuts.add(&shortcut_row(&dialog, sc));
    }
    page.add(&shortcuts);

    let behaviour = adw::PreferencesGroup::builder().title("Comportamiento").build();
    let auto_open = adw::SwitchRow::builder()
        .title("Abrir la interfaz tras capturar")
        .subtitle("Abre la captura en el Editor al terminar")
        .active(Config::load().open_editor_after_capture)
        .build();
    auto_open.connect_active_notify(|row| {
        let mut cfg = Config::load();
        cfg.open_editor_after_capture = row.is_active();
        if let Err(e) = cfg.save() {
            tracing::warn!("no se pudo guardar la configuración: {e:#}");
        }
    });
    behaviour.add(&auto_open);
    page.add(&behaviour);

    let storage = adw::PreferencesGroup::builder().title("Almacenamiento").build();
    let folder = services.root.clone();
    let row = adw::ActionRow::builder().title("Carpeta de capturas").subtitle(folder.display().to_string()).build();
    row.set_subtitle_selectable(true);
    let open = gtk::Button::from_icon_name("folder-open-symbolic");
    open.set_tooltip_text(Some("Abrir carpeta"));
    open.add_css_class("flat");
    open.set_valign(gtk::Align::Center);
    open.connect_clicked(move |b| {
        let _ = std::fs::create_dir_all(&folder);
        let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(&folder)));
        launcher.launch(b.root().and_downcast::<gtk::Window>().as_ref(), gio::Cancellable::NONE, |res| {
            if let Err(e) = res {
                tracing::warn!("no se pudo abrir la carpeta: {e}");
            }
        });
    });
    row.add_suffix(&open);
    row.set_activatable_widget(Some(&open));
    storage.add(&row);
    page.add(&storage);

    dialog.add(&page);
    dialog.present(Some(parent));
}

fn current_accel(sc: Shortcut) -> String {
    crate::setup::get_custom_binding(sc.path).unwrap_or_default()
}

fn shortcut_row(dialog: &adw::PreferencesDialog, sc: Shortcut) -> adw::ActionRow {
    let row = adw::ActionRow::builder().title(sc.title).build();
    let label = gtk::ShortcutLabel::new("");
    label.set_disabled_text("Desactivado");
    label.set_valign(gtk::Align::Center);
    let refresh = {
        let label = label.clone();
        move || {
            let accel = current_accel(sc);
            label.set_accelerator(&accel);
            label.set_tooltip_text(Some(&display_accel(&accel)));
        }
    };
    refresh();
    let change = gtk::Button::with_label("Cambiar");
    change.set_valign(gtk::Align::Center);
    // Referencia débil: el botón vive dentro del diálogo (una fuerte formaría un ciclo).
    let weak = dialog.downgrade();
    let refresh = Rc::new(refresh);
    change.connect_clicked(move |_| {
        let Some(d) = weak.upgrade() else { return };
        let (d2, refresh) = (d.clone(), refresh.clone());
        shortcut_dialog::ask(&d, sc.title, move |choice| {
            if let Some(accel) = choice {
                let r = refresh.clone();
                apply(&d2, sc, accel, Rc::new(move || r()));
            }
        });
    });
    row.add_suffix(&label);
    row.add_suffix(&change);
    row.set_activatable_widget(Some(&change));
    row
}

/// Aplica un atajo nuevo resolviendo conflictos; `done` se llama si se aplicó.
fn apply(parent: &adw::PreferencesDialog, sc: Shortcut, accel: String, done: Rc<dyn Fn()>) {
    let old = current_accel(sc);
    let conflicts = if accel.is_empty() { Vec::new() } else { find_conflicts(&accel, &read_bindings(), &[sc.path]) };
    let gnome: Vec<Binding> = conflicts.iter().filter(|b| b.source == "gnome").cloned().collect();
    let parent2 = parent.clone();
    let shown = display_accel(&accel);
    let commit = Rc::new(move |take: Vec<Binding>| {
        let mut cfg = Config::load();
        for b in &take {
            if let Err(e) = crate::setup::take_from_gnome(&b.schema, &b.key, &mut cfg) {
                tracing::warn!("no se pudo quitar {} a GNOME: {e:#}", b.key);
            }
        }
        let command = match crate::setup::exe() {
            Ok(exe) => crate::setup::command_for(&exe, sc.subcommand),
            Err(_) => format!("{} {}", crate::BIN_NAME, sc.subcommand),
        };
        if let Err(e) = crate::setup::set_custom_binding(sc.path, &sc.gnome_name(), &command, &accel) {
            tracing::warn!("no se pudo guardar el atajo: {e:#}");
            parent2.add_toast(adw::Toast::new(&format!("No se pudo guardar el atajo: {e:#}")));
            return;
        }
        done();
        offer_give_back(&parent2, &old);
    });

    if let Some(first) = gnome.first() {
        let dialog = adw::AlertDialog::new(
            Some(&format!("GNOME ya usa «{shown}»")),
            Some(&format!(
                "Lo usa el atajo del sistema «{}». Mientras lo tenga GNOME, el de pashot no funcionará.",
                first.name
            )),
        );
        dialog.add_responses(&[("cancel", "Cancelar"), ("take", "Quitárselo a GNOME")]);
        dialog.set_response_appearance("take", adw::ResponseAppearance::Suggested);
        dialog.set_close_response("cancel");
        dialog.connect_response(None, move |_, r| {
            if r == "take" {
                commit(gnome.clone());
            }
        });
        dialog.present(Some(parent));
    } else if let Some(first) = conflicts.first() {
        let dialog = adw::AlertDialog::new(
            Some(&format!("«{shown}» ya está en uso")),
            Some(&format!("Lo usa «{}». Si lo usas también para pashot, solo funcionará uno de los dos.", first.name)),
        );
        dialog.add_responses(&[("cancel", "Cancelar"), ("use", "Usar de todos modos")]);
        dialog.set_close_response("cancel");
        dialog.connect_response(None, move |_, r| {
            if r == "use" {
                commit(Vec::new());
            }
        });
        dialog.present(Some(parent));
    } else {
        commit(Vec::new());
    }
}

/// Si pashot ha dejado libre una combinación que antes quitó a GNOME, ofrece devolvérsela.
fn offer_give_back(parent: &adw::PreferencesDialog, old: &str) {
    if old.is_empty() {
        return;
    }
    let in_use = [CAPTURE, INTERFACE]
        .iter()
        .any(|sc| !find_conflicts(old, &[own_binding(*sc)], &[]).is_empty());
    if in_use {
        return;
    }
    let cfg = Config::load();
    let Some(entry) = cfg.restore_gnome.iter().find(|e| gnome_default_uses(e, old)).cloned() else { return };
    let dialog = adw::AlertDialog::new(
        Some(&format!("¿Devolver «{}» a GNOME?", display_accel(old))),
        Some("pashot ya no usa esta combinación, que antes era de un atajo del sistema."),
    );
    dialog.add_responses(&[("no", "No"), ("give", "Devolver")]);
    dialog.set_response_appearance("give", adw::ResponseAppearance::Suggested);
    dialog.set_close_response("no");
    dialog.connect_response(None, move |_, r| {
        if r == "give" {
            let mut cfg = Config::load();
            if let Err(e) = crate::setup::give_back_to_gnome(&entry, &mut cfg) {
                tracing::warn!("no se pudo devolver el atajo a GNOME: {e:#}");
            }
        }
    });
    dialog.present(Some(parent));
}

fn own_binding(sc: Shortcut) -> Binding {
    Binding {
        source: "custom".into(),
        schema: String::new(),
        key: sc.path.into(),
        name: sc.title.into(),
        accels: vec![current_accel(sc)],
    }
}

/// ¿Usa por defecto la clave de GNOME `entry` ("esquema clave") la combinación `accel`?
fn gnome_default_uses(entry: &str, accel: &str) -> bool {
    let Some((schema, key)) = entry.split_once(' ') else { return false };
    let Some(source) = gio::SettingsSchemaSource::default() else { return false };
    let Some(schema) = source.lookup(schema, true) else { return false };
    if !schema.has_key(key) {
        return false;
    }
    let value = schema.key(key).default_value();
    let accels: Vec<String> = value.get::<Vec<String>>().or_else(|| value.get::<String>().map(|s| vec![s])).unwrap_or_default();
    let probe = Binding { source: "gnome".into(), schema: String::new(), key: String::new(), name: String::new(), accels };
    !find_conflicts(accel, &[probe], &[]).is_empty()
}
