//! Pestaña Historial: filtros, capturas agrupadas por día y menú contextual.
use eframe::egui::{self, Vec2};
use pashot_core::db::{CaptureRow, DateFilter, HistoryFilter};
use pashot_core::history_model::{DayGroup, group_by_day, matches_search};

use super::{Env, Interface, local};
use crate::platform::desktop;

#[derive(Default)]
pub struct HistoryState {
    pub needs_reload: bool,
    search: String,
    date: DateFilter,
    monitor: Option<String>,
    monitors: Vec<String>,
    groups: Vec<DayGroup>,
    total_without_filters: usize,
    selected: Option<i64>,
}

const DATE_FILTERS: [(DateFilter, &str); 5] = [
    (DateFilter::All, "Todas"),
    (DateFilter::Today, "Hoy"),
    (DateFilter::Yesterday, "Ayer"),
    (DateFilter::Last7, "7 días"),
    (DateFilter::Last30, "30 días"),
];

const THUMB: Vec2 = Vec2::new(176.0, 110.0);

impl HistoryState {
    fn reload(&mut self, env: &Env, hidden: &std::collections::HashSet<i64>) {
        self.needs_reload = false;
        let now = chrono::Local::now();
        self.monitors = env.services.db.monitors().unwrap_or_default();
        if self.monitor.as_ref().is_some_and(|m| !self.monitors.contains(m)) {
            self.monitor = None;
        }
        let filter = HistoryFilter { date: self.date, monitor: self.monitor.clone() };
        let rows = env.services.db.list(&filter, now).unwrap_or_default();
        self.total_without_filters = env.services.db.recent(1).map(|r| r.len()).unwrap_or(0);
        let rows: Vec<CaptureRow> = rows.into_iter().filter(|r| !hidden.contains(&r.id) && matches_search(r, &self.search)).collect();
        self.groups = group_by_day(rows, now);
    }

    fn filters_active(&self) -> bool {
        self.date != DateFilter::All || self.monitor.is_some() || !self.search.trim().is_empty()
    }
}

