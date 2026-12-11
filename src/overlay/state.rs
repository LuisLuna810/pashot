//! Estado puro de la superposición: selección, monitor activo, documento y acciones de salida.
use crate::annotate::model::{Annotation, Document};
use crate::annotate::tools::{Key, KeyResult, Tool, ToolState};
use crate::geometry::Rect;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OverlayKey { Tool(Key), Copy, SaveOnly, SaveAs, Cancel, Nudge { dx: f64, dy: f64 } }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FinishAction { CopyAndSave, SaveOnly, SaveAs }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome { Continue, Finish(FinishAction), Abort }

/// Distancia en píxeles lógicos al borde de la selección que cuenta como tirador.
pub const HANDLE_REACH: f64 = 8.0;
/// Selecciones más pequeñas que esto en algún eje se descartan.
const MIN_SELECTION: f64 = 2.0;

/// Qué bordes de la selección se arrastran al redimensionar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Edges {
    pub left: bool,
    pub right: bool,
    pub top: bool,
    pub bottom: bool,
}

impl Edges {
    fn any(&self) -> bool {
        self.left || self.right || self.top || self.bottom
    }
}

#[derive(Debug)]
enum Phase {
    Idle,
    /// `started` pasa a verdadero cuando el arrastre supera `MIN_SELECTION`; hasta entonces la
    /// selección y las anotaciones anteriores se conservan (un clic suelto no borra nada).
    Selecting { mon: usize, start: (f64, f64), started: bool },
    Resizing { edges: Edges, orig: Rect, start: (f64, f64) },
    MovingSelection { orig: Rect, start: (f64, f64) },
    Delegated,
}

#[derive(Debug)]
pub struct OverlayState {
    /// Geometría lógica de cada monitor (posición global).
    pub monitors: Vec<Rect>,
    /// Píxeles de imagen por píxel lógico de cada monitor.
    pub scales: Vec<f64>,
    pub active: Option<usize>,
    /// Selección en coordenadas lógicas locales al monitor activo.
    pub selection: Option<Rect>,
    /// Anotaciones en píxeles de la imagen del monitor activo (absolutas, no relativas a la selección).
    pub doc: Document,
    pub tools: ToolState,
    phase: Phase,
}

impl OverlayState {
    pub fn new(monitors: Vec<Rect>) -> Self {
        let scales = vec![1.0; monitors.len()];
        OverlayState {
            monitors,
            scales,
            active: None,
            selection: None,
            doc: Document::default(),
            tools: ToolState::new(Tool::Select),
            phase: Phase::Idle,
        }
    }

    /// Verdadero mientras se arrastra para crear la selección (la barra se oculta).
    pub fn is_selecting(&self) -> bool {
        matches!(self.phase, Phase::Selecting { started: true, .. })
    }

    fn local_bounds(&self, mon: usize) -> Rect {
        let m = self.monitors[mon];
        Rect { x: 0.0, y: 0.0, w: m.w, h: m.h }
    }

    fn scale(&self, mon: usize) -> f64 {
        self.scales.get(mon).copied().unwrap_or(1.0)
    }

    /// Punto lógico local al monitor → píxeles de la imagen del monitor (coordenadas del documento).
    /// Son absolutas: mover o redimensionar la selección no desplaza las anotaciones.
    pub fn to_doc(&self, mon: usize, p: (f64, f64)) -> (f64, f64) {
        let k = self.scale(mon);
        (p.0 * k, p.1 * k)
    }

    /// Bordes de la selección bajo el punto (vacío si no hay tirador).
    pub fn edges_at(&self, p: (f64, f64)) -> Edges {
        let Some(s) = self.selection else { return Edges::default() };
        let in_y = p.1 >= s.y - HANDLE_REACH && p.1 <= s.bottom() + HANDLE_REACH;
        let in_x = p.0 >= s.x - HANDLE_REACH && p.0 <= s.right() + HANDLE_REACH;
        Edges {
            left: in_y && (p.0 - s.x).abs() <= HANDLE_REACH,
            right: in_y && (p.0 - s.right()).abs() <= HANDLE_REACH,
            top: in_x && (p.1 - s.y).abs() <= HANDLE_REACH,
            bottom: in_x && (p.1 - s.bottom()).abs() <= HANDLE_REACH,
        }
    }

