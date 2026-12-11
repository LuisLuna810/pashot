//! Sesión de captura: una ventana sin bordes por monitor con su captura congelada; la selección,
//! las herramientas y las teclas usan la misma lógica que Linux (`pashot_core::overlay::state`).
pub mod paint;
pub mod toolbar;

use eframe::egui::{self, Pos2, Vec2, ViewportBuilder, ViewportId};
use pashot_core::annotate::model::Document;
use pashot_core::annotate::tools::{Key, Tool};
use pashot_core::geometry::{Rect, Size, place_toolbar};
use pashot_core::overlay::state::{FinishAction, OverlayKey, OverlayState, Outcome};

use crate::platform::capture::Shot;
use toolbar::ToolbarEvent;

/// Margen de la barra respecto a la selección y al borde del monitor.
const MARGIN: f64 = 8.0;

/// Cómo terminó la sesión.
pub enum SessionEnd {
    Aborted,
    /// Captura lista para guardar: monitor, recorte original y anotaciones relativas al recorte.
    Finished { action: FinishAction, monitor: String, original: image::RgbaImage, doc: Document },
}

pub struct Session {
    shots: Vec<Shot>,
    textures: Vec<Option<egui::TextureHandle>>,
    state: OverlayState,
    /// Fotogramas pintados (para el registro de diagnóstico).
    frames: u64,
    pointer_monitor: usize,
    dragging: Option<usize>,
    /// Última posición del puntero (monitor, coordenadas locales).
    hover: Option<(usize, (f64, f64))>,
    /// Rectángulo de la barra en el último fotograma (monitor, pantalla).
    toolbar_rect: Option<(usize, egui::Rect)>,
    toolbar_size: Size,
    end: Option<SessionEnd>,
}

impl Session {
    pub fn new(shots: Vec<Shot>) -> Session {
        let mut state = OverlayState::new(shots.iter().map(|s| s.monitor.logical()).collect());
        state.scales = shots.iter().map(|s| s.image.width() as f64 / s.monitor.logical().w.max(1.0)).collect();
        let n = shots.len();
        Session {
            shots,
            textures: vec![None; n],
            state,
            frames: 0,
            pointer_monitor: 0,
            dragging: None,
            hover: None,
            toolbar_rect: None,
            toolbar_size: Size { w: 760.0, h: 84.0 },
            end: None,
        }
    }

    /// Aplica una escena de demostración (selección y anotaciones de ejemplo).
    pub fn apply_scene(&mut self, scene: &pashot_core::demo::Scene) {
        if scene.monitor < self.shots.len() {
            self.state.active = Some(scene.monitor);
            self.state.selection = Some(scene.selection);
            self.state.doc.items = scene.items.clone();
            if let Some(t) = scene.tool.and_then(Tool::from_key) {
                self.state.tools.tool = t;
            }
            self.pointer_monitor = scene.monitor;
        }
    }

    /// Muestra las ventanas; devuelve `Some` cuando la sesión termina (y deja de mostrarlas).
    pub fn show(&mut self, ctx: &egui::Context) -> Option<SessionEnd> {
        self.frames += 1;
        if self.frames <= 3 || self.frames % 120 == 0 {
            tracing::debug!("sesión: fotograma {} ({} monitores)", self.frames, self.shots.len());
        }
        for i in 0..self.shots.len() {
            let m = &self.shots[i].monitor;
            let logical = m.logical();
            let pos = Pos2::new(m.origin_px.0 as f32 / m.scale as f32, m.origin_px.1 as f32 / m.scale as f32);
            let builder = ViewportBuilder::default()
                .with_title(crate::APP_NAME)
                .with_decorations(false)
                .with_resizable(false)
                .with_position(pos)
                .with_inner_size(Vec2::new(logical.w as f32, logical.h as f32))
                .with_always_on_top()
                .with_taskbar(false);
            // Sin pantalla completa: en Windows, crear la ventana ya a pantalla completa hace que
            // OpenGL falle al prepararla ("controlador no válido") durante la transición, y en
            // macOS crearía un "Space" con animación. Una ventana sin bordes del tamaño del
            // monitor y siempre encima se ve igual.
            let id = ViewportId::from_hash_of(("pashot-overlay", i));
            ctx.show_viewport_immediate(id, builder, |ui, class| {
                if self.frames <= 3 {
                    tracing::debug!("  ventana {i}: incrustada={}, área {:?}, ppp {}", matches!(class, egui::ViewportClass::EmbeddedWindow), ui.max_rect(), ui.ctx().pixels_per_point());
                }
                self.monitor_ui(ui, i)
            });
            if self.end.is_some() {
                break;
            }
        }
        self.end.take()
    }

