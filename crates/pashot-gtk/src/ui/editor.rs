//! Pestaña Editor: lienzo con las herramientas de anotación, guardar/copiar/borrar y bandeja de recientes.
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use gtk4 as gtk;
use gtk4::prelude::*;
use gtk4::{cairo, gdk, glib};
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::annotate::render;
use crate::annotate::tools::{Key, KeyResult, Tool, ToolState};
use crate::app::Services;
use crate::db::CaptureRow;
use crate::editor_model::{EditorSession, View, widget_to_image};
use crate::overlay::keys::map_key;
use crate::overlay::state::OverlayKey;
use crate::overlay::toolbar::{StyleChange, Toolbar, ToolbarAction, ToolbarMode};

/// Capturas que muestra la bandeja de recientes.
const TRAY_SIZE: usize = 30;

pub struct EditorCallbacks {
    pub delete: Box<dyn Fn(CaptureRow)>,
    pub toast: Box<dyn Fn(&str)>,
    pub dirty_changed: Box<dyn Fn(bool)>,
    pub saved: Box<dyn Fn()>,
    /// Capturas con borrado pendiente (no se muestran en la bandeja).
    pub is_hidden: Box<dyn Fn(i64) -> bool>,
}

pub struct EditorView {
    pub root: gtk::Stack,
    services: Rc<Services>,
    canvas: gtk::DrawingArea,
    footer: gtk::Label,
    zoom_label: gtk::Label,
    tray: gtk::Box,
    view: RefCell<View>,
    pointer_at: Cell<(f64, f64)>,
    toolbar: Toolbar,
    session: RefCell<Option<EditorSession>>,
    surface: RefCell<Option<cairo::ImageSurface>>,
    tools: RefCell<ToolState>,
    missing: RefCell<Option<CaptureRow>>,
    was_dirty: Cell<bool>,
    callbacks: EditorCallbacks,
}

const CSS: &str = ".capt-tray-current { outline: 2px solid @accent_color; outline-offset: -2px; border-radius: 6px; }";

