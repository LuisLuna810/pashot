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
        match crate::setup::ensure_history_shortcut() {
            Ok(true) => tracing::info!("atajo de la interfaz registrado"),
            Ok(false) => {}
            Err(e) => tracing::warn!("no se pudo registrar el atajo de la interfaz: {e:#}"),
        }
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

    let history = gio::SimpleAction::new("history", None);
    let (svc, app_weak) = (services.clone(), app.downgrade());
    history.connect_activate(move |_, _| {
        let (Some(app), Some(services)) = (app_weak.upgrade(), svc.borrow().clone()) else { return };
        open_window(&app, services, None);
    });
    app.add_action(&history);

    let edit = gio::SimpleAction::new("edit", Some(glib::VariantTy::INT64));
    let (svc, app_weak) = (services.clone(), app.downgrade());
    edit.connect_activate(move |_, param| {
        let (Some(app), Some(services)) = (app_weak.upgrade(), svc.borrow().clone()) else { return };
        open_window(&app, services, param.and_then(|p| p.get::<i64>()));
    });
    app.add_action(&edit);

    // Sin subcomando (autoarranque) no se abre nada: solo queda residente.
    app.connect_command_line(|app, cmdline| {
        let args: Vec<String> = cmdline.arguments().iter().map(|a| a.to_string_lossy().into_owned()).collect();
        match args.get(1).map(String::as_str) {
            Some("capture") => app.activate_action("capture", None),
            Some("history") => app.activate_action("history", None),
            _ => {}
        }
        glib::ExitCode::SUCCESS
    });
    // Activación por D-Bus (p. ej. desde el lanzador): abre la interfaz.
    app.connect_activate(|app| app.activate_action("history", None));

    let mut args = vec![BIN_NAME.to_string()];
    match cmd {
        Cmd::Capture => args.push("capture".to_string()),
        Cmd::History => args.push("history".to_string()),
        _ => {}
    }
    app.run_with_args(&args)
}

fn start_capture(app: &adw::Application, services: Rc<Services>, current: Current) {
    let started = Instant::now();
    current.borrow_mut().busy = true;
    let demo_background = crate::demo::background();
    let rx = if demo_background.is_some() { async_channel::bounded(1).1 } else { portal::grab_blocking_on(&services.rt) };
    let app = app.clone();
    glib::spawn_future_local(async move {
        let result = async {
            let full = match demo_background {
                // Modo de demostración: imagen fija en lugar de la pantalla real.
                Some(path) => image::open(&path)?.to_rgba8(),
                None => {
                    let path = rx.recv().await??;
                    tracing::info!("portal respondió en {} ms", started.elapsed().as_millis());
                    slice::load_and_delete(&path)?
                }
            };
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
            if let Some(scene) = crate::demo::scene() {
                session.apply_demo_scene(&scene?);
            }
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

/// Abre (o presenta) la ventana de la interfaz; `edit` = captura a abrir en el Editor.
fn open_window(app: &adw::Application, services: Rc<Services>, edit: Option<i64>) {
    let open = match edit {
        Some(id) => crate::ui::window::Open::Edit(id),
        None => crate::ui::window::Open::LastTab,
    };
    crate::ui::window::MainWindow::present(app, services, open);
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
