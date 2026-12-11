//! Pestaña Historial: filtros, capturas agrupadas por día y menú contextual.
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use gtk4 as gtk;
use gtk4::prelude::*;
use gtk4::{gdk, gio, glib};
use libadwaita as adw;

use crate::app::Services;
use crate::db::{CaptureRow, DateFilter, HistoryFilter};
use crate::history_model::{DayGroup, group_by_day, matches_search};

/// Acciones que la vista pide a la ventana.
pub struct HistoryCallbacks {
    pub open: Box<dyn Fn(i64)>,
    pub delete: Box<dyn Fn(CaptureRow)>,
    pub toast: Box<dyn Fn(&str)>,
}

pub struct HistoryView {
    pub root: gtk::Box,
    services: Rc<Services>,
    search: gtk::SearchEntry,
    dates: adw::ToggleGroup,
    monitor: gtk::DropDown,
    monitors: RefCell<Vec<String>>,
    store: gio::ListStore,
    content: gtk::Stack,
    /// Capturas con borrado pendiente (ocultas hasta que se confirme o se deshaga).
    pub hidden: RefCell<HashSet<i64>>,
    callbacks: HistoryCallbacks,
}

const DATE_FILTERS: [(&str, &str, DateFilter); 5] = [
    ("all", "Todas", DateFilter::All),
    ("today", "Hoy", DateFilter::Today),
    ("yesterday", "Ayer", DateFilter::Yesterday),
    ("7d", "7 días", DateFilter::Last7),
    ("30d", "30 días", DateFilter::Last30),
];

impl HistoryView {
    pub fn new(services: Rc<Services>, callbacks: HistoryCallbacks) -> Rc<HistoryView> {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);