impl EditorView {
    pub fn new(services: Rc<Services>, callbacks: EditorCallbacks) -> Rc<EditorView> {
        install_css();
        let root = gtk::Stack::new();

        let empty = adw::StatusPage::builder()
            .icon_name("document-edit-symbolic")
            .title("Elige una captura del Historial")
            .build();
        root.add_named(&empty, Some("empty"));

        let remove = gtk::Button::with_label("Quitar del historial");
        remove.add_css_class("pill");
        remove.add_css_class("destructive-action");
        remove.set_halign(gtk::Align::Center);
        let missing = adw::StatusPage::builder()
            .icon_name("image-missing-symbolic")
            .title("El archivo ya no existe")
            .description("La imagen se borró o se movió fuera de pashot.")
            .child(&remove)
            .build();
        root.add_named(&missing, Some("missing"));

        let edit = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let canvas = gtk::DrawingArea::new();
        canvas.set_hexpand(true);
        canvas.set_vexpand(true);
        canvas.set_focusable(true);
        canvas.set_cursor_from_name(Some("crosshair"));
        let footer = gtk::Label::new(None);
        footer.set_xalign(0.0);
        footer.set_hexpand(true);
        footer.add_css_class("dim-label");
        footer.add_css_class("caption");
        let zoom_label = gtk::Label::new(Some("100 %"));
        zoom_label.set_width_chars(6);
        zoom_label.add_css_class("caption");
        zoom_label.add_css_class("numeric");
        let footer_bar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        footer_bar.set_margin_start(12);
        footer_bar.set_margin_end(8);
        footer_bar.set_margin_top(2);
        footer_bar.set_margin_bottom(2);
        footer_bar.append(&footer);
        let zoom_button = |icon: &str, tip: &str| {
            let b = gtk::Button::from_icon_name(icon);
            b.add_css_class("flat");
            b.set_tooltip_text(Some(tip));
            b.set_focusable(false);
            b.update_property(&[gtk::accessible::Property::Label(tip)]);
            b
        };
        let zoom_out = zoom_button("zoom-out-symbolic", "Alejar (Ctrl+−, Ctrl+rueda)");
        let zoom_in = zoom_button("zoom-in-symbolic", "Acercar (Ctrl++, Ctrl+rueda)");
        let zoom_100 = gtk::Button::new();
        zoom_100.set_child(Some(&zoom_label));
        zoom_100.add_css_class("flat");
        zoom_100.set_focusable(false);
        zoom_100.set_tooltip_text(Some("Tamaño real (Ctrl+1)"));
        let zoom_fit = zoom_button("zoom-fit-best-symbolic", "Ajustar a la ventana (Ctrl+0)");
        for b in [&zoom_out, &zoom_100, &zoom_in, &zoom_fit] {
            footer_bar.append(b);
        }
        let tray = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        tray.set_margin_start(8);
        tray.set_margin_end(8);
        tray.set_margin_bottom(8);
        let tray_scroll = gtk::ScrolledWindow::builder()
            .vscrollbar_policy(gtk::PolicyType::Never)
            .hscrollbar_policy(gtk::PolicyType::Automatic)
            .child(&tray)
            .build();
        tray_scroll.set_min_content_height(76);

        let view = Rc::new_cyclic(|weak: &Weak<EditorView>| {
            let (w1, w2, w3) = (weak.clone(), weak.clone(), weak.clone());
            let toolbar = Toolbar::new(
                ToolbarMode::Editor,
                move |tool| with(&w1, |v| v.set_tool(tool)),
                move |action| with(&w2, |v| v.on_action(action)),
                move |change| with(&w3, |v| v.on_style(change)),
            );
            EditorView {
                root: root.clone(),
                services,
                canvas: canvas.clone(),
                footer: footer.clone(),
                zoom_label: zoom_label.clone(),
                tray: tray.clone(),
                view: RefCell::new(View { scale: 1.0, ox: 0.0, oy: 0.0, fitted: true }),
                pointer_at: Cell::new((0.0, 0.0)),
                toolbar,
                session: RefCell::new(None),
                surface: RefCell::new(None),
                tools: RefCell::new(ToolState::new(Tool::Select)),
                missing: RefCell::new(None),
                was_dirty: Cell::new(false),
                callbacks,
            }
        });

        edit.append(&view.toolbar.root);
        edit.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        edit.append(&canvas);
        edit.append(&footer_bar);
        edit.append(&tray_scroll);
        root.add_named(&edit, Some("edit"));
        root.set_visible_child_name("empty");

        let w = Rc::downgrade(&view);
        canvas.set_draw_func(move |_, cr, width, height| with(&w, |v| v.draw(cr, width as f64, height as f64)));
        view.attach_input(&edit);
        for (button, action) in [(&zoom_out, Zoom::Out), (&zoom_in, Zoom::In), (&zoom_100, Zoom::Actual), (&zoom_fit, Zoom::Fit)] {
            let w = Rc::downgrade(&view);
            button.connect_clicked(move |_| with(&w, |v| v.zoom(action, None)));
        }
        let w = Rc::downgrade(&view);
        remove.connect_clicked(move |_| {
            with(&w, |v| {
                let row = v.missing.borrow().clone();
                if let Some(row) = row {
                    (v.callbacks.delete)(row);
                }
            })
        });
        view.sync_toolbar();
        view
    }

    pub fn has_unsaved(&self) -> bool {
        self.session.borrow().as_ref().is_some_and(EditorSession::is_dirty)
    }

    /// Id de la captura abierta.
    pub fn current_id(&self) -> Option<i64> {
        self.session.borrow().as_ref().map(|s| s.row.id)
    }

    /// Abre una captura (preguntando antes si hay cambios sin guardar).
    pub fn open(self: &Rc<Self>, id: i64) {
        if self.current_id() == Some(id) {
            return;
        }
        let w = Rc::downgrade(self);
        self.confirm_discard(Box::new(move || with(&w, |v| v.load(id))));
    }

