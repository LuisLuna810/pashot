//! Sesión de captura: una ventana a pantalla completa por monitor que comparten un `OverlayState`.
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Instant;

use gtk4 as gtk;
use gtk4::prelude::*;
use gtk4::{gdk, gio, glib};
use libadwaita as adw;

use super::keys::map_key;
use super::state::{FinishAction, OverlayKey, OverlayState, Outcome};
use super::toolbar::{StyleChange, Toolbar, ToolbarAction, ToolbarMode};
use super::view::{self, Frame};
use crate::annotate::render;
use crate::annotate::tools::{Key, Tool};
use crate::app::Services;
use crate::capture::slice::MonitorShot;
use crate::geometry::{Rect, place_toolbar};

/// Margen de la barra respecto a la selección y al borde del monitor.
const MARGIN: f64 = 8.0;

pub struct Session {
    windows: RefCell<Vec<gtk::ApplicationWindow>>,
    areas: RefCell<Vec<gtk::DrawingArea>>,
    toolbars: RefCell<Vec<Toolbar>>,
    state: RefCell<OverlayState>,
    shots: Vec<MonitorShot>,
    surfaces: Vec<gtk4::cairo::ImageSurface>,
    scales: Vec<f64>,
    pointer_monitor: Cell<usize>,
    toolbar_offset: Cell<(f64, f64)>,
    toolbar_drag_origin: Cell<(f64, f64)>,
    services: Rc<Services>,
    on_closed: RefCell<Option<Box<dyn FnOnce()>>>,
    closed: Cell<bool>,
}

impl Session {
    /// Abre la superposición en todos los monitores. `on_closed` se llama una vez al terminar.
    pub fn open(
        app: &adw::Application,
        shots: Vec<MonitorShot>,
        monitors: Vec<gdk::Monitor>,
        services: Rc<Services>,
        started: Instant,
        on_closed: impl FnOnce() + 'static,
    ) -> anyhow::Result<Rc<Session>> {

        let scales: Vec<f64> = shots.iter().map(|s| s.image.width() as f64 / s.logical.w.max(1.0)).collect();
        let surfaces = shots.iter().map(|s| render::surface_from_rgba(&s.image)).collect::<anyhow::Result<Vec<_>>>()?;
        let mut state = OverlayState::new(shots.iter().map(|s| s.logical).collect());
        state.scales = scales.clone();

        let session = Rc::new(Session {
            windows: RefCell::new(Vec::new()),
            areas: RefCell::new(Vec::new()),
            toolbars: RefCell::new(Vec::new()),
            state: RefCell::new(state),
            shots,
            surfaces,
            scales,
            pointer_monitor: Cell::new(0),
            toolbar_offset: Cell::new((0.0, 0.0)),
            toolbar_drag_origin: Cell::new((0.0, 0.0)),
            services,
            on_closed: RefCell::new(Some(Box::new(on_closed))),
            closed: Cell::new(false),
        });

        for (mon, monitor) in monitors.iter().enumerate() {
            session.build_window(app, mon, monitor, started);
        }
        session.sync_toolbars();
        Ok(session)
    }