    fn reset(&mut self) {
        self.tools.finish_text(&mut self.doc);
        self.selection = None;
        self.active = None;
        self.doc = Document::default();
        self.phase = Phase::Idle;
    }

    fn start_selecting(&mut self, mon: usize, p: (f64, f64)) {
        self.tools.finish_text(&mut self.doc);
        self.phase = Phase::Selecting { mon, start: p, started: false };
    }

    pub fn pointer_press(&mut self, mon: usize, p: (f64, f64)) {
        let Some(sel) = self.selection.filter(|_| self.active == Some(mon)) else {
            self.start_selecting(mon, p);
            return;
        };
        let edges = self.edges_at(p);
        let local = self.to_doc(mon, p);
        let editing = self.tools.editing_text.is_some();
        if edges.any() && !editing {
            self.phase = Phase::Resizing { edges, orig: sel, start: p };
        } else if sel.contains(p) {
            let over_annotation = self.doc.hit_test(local, crate::annotate::tools::HIT_TOLERANCE).is_some();
            if self.tools.tool == Tool::Select && !over_annotation {
                self.doc.selected = None;
                self.phase = Phase::MovingSelection { orig: sel, start: p };
            } else {
                self.tools.press(&mut self.doc, local);
                self.phase = Phase::Delegated;
            }
        } else {
            self.start_selecting(mon, p);
        }
    }

    pub fn pointer_motion(&mut self, mon: usize, p: (f64, f64)) {
        if let Phase::Selecting { mon: sel_mon, start, started } = self.phase {
            if sel_mon != mon {
                return;
            }
            let bounds = self.local_bounds(mon);
            let q = (p.0.clamp(bounds.x, bounds.right()), p.1.clamp(bounds.y, bounds.bottom()));
            let r = Rect::from_points(start, q);
            if !started {
                if r.w < MIN_SELECTION && r.h < MIN_SELECTION {
                    return;
                }
                self.reset();
                self.active = Some(mon);
                self.phase = Phase::Selecting { mon, start, started: true };
            }
            self.selection = Some(r);
            return;
        }
        if self.active != Some(mon) {
            return;
        }
        let bounds = self.local_bounds(mon);
        let clamp = |q: (f64, f64)| (q.0.clamp(bounds.x, bounds.right()), q.1.clamp(bounds.y, bounds.bottom()));
        match self.phase {
            Phase::Selecting { .. } => {}
            Phase::Resizing { edges, orig, start } => {
                let q = clamp(p);
                let (dx, dy) = (q.0 - start.0, q.1 - start.1);
                let (mut x0, mut y0, mut x1, mut y1) = (orig.x, orig.y, orig.right(), orig.bottom());
                if edges.left { x0 += dx; }
                if edges.right { x1 += dx; }
                if edges.top { y0 += dy; }
                if edges.bottom { y1 += dy; }
                self.selection = Some(Rect::from_points((x0, y0), (x1, y1)).clamp_to(bounds));
            }
            Phase::MovingSelection { orig, start } => {
                let moved = Rect { x: orig.x + p.0 - start.0, y: orig.y + p.1 - start.1, ..orig };
                self.selection = Some(moved.clamp_to(bounds));
            }
            Phase::Delegated => {
                let local = self.to_doc(mon, p);
                self.tools.motion(&mut self.doc, local);
            }
            Phase::Idle => {}
        }
    }

