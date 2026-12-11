//! Barra de herramientas de la superposición: herramientas, acciones y propiedades (color, grosor, letra).
use std::cell::Cell;
use std::rc::Rc;

use gtk4 as gtk;
use gtk4::prelude::*;
use gtk4::{cairo, gdk};

use crate::annotate::model::Rgba;
use crate::annotate::tools::Tool;
use crate::geometry::{Orientation, Size};

#[derive(Clone, Copy, Debug)]
pub enum ToolbarAction {
    Undo,
    Redo,
    Copy,
    Save,
    Close,
    Delete,
}

/// Dónde se usa la barra: superposición de captura (flotante, oscura) o Editor de la interfaz.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolbarMode {
    Overlay,
    Editor,
}

#[derive(Clone, Copy, Debug)]
pub enum StyleChange {
    Color(Rgba),
    Width(f64),
    FontSize(f64),
}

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

const ACTIONS: [(ToolbarAction, &str, &str); 5] = [
    (ToolbarAction::Undo, "edit-undo-symbolic", "Deshacer (Ctrl+Z)"),
    (ToolbarAction::Redo, "edit-redo-symbolic", "Rehacer (Ctrl+Shift+Z)"),
    (ToolbarAction::Save, "document-save-symbolic", "Guardar sin copiar (Ctrl+S)"),
    (ToolbarAction::Copy, "edit-copy-symbolic", "Copiar y cerrar (Enter)"),
    (ToolbarAction::Close, "window-close-symbolic", "Cancelar (Esc)"),
];

const EDITOR_HISTORY_ACTIONS: [(ToolbarAction, &str, &str); 2] = [
    (ToolbarAction::Undo, "edit-undo-symbolic", "Deshacer (Ctrl+Z)"),
    (ToolbarAction::Redo, "edit-redo-symbolic", "Rehacer (Ctrl+Shift+Z)"),
];

const EDITOR_MAIN_ACTIONS: [(ToolbarAction, &str, &str); 3] = [
    (ToolbarAction::Copy, "edit-copy-symbolic", "Copiar (Ctrl+C)"),
    (ToolbarAction::Save, "document-save-symbolic", "Guardar (Ctrl+S)"),
    (ToolbarAction::Delete, "user-trash-symbolic", "Borrar captura"),
];

fn action_box(actions: &[(ToolbarAction, &str, &str)], cb: &Rc<dyn Fn(ToolbarAction)>) -> gtk::Box {
    let bx = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    for &(action, icon, tip) in actions {
        let b = gtk::Button::from_icon_name(icon);
        b.set_tooltip_text(Some(tip));
        b.set_focus_on_click(false);
        b.set_focusable(false);
        b.update_property(&[gtk::accessible::Property::Label(tip)]);
        let cb = cb.clone();
        b.connect_clicked(move |_| cb(action));
        bx.append(&b);
    }
    bx
}

const CSS: &str = "
.capt-toolbar { background-color: #242424; color: #f2f2f2; border-radius: 12px; padding: 4px;
                border: 1px solid rgba(255,255,255,0.12); box-shadow: 0 2px 10px rgba(0,0,0,0.55); }