    fn texture(&mut self, ctx: &egui::Context, i: usize) -> egui::TextureHandle {
        self.textures[i]
            .get_or_insert_with(|| {
                let img = &self.shots[i].image;
                tracing::debug!("textura del monitor {i}: {}x{}", img.width(), img.height());
                let color = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                ctx.load_texture(format!("pashot-shot-{i}"), color, egui::TextureOptions::LINEAR)
            })
            .clone()
    }

    fn monitor_ui(&mut self, ui: &mut egui::Ui, i: usize) {
        let ctx = ui.ctx().clone();
        let area = ui.max_rect();
        let tex = self.texture(&ctx, i);
        let painter = ui.painter().clone();
        painter.image(tex.id(), area, egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), egui::Color32::WHITE);

        self.handle_input(&ctx, area.min, i);
        if self.end.is_some() {
            return;
        }

        let st = &self.state;
        let sel = st.selection.filter(|_| st.active == Some(i));
        let hole = sel.map(|s| paint::local_rect(area.min, s));
        paint::dim_outside(&painter, area, hole);
        if let (Some(s), Some(h)) = (sel, hole) {
            let k = st.scales.get(i).copied().unwrap_or(1.0) as f32;
            let clipped = painter.with_clip_rect(h);
            let t = paint::ToScreen { origin: area.min, k };
            paint::annotations(&clipped, t, &self.shots[i].image, &st.doc, &st.tools);
            let px = ((s.w * k as f64).round() as i64, (s.h * k as f64).round() as i64);
            paint::selection_frame(&painter, h, px);
            if !st.is_selecting() {
                self.toolbar(&ctx, area, i, s);
            }
        }
        ctx.set_cursor_icon(self.cursor(i));
    }

    fn cursor(&self, i: usize) -> egui::CursorIcon {
        let st = &self.state;
        let Some(pos) = self.hover.filter(|(m, _)| *m == i).map(|(_, p)| p) else { return egui::CursorIcon::Crosshair };
        if st.active != Some(i) || st.selection.is_none() {
            return egui::CursorIcon::Crosshair;
        }
        let e = st.edges_at(pos);
        match (e.left, e.right, e.top, e.bottom) {
            (true, _, true, _) | (_, true, _, true) => egui::CursorIcon::ResizeNwSe,
            (true, _, _, true) | (_, true, true, _) => egui::CursorIcon::ResizeNeSw,
            (true, _, _, _) | (_, true, _, _) => egui::CursorIcon::ResizeHorizontal,
            (_, _, true, _) | (_, _, _, true) => egui::CursorIcon::ResizeVertical,
            _ if st.selection.is_some_and(|s| s.contains(pos)) => match st.tools.tool {
                Tool::Select => egui::CursorIcon::Move,
                Tool::Text => egui::CursorIcon::Text,
                _ => egui::CursorIcon::Crosshair,
            },
            _ => egui::CursorIcon::Crosshair,
        }
    }

    fn handle_input(&mut self, ctx: &egui::Context, origin: Pos2, i: usize) {
        let (events, hover, pressed, released, down) = ctx.input(|inp| {
            (
                inp.events.clone(),
                inp.pointer.hover_pos(),
                inp.pointer.primary_pressed(),
                inp.pointer.primary_released(),
                inp.pointer.primary_down(),
            )
        });
        // Los clics sobre la barra de herramientas no son para la selección.
        let over_ui = matches!((hover, self.toolbar_rect), (Some(p), Some((m, r))) if m == i && r.contains(p));
        let local = |p: Pos2| ((p.x - origin.x) as f64, (p.y - origin.y) as f64);
        if let Some(p) = hover {
            self.pointer_monitor = i;
            self.hover = Some((i, local(p)));
        }
        if let Some(p) = hover {
            if pressed && !over_ui {
                self.state.pointer_press(i, local(p));
                self.dragging = Some(i);
            } else if self.dragging == Some(i) && down {
                self.state.pointer_motion(i, local(p));
            }
            if released && self.dragging == Some(i) {
                self.state.pointer_release(i, local(p));
                self.dragging = None;
            }
        }
        for ev in &events {
            for k in crate::keys::map_event(ev) {
                self.key(k);
                if self.end.is_some() {
                    return;
                }
            }
        }
    }

    fn key(&mut self, k: OverlayKey) {
        match self.state.key(k, self.pointer_monitor) {
            Outcome::Continue => {}
            Outcome::Abort => self.end = Some(SessionEnd::Aborted),
            Outcome::Finish(action) => self.finish(action),
        }
    }

    fn finish(&mut self, action: FinishAction) {
        {
            let st = &mut self.state;
            st.tools.finish_text(&mut st.doc);
        }
        let Some(mon) = self.state.active else { return };
        let img = &self.shots[mon].image;
        let Some((mon, (x, y, w, h), items)) = self.state.export(img.width(), img.height()) else { return };
        let original = image::imageops::crop_imm(&self.shots[mon].image, x, y, w, h).to_image();
        let mut doc = Document::default();
        doc.items = items;
        self.end = Some(SessionEnd::Finished { action, monitor: self.shots[mon].monitor.name.clone(), original, doc });
    }

    fn toolbar(&mut self, ctx: &egui::Context, area: egui::Rect, i: usize, sel: Rect) {
        let m = self.state.monitors[i];
        let bounds = Rect { x: 0.0, y: 0.0, w: m.w, h: m.h };
        // Solo disposición horizontal: si no cabe fuera, va dentro de la selección.
        let tall = Size { w: f64::MAX / 4.0, h: f64::MAX / 4.0 };
        let p = place_toolbar(sel, self.toolbar_size, tall, bounds, MARGIN);
        let pos = area.min + Vec2::new(p.rect.x as f32, p.rect.y as f32);
        let tools = &self.state.tools;
        let (tool, style) = (tools.tool, tools.style.clone());
        let resp = egui::Area::new(egui::Id::unique(("pashot-toolbar", i)))
            .fixed_pos(pos)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(egui::Color32::from_rgb(36, 36, 36))
                    .corner_radius(12)
                    .inner_margin(6)
                    .stroke(egui::Stroke::new(1.0, egui::Color32::from_white_alpha(30)))
                    .shadow(egui::epaint::Shadow { offset: [0, 2], blur: 10, spread: 0, color: egui::Color32::from_black_alpha(140) })
                    .show(ui, |ui| toolbar::show(ui, tool, &style))
                    .inner
            });
        self.toolbar_rect = Some((i, resp.response.rect));
        let size = resp.response.rect.size();
        self.toolbar_size = Size { w: size.x as f64, h: size.y as f64 };
        for ev in resp.inner {
            self.on_toolbar(ev);
        }
    }

    fn on_toolbar(&mut self, ev: ToolbarEvent) {
        let st = &mut self.state;
        match ev {
            ToolbarEvent::Tool(t) => {
                st.tools.finish_text(&mut st.doc);
                st.tools.tool = t;
            }
            ToolbarEvent::Color(c) => {
                let mut s = st.tools.style.clone();
                s.color = c;
                st.tools.set_style(&mut st.doc, s);
            }
            ToolbarEvent::Width(w) => {
                let mut s = st.tools.style.clone();
                s.width = w;
                st.tools.set_style(&mut st.doc, s);
            }
            ToolbarEvent::FontSize(f) => {
                let mut s = st.tools.style.clone();
                s.font_size = f;
                st.tools.set_style(&mut st.doc, s);
            }
            ToolbarEvent::Undo => self.key(OverlayKey::Tool(Key::Undo)),
            ToolbarEvent::Redo => self.key(OverlayKey::Tool(Key::Redo)),
            ToolbarEvent::Save => self.finish(FinishAction::SaveOnly),
            ToolbarEvent::Copy => self.finish(FinishAction::CopyAndSave),
            ToolbarEvent::Close | ToolbarEvent::Delete => self.end = Some(SessionEnd::Aborted),
        }
    }
}
