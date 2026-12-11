//! Pestaña Editor: lienzo con zoom, herramientas de anotación, guardar/copiar/borrar y bandeja
//! de recientes. Usa `EditorSession` y `View` de `pashot-core`, igual que Linux.
use eframe::egui::{self, Pos2, Vec2};
use pashot_core::annotate::tools::{Key, KeyResult, Tool, ToolState};
use pashot_core::db::CaptureRow;
use pashot_core::editor_model::{EditorSession, View, widget_to_image};
use pashot_core::overlay::state::OverlayKey;

use super::{Env, Interface, ToastSink, local};
use crate::overlay::paint;
use crate::overlay::toolbar::{self, ToolbarEvent, ToolbarKind};
use crate::render::SkiaFlattener;

const TRAY: usize = 30;

pub struct EditorState {
    session: Option<EditorSession>,
    missing: Option<CaptureRow>,
    tools: ToolState,
    view: View,
    texture: Option<egui::TextureHandle>,
    recent: Vec<CaptureRow>,
    pub recent_dirty: bool,
    dragging: bool,
    panning: Option<Pos2>,
}

impl Default for EditorState {
    fn default() -> Self {
        EditorState {
            session: None,
            missing: None,
            tools: ToolState::new(Tool::Select),
            view: View { scale: 1.0, ox: 0.0, oy: 0.0, fitted: true },
            texture: None,
            recent: Vec::new(),
            recent_dirty: true,
            dragging: false,
            panning: None,
        }
    }
}

impl EditorState {
    pub fn current_id(&self) -> Option<i64> {
        self.session.as_ref().map(|s| s.row.id)
    }

    pub fn shows(&self, id: i64) -> bool {
        self.current_id() == Some(id) || self.missing.as_ref().is_some_and(|r| r.id == id)
    }

    pub fn is_dirty(&self) -> bool {
        self.session.as_ref().is_some_and(EditorSession::is_dirty)
    }

    pub fn load(&mut self, id: i64, env: &Env) {
        self.clear();
        let Ok(row) = env.services.db.get(id) else { return };
        match EditorSession::load(row.clone()) {
            Ok(s) => self.session = Some(s),
            Err(e) => {
                tracing::warn!("no se pudo abrir la captura {id}: {e:#}");
                self.missing = Some(row);
            }
        }
        let style = self.tools.style.clone();
        self.tools = ToolState::new(Tool::Select);
        self.tools.style = style;
        self.view.fitted = true;
    }

    pub fn clear(&mut self) {
        self.session = None;
        self.missing = None;
        self.texture = None;
        self.dragging = false;
    }

    pub fn discard(&mut self, env: &Env) {
        if let Some(id) = self.current_id() {
            self.load(id, env);
        }
    }

    /// Guarda; `true` si se guardó.
    pub fn save(&mut self, env: &Env, toasts: &mut ToastSink) -> bool {
        let Some(s) = self.session.as_mut() else { return false };
        self.tools.finish_text(&mut s.doc);
        match s.save(&env.services.db, &env.services.thumbs, chrono::Local::now(), &SkiaFlattener) {
            Ok(()) => {
                toasts.push("Guardado");
                self.recent_dirty = true;
                true
            }
            Err(e) => {
                toasts.push(format!("No se pudo guardar: {e:#}"));
                false
            }
        }
    }
}

