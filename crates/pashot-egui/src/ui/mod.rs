//! Interfaz de pashot en Windows/macOS: una ventana con pestañas Historial y Editor, y Ajustes.
//! La lógica (historial, edición, zoom, borrados con deshacer) es la de `pashot-core`.
mod editor;
mod history;
mod settings;

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use eframe::egui::{self, ViewportBuilder, ViewportId};
use pashot_core::db::CaptureRow;
use pashot_core::history_model::PendingDeletes;

use crate::app::Services;
use crate::platform::desktop::Desktop;

/// Lo que la interfaz necesita de la app.
pub struct Env<'a> {
    pub services: &'a Services,
    pub clipboard: &'a mut Option<arboard::Clipboard>,
    pub desktop: Option<&'a Desktop>,
}

impl Env<'_> {
    pub fn copy_image(&mut self, img: &image::RgbaImage) -> bool {
        if self.clipboard.is_none() {
            *self.clipboard = arboard::Clipboard::new().ok();
        }
        let Some(cb) = self.clipboard.as_mut() else { return false };
        let data = arboard::ImageData {
            width: img.width() as usize,
            height: img.height() as usize,
            bytes: std::borrow::Cow::Borrowed(img.as_raw()),
        };
        cb.set_image(data).is_ok()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    History,
    Editor,
}

/// Qué hacer tras resolver el aviso de cambios sin guardar.
#[derive(Clone, Copy)]
enum After {
    OpenCapture(i64),
    CloseWindow,
}

enum Modal {
    ConfirmDelete(CaptureRow),
    Unsaved(After),
}

struct Toast {
    text: String,
    undo: Option<i64>,
    since: Instant,
}

const TOAST_SECS: u64 = 5;

pub struct Interface {
    open: bool,
    focus: bool,
    tab: Tab,
    history: history::HistoryState,
    editor: editor::EditorState,
    settings: settings::SettingsState,
    /// Miniaturas cargadas (compartidas por el Historial y la bandeja del Editor).
    thumbs: HashMap<i64, Option<egui::TextureHandle>>,
    pending: PendingDeletes,
    hidden: HashSet<i64>,
    toasts: Vec<Toast>,
    modal: Option<Modal>,
}

