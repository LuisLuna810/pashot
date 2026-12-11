//! Herramientas de anotación: traduce eventos de puntero/teclado en cambios del `Document`.
//! Sin dependencias de GTK: lo reutilizan la superposición y el editor del historial.
use super::model::{Annotation, Document, Shape, Style};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool { Select, Rect, Ellipse, Arrow, Line, Pen, Marker, Text, Pixelate, Counter }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key { Char(char), Backspace, Delete, Escape, Enter, Undo, Redo }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyResult { Consumed, NotHandled }

impl Tool {
    pub fn from_key(c: char) -> Option<Tool> {
        Some(match c.to_ascii_lowercase() {
            's' => Tool::Select,
            'r' => Tool::Rect,
            'e' => Tool::Ellipse,
            'a' => Tool::Arrow,
            'l' => Tool::Line,
            'p' => Tool::Pen,
            'm' => Tool::Marker,
            't' => Tool::Text,
            'x' => Tool::Pixelate,
            'n' => Tool::Counter,
            _ => return None,
        })
    }
}

/// Las formas creadas arrastrando más pequeñas que esto (en ambos ejes) se descartan.
const MIN_DRAG: f64 = 2.0;
/// Tolerancia en píxeles para seleccionar una anotación con el puntero.
pub const HIT_TOLERANCE: f64 = 6.0;

#[derive(Debug)]
enum Drag {
    Creating { idx: usize, start: (f64, f64), min: (f64, f64), max: (f64, f64) },
    Moving { idx: usize, last: (f64, f64), moved: bool },
}

#[derive(Debug)]
pub struct ToolState {
    pub tool: Tool,
    pub style: Style,
    drag: Option<Drag>,
    pub editing_text: Option<usize>,
}

fn shape_between(tool: Tool, a: (f64, f64), b: (f64, f64)) -> Option<Shape> {
    let r = crate::geometry::Rect::from_points(a, b);
    Some(match tool {
        Tool::Rect => Shape::Rect { r },
        Tool::Ellipse => Shape::Ellipse { r },
        Tool::Pixelate => Shape::Pixelate { r },
        Tool::Arrow => Shape::Arrow { a, b },
        Tool::Line => Shape::Line { a, b },
        Tool::Pen => Shape::Pen { points: vec![a] },
        Tool::Marker => Shape::Marker { points: vec![a] },
        _ => return None,
    })
}

impl ToolState {
    pub fn new(tool: Tool) -> Self {
        ToolState { tool, style: Style::default(), drag: None, editing_text: None }
    }

    /// Termina la edición de texto; un texto vacío se descarta sin dejar paso de deshacer.
    pub fn finish_text(&mut self, doc: &mut Document) {
        if let Some(idx) = self.editing_text.take() {
            if matches!(doc.items.get(idx), Some(Annotation { shape: Shape::Text { text, .. }, .. }) if text.is_empty()) {
                doc.abandon_change();
            }
        }
    }

    pub fn press(&mut self, doc: &mut Document, p: (f64, f64)) {
        self.finish_text(doc);
        match self.tool {
            Tool::Select => {
                doc.selected = doc.hit_test(p, HIT_TOLERANCE);
                if let Some(idx) = doc.selected {
                    doc.begin_change();
                    self.drag = Some(Drag::Moving { idx, last: p, moved: false });
                }
            }
            Tool::Text => {
                doc.push(Annotation { shape: Shape::Text { at: p, text: String::new() }, style: self.style.clone() });
                self.editing_text = Some(doc.items.len() - 1);
            }
            Tool::Counter => {
                let n = doc.next_counter();
                doc.push(Annotation { shape: Shape::Counter { at: p, n }, style: self.style.clone() });
            }
            tool => {
                if let Some(shape) = shape_between(tool, p, p) {
                    doc.push(Annotation { shape, style: self.style.clone() });
                    self.drag = Some(Drag::Creating { idx: doc.items.len() - 1, start: p, min: p, max: p });
                }
            }
        }
    }

