//! Barra de herramientas de la superposición: herramientas, acciones y propiedades.
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect as ERect, Sense, Stroke, StrokeKind, Vec2};
use pashot_core::annotate::model::{Rgba, Style};
use pashot_core::annotate::tools::Tool;

pub const PALETTE: [Rgba; 8] = [
    Rgba(229, 57, 53, 255),
    Rgba(251, 140, 0, 255),
    Rgba(253, 216, 53, 255),
    Rgba(67, 160, 71, 255),
    Rgba(13, 148, 136, 255),
    Rgba(30, 136, 229, 255),
    Rgba(0, 0, 0, 255),
    Rgba(255, 255, 255, 255),
];
pub const WIDTHS: [f64; 3] = [2.0, 4.0, 8.0];
pub const FONT_SIZES: [f64; 3] = [16.0, 24.0, 36.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ToolbarEvent {
    Tool(Tool),
    Color(Rgba),
    Width(f64),
    FontSize(f64),
    Undo,
    Redo,
    Save,
    Copy,
    Close,
    Delete,
}

/// Dónde se usa la barra: en la superposición (Cancelar) o en el Editor (Borrar captura).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolbarKind {
    Overlay,
    Editor,
}

const TOOLS: [(Tool, &str); 10] = [
    (Tool::Select, "Seleccionar y mover (S)"),
    (Tool::Rect, "Rectángulo (R)"),
    (Tool::Ellipse, "Elipse (E)"),
    (Tool::Arrow, "Flecha (A)"),
    (Tool::Line, "Línea (L)"),
    (Tool::Pen, "Lápiz (P)"),
    (Tool::Marker, "Marcador (M)"),
    (Tool::Text, "Texto (T)"),
    (Tool::Pixelate, "Pixelar (X)"),
    (Tool::Counter, "Contador (N)"),
];

const BUTTON: Vec2 = Vec2::new(36.0, 36.0);
const ACCENT: Color32 = Color32::from_rgb(13, 148, 136);

fn button(ui: &mut egui::Ui, selected: bool, tip: &str, draw: impl FnOnce(&egui::Painter, ERect, Color32)) -> bool {
    let (rect, resp) = ui.allocate_exact_size(BUTTON, Sense::click());
    let bg = if selected {
        ACCENT
    } else if resp.hovered() {
        Color32::from_gray(70)
    } else {
        Color32::from_gray(52)
    };
    let p = ui.painter();
    p.rect_filled(rect.shrink(1.0), CornerRadius::same(8), bg);
    let fg = if selected { Color32::BLACK } else { Color32::from_gray(242) };
    draw(p, rect.shrink(9.0), fg);
    resp.on_hover_text(tip).clicked()
}

/// Dibuja la barra y devuelve lo que se haya pulsado.
pub fn show(ui: &mut egui::Ui, tool: Tool, style: &Style) -> Vec<ToolbarEvent> {
    show_kind(ui, tool, style, ToolbarKind::Overlay)
}

/// Barra en dos filas (superposición) o en una sola (Editor).
pub fn show_kind(ui: &mut egui::Ui, tool: Tool, style: &Style, kind: ToolbarKind) -> Vec<ToolbarEvent> {
    if kind == ToolbarKind::Editor {
        let mut out = Vec::new();
        ui.horizontal(|ui| {
            out.extend(tool_buttons(ui, tool));
            ui.separator();
            out.extend(property_buttons(ui, style));
            ui.separator();
            let actions: [(ToolbarEvent, &str); 2] = [(ToolbarEvent::Undo, "Deshacer (Ctrl+Z)"), (ToolbarEvent::Redo, "Rehacer (Ctrl+Shift+Z)")];
            for (ev, tip) in actions {
                if button(ui, false, tip, |p, r, c| action_icon(p, r, c, ev)) {
                    out.push(ev);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let actions: [(ToolbarEvent, &str); 3] =
                    [(ToolbarEvent::Delete, "Borrar captura (Supr)"), (ToolbarEvent::Save, "Guardar (Ctrl+S)"), (ToolbarEvent::Copy, "Copiar (Ctrl+C)")];
                for (ev, tip) in actions {
                    if button(ui, false, tip, |p, r, c| action_icon(p, r, c, ev)) {
                        out.push(ev);
                    }
                }
            });
        });
        return out;
    }
    show_overlay(ui, tool, style)
}

