//! Ventana de la interfaz: pestañas Historial y Editor, ajustes y avisos.
use std::cell::RefCell;
use std::rc::Rc;

use gtk4 as gtk;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use super::editor::{EditorCallbacks, EditorView};
use super::history::{HistoryCallbacks, HistoryView};
use crate::app::Services;
use crate::config::{Config, Tab};
use crate::db::CaptureRow;
use crate::history_model::PendingDeletes;

/// Qué mostrar al presentar la ventana.
#[derive(Clone, Copy, Debug)]
pub enum Open {
    LastTab,
    Edit(i64),
}

pub struct MainWindow {
    pub window: adw::ApplicationWindow,
    stack: adw::ViewStack,
    toasts: adw::ToastOverlay,
    pub history: RefCell<Option<Rc<HistoryView>>>,
    pub editor: RefCell<Option<Rc<EditorView>>>,
    /// Permite cerrar tras resolver el aviso de cambios sin guardar.
    closing: std::cell::Cell<bool>,
    services: Rc<Services>,
    pending: RefCell<PendingDeletes>,
}

thread_local! {
    /// La ventana abierta (como mucho una).
    static CURRENT: RefCell<Option<Rc<MainWindow>>> = const { RefCell::new(None) };
}

/// La ventana abierta, si la hay.
pub fn current() -> Option<Rc<MainWindow>> {
    CURRENT.with(|c| c.borrow().clone())
}

/// Recarga el Historial si la ventana está abierta (p. ej. tras una captura nueva).
pub fn refresh_if_open() {
    if let Some(w) = current() {
        w.refresh_history();
    }
}

impl MainWindow {
    /// Abre la ventana (o la presenta si ya existe) en la pestaña pedida.
    pub fn present(app: &adw::Application, services: Rc<Services>, open: Open) {
        let win = current().unwrap_or_else(|| {
            let w = MainWindow::build(app, services);
            CURRENT.with(|c| *c.borrow_mut() = Some(w.clone()));
            w
        });
        match open {
            Open::LastTab => {}
            Open::Edit(id) => win.open_editor(id),
        }
        win.window.present();
    }