    pub fn motion(&mut self, doc: &mut Document, p: (f64, f64)) {
        match &mut self.drag {
            Some(Drag::Creating { idx, start, min, max }) => {
                *min = (min.0.min(p.0), min.1.min(p.1));
                *max = (max.0.max(p.0), max.1.max(p.1));
                let Some(item) = doc.items.get(*idx) else { return };
                let shape = match (&item.shape, self.tool) {
                    (Shape::Pen { points } | Shape::Marker { points }, tool) => {
                        let mut points = points.clone();
                        points.push(p);
                        if tool == Tool::Marker { Shape::Marker { points } } else { Shape::Pen { points } }
                    }
                    (_, tool) => match shape_between(tool, *start, p) {
                        Some(s) => s,
                        None => return,
                    },
                };
                let style = item.style.clone();
                doc.update_live(*idx, Annotation { shape, style });
            }
            Some(Drag::Moving { idx, last, moved }) => {
                let (dx, dy) = (p.0 - last.0, p.1 - last.1);
                if dx != 0.0 || dy != 0.0 {
                    doc.translate_live(*idx, dx, dy);
                    *last = p;
                    *moved = true;
                }
            }
            None => {}
        }
    }

    pub fn release(&mut self, doc: &mut Document, p: (f64, f64)) {
        self.motion(doc, p);
        match self.drag.take() {
            Some(Drag::Creating { min, max, .. }) => {
                if max.0 - min.0 < MIN_DRAG && max.1 - min.1 < MIN_DRAG {
                    doc.abandon_change();
                }
            }
            Some(Drag::Moving { moved: false, .. }) => doc.abandon_change(),
            _ => {}
        }
    }

    pub fn key(&mut self, doc: &mut Document, k: Key) -> KeyResult {
        if let Some(idx) = self.editing_text {
            let Some(Annotation { shape: Shape::Text { text, .. }, .. }) = doc.items.get_mut(idx) else {
                self.editing_text = None;
                return KeyResult::NotHandled;
            };
            match k {
                Key::Char(c) => text.push(c),
                Key::Enter => text.push('\n'),
                Key::Backspace => {
                    text.pop();
                }
                Key::Escape => self.finish_text(doc),
                Key::Delete => {}
                Key::Undo | Key::Redo => {
                    self.finish_text(doc);
                    return self.key(doc, k);
                }
            }
            return KeyResult::Consumed;
        }
        match k {
            Key::Char(c) => match Tool::from_key(c) {
                Some(tool) => {
                    self.tool = tool;
                    KeyResult::Consumed
                }
                None => KeyResult::NotHandled,
            },
            Key::Delete | Key::Backspace => {
                if doc.remove_selected() { KeyResult::Consumed } else { KeyResult::NotHandled }
            }
            Key::Escape => {
                if doc.selected.take().is_some() { KeyResult::Consumed } else { KeyResult::NotHandled }
            }
            Key::Undo => {
                doc.undo();
                KeyResult::Consumed
            }
            Key::Redo => {
                doc.redo();
                KeyResult::Consumed
            }
            Key::Enter => KeyResult::NotHandled,
        }
    }