    pub fn pointer_release(&mut self, mon: usize, p: (f64, f64)) {
        self.pointer_motion(mon, p);
        match std::mem::replace(&mut self.phase, Phase::Idle) {
            Phase::Selecting { started: true, .. } => {
                let tiny = self.selection.is_none_or(|s| s.w < MIN_SELECTION || s.h < MIN_SELECTION);
                if tiny {
                    self.selection = None;
                    self.active = None;
                }
            }
            Phase::Delegated => {
                let local = self.to_doc(mon, p);
                self.tools.release(&mut self.doc, local);
            }
            _ => {}
        }
    }

    /// Monitor, rectángulo en píxeles de imagen y anotaciones relativas al recorte, listos para guardar.
    pub fn export(&self, img_w: u32, img_h: u32) -> Option<(usize, (u32, u32, u32, u32), Vec<Annotation>)> {
        let mon = self.active?;
        let sel = self.selection?;
        let px = crate::geometry::selection_pixel_rect(sel, self.scale(mon), img_w, img_h);
        let mut items = self.doc.items.clone();
        for a in &mut items {
            a.shape.translate(-(px.0 as f64), -(px.1 as f64));
        }
        Some((mon, px, items))
    }

    fn ensure_selection(&mut self, pointer_monitor: usize) {
        if self.selection.is_none() && pointer_monitor < self.monitors.len() {
            self.active = Some(pointer_monitor);
            self.selection = Some(self.local_bounds(pointer_monitor));
        }
    }

