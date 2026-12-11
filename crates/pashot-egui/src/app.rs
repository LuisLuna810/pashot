//! Aplicación residente: la ventana raíz de eframe es invisible; las ventanas de la superposición
//! se abren como viewports adicionales cuando hay una captura en curso.
use std::path::PathBuf;

use eframe::egui;
use pashot_core::db::Db;
use pashot_core::overlay::state::FinishAction;

use crate::Command;
use crate::overlay::{Session, SessionEnd};
use crate::render::SkiaFlattener;

pub struct Services {
    pub db: Db,
    pub root: PathBuf,
    pub thumbs: PathBuf,
}

impl Services {
    fn init() -> anyhow::Result<Services> {
        Ok(Services {
            db: Db::open(&pashot_core::paths::data_dir()?.join(format!("{}.db", crate::BIN_NAME)))?,
            root: pashot_core::paths::captures_root()?,
            thumbs: pashot_core::paths::cache_dir()?.join("thumbs"),
        })
    }
}

pub struct PashotApp {
    services: Option<Services>,
    pending: Vec<Command>,
    session: Option<Session>,
    /// El portapapeles se mantiene vivo mientras la app corre (en algunos sistemas el contenido
    /// desaparece si su dueño se destruye).
    clipboard: Option<arboard::Clipboard>,
}

impl PashotApp {
    pub fn new(_cc: &eframe::CreationContext<'_>, command: Command) -> Self {
        let services = Services::init().map_err(|e| tracing::error!("no se pudo iniciar: {e:#}")).ok();
        PashotApp {
            services,
            pending: if command == Command::Daemon { Vec::new() } else { vec![command] },
            session: None,
            clipboard: None,
        }
    }

    /// Encola una orden (desde atajos, bandeja o una segunda ejecución).
    pub fn push(&mut self, command: Command) {
        self.pending.push(command);
    }

    fn start_capture(&mut self) {
        if self.session.is_some() {
            return;
        }
        let started = std::time::Instant::now();
        match crate::platform::capture::capture_all() {
            Ok(shots) => {
                tracing::info!("captura de {} monitores en {} ms", shots.len(), started.elapsed().as_millis());
                let mut session = Session::new(shots);
                if let Some(Ok(scene)) = pashot_core::demo::scene() {
                    session.apply_scene(&scene);
                }
                self.session = Some(session);
            }
            Err(e) => tracing::error!("no se pudo capturar la pantalla: {e:#}"),
        }
    }

    fn finish(&mut self, end: SessionEnd) {
        let SessionEnd::Finished { action, monitor, original, doc } = end else { return };
        let Some(s) = &self.services else { return };
        let saved = match pashot_core::save::save_capture(
            &s.db,
            &s.root,
            &s.thumbs,
            &original,
            &doc,
            &monitor,
            chrono::Local::now(),
            &SkiaFlattener,
        ) {
            Ok(saved) => saved,
            Err(e) => {
                tracing::error!("no se pudo guardar la captura: {e:#}");
                return;
            }
        };
        tracing::info!("captura {} guardada en {}", saved.id, saved.final_png.display());
        match action {
            FinishAction::CopyAndSave => self.copy(&saved.image),
            FinishAction::SaveOnly => {}
            FinishAction::SaveAs => save_as(&saved.final_png),
        }
    }

    fn copy(&mut self, img: &image::RgbaImage) {
        if self.clipboard.is_none() {
            self.clipboard = arboard::Clipboard::new().map_err(|e| tracing::warn!("portapapeles no disponible: {e}")).ok();
        }
        if let Some(cb) = self.clipboard.as_mut() {
            let data = arboard::ImageData {
                width: img.width() as usize,
                height: img.height() as usize,
                bytes: std::borrow::Cow::Borrowed(img.as_raw()),
            };
            if let Err(e) = cb.set_image(data) {
                tracing::warn!("no se pudo copiar la imagen: {e}");
            }
        }
    }
}

/// "Guardar como…": diálogo nativo tras cerrar la superposición (si no, quedaría tapado).
#[cfg(any(windows, target_os = "macos"))]
fn save_as(final_png: &std::path::Path) {
    let name = final_png.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "captura.png".into());
    if let Some(dest) = rfd::FileDialog::new().set_file_name(name).add_filter("PNG", &["png"]).save_file() {
        if let Err(e) = std::fs::copy(final_png, &dest) {
            tracing::error!("no se pudo guardar en {}: {e}", dest.display());
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn save_as(final_png: &std::path::Path) {
    tracing::info!("«Guardar como» no disponible en esta compilación de desarrollo ({})", final_png.display());
}

impl eframe::App for PashotApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        for cmd in std::mem::take(&mut self.pending) {
            match cmd {
                Command::Capture => self.start_capture(),
                Command::History => tracing::info!("la interfaz llega en el siguiente bloque"),
                Command::Daemon => {}
            }
        }
        if self.session.is_some() {
            // Con la ventana raíz oculta, eframe no pinta nada salvo que se pida.
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some(session) = self.session.as_mut() {
            if let Some(end) = session.show(&ctx) {
                self.session = None;
                self.finish(end);
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
            }
        }
    }
}