    fn build_window(self: &Rc<Self>, app: &adw::Application, mon: usize, monitor: &gdk::Monitor, started: Instant) {
        let window = gtk::ApplicationWindow::builder()
            .application(app)
            .decorated(false)
            .title(crate::APP_NAME)
            .build();
        window.add_css_class("capt-overlay");

        let area = gtk::DrawingArea::new();
        area.set_hexpand(true);
        area.set_vexpand(true);
        area.set_cursor_from_name(Some("crosshair"));
        let weak = Rc::downgrade(self);
        area.set_draw_func(move |_, cr, w, h| {
            if let Some(s) = weak.upgrade() {
                s.draw(cr, mon, w as f64, h as f64);
            }
        });

        // Puntero: arrastre con el botón principal.
        let drag = gtk::GestureDrag::new();
        drag.set_button(gdk::BUTTON_PRIMARY);
        let w = Rc::downgrade(self);
        drag.connect_drag_begin(move |_, x, y| with(&w, |s| s.on_pointer(mon, Pointer::Press, (x, y))));
        let w = Rc::downgrade(self);
        drag.connect_drag_update(move |g, dx, dy| {
            if let Some((sx, sy)) = g.start_point() {
                with(&w, |s| s.on_pointer(mon, Pointer::Motion, (sx + dx, sy + dy)));
            }
        });
        let w = Rc::downgrade(self);
        drag.connect_drag_end(move |g, dx, dy| {
            if let Some((sx, sy)) = g.start_point() {
                with(&w, |s| s.on_pointer(mon, Pointer::Release, (sx + dx, sy + dy)));
            }
        });
        area.add_controller(drag);

        let motion = gtk::EventControllerMotion::new();
        let w = Rc::downgrade(self);
        motion.connect_enter(move |_, x, y| with(&w, |s| s.on_hover(mon, (x, y))));
        let w = Rc::downgrade(self);
        motion.connect_motion(move |_, x, y| with(&w, |s| s.on_hover(mon, (x, y))));
        area.add_controller(motion);

        // Teclado: en fase de captura para adelantarse a los botones.
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let w = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, mods| {
            match map_key(key, mods) {
                Some(k) => {
                    with(&w, |s| s.on_key(k));
                    glib::Propagation::Stop
                }
                None => glib::Propagation::Proceed,
            }
        });
        // Método de entrada: compone tildes y teclas muertas (´ + a = á). Lo que confirma llega
        // por `commit`; las teclas que no consume (Esc, Enter, Ctrl+…) siguen por `key-pressed`.
        let im = gtk::IMMulticontext::new();
        im.set_client_widget(Some(&area));
        let w = Rc::downgrade(self);
        im.connect_commit(move |_, text| {
            with(&w, |s| {
                for c in text.chars().filter(|c| !c.is_control()) {
                    s.on_key(OverlayKey::Tool(Key::Char(c)));
                }
            })
        });
        keys.set_im_context(Some(&im));
        window.add_controller(keys);
        window.connect_is_active_notify(move |win| {
            if win.is_active() { im.focus_in() } else { im.focus_out() }
        });