.capt-toolbar button { min-width: 36px; min-height: 36px; padding: 0; margin: 2px; border-radius: 8px; }
.capt-toolbar button:checked { background-color: #0D9488; color: #000000; }
.capt-toolbar separator { margin: 4px; background-color: rgba(255,255,255,0.15); }
.capt-handle { padding: 0 2px; opacity: 0.6; }
.capt-editor-toolbar { padding: 6px 10px; }
.capt-editor-toolbar button { min-width: 34px; min-height: 34px; margin: 2px 3px; }
.capt-editor-toolbar separator { margin: 6px 10px; }
.capt-size-label { background-color: #242424; color: #f2f2f2; border-radius: 6px; padding: 2px 6px; font-size: 0.85em; }
";

/// Registra el CSS de la superposición una vez por pantalla.
pub fn install_css() {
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

pub struct Toolbar {
    pub root: gtk::Box,
    groups: Vec<gtk::Box>,
    separators: Vec<gtk::Separator>,
    tool_buttons: Vec<(Tool, gtk::ToggleButton)>,
    color_buttons: Vec<gtk::ToggleButton>,
    width_buttons: Vec<gtk::ToggleButton>,
    font_buttons: Vec<gtk::ToggleButton>,
    pub handle: gtk::Image,
    syncing: Rc<Cell<bool>>,
    sizes: Cell<Option<(Size, Size)>>,
}

fn icon_area(draw: impl Fn(&cairo::Context, f64, f64) + 'static) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_content_width(20);
    area.set_content_height(20);
    // Sin esto el botón estira el área y el dibujo (fijo a 20×20) queda arriba a la izquierda.
    area.set_halign(gtk::Align::Center);
    area.set_valign(gtk::Align::Center);
    area.set_can_target(false);
    area.set_draw_func(move |a, cr, w, h| {
        let c = a.color();
        cr.set_source_rgba(c.red() as f64, c.green() as f64, c.blue() as f64, c.alpha() as f64);
        cr.set_line_width(2.0);
        cr.set_line_cap(cairo::LineCap::Round);
        cr.set_line_join(cairo::LineJoin::Round);
        draw(cr, w as f64, h as f64);
    });
    area
}

/// Icono monocromo de cada herramienta, dibujado a 20×20.
fn draw_tool_icon(tool: Tool, cr: &cairo::Context, w: f64, h: f64) {
    let (cx, cy) = (w / 2.0, h / 2.0);
    match tool {
        Tool::Select => {
            cr.move_to(5.0, 3.0);
            cr.line_to(5.0, 16.0);
            cr.line_to(8.5, 12.5);
            cr.line_to(11.0, 17.5);
            cr.line_to(13.0, 16.5);
            cr.line_to(10.5, 11.5);
            cr.line_to(15.0, 11.5);
            cr.close_path();
            let _ = cr.fill();
        }
        Tool::Rect => {
            cr.rectangle(3.0, 5.0, 14.0, 10.0);
            let _ = cr.stroke();
        }
        Tool::Ellipse => {
            let _ = cr.save();
            cr.translate(cx, cy);
            cr.scale(7.0, 5.5);
            cr.arc(0.0, 0.0, 1.0, 0.0, std::f64::consts::TAU);
            let _ = cr.restore();
            let _ = cr.stroke();
        }
        Tool::Arrow => {
            cr.move_to(4.0, 16.0);
            cr.line_to(14.0, 6.0);
            let _ = cr.stroke();
            cr.move_to(16.5, 3.5);
            cr.line_to(9.5, 5.0);
            cr.line_to(15.0, 10.5);
            cr.close_path();
            let _ = cr.fill();
        }
        Tool::Line => {
            cr.move_to(4.0, 16.0);
            cr.line_to(16.0, 4.0);
            let _ = cr.stroke();
        }
        Tool::Pen => {
            cr.move_to(3.0, 14.0);
            cr.curve_to(6.0, 4.0, 9.0, 18.0, 12.0, 9.0);
            cr.curve_to(13.5, 5.0, 15.5, 6.0, 17.0, 8.0);
            let _ = cr.stroke();
        }
        Tool::Marker => {
            let _ = cr.save();
            cr.set_line_width(6.0);
            cr.set_line_cap(cairo::LineCap::Butt);
            let c = cr.source();
            let _ = cr.push_group();
            cr.set_source(&c).ok();
            cr.move_to(3.0, cy);
            cr.line_to(17.0, cy);
            let _ = cr.stroke();
            let _ = cr.pop_group_to_source();
            let _ = cr.paint_with_alpha(0.55);
            let _ = cr.restore();
        }
        Tool::Text => {
            cr.move_to(4.0, 4.0);
            cr.line_to(16.0, 4.0);
            cr.move_to(cx, 4.0);
            cr.line_to(cx, 17.0);
            let _ = cr.stroke();
        }
        Tool::Pixelate => {
            for (i, j) in [(0, 0), (2, 0), (1, 1), (0, 2), (2, 2)] {
                cr.rectangle(3.0 + i as f64 * 5.0, 3.0 + j as f64 * 5.0, 4.5, 4.5);
            }
            let _ = cr.fill();
        }
        Tool::Counter => {
            cr.arc(cx, cy, 8.0, 0.0, std::f64::consts::TAU);
            let _ = cr.stroke();
            cr.move_to(cx - 1.5, cy - 3.5);
            cr.line_to(cx + 0.5, cy - 5.0);
            cr.line_to(cx + 0.5, cy + 5.0);
            let _ = cr.stroke();
        }
    }
}

fn toggle(tooltip: &str, child: &impl IsA<gtk::Widget>) -> gtk::ToggleButton {
    let b = gtk::ToggleButton::new();
    b.set_child(Some(child));
    b.set_tooltip_text(Some(tooltip));
    b.set_focus_on_click(false);
    b.set_focusable(false);
    b.update_property(&[gtk::accessible::Property::Label(tooltip)]);
    b
}

impl Toolbar {
    pub fn new(
        mode: ToolbarMode,
        on_tool: impl Fn(Tool) + 'static,
        on_action: impl Fn(ToolbarAction) + 'static,
        on_style: impl Fn(StyleChange) + 'static,
    ) -> Toolbar {
        install_css();
        let syncing = Rc::new(Cell::new(false));
        let on_tool = Rc::new(on_tool);
        let on_style = Rc::new(on_style);

        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        if mode == ToolbarMode::Overlay {
            root.add_css_class("capt-toolbar");
            root.set_halign(gtk::Align::Start);
            root.set_valign(gtk::Align::Start);
        } else {
            root.add_css_class("toolbar");
            root.add_css_class("capt-editor-toolbar");
        }

        let handle = gtk::Image::from_icon_name("list-drag-handle-symbolic");
        handle.add_css_class("capt-handle");
        handle.set_tooltip_text(Some("Arrastra para mover la barra"));
        handle.set_cursor_from_name(Some("grab"));

        // Herramientas
        let tools_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        tools_box.append(&handle);
        let mut tool_buttons = Vec::new();
        let mut first: Option<gtk::ToggleButton> = None;
        for (tool, tip) in TOOLS {
            let b = toggle(tip, &icon_area(move |cr, w, h| draw_tool_icon(tool, cr, w, h)));
            if let Some(f) = &first {
                b.set_group(Some(f));
            } else {
                first = Some(b.clone());
            }
            let (cb, sy) = (on_tool.clone(), syncing.clone());
            b.connect_toggled(move |b| {
                if b.is_active() && !sy.get() {
                    cb(tool);
                }
            });
            tools_box.append(&b);
            tool_buttons.push((tool, b));
        }

        // Acciones
        let on_action: Rc<dyn Fn(ToolbarAction)> = Rc::new(on_action);
        let actions_box = match mode {
            ToolbarMode::Overlay => action_box(&ACTIONS, &on_action),
            ToolbarMode::Editor => action_box(&EDITOR_HISTORY_ACTIONS, &on_action),
        };

        // Propiedades
        let colors_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let mut color_buttons = Vec::new();
        for (i, color) in PALETTE.iter().copied().enumerate() {
            let swatch = icon_area(move |cr, w, h| {
                cr.arc(w / 2.0, h / 2.0, 7.0, 0.0, std::f64::consts::TAU);
                cr.set_source_rgb(color.0 as f64 / 255.0, color.1 as f64 / 255.0, color.2 as f64 / 255.0);
                let _ = cr.fill_preserve();
                cr.set_source_rgba(0.5, 0.5, 0.5, 0.8);
                cr.set_line_width(1.0);
                let _ = cr.stroke();
            });
            let b = toggle(&format!("Color {}", i + 1), &swatch);
            if let Some(f) = color_buttons.first() {
                b.set_group(Some(f));
            }
            let (cb, sy) = (on_style.clone(), syncing.clone());
            b.connect_toggled(move |b| {
                if b.is_active() && !sy.get() {
                    cb(StyleChange::Color(color));
                }
            });
            colors_box.append(&b);
            color_buttons.push(b);
        }

        let widths_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let mut width_buttons = Vec::new();
        for width in WIDTHS {
            let icon = icon_area(move |cr, w, h| {
                cr.set_line_width(width);
                cr.move_to(4.0, h / 2.0);
                cr.line_to(w - 4.0, h / 2.0);
                let _ = cr.stroke();
            });
            let b = toggle(&format!("Grosor {width}"), &icon);
            if let Some(f) = width_buttons.first() {
                b.set_group(Some(f));
            }
            let (cb, sy) = (on_style.clone(), syncing.clone());
            b.connect_toggled(move |b| {
                if b.is_active() && !sy.get() {
                    cb(StyleChange::Width(width));
                }
            });
            widths_box.append(&b);
            width_buttons.push(b);
        }

        let fonts_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let mut font_buttons = Vec::new();
        for (i, size) in FONT_SIZES.into_iter().enumerate() {
            let label = gtk::Label::new(None);
            label.set_markup(&format!("<span size='{}%'>A</span>", [80, 110, 140][i]));
            let b = toggle(&format!("Tamaño de letra {size}"), &label);
            if let Some(f) = font_buttons.first() {
                b.set_group(Some(f));
            }
            let (cb, sy) = (on_style.clone(), syncing.clone());
            b.connect_toggled(move |b| {
                if b.is_active() && !sy.get() {
                    cb(StyleChange::FontSize(size));
                }
            });
            fonts_box.append(&b);
            font_buttons.push(b);
        }

        if mode == ToolbarMode::Editor {
            handle.set_visible(false);
        }
        let groups = vec![tools_box, actions_box, colors_box, widths_box, fonts_box];
        let mut separators = Vec::new();
        // Superposición: fila 1 herramientas | acciones; fila 2 colores | grosor | letra.
        // Editor: una sola fila con todo y, a la derecha, Copiar / Guardar / Borrar.
        let row1 = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let row2 = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let layout: [(&gtk::Box, &[usize]); 2] = match mode {
            ToolbarMode::Overlay => [(&row1, &[0, 1]), (&row2, &[2, 3, 4])],
            ToolbarMode::Editor => [(&row1, &[0, 2, 3, 4, 1]), (&row2, &[])],
        };
        for (row, idxs) in layout {
            for (n, &i) in idxs.iter().enumerate() {
                if n > 0 {
                    let sep = gtk::Separator::new(gtk::Orientation::Vertical);
                    row.append(&sep);
                    separators.push(sep);
                }
                row.append(&groups[i]);
            }
        }
        root.append(&row1);
        if mode == ToolbarMode::Overlay {
            root.append(&row2);
        } else {
            let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            spacer.set_hexpand(true);
            row1.append(&spacer);
            row1.append(&action_box(&EDITOR_MAIN_ACTIONS, &on_action));
        }
        let mut groups = groups;
        groups.push(row1);
        groups.push(row2);

        Toolbar {
            root,
            groups,
            separators,
            tool_buttons,
            color_buttons,
            width_buttons,
            font_buttons,
            handle,
            syncing,
            sizes: Cell::new(None),
        }
    }

    /// Cambia la disposición: horizontal (barra ancha) o vertical (barra alta, a los lados).
    pub fn set_orientation(&self, o: Orientation) {
        let (inner, outer, sep) = match o {
            Orientation::Horizontal => (gtk::Orientation::Horizontal, gtk::Orientation::Vertical, gtk::Orientation::Vertical),
            Orientation::Vertical => (gtk::Orientation::Vertical, gtk::Orientation::Horizontal, gtk::Orientation::Horizontal),
        };
        self.root.set_orientation(outer);
        for g in &self.groups {
            g.set_orientation(inner);
        }
        for s in &self.separators {
            s.set_orientation(sep);
        }
    }

    fn measure(&self) -> Size {
        let (_, w, _, _) = self.root.measure(gtk::Orientation::Horizontal, -1);
        let (_, h, _, _) = self.root.measure(gtk::Orientation::Vertical, w);
        Size { w: w as f64, h: h as f64 }
    }

    /// Tamaños (horizontal, vertical) de la barra, medidos una vez.
    pub fn sizes(&self) -> (Size, Size) {
        if let Some(s) = self.sizes.get() {
            return s;
        }
        self.set_orientation(Orientation::Vertical);
        let v = self.measure();
        self.set_orientation(Orientation::Horizontal);
        let h = self.measure();
        let s = (h, v);
        if h.w > 0.0 && v.h > 0.0 {
            self.sizes.set(Some(s));
        }
        s
    }

    /// Refleja en los botones la herramienta y el estilo actuales sin disparar callbacks.
    pub fn sync(&self, tool: Tool, color: Rgba, width: f64, font_size: f64) {
        self.syncing.set(true);
        for (t, b) in &self.tool_buttons {
            b.set_active(*t == tool);
        }
        for (b, c) in self.color_buttons.iter().zip(PALETTE) {
            b.set_active(c == color);
        }
        for (b, w) in self.width_buttons.iter().zip(WIDTHS) {
            b.set_active(w == width);
        }
        for (b, f) in self.font_buttons.iter().zip(FONT_SIZES) {
            b.set_active(f == font_size);
        }
        self.syncing.set(false);
    }
}
