//! Aplicación residente: la ventana raíz de eframe es invisible; las ventanas de la superposición
//! se abren como viewports adicionales cuando hay una captura en curso.
use std::path::PathBuf;

use eframe::egui;
use pashot_core::db::Db;
use pashot_core::overlay::state::FinishAction;

use crate::Command;
use crate::overlay::{Session, SessionEnd};
use crate::platform::desktop::{self, Action, Desktop, Inbox};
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
    inbox: Inbox,
    desktop: Option<Desktop>,
    autostart: bool,
    interface: crate::ui::Interface,
    /// Fotogramas en los que aún hay que (re)ocultar la ventana raíz tras mostrarla eframe.
    hide_root_frames: u8,
    session: Option<Session>,
    /// El portapapeles se mantiene vivo mientras la app corre (en algunos sistemas el contenido
    /// desaparece si su dueño se destruye).
    clipboard: Option<arboard::Clipboard>,
}

impl PashotApp {
    pub fn new(cc: &eframe::CreationContext<'_>, command: Command) -> Self {
        let services = Services::init().map_err(|e| tracing::error!("no se pudo iniciar: {e:#}")).ok();
        let inbox = Inbox::new(cc.egui_ctx.clone());
        let ipc_inbox = inbox.clone();
        if let Err(e) = crate::platform::ipc::listen(&crate::platform::ipc::socket_name(), move |c| ipc_inbox.push(Action::Run(c))) {
            tracing::warn!("no se pudo escuchar órdenes de otras instancias: {e:#}");
        }
        PashotApp {
            services,
            pending: if command == Command::Daemon { Vec::new() } else { vec![command] },
            inbox,
            desktop: None,
            autostart: pashot_core::config::Config::load().autostart,
            hide_root_frames: 10,
            interface: crate::ui::Interface::new(),
            session: None,
            clipboard: None,
        }
    }

    /// Primer fotograma: atajos globales, bandeja y arranque automático (en macOS deben crearse
    /// con el bucle de eventos ya en marcha).
    fn start_desktop(&mut self) {
        let cfg = pashot_core::config::Config::load();
        let capture = if cfg.capture_hotkey.is_empty() { desktop::default_capture_hotkey().to_string() } else { cfg.capture_hotkey.clone() };
        let history = if cfg.history_hotkey.is_empty() { desktop::default_history_hotkey().to_string() } else { cfg.history_hotkey.clone() };
        let d = Desktop::start(self.inbox.clone(), &capture, &history, cfg.autostart);
        if let Err(e) = desktop::set_autostart(cfg.autostart) {
            tracing::warn!("no se pudo configurar el inicio automático: {e:#}");
        }
        for w in &d.warnings {
            tracing::warn!("{w}");
        }
        show_warnings(&d.warnings);
        self.desktop = Some(d);
    }

    fn toggle_autostart(&mut self) {
        let on = !self.autostart;
        match desktop::set_autostart(on) {
            Ok(()) => {
                self.autostart = on;
                let mut cfg = pashot_core::config::Config::load();
                cfg.autostart = on;
                let _ = cfg.save();
            }
            Err(e) => tracing::warn!("no se pudo cambiar el inicio automático: {e:#}"),
        }
        if let Some(d) = &self.desktop {
            d.set_autostart_checked(self.autostart);
        }
    }

    fn start_capture(&mut self) {
        if self.session.is_some() {
            return;
        }
        let started = std::time::Instant::now();
        match crate::platform::capture::capture_all() {
            Ok(shots) => {
                tracing::info!("captura de {} monitores en {} ms", shots.len(), started.elapsed().as_millis());
                for s in &shots {
                    tracing::info!(
                        "  monitor {:?}: origen {:?}, {}x{} px, escala {}, imagen {}x{}",
                        s.monitor.name,
                        s.monitor.origin_px,
                        s.monitor.size_px.0,
                        s.monitor.size_px.1,
                        s.monitor.scale,
                        s.image.width(),
                        s.image.height()
                    );
                }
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
        self.interface.refresh();
        if pashot_core::config::Config::load().open_editor_after_capture {
            self.open_interface(Some(saved.id));
        }
        match action {
            FinishAction::CopyAndSave => self.copy(&saved.image),
            FinishAction::SaveOnly => {}
            FinishAction::SaveAs => save_as(&saved.final_png),
        }
    }

    fn open_interface(&mut self, edit: Option<i64>) {
        let Some(services) = &self.services else { return };
        let mut env = crate::ui::Env { services, clipboard: &mut self.clipboard, desktop: self.desktop.as_ref() };
        self.interface.open(edit, &mut env);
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

/// Avisos al arrancar (p. ej. un atajo ya usado por otra app).
#[cfg(any(windows, target_os = "macos"))]
fn show_warnings(warnings: &[String]) {
    if !warnings.is_empty() {
        rfd::MessageDialog::new()
            .set_title(crate::APP_NAME)
            .set_description(warnings.join("\n"))
            .set_level(rfd::MessageLevel::Warning)
            .show();
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn show_warnings(_warnings: &[String]) {}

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
        // eframe hace visible la ventana raíz tras el primer fotograma: se oculta de nuevo durante
        // unos fotogramas (no todos los sistemas informan de si está visible, p. ej. Wayland).
        if self.hide_root_frames > 0 {
            self.hide_root_frames -= 1;
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Visible(false));
            if self.hide_root_frames == 0 {
                tracing::debug!("ventana raíz ocultada");
            } else {
                ctx.request_repaint();
            }
        }
        if self.desktop.is_none() {
            self.start_desktop();
        }
        for action in self.inbox.take() {
            match action {
                Action::Run(cmd) => self.pending.push(cmd),
                Action::OpenFolder => {
                    if let Some(s) = &self.services {
                        desktop::open_folder(&s.root);
                    }
                }
                Action::ToggleAutostart => self.toggle_autostart(),
                Action::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            }
        }
        for cmd in std::mem::take(&mut self.pending) {
            match cmd {
                Command::Capture => self.start_capture(),
                Command::History => self.open_interface(None),
                Command::Daemon => {}
            }
        }
        if self.session.is_some() || self.interface.is_open() {
            // Con la ventana raíz oculta, eframe no pinta nada salvo que se pida.
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.interface.is_open() {
            if let Some(services) = &self.services {
                let mut env = crate::ui::Env { services, clipboard: &mut self.clipboard, desktop: self.desktop.as_ref() };
                self.interface.show(&ctx, &mut env);
            }
            if self.interface.is_open() {
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
            }
        }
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