        let toolbar = self.build_toolbar();
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&area));
        overlay.add_overlay(&toolbar.root);
        self.attach_toolbar_drag(&overlay, &toolbar.handle);
        toolbar.root.set_visible(false);
        window.set_child(Some(&overlay));

        let w = Rc::downgrade(self);
        window.connect_close_request(move |_| {
            with(&w, |s| s.close());
            glib::Propagation::Proceed
        });
        if mon == 0 {
            window.connect_map(move |_| {
                tracing::info!("overlay visible in {} ms", started.elapsed().as_millis());
            });
        }

        window.fullscreen_on_monitor(monitor);
        window.present();

        self.windows.borrow_mut().push(window);
        self.areas.borrow_mut().push(area);
        self.toolbars.borrow_mut().push(toolbar);
    }

    fn build_toolbar(self: &Rc<Self>) -> Toolbar {
        let (w1, w2, w3) = (Rc::downgrade(self), Rc::downgrade(self), Rc::downgrade(self));
        let toolbar = Toolbar::new(
            ToolbarMode::Overlay,
            move |tool| {
                with(&w1, |s| {
                    {
                        let mut guard = s.state.borrow_mut();
                        let st = &mut *guard;
                        st.tools.finish_text(&mut st.doc);
                        st.tools.tool = tool;
                    }
                    s.refresh();
                })
            },
            move |action| with(&w2, |s| s.on_toolbar_action(action)),
            move |change| with(&w3, |s| s.on_style(change)),
        );
        toolbar
    }

    /// Arrastre de la barra por su asa. El gesto va en el `Overlay` (que no se mueve) y no en el
    /// asa: si estuviera en el asa, sus coordenadas cambiarían al moverla y la barra temblaría.
    fn attach_toolbar_drag(self: &Rc<Self>, overlay: &gtk::Overlay, handle: &gtk::Image) {
        let drag = gtk::GestureDrag::new();
        drag.set_button(gdk::BUTTON_PRIMARY);
        let active = Rc::new(Cell::new(false));
        let (w, ov, h, act) = (Rc::downgrade(self), overlay.clone(), handle.clone(), active.clone());
        drag.connect_drag_begin(move |g, x, y| {
            let on_handle = h.is_visible()
                && h.compute_bounds(&ov).is_some_and(|b| b.contains_point(&gtk4::graphene::Point::new(x as f32, y as f32)));
            act.set(on_handle);
            if !on_handle {
                g.set_state(gtk::EventSequenceState::Denied);
                return;
            }
            g.set_state(gtk::EventSequenceState::Claimed);
            with(&w, |s| s.toolbar_drag_origin.set(s.toolbar_offset.get()));
        });
        let (w, act) = (Rc::downgrade(self), active.clone());
        drag.connect_drag_update(move |_, dx, dy| {
            if act.get() {
                with(&w, |s| {
                    let (ox, oy) = s.toolbar_drag_origin.get();
                    s.toolbar_offset.set((ox + dx, oy + dy));
                    s.place_toolbars();
                })
            }
        });
        drag.connect_drag_end(move |_, _, _| active.set(false));
        overlay.add_controller(drag);
    }

    fn draw(&self, cr: &gtk4::cairo::Context, mon: usize, w: f64, h: f64) {
        let st = self.state.borrow();
        let frame = Frame { surface: &self.surfaces[mon], k: self.scales[mon], state: &st, mon, image: &self.shots[mon].image };
        view::draw(cr, &frame, w, h);
    }

    fn on_pointer(&self, mon: usize, ev: Pointer, p: (f64, f64)) {
        self.pointer_monitor.set(mon);
        {
            let mut st = self.state.borrow_mut();
            match ev {
                Pointer::Press => st.pointer_press(mon, p),
                Pointer::Motion => st.pointer_motion(mon, p),
                Pointer::Release => st.pointer_release(mon, p),
            }
            if st.is_selecting() {
                self.toolbar_offset.set((0.0, 0.0));
            }
        }
        self.refresh();
    }

    fn on_hover(&self, mon: usize, p: (f64, f64)) {
        self.pointer_monitor.set(mon);
        let st = self.state.borrow();
        let name = if st.active != Some(mon) || st.selection.is_none() {
            "crosshair"
        } else {
            let e = st.edges_at(p);
            match (e.left, e.right, e.top, e.bottom) {
                (true, _, true, _) | (_, true, _, true) => "nwse-resize",
                (true, _, _, true) | (_, true, true, _) => "nesw-resize",
                (true, _, _, _) | (_, true, _, _) => "ew-resize",
                (_, _, true, _) | (_, _, _, true) => "ns-resize",
                _ if st.selection.is_some_and(|s| s.contains(p)) => match st.tools.tool {
                    Tool::Select => "move",
                    Tool::Text => "text",
                    _ => "crosshair",
                },
                _ => "crosshair",
            }
        };
        if let Some(area) = self.areas.borrow().get(mon) {
            area.set_cursor_from_name(Some(name));
        }
    }

    fn on_key(self: &Rc<Self>, k: OverlayKey) {
        let outcome = self.state.borrow_mut().key(k, self.pointer_monitor.get());
        match outcome {
            Outcome::Continue => self.refresh(),
            Outcome::Abort => self.close(),
            Outcome::Finish(action) => self.finish(action),
        }
    }

    fn on_toolbar_action(self: &Rc<Self>, action: ToolbarAction) {
        match action {
            ToolbarAction::Undo => self.on_key(OverlayKey::Tool(Key::Undo)),
            ToolbarAction::Redo => self.on_key(OverlayKey::Tool(Key::Redo)),
            ToolbarAction::Copy => self.finish(FinishAction::CopyAndSave),
            ToolbarAction::Save => self.finish(FinishAction::SaveOnly),
            ToolbarAction::Close | ToolbarAction::Delete => self.close(),
        }
    }

    fn on_style(&self, change: StyleChange) {
        {
            let mut st = self.state.borrow_mut();
            let st = &mut *st;
            let mut style = st.tools.style.clone();
            match change {
                StyleChange::Color(c) => style.color = c,
                StyleChange::Width(w) => style.width = w,
                StyleChange::FontSize(f) => style.font_size = f,
            }
            st.tools.set_style(&mut st.doc, style);
        }
        self.refresh();
    }

    /// Redibuja todo y recoloca/sincroniza la barra.
    fn refresh(&self) {
        for a in self.areas.borrow().iter() {
            a.queue_draw();
        }
        self.sync_toolbars();
        self.place_toolbars();
    }

    fn sync_toolbars(&self) {
        let st = self.state.borrow();
        let style = &st.tools.style;
        for t in self.toolbars.borrow().iter() {
            t.sync(st.tools.tool, style.color, style.width, style.font_size);
        }
    }

    fn place_toolbars(&self) {
        let st = self.state.borrow();
        for (mon, t) in self.toolbars.borrow().iter().enumerate() {
            let show = st.active == Some(mon) && st.selection.is_some() && !st.is_selecting();
            t.root.set_visible(show);
            if !show {
                continue;
            }
            let sel = st.selection.unwrap_or_default();
            let m = self.shots[mon].logical;
            let bounds = Rect { x: 0.0, y: 0.0, w: m.w, h: m.h };
            let (bar_h, bar_v) = t.sizes();
            let p = place_toolbar(sel, bar_h, bar_v, bounds, MARGIN);
            t.set_orientation(p.orientation);
            let (ox, oy) = self.toolbar_offset.get();
            let r = Rect { x: p.rect.x + ox, y: p.rect.y + oy, ..p.rect }.clamp_to(bounds.inset(MARGIN));
            t.root.set_margin_start(r.x.round() as i32);
            t.root.set_margin_top(r.y.round() as i32);
        }
    }

    /// Aplica una escena de demostración (selección, herramienta y anotaciones de ejemplo).
    pub fn apply_demo_scene(&self, scene: &crate::demo::Scene) {
        {
            let mut st = self.state.borrow_mut();
            if scene.monitor >= st.monitors.len() {
                return;
            }
            st.active = Some(scene.monitor);
            st.selection = Some(scene.selection);
            st.doc.items = scene.items.clone();
            if let Some(tool) = scene.tool.and_then(crate::annotate::tools::Tool::from_key) {
                st.tools.tool = tool;
            }
        }
        self.pointer_monitor.set(scene.monitor);
        self.refresh();
    }

    /// Recorta la selección, guarda en el historial y realiza la acción final.
    fn finish(self: &Rc<Self>, action: FinishAction) {
        let (mon, original, doc) = {
            let mut st = self.state.borrow_mut();
            {
                let st = &mut *st;
                st.tools.finish_text(&mut st.doc);
            }
            if st.selection.is_none() {
                let pm = self.pointer_monitor.get();
                st.key(OverlayKey::Copy, pm);
            }
            let Some(mon) = st.active else { return };
            let img = &self.shots[mon].image;
            let Some((mon, (x, y, w, h), items)) = st.export(img.width(), img.height()) else { return };
            let original = image::imageops::crop_imm(&self.shots[mon].image, x, y, w, h).to_image();
            let mut doc = crate::annotate::model::Document::default();
            doc.items = items;
            (mon, original, doc)
        };

        match action {
            FinishAction::SaveAs => self.save_as(mon, original, doc),
            FinishAction::CopyAndSave | FinishAction::SaveOnly => match self.save(mon, &original, &doc) {
                Ok(saved) => {
                    if action == FinishAction::CopyAndSave {
                        copy_to_clipboard(&saved.image);
                    }
                    self.close();
                }
                Err(e) => self.show_error(&format!("No se pudo guardar la captura: {e:#}")),
            },
        }
    }

    fn save(&self, mon: usize, original: &image::RgbaImage, doc: &crate::annotate::model::Document) -> anyhow::Result<crate::save::SavedCapture> {
        let s = &self.services;
        let saved = crate::save::save_capture(&s.db, &s.root, &s.thumbs, original, doc, &self.shots[mon].connector, chrono::Local::now(), &crate::annotate::render::CairoFlattener)?;
        tracing::info!("captura {} guardada en {}", saved.id, saved.final_png.display());
        self.after_saved(saved.id);
        Ok(saved)
    }

    /// Tras guardar: refresca la interfaz si está abierta y, si así está configurado, abre la
    /// captura en el Editor (en la siguiente vuelta del bucle, cuando la superposición ya se cerró).
    fn after_saved(&self, id: i64) {
        let app = self.windows.borrow().first().and_then(|w| w.application());
        let open_editor = crate::config::Config::load().open_editor_after_capture;
        glib::idle_add_local_once(move || {
            crate::ui::window::refresh_if_open();
            if open_editor {
                if let Some(app) = app {
                    app.activate_action("edit", Some(&id.to_variant()));
                }
            }
        });
    }

    fn save_as(self: &Rc<Self>, mon: usize, original: image::RgbaImage, doc: crate::annotate::model::Document) {
        let name = format!("captura-{}.png", chrono::Local::now().format("%Y-%m-%d_%H-%M-%S"));
        let dialog = gtk::FileDialog::builder().title("Guardar captura como").initial_name(name).modal(true).build();
        let parent = self.windows.borrow().get(mon).cloned();
        let weak = Rc::downgrade(self);
        dialog.save(parent.as_ref(), gio::Cancellable::NONE, move |res| {
            let Some(s) = weak.upgrade() else { return };
            let Ok(file) = res else { return }; // Cancelado: se vuelve a la superposición.
            let Some(path) = file.path() else {
                s.show_error("Solo se puede guardar en archivos locales.");
                return;
            };
            match s.save(mon, &original, &doc).and_then(|saved| {
                std::fs::copy(&saved.final_png, &path)?;
                Ok(())
            }) {
                Ok(()) => s.close(),
                Err(e) => s.show_error(&format!("No se pudo guardar la captura: {e:#}")),
            }
        });
    }

    fn show_error(&self, msg: &str) {
        tracing::error!("{msg}");
        let parent = self.windows.borrow().get(self.pointer_monitor.get()).cloned();
        let dialog = gtk::AlertDialog::builder().message(crate::APP_NAME).detail(msg).modal(true).build();
        dialog.show(parent.as_ref());
    }

    /// Cierra todas las ventanas de la sesión (una sola vez).
    pub fn close(&self) {
        if self.closed.replace(true) {
            return;
        }
        let windows: Vec<_> = self.windows.borrow_mut().drain(..).collect();
        for w in windows {
            w.destroy();
        }
        self.areas.borrow_mut().clear();
        self.toolbars.borrow_mut().clear();
        if let Some(cb) = self.on_closed.borrow_mut().take() {
            cb();
        }
    }
}

#[derive(Clone, Copy)]
enum Pointer {
    Press,
    Motion,
    Release,
}

fn with(weak: &Weak<Session>, f: impl FnOnce(&Rc<Session>)) {
    if let Some(s) = weak.upgrade() {
        f(&s);
    }
}

/// Copia la imagen al portapapeles. El proceso residente mantiene el contenido tras cerrar.
fn copy_to_clipboard(img: &image::RgbaImage) {
    let Some(display) = gdk::Display::default() else { return };
    let (w, h) = img.dimensions();
    let bytes = glib::Bytes::from_owned(img.as_raw().clone());
    let texture = gdk::MemoryTexture::new(w as i32, h as i32, gdk::MemoryFormat::R8g8b8a8, &bytes, (w * 4) as usize);
    display.clipboard().set_texture(&texture);
}