fn tool_buttons(ui: &mut egui::Ui, tool: Tool) -> Vec<ToolbarEvent> {
    let mut out = Vec::new();
    for (t, tip) in TOOLS {
        if button(ui, t == tool, tip, |p, r, c| tool_icon(p, r, c, t)) {
            out.push(ToolbarEvent::Tool(t));
        }
    }
    out
}

fn property_buttons(ui: &mut egui::Ui, style: &Style) -> Vec<ToolbarEvent> {
    let mut out = Vec::new();
    for (i, col) in PALETTE.into_iter().enumerate() {
        if button(ui, style.color == col, &format!("Color {}", i + 1), |p, r, _| {
            p.circle_filled(r.center(), 8.0, Color32::from_rgb(col.0, col.1, col.2));
            p.circle_stroke(r.center(), 8.0, Stroke::new(1.0, Color32::from_gray(128)));
        }) {
            out.push(ToolbarEvent::Color(col));
        }
    }
    ui.separator();
    for w in WIDTHS {
        if button(ui, style.width == w, &format!("Grosor {w}"), |p, r, c| {
            p.line_segment([r.left_center(), r.right_center()], Stroke::new(w as f32, c));
        }) {
            out.push(ToolbarEvent::Width(w));
        }
    }
    ui.separator();
    for (i, f) in FONT_SIZES.into_iter().enumerate() {
        if button(ui, style.font_size == f, &format!("Tamaño de letra {f}"), |p, r, c| {
            p.text(r.center(), egui::Align2::CENTER_CENTER, "A", egui::FontId::proportional([12.0, 16.0, 21.0][i]), c);
        }) {
            out.push(ToolbarEvent::FontSize(f));
        }
    }
    out
}

fn show_overlay(ui: &mut egui::Ui, tool: Tool, style: &Style) -> Vec<ToolbarEvent> {
    let mut out = Vec::new();
    ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
    ui.horizontal(|ui| {
        for (t, tip) in TOOLS {
            if button(ui, t == tool, tip, |p, r, c| tool_icon(p, r, c, t)) {
                out.push(ToolbarEvent::Tool(t));
            }
        }
        ui.separator();
        let actions: [(ToolbarEvent, &str); 5] = [
            (ToolbarEvent::Undo, "Deshacer (Ctrl+Z)"),
            (ToolbarEvent::Redo, "Rehacer (Ctrl+Shift+Z)"),
            (ToolbarEvent::Save, "Guardar sin copiar (Ctrl+S)"),
            (ToolbarEvent::Copy, "Copiar y cerrar (Enter)"),
            (ToolbarEvent::Close, "Cancelar (Esc)"),
        ];
        for (ev, tip) in actions {
            if button(ui, false, tip, |p, r, c| action_icon(p, r, c, ev)) {
                out.push(ev);
            }
        }
    });
    ui.horizontal(|ui| {
        for (i, col) in PALETTE.into_iter().enumerate() {
            if button(ui, style.color == col, &format!("Color {}", i + 1), |p, r, _| {
                p.circle_filled(r.center(), 8.0, Color32::from_rgb(col.0, col.1, col.2));
                p.circle_stroke(r.center(), 8.0, Stroke::new(1.0, Color32::from_gray(128)));
            }) {
                out.push(ToolbarEvent::Color(col));
            }
        }
        ui.separator();
        for w in WIDTHS {
            if button(ui, style.width == w, &format!("Grosor {w}"), |p, r, c| {
                p.line_segment([r.left_center(), r.right_center()], Stroke::new(w as f32, c));
            }) {
                out.push(ToolbarEvent::Width(w));
            }
        }
        ui.separator();
        for (i, f) in FONT_SIZES.into_iter().enumerate() {
            if button(ui, style.font_size == f, &format!("Tamaño de letra {f}"), |p, r, c| {
                p.text(r.center(), egui::Align2::CENTER_CENTER, "A", egui::FontId::proportional([12.0, 16.0, 21.0][i]), c);
            }) {
                out.push(ToolbarEvent::FontSize(f));
            }
        }
    });
    out
}