    fn build(app: &adw::Application, services: Rc<Services>) -> Rc<MainWindow> {
        let cfg = Config::load();
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title(crate::APP_NAME)
            .default_width(cfg.window_width.max(600))
            .default_height(cfg.window_height.max(400))
            .maximized(true)
            .build();

        let stack = adw::ViewStack::new();
        let switcher = adw::ViewSwitcher::builder().stack(&stack).policy(adw::ViewSwitcherPolicy::Wide).build();
        let header = adw::HeaderBar::new();
        header.set_title_widget(Some(&switcher));
        let settings = gtk::Button::from_icon_name("emblem-system-symbolic");
        settings.set_tooltip_text(Some("Ajustes (Ctrl+,)"));
        settings.set_action_name(Some("win.settings"));
        header.pack_end(&settings);

        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&stack));
        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        view.set_content(Some(&toasts));
        window.set_content(Some(&view));

        let win = Rc::new(MainWindow {
            window,
            stack,
            toasts,
            history: RefCell::new(None),
            editor: RefCell::new(None),
            closing: std::cell::Cell::new(false),
            services: services.clone(),
            pending: RefCell::new(PendingDeletes::new()),
        });

        let (w1, w2, w3) = (Rc::downgrade(&win), Rc::downgrade(&win), Rc::downgrade(&win));
        let history = HistoryView::new(
            services.clone(),
            HistoryCallbacks {
                open: Box::new(move |id| with(&w1, |w| w.open_editor(id))),
                delete: Box::new(move |row| with(&w2, |w| w.delete(row))),
                toast: Box::new(move |msg| with(&w3, |w| w.toast(msg))),
            },
        );
        win.stack.add_titled_with_icon(&history.root, Some("history"), "Historial", "view-grid-symbolic");
        let (w1, w2, w3, w4, w5) =
            (Rc::downgrade(&win), Rc::downgrade(&win), Rc::downgrade(&win), Rc::downgrade(&win), Rc::downgrade(&win));
        let editor = EditorView::new(
            services,
            EditorCallbacks {
                delete: Box::new(move |row| with(&w1, |w| w.delete(row))),
                toast: Box::new(move |msg| with(&w2, |w| w.toast(msg))),
                dirty_changed: Box::new(move |dirty| with(&w3, |w| w.set_editor_dirty(dirty))),
                saved: Box::new(move || with(&w4, |w| w.refresh_history())),
                is_hidden: Box::new(move |id| w5.upgrade().is_some_and(|w| w.pending.borrow().is_pending(id))),
            },
        );
        win.stack.add_titled_with_icon(&editor.root, Some("editor"), "Editor", "document-edit-symbolic");
        *win.history.borrow_mut() = Some(history);
        *win.editor.borrow_mut() = Some(editor);

        win.stack.set_visible_child_name(match cfg.last_tab {
            Tab::History => "history",
            Tab::Editor => "editor",
        });

        win.install_actions();
        let w = Rc::downgrade(&win);
        win.window.connect_close_request(move |_| {
            let Some(w) = w.upgrade() else { return gtk4::glib::Propagation::Proceed };
            let editor = w.editor.borrow().clone();
            if let Some(ed) = editor.filter(|e| e.has_unsaved() && !w.closing.get()) {
                w.stack.set_visible_child_name("editor");
                let weak = Rc::downgrade(&w);
                ed.confirm_discard(Box::new(move || {
                    with(&weak, |w| {
                        w.closing.set(true);
                        w.window.close();
                    })
                }));
                return gtk4::glib::Propagation::Stop;
            }
            w.on_close();
            gtk4::glib::Propagation::Proceed
        });
        win
    }

    fn install_actions(self: &Rc<Self>) {
        let settings = gtk4::gio::SimpleAction::new("settings", None);
        let w = Rc::downgrade(self);
        settings.connect_activate(move |_, _| with(&w, |w| super::settings::show(&w.window, w.services.clone())));
        self.window.add_action(&settings);
        if let Some(app) = self.window.application() {
            app.set_accels_for_action("win.settings", &["<Control>comma"]);
        }
    }

    pub fn refresh_history(&self) {
        if let Some(h) = self.history.borrow().as_ref() {
            h.reload();
        }
        if let Some(ed) = self.editor.borrow().as_ref() {
            ed.rebuild_tray();
        }
    }

    pub fn toast(&self, msg: &str) {
        self.toasts.add_toast(adw::Toast::new(msg));
    }

    fn open_editor(&self, id: i64) {
        self.stack.set_visible_child_name("editor");
        let editor = self.editor.borrow().clone();
        if let Some(ed) = editor {
            ed.open(id);
        }
    }

    /// Marca la pestaña Editor con "•" si hay cambios sin guardar.
    fn set_editor_dirty(&self, dirty: bool) {
        if let Some(ed) = self.editor.borrow().as_ref() {
            let page = self.stack.page(&ed.root);
            page.set_title(Some(if dirty { "Editor •" } else { "Editor" }));
            page.set_needs_attention(dirty);
        }
    }

    /// Pide confirmación y, si se acepta, borra (con deshacer durante unos segundos).
    pub fn delete(self: &Rc<Self>, row: CaptureRow) {
        let when = chrono::DateTime::from_timestamp_millis(row.created_at_ms)
            .unwrap_or_default()
            .with_timezone(&chrono::Local)
            .format("%d/%m/%Y %H:%M");
        let dialog = adw::AlertDialog::new(
            Some("¿Borrar esta captura?"),
            Some(&format!("Captura del {when}. Se borrarán la imagen, el original y sus anotaciones.")),
        );
        dialog.add_responses(&[("cancel", "Cancelar"), ("delete", "Borrar")]);
        dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
        dialog.set_default_response(Some("cancel"));
        dialog.set_close_response("cancel");
        let w = Rc::downgrade(self);
        let row = std::cell::RefCell::new(Some(row));
        dialog.connect_response(None, move |_, response| {
            if response == "delete" {
                if let Some(row) = row.borrow_mut().take() {
                    with(&w, |w| w.delete_confirmed(row));
                }
            }
        });
        dialog.present(Some(&self.window));
    }

    /// Borrado con deshacer: oculta la captura y la borra de verdad al expirar el aviso.
    fn delete_confirmed(self: &Rc<Self>, row: CaptureRow) {
        let id = row.id;
        let editor = self.editor.borrow().clone();
        if let Some(ed) = editor.filter(|e| e.shows(id)) {
            ed.clear();
            self.stack.set_visible_child_name("history");
        }
        self.pending.borrow_mut().schedule(row);
        if let Some(h) = self.history.borrow().as_ref() {
            h.hidden.borrow_mut().insert(id);
        }
        self.refresh_history(); // también rehace la bandeja, que ya no muestra esta captura

        let toast = adw::Toast::builder().title("Captura eliminada").button_label("Deshacer").timeout(5).build();
        let w = Rc::downgrade(self);
        toast.connect_button_clicked(move |_| {
            with(&w, |w| {
                w.pending.borrow_mut().undo(id);
                if let Some(h) = w.history.borrow().as_ref() {
                    h.hidden.borrow_mut().remove(&id);
                }
                w.refresh_history();
                if let Some(ed) = w.editor.borrow().as_ref() {
                    ed.rebuild_tray();
                }
            })
        });
        let w = Rc::downgrade(self);
        toast.connect_dismissed(move |_| with(&w, |w| w.commit_delete(id)));
        self.toasts.add_toast(toast);
    }

    fn commit_delete(&self, id: i64) {
        if !self.pending.borrow().is_pending(id) {
            return; // deshecho
        }
        let result = self.pending.borrow_mut().commit(&self.services.db, id);
        let editor = self.editor.borrow().clone();
        if let Some(ed) = editor.filter(|e| e.shows(id)) {
            ed.clear();
        }
        if let Some(h) = self.history.borrow().as_ref() {
            h.hidden.borrow_mut().remove(&id);
        }
        if let Err(e) = result {
            self.toast(&format!("No se pudo borrar: {e:#}"));
        }
        self.refresh_history();
    }

    fn on_close(&self) {
        if let Err(e) = self.pending.borrow_mut().commit_all(&self.services.db) {
            tracing::warn!("no se pudieron completar los borrados pendientes: {e:#}");
        }
        let mut cfg = Config::load();
        let (w, h) = self.window.default_size();
        cfg.window_width = w;
        cfg.window_height = h;
        cfg.last_tab = if self.stack.visible_child_name().as_deref() == Some("editor") { Tab::Editor } else { Tab::History };
        if let Err(e) = cfg.save() {
            tracing::warn!("no se pudo guardar la configuración: {e:#}");
        }
        CURRENT.with(|c| *c.borrow_mut() = None);
    }
}

fn with(weak: &std::rc::Weak<MainWindow>, f: impl FnOnce(&Rc<MainWindow>)) {
    if let Some(w) = weak.upgrade() {
        f(&w);
    }
}
