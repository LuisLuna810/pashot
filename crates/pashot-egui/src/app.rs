//! Aplicación residente: la ventana raíz de eframe es invisible; las ventanas de la superposición
//! se abren como viewports adicionales cuando hay una captura en curso.
use eframe::egui;

use crate::Command;

pub struct PashotApp {
    pending: Option<Command>,
}

impl PashotApp {
    pub fn new(_cc: &eframe::CreationContext<'_>, command: Command) -> Self {
        PashotApp { pending: (command != Command::Daemon).then_some(command) }
    }
}

impl eframe::App for PashotApp {
    fn logic(&mut self, _ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(cmd) = self.pending.take() {
            tracing::info!("orden recibida: {cmd:?}");
        }
    }

    fn ui(&mut self, _ui: &mut egui::Ui, _frame: &mut eframe::Frame) {}
}