fn action_icon(p: &egui::Painter, r: ERect, c: Color32, ev: ToolbarEvent) {
    let s = Stroke::new(2.0, c);
    let at = |x: f32, y: f32| Pos2::new(r.min.x + x / 20.0 * r.width(), r.min.y + y / 20.0 * r.height());
    match ev {
        ToolbarEvent::Undo | ToolbarEvent::Redo => {
            let flip = |x: f32| if ev == ToolbarEvent::Redo { 20.0 - x } else { x };
            let arc: Vec<Pos2> = (0..=10)
                .map(|i| {
                    let a = std::f32::consts::PI * (1.0 - i as f32 / 10.0);
                    at(flip(10.0 + 6.0 * a.cos()), 12.0 - 6.0 * a.sin())
                })
                .collect();
            p.add(egui::Shape::line(arc, s));
            p.add(egui::Shape::convex_polygon(vec![at(flip(1.5), 11.0), at(flip(8.0), 11.0), at(flip(4.0), 16.0)], c, Stroke::NONE));
        }
        ToolbarEvent::Save => {
            p.rect_stroke(ERect::from_min_max(at(3., 3.), at(17., 17.)), 2.0, s, StrokeKind::Middle);
            p.rect_filled(ERect::from_min_max(at(6., 3.), at(14., 8.)), 0.0, c);
            p.rect_stroke(ERect::from_min_max(at(6., 11.), at(14., 17.)), 0.0, s, StrokeKind::Middle);
        }
        ToolbarEvent::Copy => {
            p.rect_stroke(ERect::from_min_max(at(7., 7.), at(17., 17.)), 2.0, s, StrokeKind::Middle);
            p.rect_stroke(ERect::from_min_max(at(3., 3.), at(13., 13.)), 2.0, s, StrokeKind::Middle);
        }
        ToolbarEvent::Delete => {
            p.line_segment([at(3., 5.), at(17., 5.)], s);
            p.line_segment([at(8., 3.), at(12., 3.)], s);
            p.rect_stroke(ERect::from_min_max(at(5., 5.), at(15., 17.)), 1.0, s, StrokeKind::Middle);
            p.line_segment([at(8.5, 8.), at(8.5, 14.)], s);
            p.line_segment([at(11.5, 8.), at(11.5, 14.)], s);
        }
        _ => {
            p.line_segment([at(4., 4.), at(16., 16.)], s);
            p.line_segment([at(16., 4.), at(4., 16.)], s);
        }
    }
}

fn tool_icon(p: &egui::Painter, r: ERect, c: Color32, tool: Tool) {
    let s = Stroke::new(2.0, c);
    let at = |x: f32, y: f32| Pos2::new(r.min.x + x / 20.0 * r.width(), r.min.y + y / 20.0 * r.height());
    match tool {
        Tool::Select => {
            let pts = vec![at(5., 3.), at(5., 16.), at(8.5, 12.5), at(11., 17.5), at(13., 16.5), at(10.5, 11.5), at(15., 11.5)];
            p.add(egui::Shape::convex_polygon(pts, c, Stroke::NONE));
        }
        Tool::Rect => {
            p.rect_stroke(ERect::from_min_max(at(3., 5.), at(17., 15.)), 0.0, s, StrokeKind::Middle);
        }
        Tool::Ellipse => {
            p.add(egui::Shape::ellipse_stroke(r.center(), Vec2::new(r.width() * 0.35, r.height() * 0.27), s));
        }
        Tool::Arrow => {
            p.line_segment([at(4., 16.), at(14., 6.)], s);
            p.add(egui::Shape::convex_polygon(vec![at(16.5, 3.5), at(9.5, 5.), at(15., 10.5)], c, Stroke::NONE));
        }
        Tool::Line => {
            p.line_segment([at(4., 16.), at(16., 4.)], s);
        }
        Tool::Pen => {
            let pts = (0..=12).map(|i| {
                let x = 3.0 + i as f32;
                at(x, 10.0 + 4.0 * (x / 2.0).sin())
            });
            p.add(egui::Shape::line(pts.collect(), s));
        }
        Tool::Marker => {
            p.line_segment([at(3., 10.), at(17., 10.)], Stroke::new(6.0, c.gamma_multiply(0.55)));
        }
        Tool::Text => {
            p.line_segment([at(4., 4.), at(16., 4.)], s);
            p.line_segment([at(10., 4.), at(10., 17.)], s);
        }
        Tool::Pixelate => {
            for (i, j) in [(0., 0.), (2., 0.), (1., 1.), (0., 2.), (2., 2.)] {
                p.rect_filled(ERect::from_min_size(at(3. + i * 5., 3. + j * 5.), Vec2::splat(r.width() * 0.22)), 0.0, c);
            }
        }
        Tool::Counter => {
            p.circle_stroke(r.center(), r.width() * 0.4, s);
            p.text(r.center(), egui::Align2::CENTER_CENTER, "1", egui::FontId::proportional(11.0), c);
        }
    }
}