    fn load(self: &Rc<Self>, id: i64) {
        let row = match self.services.db.get(id) {
            Ok(r) => r,
            Err(e) => {
                (self.callbacks.toast)(&format!("No se encontró la captura: {e:#}"));
                return;
            }
        };
        match EditorSession::load(row.clone()) {
            Ok(session) => {
                *self.surface.borrow_mut() = render::surface_from_rgba(&session.original).ok();
                self.view.borrow_mut().fitted = true;
                *self.session.borrow_mut() = Some(session);
                let style = self.tools.borrow().style.clone();
                let mut tools = ToolState::new(Tool::Select);
                tools.style = style;
                *self.tools.borrow_mut() = tools;
                self.root.set_visible_child_name("edit");
                self.canvas.grab_focus();
            }
            Err(e) => {
                tracing::warn!("no se pudo abrir la captura {id}: {e:#}");
                *self.session.borrow_mut() = None;
                *self.missing.borrow_mut() = Some(row);
                self.root.set_visible_child_name("missing");
            }
        }
        self.update_footer();
        self.rebuild_tray();
        self.sync_toolbar();
        self.notify_dirty();
        self.canvas.queue_draw();
    }

    /// ¿Muestra el Editor esta captura (abierta o como "archivo inexistente")?
    pub fn shows(&self, id: i64) -> bool {
        self.current_id() == Some(id) || self.missing.borrow().as_ref().is_some_and(|r| r.id == id)
    }

    /// Cierra la captura abierta (p. ej. si se borró desde el Historial).
    pub fn clear(self: &Rc<Self>) {
        *self.session.borrow_mut() = None;
        *self.missing.borrow_mut() = None;
        *self.surface.borrow_mut() = None;
        self.root.set_visible_child_name("empty");
        self.notify_dirty();
        self.rebuild_tray();
    }