    /// Cambia el estilo para las próximas anotaciones y lo aplica a la seleccionada (con deshacer).
    pub fn set_style(&mut self, doc: &mut Document, style: Style) {
        if let Some(idx) = doc.selected.or(self.editing_text) {
            if let Some(item) = doc.items.get(idx) {
                let updated = Annotation { shape: item.shape.clone(), style: style.clone() };
                doc.update(idx, updated);
                doc.selected = Some(idx);
            }
        }
        self.style = style;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotate::model::Rgba;

    fn draw(t: &mut ToolState, d: &mut Document, a: (f64, f64), b: (f64, f64)) {
        t.press(d, a);
        t.motion(d, b);
        t.release(d, b);
    }

    #[test]
    fn tool_keys() {
        let expected = [('r', Tool::Rect), ('e', Tool::Ellipse), ('a', Tool::Arrow), ('l', Tool::Line), ('p', Tool::Pen),
            ('m', Tool::Marker), ('t', Tool::Text), ('x', Tool::Pixelate), ('n', Tool::Counter), ('s', Tool::Select)];
        for (c, tool) in expected {
            assert_eq!(Tool::from_key(c), Some(tool));
            assert_eq!(Tool::from_key(c.to_ascii_uppercase()), Some(tool));
        }
        assert_eq!(Tool::from_key('z'), None);
    }

    #[test]
    fn text_tool_letters_do_not_switch_tool() {
        let mut d = Document::default();
        let mut t = ToolState::new(Tool::Text);
        t.press(&mut d, (10., 10.));
        t.release(&mut d, (10., 10.));
        for c in "rea".chars() {
            assert_eq!(t.key(&mut d, Key::Char(c)), KeyResult::Consumed);
        }
        assert_eq!(t.tool, Tool::Text);
        assert!(matches!(&d.items[0].shape, Shape::Text { text, .. } if text == "rea"));
        assert_eq!(t.key(&mut d, Key::Escape), KeyResult::Consumed);
        assert!(t.editing_text.is_none());
        assert_eq!(t.key(&mut d, Key::Char('r')), KeyResult::Consumed);
        assert_eq!(t.tool, Tool::Rect);
    }

    #[test]
    fn empty_text_is_discarded_without_undo_step() {
        let mut d = Document::default();
        let mut t = ToolState::new(Tool::Text);
        t.press(&mut d, (10., 10.));
        t.release(&mut d, (10., 10.));
        t.key(&mut d, Key::Escape);
        assert!(d.items.is_empty());
        assert!(!d.undo());
    }

    #[test]
    fn tiny_drag_creates_nothing() {
        let mut d = Document::default();
        let mut t = ToolState::new(Tool::Rect);
        draw(&mut t, &mut d, (5., 5.), (6., 6.));
        assert!(d.items.is_empty());
        assert!(!d.undo());
    }

    #[test]
    fn rect_drag_creates_normalized_rect_with_one_undo_step() {
        let mut d = Document::default();
        let mut t = ToolState::new(Tool::Rect);
        t.press(&mut d, (50., 50.));
        t.motion(&mut d, (30., 30.));
        t.motion(&mut d, (10., 20.));
        t.release(&mut d, (10., 20.));
        assert!(matches!(d.items[0].shape, Shape::Rect { r } if r.x == 10. && r.y == 20. && r.w == 40. && r.h == 30.));
        assert!(d.undo());
        assert!(d.items.is_empty());
    }

    #[test]
    fn select_and_move_annotation() {
        let mut d = Document::default();
        let mut t = ToolState::new(Tool::Rect);
        draw(&mut t, &mut d, (0., 0.), (50., 50.));
        t.tool = Tool::Select;
        draw(&mut t, &mut d, (0., 25.), (10., 25.));
        assert_eq!(d.selected, Some(0));
        assert!(matches!(d.items[0].shape, Shape::Rect { r } if r.x == 10.));
        assert!(d.undo());
        assert!(matches!(d.items[0].shape, Shape::Rect { r } if r.x == 0.));
    }

    #[test]
    fn counter_numbers_increase() {
        let mut d = Document::default();
        let mut t = ToolState::new(Tool::Counter);
        draw(&mut t, &mut d, (10., 10.), (10., 10.));
        draw(&mut t, &mut d, (90., 10.), (90., 10.));
        assert!(matches!(d.items[1].shape, Shape::Counter { n: 2, .. }));
    }

    #[test]
    fn delete_removes_selected_and_style_restyles_it() {
        let mut d = Document::default();
        let mut t = ToolState::new(Tool::Line);
        draw(&mut t, &mut d, (0., 0.), (100., 0.));
        d.selected = Some(0);
        let blue = Style { color: Rgba(0, 0, 255, 255), width: 8.0, font_size: 24.0 };
        t.set_style(&mut d, blue.clone());
        assert_eq!(d.items[0].style, blue);
        assert_eq!(t.style, blue);
        assert_eq!(t.key(&mut d, Key::Delete), KeyResult::Consumed);
        assert!(d.items.is_empty());
        assert_eq!(t.key(&mut d, Key::Delete), KeyResult::NotHandled);
    }

    #[test]
    fn escape_deselects_first() {
        let mut d = Document::default();
        let mut t = ToolState::new(Tool::Rect);
        draw(&mut t, &mut d, (0., 0.), (50., 50.));
        d.selected = Some(0);
        assert_eq!(t.key(&mut d, Key::Escape), KeyResult::Consumed);
        assert_eq!(d.selected, None);
        assert_eq!(t.key(&mut d, Key::Escape), KeyResult::NotHandled);
    }

    #[test]
    fn pen_collects_points() {
        let mut d = Document::default();
        let mut t = ToolState::new(Tool::Pen);
        t.press(&mut d, (0., 0.));
        t.motion(&mut d, (10., 0.));
        t.motion(&mut d, (10., 10.));
        t.release(&mut d, (10., 10.));
        assert!(matches!(&d.items[0].shape, Shape::Pen { points } if points.len() >= 3));
        let _ = Annotation { shape: Shape::Line { a: (0., 0.), b: (1., 1.) }, style: Style::default() };
    }
}