pub fn show(iface: &mut Interface, ui: &mut egui::Ui, env: &mut Env) {
    if iface.editor.recent_dirty {
        iface.editor.recent_dirty = false;
        iface.editor.recent = env.services.db.recent(TRAY + 8).unwrap_or_default().into_iter().filter(|r| !iface.hidden.contains(&r.id)).take(TRAY).collect();
    }
    if let Some(row) = iface.editor.missing.clone() {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() / 3.0);
            ui.heading("El archivo ya no existe");
            ui.label("La imagen se borró o se movió fuera de pashot.");
            if ui.button("Quitar del historial").clicked() {
                iface.request_delete(row);
            }
        });
        return;
    }
    if iface.editor.session.is_none() {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() / 3.0);
            ui.heading("Elige una captura del Historial");
        });
        tray(iface, ui, env);
        return;
    }

    // Barra de herramientas.
    let events = {
        let t = &iface.editor.tools;
        toolbar::show_kind(ui, t.tool, &t.style.clone(), ToolbarKind::Editor)
    };
    ui.separator();
    for ev in events {
        on_toolbar(iface, ev, env);
    }
    if iface.editor.session.is_none() {
        return;
    }

    // Lienzo.
    let footer_h = 26.0 + 84.0;
    let size = Vec2::new(ui.available_width(), (ui.available_height() - footer_h).max(100.0));
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    let ctx = ui.ctx().clone();
    let ed = &mut iface.editor;
    let s = ed.session.as_ref().expect("sesión");
    let img = (s.original.width(), s.original.height());
    let area = (rect.width() as f64, rect.height() as f64);
    ed.view.update(img, area);
    let tex = ed
        .texture
        .get_or_insert_with(|| {
            let color = egui::ColorImage::from_rgba_unmultiplied([img.0 as usize, img.1 as usize], s.original.as_raw());
            ctx.load_texture("pashot-editor-image", color, egui::TextureOptions::LINEAR)
        })
        .clone();

    // Zoom y desplazamiento.
    if resp.hovered() {
        let (zoom, scroll, pointer, shift) = ctx.input(|i| (i.zoom_delta(), i.smooth_scroll_delta, i.pointer.hover_pos(), i.modifiers.shift));
        let anchor = pointer.map(|p| ((p.x - rect.min.x) as f64, (p.y - rect.min.y) as f64)).unwrap_or((area.0 / 2.0, area.1 / 2.0));
        if zoom != 1.0 {
            ed.view.zoom_at(zoom as f64, anchor, img, area);
        } else if scroll != Vec2::ZERO {
            let (dx, dy) = if shift && scroll.x == 0.0 { (scroll.y, 0.0) } else { (scroll.x, scroll.y) };
            ed.view.pan(dx as f64, dy as f64, img, area);
        }
    }
    if resp.drag_started_by(egui::PointerButton::Middle) {
        ed.panning = resp.interact_pointer_pos();
    }
    if let (Some(last), Some(p)) = (ed.panning, resp.interact_pointer_pos()) {
        if resp.dragged_by(egui::PointerButton::Middle) {
            ed.view.pan((p.x - last.x) as f64, (p.y - last.y) as f64, img, area);
            ed.panning = Some(p);
        }
    }
    if resp.drag_stopped_by(egui::PointerButton::Middle) {
        ed.panning = None;
    }

    let (k, ox, oy) = ed.view.transform();
    let to_img = |p: Pos2| widget_to_image(((p.x - rect.min.x) as f64, (p.y - rect.min.y) as f64), (k, ox, oy));

    // Herramientas con el botón principal.
    let s = ed.session.as_mut().expect("sesión");
    if resp.drag_started_by(egui::PointerButton::Primary) {
        if let Some(p) = resp.interact_pointer_pos() {
            ed.tools.press(&mut s.doc, to_img(p));
            ed.dragging = true;
        }
    } else if resp.clicked_by(egui::PointerButton::Primary) {
        if let Some(p) = resp.interact_pointer_pos() {
            ed.tools.press(&mut s.doc, to_img(p));
            ed.tools.release(&mut s.doc, to_img(p));
        }
    }
    if ed.dragging {
        if let Some(p) = resp.interact_pointer_pos() {
            ed.tools.motion(&mut s.doc, to_img(p));
        }
        if resp.drag_stopped_by(egui::PointerButton::Primary) {
            if let Some(p) = resp.interact_pointer_pos().or(ctx.input(|i| i.pointer.hover_pos())) {
                ed.tools.release(&mut s.doc, to_img(p));
            }
            ed.dragging = false;
        }
    }

    // Pintado.
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, ui.visuals().extreme_bg_color);
    let origin = rect.min + Vec2::new(ox as f32, oy as f32);
    let img_rect = egui::Rect::from_min_size(origin, Vec2::new(img.0 as f32 * k as f32, img.1 as f32 * k as f32));
    painter.image(tex.id(), img_rect, egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), egui::Color32::WHITE);
    let clipped = painter.with_clip_rect(img_rect.intersect(rect));
    paint::annotations(&clipped, paint::ToScreen { origin, k: (1.0 / k) as f32 }, &s.original, &s.doc, &ed.tools);

    // Teclado (cuando ningún campo de texto tiene el foco y no hay diálogos).
    if iface.modal.is_none() && !iface.settings.open && !ctx.egui_wants_keyboard_input() {
        let events = ctx.input(|i| i.events.clone());
        for ev in &events {
            if let egui::Event::Key { key, pressed: true, modifiers, .. } = ev {
                if modifiers.command && !iface.editor.tools.editing_text.is_some() {
                    let zoom = match key {
                        egui::Key::Plus | egui::Key::Equals => Some(1.25),
                        egui::Key::Minus => Some(0.8),
                        _ => None,
                    };
                    let center = (area.0 / 2.0, area.1 / 2.0);
                    if let Some(f) = zoom {
                        iface.editor.view.zoom_at(f, center, img, area);
                        continue;
                    }
                    if *key == egui::Key::Num0 {
                        iface.editor.view = View::fitted(img, area);
                        continue;
                    }
                    if *key == egui::Key::Num1 {
                        iface.editor.view.set_scale(1.0, center, img, area);
                        continue;
                    }
                }
                if *key == egui::Key::Enter && modifiers.is_none() {
                    if iface.editor.tools.editing_text.is_some() {
                        tool_key(iface, Key::Enter);
                    }
                    continue;
                }
            }
            for k in crate::keys::map_event(ev) {
                match k {
                    OverlayKey::Tool(Key::Delete) => {
                        if tool_key(iface, Key::Delete) == KeyResult::NotHandled {
                            if let Some(row) = iface.editor.session.as_ref().map(|s| s.row.clone()) {
                                iface.request_delete(row);
                            }
                        }
                    }
                    OverlayKey::Tool(key) => {
                        tool_key(iface, key);
                    }
                    OverlayKey::Copy => copy(iface, env),
                    OverlayKey::SaveOnly | OverlayKey::SaveAs => {
                        let mut sink = super::ToastSink(&mut iface.toasts);
                        if iface.editor.save(env, &mut sink) {
                            iface.history.needs_reload = true;
                        }
                    }
                    OverlayKey::Cancel => {
                        tool_key(iface, Key::Escape);
                    }
                    OverlayKey::Nudge { .. } => {}
                }
            }
        }
    }

    // Pie: datos y zoom.
    ui.horizontal(|ui| {
        if let Some(s) = iface.editor.session.as_ref() {
            let r = &s.row;
            let mut text = format!("{} · {} · {} × {}", local(r.created_at_ms).format("%d/%m/%Y %H:%M"), r.monitor.as_deref().unwrap_or("?"), r.width, r.height);
            if let Some(e) = r.edited_at_ms {
                text.push_str(&format!(" · editada {}", local(e).format("%d/%m %H:%M")));
            }
            ui.label(egui::RichText::new(text).weak().small());
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let center = (area.0 / 2.0, area.1 / 2.0);
            if ui.button("Ajustar").on_hover_text("Ajustar a la ventana (Ctrl+0)").clicked() {
                iface.editor.view = View::fitted(img, area);
            }
            if ui.button("+").on_hover_text("Acercar (Ctrl++, Ctrl+rueda)").clicked() {
                iface.editor.view.zoom_at(1.25, center, img, area);
            }
            if ui.button(format!("{} %", (iface.editor.view.scale * 100.0).round() as i64)).on_hover_text("Tamaño real (Ctrl+1)").clicked() {
                iface.editor.view.set_scale(1.0, center, img, area);
            }
            if ui.button("−").on_hover_text("Alejar (Ctrl+−, Ctrl+rueda)").clicked() {
                iface.editor.view.zoom_at(0.8, center, img, area);
            }
        });
    });
    tray(iface, ui, env);
}