    /// Si hay cambios sin guardar, pregunta Guardar / Descartar / Cancelar y luego ejecuta `then`.
    pub fn confirm_discard(self: &Rc<Self>, then: Box<dyn FnOnce()>) {
        if !self.has_unsaved() {
            then();
            return;
        }
        let dialog = adw::AlertDialog::new(Some("¿Guardar los cambios?"), Some("Si no los guardas, se perderán."));
        dialog.add_responses(&[("discard", "Descartar"), ("cancel", "Cancelar"), ("save", "Guardar")]);
        dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
        dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("save"));
        dialog.set_close_response("cancel");
        let w = Rc::downgrade(self);
        let then = RefCell::new(Some(then));
        dialog.connect_response(None, move |_, response| {
            let Some(v) = w.upgrade() else { return };
            let proceed = match response {
                "save" => v.save(),
                "discard" => {
                    v.discard();
                    true
                }
                _ => false,
            };
            if proceed {
                if let Some(f) = then.borrow_mut().take() {
                    f();
                }
            }
        });
        dialog.present(Some(&self.root));
    }

    fn discard(&self) {
        let row = self.session.borrow().as_ref().map(|s| s.row.clone());
        if let Some(row) = row {
            if let Ok(fresh) = EditorSession::load(row) {
                *self.session.borrow_mut() = Some(fresh);
            }
        }
        self.notify_dirty();
        self.canvas.queue_draw();
    }

    /// Guarda; devuelve `true` si se guardó.
    pub fn save(self: &Rc<Self>) -> bool {
        let result = {
            let mut session = self.session.borrow_mut();
            let Some(s) = session.as_mut() else { return false };
            self.tools.borrow_mut().finish_text(&mut s.doc);
            s.save(&self.services.db, &self.services.thumbs, chrono::Local::now(), &render::CairoFlattener)
        };
        match result {
            Ok(()) => {
                (self.callbacks.toast)("Guardado");
                self.update_footer();
                self.notify_dirty();
                self.rebuild_tray();
                (self.callbacks.saved)();
                true
            }
            Err(e) => {
                (self.callbacks.toast)(&format!("No se pudo guardar: {e:#}"));
                false
            }
        }
    }

    fn copy(&self) {
        let image = {
            let mut session = self.session.borrow_mut();
            let Some(s) = session.as_mut() else { return };
            self.tools.borrow_mut().finish_text(&mut s.doc);
            s.current_image(&render::CairoFlattener)
        };
        match image {
            Ok(img) => {
                if let Some(display) = gdk::Display::default() {
                    let (w, h) = img.dimensions();
                    let bytes = glib::Bytes::from_owned(img.into_raw());
                    let tex = gdk::MemoryTexture::new(w as i32, h as i32, gdk::MemoryFormat::R8g8b8a8, &bytes, (w * 4) as usize);
                    display.clipboard().set_texture(&tex);
                    (self.callbacks.toast)("Imagen copiada");
                }
            }
            Err(e) => (self.callbacks.toast)(&format!("No se pudo copiar: {e:#}")),
        }
    }

    /// Pide borrar la captura abierta (la ventana confirma; si se acepta, el Editor se vacía).
    fn delete(self: &Rc<Self>) {
        let Some(row) = self.session.borrow().as_ref().map(|s| s.row.clone()) else { return };
        (self.callbacks.delete)(row);
    }

    fn on_action(self: &Rc<Self>, action: ToolbarAction) {
        match action {
            ToolbarAction::Undo => {
                self.tool_key(Key::Undo);
            }
            ToolbarAction::Redo => {
                self.tool_key(Key::Redo);
            }
            ToolbarAction::Copy => self.copy(),
            ToolbarAction::Save => {
                self.save();
            }
            ToolbarAction::Delete => self.delete(),
            ToolbarAction::Close => {}
        }
    }

    fn set_tool(&self, tool: Tool) {
        {
            let mut tools = self.tools.borrow_mut();
            if let Some(s) = self.session.borrow_mut().as_mut() {
                tools.finish_text(&mut s.doc);
            }
            tools.tool = tool;
        }
        self.after_change();
    }

    fn on_style(&self, change: StyleChange) {
        {
            let mut tools = self.tools.borrow_mut();
            let mut style = tools.style.clone();
            match change {
                StyleChange::Color(c) => style.color = c,
                StyleChange::Width(w) => style.width = w,
                StyleChange::FontSize(f) => style.font_size = f,
            }
            match self.session.borrow_mut().as_mut() {
                Some(s) => tools.set_style(&mut s.doc, style),
                None => tools.style = style,
            }
        }
        self.after_change();
    }

    fn tool_key(&self, k: Key) -> KeyResult {
        let result = match self.session.borrow_mut().as_mut() {
            Some(s) => self.tools.borrow_mut().key(&mut s.doc, k),
            None => KeyResult::NotHandled,
        };
        self.after_change();
        result
    }

    fn after_change(&self) {
        self.sync_toolbar();
        self.notify_dirty();
        self.canvas.queue_draw();
    }

    fn sync_toolbar(&self) {
        let t = self.tools.borrow();
        self.toolbar.sync(t.tool, t.style.color, t.style.width, t.style.font_size);
    }

    fn notify_dirty(&self) {
        let dirty = self.has_unsaved();
        if dirty != self.was_dirty.replace(dirty) {
            (self.callbacks.dirty_changed)(dirty);
        }
    }

    fn area(&self) -> (f64, f64) {
        (self.canvas.width() as f64, self.canvas.height() as f64)
    }

    fn image_size(&self) -> Option<(u32, u32)> {
        self.session.borrow().as_ref().map(|s| s.original.dimensions())
    }

    fn fit_now(&self) -> Option<(f64, f64, f64)> {
        let img = self.image_size()?;
        let mut view = self.view.borrow_mut();
        view.update(img, self.area());
        Some(view.transform())
    }

    /// Cambia el zoom; `anchor` = punto de la pantalla que se queda fijo (por defecto el centro).
    fn zoom(&self, action: Zoom, anchor: Option<(f64, f64)>) {
        let Some(img) = self.image_size() else { return };
        let area = self.area();
        let anchor = anchor.unwrap_or((area.0 / 2.0, area.1 / 2.0));
        {
            let mut view = self.view.borrow_mut();
            view.update(img, area);
            match action {
                Zoom::In => view.zoom_at(1.25, anchor, img, area),
                Zoom::Out => view.zoom_at(0.8, anchor, img, area),
                Zoom::By(f) => view.zoom_at(f, anchor, img, area),
                Zoom::Actual => view.set_scale(1.0, anchor, img, area),
                Zoom::Fit => *view = View::fitted(img, area),
            }
        }
        self.after_view();
    }

    fn pan(&self, dx: f64, dy: f64) {
        let Some(img) = self.image_size() else { return };
        self.view.borrow_mut().pan(dx, dy, img, self.area());
        self.after_view();
    }

    fn after_view(&self) {
        let scale = self.view.borrow().scale;
        self.zoom_label.set_text(&format!("{} %", (scale * 100.0).round() as i64));
        self.canvas.queue_draw();
    }

    fn draw(&self, cr: &cairo::Context, width: f64, height: f64) {
        let session = self.session.borrow();
        let (Some(s), Some(surface)) = (session.as_ref(), self.surface.borrow().clone()) else { return };
        let (k, ox, oy) = {
            let mut view = self.view.borrow_mut();
            view.update(s.original.dimensions(), (width, height));
            view.transform()
        };
        let label = format!("{} %", (k * 100.0).round() as i64);
        if self.zoom_label.text() != label {
            self.zoom_label.set_text(&label);
        }
        let _ = cr.save();
        cr.translate(ox, oy);
        cr.scale(k, k);
        let _ = cr.set_source_surface(&surface, 0.0, 0.0);
        cr.source().set_filter(cairo::Filter::Good);
        let _ = cr.paint();
        cr.rectangle(0.0, 0.0, s.original.width() as f64, s.original.height() as f64);
        cr.clip();
        render::paint(cr, &s.original, &s.doc);
        crate::overlay::view::draw_text_caret(cr, &s.doc, &self.tools.borrow());
        let _ = cr.restore();
    }

    fn pointer(&self, phase: u8, p: (f64, f64)) {
        let Some(f) = self.fit_now() else { return };
        let q = widget_to_image(p, f);
        if let Some(s) = self.session.borrow_mut().as_mut() {
            let mut t = self.tools.borrow_mut();
            match phase {
                0 => t.press(&mut s.doc, q),
                1 => t.motion(&mut s.doc, q),
                _ => t.release(&mut s.doc, q),
            }
        }
        self.after_change();
    }

    fn attach_input(self: &Rc<Self>, edit: &gtk::Box) {
        let drag = gtk::GestureDrag::new();
        drag.set_button(gdk::BUTTON_PRIMARY);
        let w = Rc::downgrade(self);
        drag.connect_drag_begin(move |_, x, y| {
            with(&w, |v| {
                v.canvas.grab_focus();
                v.pointer(0, (x, y));
            })
        });
        let w = Rc::downgrade(self);
        drag.connect_drag_update(move |g, dx, dy| {
            if let Some((sx, sy)) = g.start_point() {
                with(&w, |v| v.pointer(1, (sx + dx, sy + dy)));
            }
        });
        let w = Rc::downgrade(self);
        drag.connect_drag_end(move |g, dx, dy| {
            if let Some((sx, sy)) = g.start_point() {
                with(&w, |v| v.pointer(2, (sx + dx, sy + dy)));
            }
        });
        self.canvas.add_controller(drag);

        // Zoom con Ctrl+rueda (centrado en el puntero); rueda = desplazar, Mayús+rueda = a los lados.
        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        let w = Rc::downgrade(self);
        scroll.connect_scroll(move |c, dx, dy| {
            let Some(v) = w.upgrade() else { return glib::Propagation::Proceed };
            if v.session.borrow().is_none() {
                return glib::Propagation::Proceed;
            }
            let mods = c.current_event_state();
            let wheel = c.unit() == gdk::ScrollUnit::Wheel;
            if mods.contains(gdk::ModifierType::CONTROL_MASK) {
                let steps = if wheel { dy } else { dy / 10.0 };
                v.zoom(Zoom::By(1.15f64.powf(-steps)), Some(v.pointer_at.get()));
            } else {
                let k = if wheel { 60.0 } else { 1.0 };
                let (dx, dy) = if mods.contains(gdk::ModifierType::SHIFT_MASK) && dx == 0.0 { (dy, 0.0) } else { (dx, dy) };
                v.pan(-dx * k, -dy * k);
            }
            glib::Propagation::Stop
        });
        self.canvas.add_controller(scroll);

        let motion = gtk::EventControllerMotion::new();
        let w = Rc::downgrade(self);
        motion.connect_motion(move |_, x, y| with(&w, |v| v.pointer_at.set((x, y))));
        self.canvas.add_controller(motion);

        // Arrastrar con el botón central (rueda) mueve la imagen ampliada.
        let pan_drag = gtk::GestureDrag::new();
        pan_drag.set_button(gdk::BUTTON_MIDDLE);
        let last = Rc::new(Cell::new((0.0, 0.0)));
        let (w, l) = (Rc::downgrade(self), last.clone());
        pan_drag.connect_drag_begin(move |_, _, _| {
            l.set((0.0, 0.0));
            with(&w, |v| v.canvas.set_cursor_from_name(Some("grabbing")));
        });
        let (w, l) = (Rc::downgrade(self), last.clone());
        pan_drag.connect_drag_update(move |_, dx, dy| {
            let (lx, ly) = l.replace((dx, dy));
            with(&w, |v| v.pan(dx - lx, dy - ly));
        });
        let w = Rc::downgrade(self);
        pan_drag.connect_drag_end(move |_, _, _| with(&w, |v| v.canvas.set_cursor_from_name(Some("crosshair"))));
        self.canvas.add_controller(pan_drag);

        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let w = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, mods| {
            let Some(v) = w.upgrade() else { return glib::Propagation::Proceed };
            if v.session.borrow().is_none() {
                return glib::Propagation::Proceed;
            }
            if mods.contains(gdk::ModifierType::CONTROL_MASK) && v.tools.borrow().editing_text.is_none() {
                let zoom = match key {
                    gdk::Key::plus | gdk::Key::equal | gdk::Key::KP_Add => Some(Zoom::In),
                    gdk::Key::minus | gdk::Key::KP_Subtract => Some(Zoom::Out),
                    gdk::Key::_0 | gdk::Key::KP_0 => Some(Zoom::Fit),
                    gdk::Key::_1 | gdk::Key::KP_1 => Some(Zoom::Actual),
                    _ => None,
                };
                if let Some(z) = zoom {
                    v.zoom(z, None);
                    return glib::Propagation::Stop;
                }
            }
            // En el editor, Enter no termina nada: solo salto de línea al escribir texto.
            if matches!(key, gdk::Key::Return | gdk::Key::KP_Enter) && mods.is_empty() {
                if v.tools.borrow().editing_text.is_some() {
                    v.tool_key(Key::Enter);
                    return glib::Propagation::Stop;
                }
                return glib::Propagation::Proceed;
            }
            match map_key(key, mods) {
                // Supr sin dibujo seleccionado: borrar la captura (con confirmación).
                Some(OverlayKey::Tool(Key::Delete)) => {
                    if v.tool_key(Key::Delete) == KeyResult::NotHandled {
                        v.delete();
                    }
                }
                Some(OverlayKey::Tool(k)) => {
                    v.tool_key(k);
                }
                Some(OverlayKey::Copy) => v.copy(),
                Some(OverlayKey::SaveOnly) | Some(OverlayKey::SaveAs) => {
                    v.save();
                }
                Some(OverlayKey::Cancel) => {
                    v.tool_key(Key::Escape);
                }
                Some(OverlayKey::Nudge { .. }) | None => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        let im = gtk::IMMulticontext::new();
        im.set_client_widget(Some(&self.canvas));
        let w = Rc::downgrade(self);
        im.connect_commit(move |_, text| {
            with(&w, |v| {
                for c in text.chars().filter(|c| !c.is_control()) {
                    v.tool_key(Key::Char(c));
                }
            })
        });
        keys.set_im_context(Some(&im));
        edit.add_controller(keys);
        let focus = gtk::EventControllerFocus::new();
        let im2 = im.clone();
        focus.connect_enter(move |_| im2.focus_in());
        focus.connect_leave(move |_| im.focus_out());
        self.canvas.add_controller(focus);
    }

    fn update_footer(&self) {
        let session = self.session.borrow();
        let Some(s) = session.as_ref() else {
            self.footer.set_text("");
            return;
        };
        let r = &s.row;
        let mut text = format!(
            "{} · {} · {} × {}",
            local(r.created_at_ms).format("%d/%m/%Y %H:%M"),
            r.monitor.as_deref().unwrap_or("?"),
            r.width,
            r.height
        );
        if let Some(e) = r.edited_at_ms {
            text.push_str(&format!(" · editada {}", local(e).format("%d/%m %H:%M")));
        }
        self.footer.set_text(&text);
    }

    /// Bandeja de recientes (al estilo Snagit): clic = abrir esa captura.
    pub fn rebuild_tray(self: &Rc<Self>) {
        while let Some(child) = self.tray.first_child() {
            self.tray.remove(&child);
        }
        let current = self.current_id();
        let rows = self.services.db.recent(TRAY_SIZE + 8).unwrap_or_default();
        for row in rows.into_iter().filter(|r| !(self.callbacks.is_hidden)(r.id)).take(TRAY_SIZE) {
            let picture = gtk::Picture::new();
            picture.set_size_request(96, 60);
            picture.set_content_fit(gtk::ContentFit::Contain);
            picture.set_can_shrink(true);
            if let Some(tex) = row.thumb_path.as_ref().and_then(|p| gdk::Texture::from_filename(p).ok()) {
                picture.set_paintable(Some(&tex));
            }
            let b = gtk::Button::new();
            b.set_child(Some(&picture));
            b.add_css_class("flat");
            if current == Some(row.id) {
                b.add_css_class("capt-tray-current");
            }
            let tip = local(row.created_at_ms).format("%d/%m/%Y %H:%M").to_string();
            b.set_tooltip_text(Some(&tip));
            b.update_property(&[gtk::accessible::Property::Label(&format!("Abrir captura del {tip}"))]);
            let (w, id) = (Rc::downgrade(self), row.id);
            b.connect_clicked(move |_| with(&w, |v| v.open(id)));
            self.tray.append(&b);
        }
    }
}

#[derive(Clone, Copy)]
enum Zoom {
    In,
    Out,
    By(f64),
    Actual,
    Fit,
}

fn install_css() {
    thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
    if DONE.with(|d| d.replace(true)) {
        return;
    }
    let provider = gtk::CssProvider::new();
    provider.load_from_string(CSS);
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&display, &provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }
}

fn local(ms: i64) -> chrono::DateTime<chrono::Local> {
    chrono::DateTime::from_timestamp_millis(ms).unwrap_or_default().with_timezone(&chrono::Local)
}

fn with(weak: &Weak<EditorView>, f: impl FnOnce(&Rc<EditorView>)) {
    if let Some(v) = weak.upgrade() {
        f(&v);
    }
}