    pub fn key(&mut self, k: OverlayKey, pointer_monitor: usize) -> Outcome {
        let finish = |s: &mut Self, action| {
            s.tools.finish_text(&mut s.doc);
            s.ensure_selection(pointer_monitor);
            Outcome::Finish(action)
        };
        match k {
            OverlayKey::Tool(key) => {
                self.tools.key(&mut self.doc, key);
                Outcome::Continue
            }
            OverlayKey::Copy if self.tools.editing_text.is_some() => {
                self.tools.key(&mut self.doc, Key::Enter);
                Outcome::Continue
            }
            OverlayKey::Copy => finish(self, FinishAction::CopyAndSave),
            OverlayKey::SaveOnly => finish(self, FinishAction::SaveOnly),
            OverlayKey::SaveAs => finish(self, FinishAction::SaveAs),
            OverlayKey::Cancel => match self.tools.key(&mut self.doc, Key::Escape) {
                KeyResult::Consumed => Outcome::Continue,
                KeyResult::NotHandled => Outcome::Abort,
            },
            OverlayKey::Nudge { dx, dy } => {
                if let (Some(sel), Some(mon)) = (self.selection, self.active) {
                    let moved = Rect { x: sel.x + dx, y: sel.y + dy, ..sel };
                    self.selection = Some(moved.clamp_to(self.local_bounds(mon)));
                }
                Outcome::Continue
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotate::model::Shape;

    fn two_mons() -> OverlayState {
        OverlayState::new(vec![Rect { x: 0., y: 0., w: 1920., h: 1080. }, Rect { x: 1920., y: 0., w: 1920., h: 1080. }])
    }

    fn drag(s: &mut OverlayState, mon: usize, a: (f64, f64), b: (f64, f64)) {
        s.pointer_press(mon, a);
        s.pointer_motion(mon, b);
        s.pointer_release(mon, b);
    }

    #[test]
    fn is_selecting_only_while_dragging_selection() {
        let mut s = two_mons();
        assert!(!s.is_selecting());
        s.pointer_press(0, (10., 10.));
        s.pointer_motion(0, (90., 90.));
        assert!(s.is_selecting());
        s.pointer_release(0, (90., 90.));
        assert!(!s.is_selecting());
    }

    fn rect_of(a: &crate::annotate::model::Annotation) -> Rect {
        match a.shape {
            Shape::Rect { r } => r,
            _ => panic!("se esperaba un rectángulo"),
        }
    }

    #[test]
    fn moving_selection_keeps_annotations_on_their_content() {
        let mut s = two_mons();
        drag(&mut s, 0, (100., 100.), (300., 300.));
        s.tools.tool = Tool::Rect;
        drag(&mut s, 0, (150., 150.), (200., 200.));
        s.tools.tool = Tool::Select;
        drag(&mut s, 0, (250., 250.), (270., 270.)); // mueve la selección +20,+20
        let (mon, px, items) = s.export(1920, 1080).unwrap();
        assert_eq!((mon, px), (0, (120, 120, 200, 200)));
        assert_eq!(rect_of(&items[0]), Rect { x: 30., y: 30., w: 50., h: 50. });
    }

    #[test]
    fn resizing_left_edge_keeps_annotations_on_their_content() {
        let mut s = two_mons();
        drag(&mut s, 0, (100., 100.), (300., 300.));
        s.tools.tool = Tool::Rect;
        drag(&mut s, 0, (150., 150.), (200., 200.));
        drag(&mut s, 0, (100., 200.), (50., 200.)); // borde izquierdo de 100 a 50
        s.key(OverlayKey::Nudge { dx: 0., dy: 10. }, 0);
        let (_, px, items) = s.export(1920, 1080).unwrap();
        assert_eq!(px, (50, 110, 250, 200));
        assert_eq!(rect_of(&items[0]), Rect { x: 100., y: 40., w: 50., h: 50. });
    }

    #[test]
    fn export_scales_to_image_pixels() {
        let mut s = two_mons();
        s.scales = vec![2.0, 2.0];
        drag(&mut s, 1, (100., 100.), (300., 300.));
        s.tools.tool = Tool::Rect;
        drag(&mut s, 1, (150., 150.), (200., 200.));
        let (mon, px, items) = s.export(3840, 2160).unwrap();
        assert_eq!((mon, px), (1, (200, 200, 400, 400)));
        assert_eq!(rect_of(&items[0]), Rect { x: 100., y: 100., w: 100., h: 100. });
    }

    #[test]
    fn stray_click_outside_keeps_selection_and_annotations() {
        let mut s = two_mons();
        drag(&mut s, 0, (100., 100.), (300., 300.));
        s.tools.tool = Tool::Rect;
        drag(&mut s, 0, (150., 150.), (200., 200.));
        for mon in [0, 1] {
            s.pointer_press(mon, (800., 800.));
            s.pointer_release(mon, (800., 800.));
        }
        assert_eq!(s.active, Some(0));
        assert_eq!(s.selection, Some(Rect { x: 100., y: 100., w: 200., h: 200. }));
        assert_eq!(s.doc.items.len(), 1);
    }

    #[test]
    fn click_without_drag_makes_no_selection() {
        let mut s = two_mons();
        s.pointer_press(1, (100., 100.));
        s.pointer_release(1, (100., 100.));
        assert!(s.selection.is_none());
    }

    #[test]
    fn selection_on_second_monitor() {
        let mut s = two_mons();
        drag(&mut s, 1, (100., 100.), (400., 300.));
        assert_eq!(s.active, Some(1));
        assert_eq!(s.selection, Some(Rect { x: 100., y: 100., w: 300., h: 200. }));
    }

    #[test]
    fn selection_clamped_to_monitor() {
        let mut s = two_mons();
        drag(&mut s, 0, (1800., 1000.), (2500., 1300.));
        assert_eq!(s.selection, Some(Rect { x: 1800., y: 1000., w: 120., h: 80. }));
    }

    #[test]
    fn pressing_other_monitor_resets() {
        let mut s = two_mons();
        drag(&mut s, 1, (100., 100.), (400., 300.));
        s.tools.tool = Tool::Rect;
        drag(&mut s, 1, (150., 150.), (200., 200.));
        assert_eq!(s.doc.items.len(), 1);
        drag(&mut s, 0, (10., 10.), (60., 60.));
        assert_eq!(s.active, Some(0));
        assert_eq!(s.selection, Some(Rect { x: 10., y: 10., w: 50., h: 50. }));
        assert!(s.doc.items.is_empty());
    }

    #[test]
    fn exported_annotations_are_relative_to_crop() {
        let mut s = two_mons();
        drag(&mut s, 0, (100., 100.), (600., 600.));
        s.tools.tool = Tool::Rect;
        drag(&mut s, 0, (150., 160.), (250., 260.));
        let (_, _, items) = s.export(1920, 1080).unwrap();
        assert_eq!(rect_of(&items[0]), Rect { x: 50., y: 60., w: 100., h: 100. });
    }

    #[test]
    fn select_tool_drag_inside_moves_selection() {
        let mut s = two_mons();
        drag(&mut s, 0, (100., 100.), (300., 300.));
        drag(&mut s, 0, (200., 200.), (250., 220.));
        assert_eq!(s.selection, Some(Rect { x: 150., y: 120., w: 200., h: 200. }));
    }

    #[test]
    fn dragging_right_edge_resizes() {
        let mut s = two_mons();
        drag(&mut s, 0, (100., 100.), (300., 300.));
        drag(&mut s, 0, (302., 200.), (402., 200.));
        assert_eq!(s.selection, Some(Rect { x: 100., y: 100., w: 300., h: 200. }));
    }

    #[test]
    fn enter_without_selection_takes_monitor_under_pointer() {
        let mut s = two_mons();
        assert_eq!(s.key(OverlayKey::Copy, 1), Outcome::Finish(FinishAction::CopyAndSave));
        assert_eq!(s.active, Some(1));
        assert_eq!(s.selection, Some(Rect { x: 0., y: 0., w: 1920., h: 1080. }));
    }

    #[test]
    fn enter_while_typing_text_inserts_newline() {
        let mut s = two_mons();
        drag(&mut s, 0, (0., 0.), (500., 500.));
        s.tools.tool = Tool::Text;
        s.pointer_press(0, (10., 10.));
        s.pointer_release(0, (10., 10.));
        s.key(OverlayKey::Tool(Key::Char('a')), 0);
        assert_eq!(s.key(OverlayKey::Copy, 0), Outcome::Continue);
        s.key(OverlayKey::Tool(Key::Char('b')), 0);
        assert!(matches!(&s.doc.items[0].shape, Shape::Text { text, .. } if text == "a\nb"));
    }

    #[test]
    fn save_keys_finish() {
        let mut s = two_mons();
        drag(&mut s, 0, (0., 0.), (500., 500.));
        assert_eq!(s.key(OverlayKey::SaveOnly, 0), Outcome::Finish(FinishAction::SaveOnly));
        assert_eq!(s.key(OverlayKey::SaveAs, 0), Outcome::Finish(FinishAction::SaveAs));
    }

    #[test]
    fn escape_deselects_then_aborts() {
        let mut s = two_mons();
        drag(&mut s, 0, (0., 0.), (500., 500.));
        s.tools.tool = Tool::Rect;
        drag(&mut s, 0, (10., 10.), (100., 100.));
        s.doc.selected = Some(0);
        assert_eq!(s.key(OverlayKey::Cancel, 0), Outcome::Continue);
        assert_eq!(s.key(OverlayKey::Cancel, 0), Outcome::Abort);
    }

    #[test]
    fn nudge_moves_selection_within_monitor() {
        let mut s = two_mons();
        drag(&mut s, 0, (0., 0.), (100., 100.));
        s.key(OverlayKey::Nudge { dx: -10., dy: 1. }, 0);
        assert_eq!(s.selection, Some(Rect { x: 0., y: 1., w: 100., h: 100. }));
        s.key(OverlayKey::Nudge { dx: 10., dy: 0. }, 0);
        assert_eq!(s.selection, Some(Rect { x: 10., y: 1., w: 100., h: 100. }));
    }
}