        // Barra de filtros.
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        bar.set_margin_start(12);
        bar.set_margin_end(12);
        bar.set_margin_top(8);
        bar.set_margin_bottom(8);
        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some("Buscar…"));
        search.set_search_delay(200);
        search.set_hexpand(true);
        search.update_property(&[gtk::accessible::Property::Label("Buscar capturas")]);
        let dates = adw::ToggleGroup::new();
        for (name, label, _) in DATE_FILTERS {
            dates.add(adw::Toggle::builder().name(name).label(label).build());
        }
        dates.set_active_name(Some("all"));
        let monitor = gtk::DropDown::from_strings(&["Todos los monitores"]);
        monitor.set_tooltip_text(Some("Filtrar por monitor"));
        bar.append(&search);
        bar.append(&dates);
        bar.append(&monitor);
        root.append(&bar);

        // Contenido: lista de días / sin capturas / sin resultados.
        let store = gio::ListStore::new::<glib::BoxedAnyObject>();
        let content = gtk::Stack::new();
        content.set_vexpand(true);
        let scroller = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).build();
        let selection = gtk::NoSelection::new(Some(store.clone()));
        let factory = gtk::SignalListItemFactory::new();
        let list = gtk::ListView::new(Some(selection), Some(factory.clone()));
        list.add_css_class("navigation-sidebar");
        list.set_single_click_activate(false);
        scroller.set_child(Some(&list));
        content.add_named(&scroller, Some("list"));

        let empty = adw::StatusPage::builder()
            .icon_name("camera-photo-symbolic")
            .title("Aún no hay capturas")
            .build();
        content.add_named(&empty, Some("empty"));
        let clear = gtk::Button::with_label("Quitar filtros");
        clear.add_css_class("pill");
        clear.set_halign(gtk::Align::Center);
        let no_results = adw::StatusPage::builder()
            .icon_name("edit-find-symbolic")
            .title("Ninguna captura coincide con los filtros")
            .child(&clear)
            .build();
        content.add_named(&no_results, Some("no-results"));
        root.append(&content);

        let view = Rc::new(HistoryView {
            root,
            services,
            search,
            dates,
            monitor,
            monitors: RefCell::new(Vec::new()),
            store,
            content,
            hidden: RefCell::new(HashSet::new()),
            callbacks,
        });
        let capture_label = crate::setup::get_custom_binding(crate::setup::KEYBINDING_PATH)
            .filter(|b| !b.is_empty())
            .map(|b| crate::shortcuts::display_accel(&b))
            .unwrap_or_else(|| "el atajo de captura".into());
        empty.set_description(Some(&format!("Pulsa {capture_label} para hacer la primera.")));

        view.setup_factory(&factory);
        view.install_actions();

        let w = Rc::downgrade(&view);
        view.search.connect_search_changed(move |_| with(&w, |v| v.reload()));
        let w = Rc::downgrade(&view);
        view.dates.connect_active_name_notify(move |_| with(&w, |v| v.reload()));
        let w = Rc::downgrade(&view);
        view.monitor.connect_selected_notify(move |_| with(&w, |v| v.reload()));
        let w = Rc::downgrade(&view);
        clear.connect_clicked(move |_| {
            with(&w, |v| {
                v.search.set_text("");
                v.dates.set_active_name(Some("all"));
                v.monitor.set_selected(0);
            })
        });
        view.reload();
        view
    }

    fn filter(&self) -> HistoryFilter {
        let active = self.dates.active_name();
        let date = DATE_FILTERS
            .iter()
            .find(|(name, _, _)| active.as_deref() == Some(*name))
            .map(|(_, _, f)| *f)
            .unwrap_or_default();
        let sel = self.monitor.selected() as usize;
        let monitor = if sel == 0 { None } else { self.monitors.borrow().get(sel - 1).cloned() };
        HistoryFilter { date, monitor }
    }

    fn filters_active(&self) -> bool {
        self.filter() != HistoryFilter::default() || !self.search.text().trim().is_empty()
    }

    /// Recarga desde la base de datos aplicando filtros y búsqueda.
    pub fn reload(&self) {
        self.refresh_monitors();
        let now = chrono::Local::now();
        let rows = match self.services.db.list(&self.filter(), now) {
            Ok(rows) => rows,
            Err(e) => {
                (self.callbacks.toast)(&format!("No se pudo leer el historial: {e:#}"));
                Vec::new()
            }
        };
        let query = self.search.text().to_string();
        let hidden = self.hidden.borrow();
        let rows: Vec<CaptureRow> =
            rows.into_iter().filter(|r| !hidden.contains(&r.id) && matches_search(r, &query)).collect();
        drop(hidden);
        let groups = group_by_day(rows, now);
        self.store.remove_all();
        let empty = groups.is_empty();
        for g in groups {
            self.store.append(&glib::BoxedAnyObject::new(g));
        }
        let page = if !empty {
            "list"
        } else if self.filters_active() {
            "no-results"
        } else {
            "empty"
        };
        self.content.set_visible_child_name(page);
    }

    fn refresh_monitors(&self) {
        let found = self.services.db.monitors().unwrap_or_default();
        if *self.monitors.borrow() == found {
            return;
        }
        let current = self.filter().monitor;
        let mut labels = vec!["Todos los monitores".to_string()];
        labels.extend(found.iter().cloned());
        let strs: Vec<&str> = labels.iter().map(String::as_str).collect();
        self.monitor.set_model(Some(&gtk::StringList::new(&strs)));
        let sel = current.and_then(|m| found.iter().position(|x| *x == m)).map(|i| i + 1).unwrap_or(0);
        *self.monitors.borrow_mut() = found;
        self.monitor.set_selected(sel as u32);
    }

    fn setup_factory(self: &Rc<Self>, factory: &gtk::SignalListItemFactory) {
        factory.connect_setup(|_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().expect("ListItem");
            let bx = gtk::Box::new(gtk::Orientation::Vertical, 6);
            bx.set_margin_start(12);
            bx.set_margin_end(12);
            bx.set_margin_top(10);
            bx.set_margin_bottom(4);
            let label = gtk::Label::new(None);
            label.set_xalign(0.0);
            label.add_css_class("heading");
            let wrap = adw::WrapBox::new();
            wrap.set_child_spacing(10);
            wrap.set_line_spacing(10);
            bx.append(&label);
            bx.append(&wrap);
            item.set_child(Some(&bx));
            item.set_activatable(false);
            item.set_focusable(false);
        });
        let weak = Rc::downgrade(self);
        factory.connect_bind(move |_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().expect("ListItem");
            let Some(view) = weak.upgrade() else { return };
            let Some(obj) = item.item().and_downcast::<glib::BoxedAnyObject>() else { return };
            let group = obj.borrow::<DayGroup>();
            let Some(bx) = item.child().and_downcast::<gtk::Box>() else { return };
            let label = bx.first_child().and_downcast::<gtk::Label>().expect("label");
            let wrap = bx.last_child().and_downcast::<adw::WrapBox>().expect("wrap");
            label.set_text(&group.label);
            while let Some(child) = wrap.first_child() {
                wrap.remove(&child);
            }
            for row in &group.rows {
                wrap.append(&view.cell(row));
            }
        });
    }

    /// Celda de una captura: miniatura + hora y tamaño.
    fn cell(self: &Rc<Self>, row: &CaptureRow) -> gtk::Button {
        let when = local(row.created_at_ms);
        let picture = gtk::Picture::new();
        picture.set_size_request(160, 100);
        picture.set_content_fit(gtk::ContentFit::Contain);
        picture.set_can_shrink(true);
        let thumb = row.thumb_path.as_ref().filter(|p| p.exists());
        match thumb.and_then(|p| gdk::Texture::from_filename(p).ok()) {
            Some(tex) => picture.set_paintable(Some(&tex)),
            None => {
                let missing = gtk::IconTheme::for_display(&gdk::Display::default().expect("pantalla")).lookup_icon(
                    "image-missing-symbolic",
                    &[],
                    48,
                    1,
                    gtk::TextDirection::None,
                    gtk::IconLookupFlags::empty(),
                );
                picture.set_paintable(Some(&missing));
            }
        }
        let caption = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        caption.set_halign(gtk::Align::Center);
        let text = gtk::Label::new(Some(&format!("{} · {}×{}", when.format("%H:%M"), row.width, row.height)));
        text.add_css_class("caption");
        caption.append(&text);
        if row.edited_at_ms.is_some() {
            let pencil = gtk::Image::from_icon_name("document-edit-symbolic");
            pencil.set_tooltip_text(Some("Editada"));
            pencil.add_css_class("dim-label");
            caption.append(&pencil);
        }
        // El tamaño natural de un Picture es el de la imagen (320 px): se limita a 160 de ancho
        // para que las celdas no reserven el doble de espacio.
        let clamp = adw::Clamp::builder().maximum_size(160).tightening_threshold(160).child(&picture).build();
        let content = gtk::Box::new(gtk::Orientation::Vertical, 4);
        content.set_size_request(168, -1);
        content.append(&clamp);
        content.append(&caption);

        let button = gtk::Button::new();
        button.set_child(Some(&content));
        button.add_css_class("flat");
        let monitor = row.monitor.as_deref().unwrap_or("?");
        let tip = format!("{} · {monitor}", when.format("%d/%m/%Y %H:%M"));
        button.set_tooltip_text(Some(&tip));
        button.update_property(&[gtk::accessible::Property::Label(&format!("Captura del {tip}"))]);

        let id = row.id;
        let w = Rc::downgrade(self);
        button.connect_clicked(move |_| with(&w, |v| (v.callbacks.open)(id)));

        // Menú contextual: clic derecho o tecla Menú.
        let click = gtk::GestureClick::new();
        click.set_button(gdk::BUTTON_SECONDARY);
        // El botón se obtiene del controlador: capturarlo formaría un ciclo y la celda no se liberaría.
        click.connect_pressed(move |g, _, x, y| {
            g.set_state(gtk::EventSequenceState::Claimed);
            if let Some(b) = g.widget().and_downcast::<gtk::Button>() {
                show_menu(&b, id, Some((x, y)));
            }
        });
        button.add_controller(click);

        let keys = gtk::EventControllerKey::new();
        let w = Rc::downgrade(self);
        keys.connect_key_pressed(move |c, key, _, mods| {
            let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
            match key {
                gdk::Key::Delete | gdk::Key::KP_Delete => {
                    with(&w, |v| v.delete(id));
                    glib::Propagation::Stop
                }
                gdk::Key::Menu => {
                    if let Some(b) = c.widget().and_downcast::<gtk::Button>() {
                        show_menu(&b, id, None);
                    }
                    glib::Propagation::Stop
                }
                k if ctrl && k.to_lower() == gdk::Key::c => {
                    with(&w, |v| v.copy(id));
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
        button.add_controller(keys);
        button
    }

    fn row(&self, id: i64) -> Option<CaptureRow> {
        match self.services.db.get(id) {
            Ok(r) => Some(r),
            Err(e) => {
                (self.callbacks.toast)(&format!("No se encontró la captura: {e:#}"));
                None
            }
        }
    }

    fn delete(&self, id: i64) {
        if let Some(row) = self.row(id) {
            (self.callbacks.delete)(row);
        }
    }

    fn copy(&self, id: i64) {
        let Some(row) = self.row(id) else { return };
        match gdk::Texture::from_filename(&row.path) {
            Ok(tex) => {
                if let Some(d) = gdk::Display::default() {
                    d.clipboard().set_texture(&tex);
                    (self.callbacks.toast)("Imagen copiada");
                }
            }
            Err(e) => (self.callbacks.toast)(&format!("No se pudo copiar: {e}")),
        }
    }

    fn launch(self: &Rc<Self>, id: i64, folder: bool) {
        let Some(row) = self.row(id) else { return };
        let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(&row.path)));
        let window = self.root.root().and_downcast::<gtk::Window>();
        let w = Rc::downgrade(self);
        let done = move |res: Result<(), glib::Error>| {
            if let Err(e) = res {
                with(&w, |v| (v.callbacks.toast)(&format!("No se pudo abrir: {}", e.message())));
            }
        };
        if folder {
            launcher.open_containing_folder(window.as_ref(), gio::Cancellable::NONE, done);
        } else {
            launcher.launch(window.as_ref(), gio::Cancellable::NONE, done);
        }
    }

    /// Acciones `cell.*` (con el id de la captura) usadas por el menú contextual.
    fn install_actions(self: &Rc<Self>) {
        let group = gio::SimpleActionGroup::new();
        let add = |name: &str, f: Rc<dyn Fn(&Rc<HistoryView>, i64)>| {
            let action = gio::SimpleAction::new(name, Some(glib::VariantTy::INT64));
            let w = Rc::downgrade(self);
            action.connect_activate(move |_, p| {
                if let (Some(v), Some(id)) = (w.upgrade(), p.and_then(|p| p.get::<i64>())) {
                    f(&v, id);
                }
            });
            group.add_action(&action);
        };
        add("edit", Rc::new(|v, id| (v.callbacks.open)(id)));
        add("copy", Rc::new(|v, id| v.copy(id)));
        add("open", Rc::new(|v, id| v.launch(id, false)));
        add("folder", Rc::new(|v, id| v.launch(id, true)));
        add("delete", Rc::new(|v, id| v.delete(id)));
        self.root.insert_action_group("cell", Some(&group));
    }
}

fn show_menu(anchor: &gtk::Button, id: i64, at: Option<(f64, f64)>) {
    let menu = gio::Menu::new();
    let item = |label: &str, action: &str| {
        let it = gio::MenuItem::new(Some(label), None);
        it.set_action_and_target_value(Some(action), Some(&id.to_variant()));
        it
    };
    let main = gio::Menu::new();
    main.append_item(&item("Editar", "cell.edit"));
    main.append_item(&item("Copiar imagen", "cell.copy"));
    main.append_item(&item("Abrir con la aplicación predeterminada", "cell.open"));
    main.append_item(&item("Mostrar en la carpeta", "cell.folder"));
    menu.append_section(None, &main);
    let danger = gio::Menu::new();
    danger.append_item(&item("Borrar", "cell.delete"));
    menu.append_section(None, &danger);

    let popover = gtk::PopoverMenu::from_model(Some(&menu));
    popover.set_parent(anchor);
    popover.set_has_arrow(false);
    if let Some((x, y)) = at {
        popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    }
    popover.connect_closed(|p| {
        let p = p.clone();
        glib::idle_add_local_once(move || p.unparent());
    });
    popover.popup();
}

fn local(ms: i64) -> chrono::DateTime<chrono::Local> {
    chrono::DateTime::from_timestamp_millis(ms).unwrap_or_default().with_timezone(&chrono::Local)
}

fn with(weak: &std::rc::Weak<HistoryView>, f: impl FnOnce(&Rc<HistoryView>)) {
    if let Some(v) = weak.upgrade() {
        f(&v);
    }
}