fn tool_key(iface: &mut Interface, k: Key) -> KeyResult {
    let ed = &mut iface.editor;
    match ed.session.as_mut() {
        Some(s) => ed.tools.key(&mut s.doc, k),
        None => KeyResult::NotHandled,
    }
}

fn copy(iface: &mut Interface, env: &mut Env) {
    let image = {
        let ed = &mut iface.editor;
        let Some(s) = ed.session.as_mut() else { return };
        ed.tools.finish_text(&mut s.doc);
        s.current_image(&SkiaFlattener)
    };
    match image {
        Ok(img) if env.copy_image(&img) => iface.toast("Imagen copiada"),
        _ => iface.toast("No se pudo copiar la imagen"),
    }
}

fn on_toolbar(iface: &mut Interface, ev: ToolbarEvent, env: &mut Env) {
    let ed = &mut iface.editor;
    let Some(s) = ed.session.as_mut() else { return };
    match ev {
        ToolbarEvent::Tool(t) => {
            ed.tools.finish_text(&mut s.doc);
            ed.tools.tool = t;
        }
        ToolbarEvent::Color(c) => {
            let mut st = ed.tools.style.clone();
            st.color = c;
            ed.tools.set_style(&mut s.doc, st);
        }
        ToolbarEvent::Width(w) => {
            let mut st = ed.tools.style.clone();
            st.width = w;
            ed.tools.set_style(&mut s.doc, st);
        }
        ToolbarEvent::FontSize(f) => {
            let mut st = ed.tools.style.clone();
            st.font_size = f;
            ed.tools.set_style(&mut s.doc, st);
        }
        ToolbarEvent::Undo => {
            ed.tools.key(&mut s.doc, Key::Undo);
        }
        ToolbarEvent::Redo => {
            ed.tools.key(&mut s.doc, Key::Redo);
        }
        ToolbarEvent::Copy => copy(iface, env),
        ToolbarEvent::Save => {
            let mut sink = super::ToastSink(&mut iface.toasts);
            if iface.editor.save(env, &mut sink) {
                iface.history.needs_reload = true;
            }
        }
        ToolbarEvent::Delete => {
            let row = s.row.clone();
            iface.request_delete(row);
        }
        ToolbarEvent::Close => {}
    }
}

