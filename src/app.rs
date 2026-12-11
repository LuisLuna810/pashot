//! Aplicación residente de instancia única (`io.github.LuisLuna810.pashot`).
//!
//! `pashot capture` reenvía la orden por D-Bus a la instancia viva, así la superposición
//! aparece al instante y el portapapeles de Wayland sigue disponible tras cerrarla.
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::prelude::*;
use gtk4::{gdk, gio, glib};
use libadwaita as adw;

use crate::Cmd;
use crate::capture::{portal, slice};
use crate::db::Db;
use crate::geometry::Rect;
use crate::overlay::session::Session;

use crate::{APP_ID, APP_NAME, BIN_NAME};

pub struct Services {
    pub db: Db,
    pub root: PathBuf,
    pub thumbs: PathBuf,
    pub rt: tokio::runtime::Runtime,
}

impl Services {
    fn init() -> anyhow::Result<Services> {
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build()?;
        let db = Db::open(&crate::paths::data_dir()?.join(format!("{BIN_NAME}.db")))?;
        let root = crate::paths::captures_root()?;
        let thumbs = crate::paths::cache_dir()?.join("thumbs");
        // Autoconfiguración: el lanzador (para que el portal reconozca el ID) y el permiso de
        // captura, así funciona aunque nunca se haya ejecutado `pashot setup`.
        match crate::setup::ensure_launcher() {
            Ok(true) => tracing::info!("lanzador creado"),
            Ok(false) => {}
            Err(e) => tracing::warn!("no se pudo crear el lanzador: {e:#}"),
        }
        rt.block_on(async {
            match tokio::time::timeout(Duration::from_secs(2), portal::register_host_app()).await {
                Ok(Ok(())) => tracing::info!("registrado en el portal como {APP_ID}"),
                Ok(Err(e)) => tracing::warn!("no se pudo registrar en el portal (¿falta `pashot setup`?): {e:#}"),
                Err(_) => tracing::warn!("el registro en el portal no respondió"),
            }
        });
        match crate::setup::ensure_screenshot_permission() {
            Ok(true) => tracing::info!("permiso de captura de pantalla concedido a {APP_ID}"),
            Ok(false) => {}
            Err(e) => tracing::warn!("no se pudo conceder el permiso de captura: {e:#}"),
        }
        Ok(Services { db, root, thumbs, rt })
    }
}

/// Estado de la captura en curso: `busy` desde que se pide al portal hasta que se cierra la sesión.
#[derive(Default)]
struct CaptureState {
    busy: bool,
    session: Option<Rc<Session>>,
}

type Current = Rc<RefCell<CaptureState>>;

pub fn run(cmd: Cmd) -> glib::ExitCode {
    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();

    let services: Rc<RefCell<Option<Rc<Services>>>> = Rc::new(RefCell::new(None));
    let current: Current = Rc::new(RefCell::new(CaptureState::default()));

    let svc = services.clone();
    app.connect_startup(move |app| {
        match Services::init() {
            Ok(s) => *svc.borrow_mut() = Some(Rc::new(s)),
            Err(e) => {
                tracing::error!("no se pudo iniciar: {e:#}");
                notify(app, &format!("No se pudo iniciar {APP_NAME}"), &format!("{e:#}"));
            }
        }
        // Residente: no salir al cerrar la última ventana.
        std::mem::forget(app.hold());
    });

    let capture = gio::SimpleAction::new("capture", None);
    let (svc, cur, app_weak) = (services.clone(), current.clone(), app.downgrade());
    capture.connect_activate(move |_, _| {
        let Some(app) = app_weak.upgrade() else { return };
        let Some(services) = svc.borrow().clone() else { return };
        if cur.borrow().busy {
            return; // Ya hay una captura en curso.
        }
        start_capture(&app, services, cur.clone());
    });
    app.add_action(&capture);

    app.connect_command_line(|app, cmdline| {
        let args: Vec<String> = cmdline.arguments().iter().map(|a| a.to_string_lossy().into_owned()).collect();
        if args.iter().skip(1).any(|a| a == "capture") {
            app.activate_action("capture", None);
        }
        glib::ExitCode::SUCCESS
    });
    app.connect_activate(|_| {});

    let mut args = vec![BIN_NAME.to_string()];
    if matches!(cmd, Cmd::Capture) {
        args.push("capture".to_string());
    }
    app.run_with_args(&args)
}

fn start_capture(app: &adw::Application, services: Rc<Services>, current: Current) {
    let started = Instant::now();
    current.borrow_mut().busy = true;
    let rx = portal::grab_blocking_on(&services.rt);
    let app = app.clone();
    glib::spawn_future_local(async move {
        let result = async {
            let path = rx.recv().await??;
            tracing::info!("portal respondió en {} ms", started.elapsed().as_millis());
            let full = slice::load_and_delete(&path)?;
            let monitors = list_monitors();
            anyhow::ensure!(!monitors.is_empty(), "no se encontraron monitores");
            let geoms: Vec<(String, Rect)> = monitors.iter().map(|(c, r, _)| (c.clone(), *r)).collect();
            let shots = slice::slice_by_monitors(&full, &geoms);
            let gdk_monitors = monitors.into_iter().map(|(_, _, m)| m).collect();
            let cur = current.clone();
            let session = Session::open(&app, shots, gdk_monitors, services, started, move || {
                // Se libera en la siguiente vuelta del bucle: aún estamos dentro de un método de la sesión.
                glib::idle_add_local_once(move || *cur.borrow_mut() = CaptureState::default());
            })?;
            current.borrow_mut().session = Some(session);
            anyhow::Ok(())
        }
        .await;
        if let Err(e) = result {
            *current.borrow_mut() = CaptureState::default();
            tracing::error!("captura fallida: {e:#}");
            notify(&app, "No se pudo capturar la pantalla", &explain_capture_error(&format!("{e:#}")));
        }
    });
}

fn list_monitors() -> Vec<(String, Rect, gdk::Monitor)> {
    let Some(display) = gdk::Display::default() else { return Vec::new() };
    let model = display.monitors();
    (0..model.n_items())
        .filter_map(|i| model.item(i).and_downcast::<gdk::Monitor>())
        .map(|m| {
            let g = m.geometry();
            let connector = m.connector().map(|c| c.to_string()).unwrap_or_else(|| "?".into());
            (connector, Rect { x: g.x() as f64, y: g.y() as f64, w: g.width() as f64, h: g.height() as f64 }, m)
        })
        .collect()
}

fn notify(app: &adw::Application, title: &str, body: &str) {
    let n = gio::Notification::new(title);
    n.set_body(Some(body));
    app.send_notification(Some("pashot-error"), &n);
}

/// Mensaje para el usuario cuando falla una captura, con la solución si se conoce.
pub fn explain_capture_error(err: &str) -> String {
    if err.contains("didn't succeed") || err.contains("Cancelled") {
        format!(
            "GNOME ha denegado la captura: {APP_NAME} no tiene permiso de captura de pantalla. \
             Ejecuta en una terminal: pashot setup"
        )
    } else {
        err.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn denied_portal_suggests_permission_command() {
        let msg = explain_capture_error("Portal request didn't succeed with no information");
        assert!(msg.contains("pashot setup"), "{msg}");
    }

    #[test]
    fn other_errors_are_shown_as_is() {
        assert_eq!(explain_capture_error("no se encontraron monitores"), "no se encontraron monitores");
    }
}