pub fn show(iface: &mut Interface, ui: &mut egui::Ui, env: &mut Env) {
    if iface.history.needs_reload {
        iface.history.reload(env, &iface.hidden);
    }
    // Barra de filtros.
    let mut changed = false;
    ui.horizontal(|ui| {
        let search = ui.add(egui::TextEdit::singleline(&mut iface.history.search).hint_text("Buscar…").desired_width(ui.available_width() - 520.0));
        changed |= search.changed();
        ui.separator();
        for (f, label) in DATE_FILTERS {
            changed |= ui.selectable_value(&mut iface.history.date, f, label).changed();
        }
        ui.separator();
        let current = iface.history.monitor.clone().unwrap_or_else(|| "Todos los monitores".into());
        egui::ComboBox::from_id_salt("pashot-monitor").selected_text(current).show_ui(ui, |ui| {
            changed |= ui.selectable_value(&mut iface.history.monitor, None, "Todos los monitores").changed();
            for m in iface.history.monitors.clone() {
                changed |= ui.selectable_value(&mut iface.history.monitor, Some(m.clone()), m).changed();
            }
        });
    });
    if changed {
        iface.history.reload(env, &iface.hidden);
    }
    ui.add_space(6.0);

    if iface.history.groups.is_empty() {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() / 3.0);
            if iface.history.filters_active() {
                ui.heading("Ninguna captura coincide con los filtros");
                if ui.button("Quitar filtros").clicked() {
                    iface.history.search.clear();
                    iface.history.date = DateFilter::All;
                    iface.history.monitor = None;
                    iface.history.needs_reload = true;
                }
            } else {
                ui.heading("Aún no hay capturas");
                ui.label(format!("Pulsa {} para hacer la primera.", desktop::display_hotkey(desktop::default_capture_hotkey())));
            }
        });
        return;
    }

    let ctx = ui.ctx().clone();
    let mut open = None;
    let mut delete = None;
    let mut copy = None;
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        let groups = iface.history.groups.clone();
        for g in &groups {
            ui.add_space(8.0);
            ui.label(egui::RichText::new(&g.label).strong().size(16.0));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(12.0, 12.0);
                for row in &g.rows {
                    let (rect, resp) = ui.allocate_exact_size(THUMB + Vec2::new(0.0, 22.0), egui::Sense::click());
                    if ui.is_rect_visible(rect) {
                        let selected = iface.history.selected == Some(row.id);
                        let bg = if resp.hovered() || selected { ui.visuals().widgets.hovered.bg_fill } else { ui.visuals().faint_bg_color };
                        ui.painter().rect_filled(rect, 8.0, bg);
                        let img_rect = egui::Rect::from_min_size(rect.min + Vec2::new(8.0, 6.0), THUMB - Vec2::new(16.0, 8.0));
                        match iface.thumb(&ctx, row) {
                            Some(tex) => {
                                let size = tex.resolution_vec2();
                                let k = (img_rect.width() / size.x).min(img_rect.height() / size.y).min(1.0);
                                let r = egui::Rect::from_center_size(img_rect.center(), size * k);
                                ui.painter().image(tex.id(), r, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)), egui::Color32::WHITE);
                            }
                            None => {
                                ui.painter().text(img_rect.center(), egui::Align2::CENTER_CENTER, "Sin vista previa", egui::FontId::proportional(12.0), ui.visuals().weak_text_color());
                            }
                        }
                        let when = local(row.created_at_ms);
                        let mut caption = format!("{} · {}×{}", when.format("%H:%M"), row.width, row.height);
                        if row.edited_at_ms.is_some() {
                            caption.push_str(" · editada");
                        }
                        ui.painter().text(
                            egui::Pos2::new(rect.center().x, rect.max.y - 11.0),
                            egui::Align2::CENTER_CENTER,
                            caption,
                            egui::FontId::proportional(12.0),
                            ui.visuals().text_color(),
                        );
                    }
                    let tip = format!("{} · {}", local(row.created_at_ms).format("%d/%m/%Y %H:%M"), row.monitor.as_deref().unwrap_or("?"));
                    let resp = resp.on_hover_text(tip);
                    if resp.clicked() {
                        iface.history.selected = Some(row.id);
                        open = Some(row.id);
                    }
                    resp.context_menu(|ui| {
                        iface.history.selected = Some(row.id);
                        if ui.button("Editar").clicked() {
                            open = Some(row.id);
                            ui.close();
                        }
                        if ui.button("Copiar imagen").clicked() {
                            copy = Some(row.clone());
                            ui.close();
                        }
                        if ui.button("Abrir con la aplicación predeterminada").clicked() {
                            desktop::open_file(&row.path);
                            ui.close();
                        }
                        if ui.button("Mostrar en la carpeta").clicked() {
                            desktop::reveal_file(&row.path);
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Borrar").clicked() {
                            delete = Some(row.clone());
                            ui.close();
                        }
                    });
                }
            });
        }
    });

    // Teclado: Supr borra la seleccionada, Ctrl+C la copia.
    if iface.modal.is_none() && !ctx.egui_wants_keyboard_input() {
        if let Some(sel) = iface.history.selected {
            if ctx.input(|i| i.key_pressed(egui::Key::Delete)) {
                delete = env.services.db.get(sel).ok();
            }
            if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
                copy = env.services.db.get(sel).ok();
            }
        }
    }

    if let Some(row) = copy {
        match image::open(&row.path) {
            Ok(img) if env.copy_image(&img.to_rgba8()) => iface.toast("Imagen copiada"),
            _ => iface.toast("No se pudo copiar la imagen"),
        }
    }
    if let Some(row) = delete {
        iface.request_delete(row);
    }
    if let Some(id) = open {
        iface.request_open_capture(id, env);
    }
}