/// Bandeja de recientes (al estilo Snagit): clic = abrir esa captura.
fn tray(iface: &mut Interface, ui: &mut egui::Ui, env: &mut Env) {
    let ctx = ui.ctx().clone();
    let current = iface.editor.current_id();
    let recent = iface.editor.recent.clone();
    let mut open = None;
    egui::ScrollArea::horizontal().id_salt("pashot-tray").show(ui, |ui| {
        ui.horizontal(|ui| {
            for row in &recent {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(104.0, 68.0), egui::Sense::click());
                if ui.is_rect_visible(rect) {
                    if let Some(tex) = iface.thumb(&ctx, row) {
                        let size = tex.resolution_vec2();
                        let inner = rect.shrink(4.0);
                        let k = (inner.width() / size.x).min(inner.height() / size.y);
                        let r = egui::Rect::from_center_size(inner.center(), size * k);
                        ui.painter().image(tex.id(), r, egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), egui::Color32::WHITE);
                    }
                    if current == Some(row.id) {
                        ui.painter().rect_stroke(rect, 6.0, egui::Stroke::new(2.0, paint::ACCENT), egui::StrokeKind::Inside);
                    } else if resp.hovered() {
                        ui.painter().rect_stroke(rect, 6.0, egui::Stroke::new(1.0, ui.visuals().widgets.hovered.fg_stroke.color), egui::StrokeKind::Inside);
                    }
                }
                let resp = resp.on_hover_text(local(row.created_at_ms).format("%d/%m/%Y %H:%M").to_string());
                if resp.clicked() {
                    open = Some(row.id);
                }
            }
        });
    });
    if let Some(id) = open {
        iface.request_open_capture(id, env);
    }
}