impl Interface {
    pub fn new() -> Interface {
        Interface {
            open: false,
            focus: false,
            tab: Tab::History,
            history: history::HistoryState::default(),
            editor: editor::EditorState::default(),
            settings: settings::SettingsState::default(),
            thumbs: HashMap::new(),
            pending: PendingDeletes::new(),
            hidden: HashSet::new(),
            toasts: Vec::new(),
            modal: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Abre (o trae al frente) la ventana; con `Some(id)` abre esa captura en el Editor.
    pub fn open(&mut self, edit: Option<i64>, env: &mut Env) {
        self.open = true;
        self.focus = true;
        self.history.needs_reload = true;
        if let Some(id) = edit {
            self.request_open_capture(id, env);
        }
    }

    /// Recarga el Historial (p. ej. tras guardar una captura nueva).
    pub fn refresh(&mut self) {
        self.history.needs_reload = true;
        self.editor.recent_dirty = true;
    }

    fn close(&mut self, env: &mut Env) {
        if let Err(e) = self.pending.commit_all(&env.services.db) {
            tracing::warn!("no se pudieron completar los borrados pendientes: {e:#}");
        }
        self.hidden.clear();
        self.toasts.clear();
        self.open = false;
    }

    fn toast(&mut self, text: impl Into<String>) {
        self.toasts.push(Toast { text: text.into(), undo: None, since: Instant::now() });
    }

    /// Abre una captura en el Editor, preguntando antes si hay cambios sin guardar.
    fn request_open_capture(&mut self, id: i64, env: &mut Env) {
        self.tab = Tab::Editor;
        if self.editor.current_id() == Some(id) {
            return;
        }
        if self.editor.is_dirty() {
            self.modal = Some(Modal::Unsaved(After::OpenCapture(id)));
        } else {
            self.editor.load(id, env);
        }
    }

    fn request_delete(&mut self, row: CaptureRow) {
        self.modal = Some(Modal::ConfirmDelete(row));
    }

    fn delete_confirmed(&mut self, row: CaptureRow) {
        let id = row.id;
        if self.editor.shows(id) {
            self.editor.clear();
            self.tab = Tab::History;
        }
        self.pending.schedule(row);
        self.hidden.insert(id);
        self.history.needs_reload = true;
        self.editor.recent_dirty = true;
        self.toasts.push(Toast { text: "Captura eliminada".into(), undo: Some(id), since: Instant::now() });
    }

    fn commit_delete(&mut self, id: i64, env: &mut Env) {
        if !self.pending.is_pending(id) {
            return;
        }
        if let Err(e) = self.pending.commit(&env.services.db, id) {
            self.toast(format!("No se pudo borrar: {e:#}"));
        }
        self.hidden.remove(&id);
        self.thumbs.remove(&id);
        if self.editor.shows(id) {
            self.editor.clear();
        }
        self.history.needs_reload = true;
        self.editor.recent_dirty = true;
    }

    fn undo_delete(&mut self, id: i64) {
        self.pending.undo(id);
        self.hidden.remove(&id);
        self.history.needs_reload = true;
        self.editor.recent_dirty = true;
    }

    /// Miniatura de una captura (se carga la primera vez que se pide).
    fn thumb(&mut self, ctx: &egui::Context, row: &CaptureRow) -> Option<egui::TextureHandle> {
        self.thumbs
            .entry(row.id)
            .or_insert_with(|| {
                let path = row.thumb_path.as_ref().filter(|p| p.exists())?;
                let img = image::open(path).ok()?.to_rgba8();
                let color = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                Some(ctx.load_texture(format!("thumb-{}", row.id), color, egui::TextureOptions::LINEAR))
            })
            .clone()
    }

    /// Dibuja la ventana si está abierta.
    pub fn show(&mut self, ctx: &egui::Context, env: &mut Env) {
        if !self.open {
            return;
        }
        // Avisos caducados: el borrado se hace efectivo.
        let expired: Vec<Option<i64>> = self
            .toasts
            .iter()
            .filter(|t| t.since.elapsed() >= Duration::from_secs(TOAST_SECS))
            .map(|t| t.undo)
            .collect();
        self.toasts.retain(|t| t.since.elapsed() < Duration::from_secs(TOAST_SECS));
        for id in expired.into_iter().flatten() {
            self.commit_delete(id, env);
        }

        let builder = ViewportBuilder::default()
            .with_title(crate::APP_NAME)
            .with_app_id(crate::APP_ID)
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([720.0, 480.0])
            .with_maximized(true);
        let id = ViewportId::from_hash_of("pashot-window");
        ctx.show_viewport_immediate(id, builder, |ui, _| self.window_ui(ui, env));
    }

    fn window_ui(&mut self, ui: &mut egui::Ui, env: &mut Env) {
        let ctx = ui.ctx().clone();
        if std::mem::take(&mut self.focus) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.editor.is_dirty() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.tab = Tab::Editor;
                self.modal = Some(Modal::Unsaved(After::CloseWindow));
            } else {
                self.close(env);
                return;
            }
        }

        egui::Panel::top("pashot-top").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space(ui.available_width() / 2.0 - 110.0);
                ui.selectable_value(&mut self.tab, Tab::History, "Historial");
                let editor_label = if self.editor.is_dirty() { "Editor •" } else { "Editor" };
                ui.selectable_value(&mut self.tab, Tab::Editor, editor_label);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Ajustes").clicked() {
                        self.settings.open = true;
                    }
                });
            });
            ui.add_space(4.0);
        });

        egui::CentralPanel::default().show(ui, |ui| match self.tab {
            Tab::History => history::show(self, ui, env),
            Tab::Editor => editor::show(self, ui, env),
        });

        settings::show(self, &ctx, env);
        self.toasts_ui(&ctx);
        self.modal_ui(&ctx, env);
    }

    fn toasts_ui(&mut self, ctx: &egui::Context) {
        let mut undo = None;
        let mut y = -24.0;
        for (i, t) in self.toasts.iter().enumerate().rev() {
            egui::Area::new(egui::Id::unique(("pashot-toast", i)))
                .anchor(egui::Align2::CENTER_BOTTOM, [0.0, y])
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(&t.text);
                            if let Some(id) = t.undo {
                                if ui.button("Deshacer").clicked() {
                                    undo = Some(id);
                                }
                            }
                        });
                    });
                });
            y -= 48.0;
        }
        if let Some(id) = undo {
            self.toasts.retain(|t| t.undo != Some(id));
            self.undo_delete(id);
        }
        if !self.toasts.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn modal_ui(&mut self, ctx: &egui::Context, env: &mut Env) {
        let Some(modal) = self.modal.take() else { return };
        let mut keep = true;
        match modal {
            Modal::ConfirmDelete(row) => {
                let when = local(row.created_at_ms).format("%d/%m/%Y %H:%M").to_string();
                let mut decision = None;
                egui::Modal::new(egui::Id::unique("pashot-confirm-delete")).show(ctx, |ui| {
                    ui.heading("¿Borrar esta captura?");
                    ui.label(format!("Captura del {when}. Se borrarán la imagen, el original y sus anotaciones."));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Cancelar").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            decision = Some(false);
                        }
                        if ui.add(egui::Button::new(egui::RichText::new("Borrar").color(egui::Color32::WHITE)).fill(egui::Color32::from_rgb(192, 28, 40))).clicked() {
                            decision = Some(true);
                        }
                    });
                });
                match decision {
                    Some(true) => {
                        keep = false;
                        self.delete_confirmed(row);
                    }
                    Some(false) => keep = false,
                    None => self.modal = Some(Modal::ConfirmDelete(row)),
                }
            }
            Modal::Unsaved(after) => {
                let mut decision = None;
                egui::Modal::new(egui::Id::unique("pashot-unsaved")).show(ctx, |ui| {
                    ui.heading("¿Guardar los cambios?");
                    ui.label("Si no los guardas, se perderán.");
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Descartar").clicked() {
                            decision = Some("discard");
                        }
                        if ui.button("Cancelar").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            decision = Some("cancel");
                        }
                        if ui.add(egui::Button::new("Guardar").fill(egui::Color32::from_rgb(13, 148, 136))).clicked() {
                            decision = Some("save");
                        }
                    });
                });
                match decision {
                    Some("save") | Some("discard") => {
                        keep = false;
                        let ok = if decision == Some("save") { self.editor.save(env, &mut ToastSink(&mut self.toasts)) } else { self.editor.discard(env); true };
                        if ok {
                            match after {
                                After::OpenCapture(id) => self.editor.load(id, env),
                                After::CloseWindow => self.close(env),
                            }
                            self.history.needs_reload = true;
                        }
                    }
                    Some(_) => keep = false,
                    None => self.modal = Some(Modal::Unsaved(after)),
                }
            }
        }
        let _ = keep;
    }
}

/// Permite al Editor añadir avisos.
pub struct ToastSink<'a>(&'a mut Vec<Toast>);

impl ToastSink<'_> {
    pub fn push(&mut self, text: impl Into<String>) {
        self.0.push(Toast { text: text.into(), undo: None, since: Instant::now() });
    }
}

pub fn local(ms: i64) -> chrono::DateTime<chrono::Local> {
    chrono::DateTime::from_timestamp_millis(ms).unwrap_or_default().with_timezone(&chrono::Local)
}
