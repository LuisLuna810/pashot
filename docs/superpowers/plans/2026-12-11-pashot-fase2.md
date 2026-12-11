# pashot — Fase 2 (interfaz) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ventana de pashot (atajo propio) con pestañas Historial y Editor, bandeja de recientes, ajustes de atajos y "abrir tras capturar".

**Architecture:** Todo en el proceso residente. Lógica pura y testeable en módulos sin GTK (`config`, `history` en `db`, `shortcuts`, `editor_model`); capa GTK fina en `src/ui/`. La barra de herramientas de la superposición se reutiliza en el Editor. El editor reutiliza `ToolState`/`Document`/`render`.

**Tech Stack:** lo de la fase 1 + `toml` 0.9, libadwaita feature `v1_7`.

**Spec:** `docs/superpowers/specs/2026-12-11-pashot-fase2-design.md` (y la de fase 1 `2026-12-11-capturador-design.md`).

## Global Constraints

- App id `io.github.LuisLuna810.pashot`; binario `pashot`; constantes `crate::{APP_ID, APP_NAME, BIN_NAME}`.
- libadwaita ≥ 1.7 (feature `v1_7`), GTK ≥ 4.14. Sin red, sin privilegios.
- Pruebas siempre con `cargo test --release` (sin `target/debug` por falta de disco); `[profile.dev] debug = 0` se mantiene. Vigilar `df -h /` (≥ 500 MB libres antes de compilar).
- Atajo de la interfaz por defecto `<Shift><Super>h`, ruta gsettings `/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/pashot-history/`; atajo de captura en `…/pashot/` (existente).
- Config en `~/.config/pashot/config.toml`: `open_editor_after_capture = false`, `last_tab = "history"`, `window_width = 1100`, `window_height = 720`, `restore_gnome = []` (lista de `"schema key"` quitados a GNOME). Fichero ausente o inválido → valores por defecto + aviso en log.
- El `.orig.png` nunca se modifica. El portapapeles solo cambia con "Copiar".
- Toast de deshacer borrado: 5 s. Bandeja de recientes: 30 capturas. Búsqueda con retardo 200 ms.
- Etiquetas de día: "Hoy", "Ayer", y si no `"<díasemana> <d> de <mes>"` en español en minúsculas (`"martes 9 de diciembre"`), añadiendo `" de <año>"` si no es el año actual.
- Tooltips "Nombre (Tecla)", botones ≥ 36 px, iconos simbólicos, todo usable por teclado.
- La ventana sigue el tema del sistema; la superposición ya no llama a `set_color_scheme(ForceDark)`.

## Review Focus

1. **Editar y guardar una captura de la fase 1** (JSON v1 con coordenadas relativas al recorte): las anotaciones deben aparecer exactamente donde estaban. → test en Task 6 (`load_phase1_capture_roundtrip`).
2. **Archivo borrado fuera de pashot**: el Historial no debe fallar ni quedarse en blanco; el Editor ofrece "Quitar del historial". → test en Task 2 (`list_includes_rows_with_missing_files`) y Task 6 (`load_missing_original_is_error_not_panic`).
3. **Cerrar la ventana con un borrado pendiente o con cambios sin guardar**: el borrado se confirma; los cambios piden confirmación. → test en Task 3 (`commit_all_on_close`).
4. **Atajo con solo modificadores o tecla suelta** (p. ej. `a`, `Shift`): rechazado con mensaje; `Print` y `F1–F12` sí permitidos solos. → test en Task 4.
5. **Dos capturas en el mismo minuto y medianoche**: agrupación por día correcta en el límite 23:59/00:00 local. → test en Task 3 (`groups_split_at_local_midnight`).

---

## File Structure

```
src/config.rs              Config (serde/toml), load/save con defaults
src/db.rs                  + DateFilter, HistoryFilter, list, monitors, update_after_edit, delete
src/history_model.rs       agrupación por día (etiquetas), búsqueda normalizada, PendingDeletes
src/shortcuts.rs           acelerador desde tecla, validación, conflictos (puro) + lectura gsettings
src/setup.rs               + atajo de interfaz, desktop entry con acción, quitar/devolver a GNOME
src/editor_model.rs        EditorSession: carga, dirty, guardar; fit/mapeo de coordenadas
src/overlay/toolbar.rs     modo Overlay/Editor (acciones y estilo)
src/overlay/session.rs     sin ForceDark; tras guardar → app.edit(id) si config lo pide
src/ui/mod.rs
src/ui/window.rs           ventana, ViewSwitcher/ViewStack, toasts, tamaño/pestaña recordados
src/ui/history.rs          filtros, lista de días + WrapBox, menú contextual, estados vacíos
src/ui/editor.rs           lienzo, barra, guardar/copiar/borrar, aviso sin guardar, bandeja
src/ui/settings.rs         PreferencesDialog
src/ui/shortcut_dialog.rs  "Pulsa la nueva combinación"
src/app.rs                 acciones history / edit(id), activate→history, notificar refrescos
src/main.rs                subcomando History; setup --history-hotkey
install.sh, README.md
```

---

### Task 1: Configuración

**Files:** Create `src/config.rs`; Modify `Cargo.toml` (añadir `toml = "0.9"`; libadwaita feature `v1_7`), `src/main.rs` (`mod config;`)

**Interfaces — Produces:**
- `#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)] #[serde(default)] pub struct Config { pub open_editor_after_capture: bool, pub last_tab: Tab, pub window_width: i32, pub window_height: i32, pub restore_gnome: Vec<String> }` con `Default` según Global Constraints.
- `#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)] #[serde(rename_all = "lowercase")] pub enum Tab { History, Editor }`
- `Config::load_from(path: &Path) -> Config` (nunca falla), `Config::save_to(&self, path: &Path) -> anyhow::Result<()>` (crea directorio, escritura atómica: fichero temporal + rename), `config::path() -> anyhow::Result<PathBuf>` (`ProjectDirs::config_dir()/config.toml`).

- [ ] **Step 1: Tests que fallan**

```rust
#[test] fn defaults_when_missing() {
    let d = tempfile::tempdir().unwrap();
    let c = Config::load_from(&d.path().join("nope.toml"));
    assert_eq!(c, Config::default());
    assert!(!c.open_editor_after_capture);
    assert_eq!((c.window_width, c.window_height, c.last_tab), (1100, 720, Tab::History));
}
#[test] fn roundtrip_and_partial_file() {
    let d = tempfile::tempdir().unwrap(); let p = d.path().join("a/config.toml");
    let mut c = Config::default(); c.open_editor_after_capture = true; c.last_tab = Tab::Editor;
    c.save_to(&p).unwrap();
    assert_eq!(Config::load_from(&p), c);
    std::fs::write(&p, "open_editor_after_capture = true\n").unwrap();
    let partial = Config::load_from(&p);
    assert!(partial.open_editor_after_capture); assert_eq!(partial.window_width, 1100);
}
#[test] fn invalid_file_gives_defaults() {
    let d = tempfile::tempdir().unwrap(); let p = d.path().join("c.toml");
    std::fs::write(&p, "esto no es toml = = =").unwrap();
    assert_eq!(Config::load_from(&p), Config::default());
}
```

- [ ] **Step 2:** `cargo test --release config::` → FAIL. **Step 3:** implementar. **Step 4:** PASS (y suite completa). **Step 5:** commit `feat: persistent config`.

---

### Task 2: Consultas del historial en la BD

**Files:** Modify `src/db.rs`

**Interfaces — Produces:**
- `#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)] pub enum DateFilter { #[default] All, Today, Yesterday, Last7, Last30 }` con `fn range_ms(self, now: chrono::DateTime<chrono::Local>) -> Option<(i64, i64)>` → `[desde, hasta)` en ms; `All` → `None`. Hoy = 00:00 local de hoy..mañana 00:00; Ayer = ayer 00:00..hoy 00:00; Last7 = 00:00 de hace 6 días..mañana 00:00; Last30 = 00:00 de hace 29 días..mañana 00:00.
- `#[derive(Clone, Debug, Default, PartialEq)] pub struct HistoryFilter { pub date: DateFilter, pub monitor: Option<String> }` (la búsqueda de texto se aplica en Rust, Task 3).
- `Db::list(&self, f: &HistoryFilter, now: DateTime<Local>) -> anyhow::Result<Vec<CaptureRow>>` orden `created_at DESC, id DESC`.
- `Db::recent(&self, limit: usize) -> anyhow::Result<Vec<CaptureRow>>`.
- `Db::monitors(&self) -> anyhow::Result<Vec<String>>` distintos, ordenados, sin NULL.
- `Db::update_after_edit(&self, id: i64, annotations: &str, edited_at_ms: i64) -> anyhow::Result<()>`.
- `Db::delete(&self, id: i64) -> anyhow::Result<()>`.
- Quitar los `allow(dead_code)` de `CaptureRow`/`get`.

- [ ] **Step 1: Tests que fallan** (helper `insert_at(db, ms, monitor) -> i64` en tests)

```rust
fn noon(y: i32, m: u32, d: u32) -> chrono::DateTime<chrono::Local> { chrono::Local.with_ymd_and_hms(y, m, d, 12, 0, 0).unwrap() }
#[test] fn date_ranges() {
    let now = noon(2026, 12, 11);
    let day = |d: u32| chrono::Local.with_ymd_and_hms(2026, 12, d, 0, 0, 0).unwrap().timestamp_millis();
    assert_eq!(DateFilter::All.range_ms(now), None);
    assert_eq!(DateFilter::Today.range_ms(now), Some((day(11), day(12))));
    assert_eq!(DateFilter::Yesterday.range_ms(now), Some((day(10), day(11))));
    assert_eq!(DateFilter::Last7.range_ms(now), Some((day(5), day(12))));
}
#[test] fn list_filters_and_orders() {
    let db = Db::open_in_memory().unwrap(); let now = noon(2026, 12, 11);
    let a = insert_at(&db, noon(2026, 12, 11).timestamp_millis(), "DP-1");
    let b = insert_at(&db, noon(2026, 12, 10).timestamp_millis(), "HDMI-1");
    let c = insert_at(&db, noon(2026, 11, 1).timestamp_millis(), "DP-1");
    let ids = |f: HistoryFilter| db.list(&f, now).unwrap().iter().map(|r| r.id).collect::<Vec<_>>();
    assert_eq!(ids(HistoryFilter::default()), vec![a, b, c]);
    assert_eq!(ids(HistoryFilter { date: DateFilter::Today, monitor: None }), vec![a]);
    assert_eq!(ids(HistoryFilter { date: DateFilter::All, monitor: Some("DP-1".into()) }), vec![a, c]);
    assert_eq!(db.monitors().unwrap(), vec!["DP-1".to_string(), "HDMI-1".to_string()]);
    assert_eq!(db.recent(2).unwrap().iter().map(|r| r.id).collect::<Vec<_>>(), vec![a, b]);
}
#[test] fn list_includes_rows_with_missing_files() {     // Review Focus 2
    let db = Db::open_in_memory().unwrap();
    insert_at(&db, 1, "DP-1");   // rutas /c/a.png inexistentes
    assert_eq!(db.list(&HistoryFilter::default(), noon(2026, 12, 11)).unwrap().len(), 1);
}
#[test] fn update_and_delete() {
    let db = Db::open_in_memory().unwrap(); let id = insert_at(&db, 1, "DP-1");
    db.update_after_edit(id, "{\"version\":1,\"items\":[]}", 99).unwrap();
    assert_eq!(db.get(id).unwrap().edited_at_ms, Some(99));
    db.delete(id).unwrap(); assert!(db.get(id).is_err());
}
```

- [ ] **Step 2:** FAIL. **Step 3:** implementar (SQL con `WHERE (?1 IS NULL OR created_at >= ?1) AND (?2 IS NULL OR created_at < ?2) AND (?3 IS NULL OR monitor = ?3)`). **Step 4:** PASS. **Step 5:** commit `feat: history queries`.

---

### Task 3: Modelo del historial (días, búsqueda, borrados pendientes)

**Files:** Create `src/history_model.rs`

**Interfaces — Consumes:** `CaptureRow`, `Db::delete`. **Produces:**
- `pub fn day_label(day: chrono::NaiveDate, today: chrono::NaiveDate) -> String` (reglas de Global Constraints; días `["lunes","martes","miércoles","jueves","viernes","sábado","domingo"]`, meses en minúsculas).
- `pub struct DayGroup { pub day: chrono::NaiveDate, pub label: String, pub rows: Vec<CaptureRow> }`
- `pub fn group_by_day(rows: Vec<CaptureRow>, now: DateTime<Local>) -> Vec<DayGroup>` (conserva el orden de entrada; día = fecha local de `created_at_ms`).
- `pub fn normalize(s: &str) -> String` (minúsculas y sin tildes/diéresis: á→a, é→e, í→i, ó→o, ú→u, ü→u, ñ→n).
- `pub fn matches_search(row: &CaptureRow, query: &str) -> bool` — consulta vacía → true; cada palabra de la consulta debe aparecer (normalizada) en nombre de fichero + monitor + nota + fecha `"dd/mm/aaaa"`.
- `pub struct PendingDeletes { … }` con `new() -> Self`, `schedule(&mut self, row: CaptureRow)`, `undo(&mut self, id: i64) -> Option<CaptureRow>`, `is_pending(&self, id: i64) -> bool`, `commit(&mut self, db: &Db, id: i64) -> anyhow::Result<()>` (borra fila, `path`, `original_path`, `thumb_path`; ficheros ausentes no son error), `commit_all(&mut self, db: &Db) -> anyhow::Result<()>`.

- [ ] **Step 1: Tests que fallan**

```rust
#[test] fn labels() {
    let today = NaiveDate::from_ymd_opt(2026, 12, 11).unwrap();
    assert_eq!(day_label(today, today), "Hoy");
    assert_eq!(day_label(today.pred_opt().unwrap(), today), "Ayer");
    assert_eq!(day_label(NaiveDate::from_ymd_opt(2026, 12, 8).unwrap(), today), "martes 8 de diciembre");
    assert_eq!(day_label(NaiveDate::from_ymd_opt(2025, 1, 1).unwrap(), today), "miércoles 1 de enero de 2025");
}
#[test] fn groups_split_at_local_midnight() {               // Review Focus 5
    let at = |d, h, m| chrono::Local.with_ymd_and_hms(2026, 12, d, h, m, 0).unwrap().timestamp_millis();
    let rows = vec![row(3, at(11, 0, 0)), row(2, at(10, 23, 59)), row(1, at(10, 23, 59))];
    let g = group_by_day(rows, chrono::Local.with_ymd_and_hms(2026, 12, 11, 9, 0, 0).unwrap());
    assert_eq!(g.len(), 2);
    assert_eq!((g[0].label.as_str(), g[0].rows.len()), ("Hoy", 1));
    assert_eq!((g[1].label.as_str(), g[1].rows.len()), ("Ayer", 2));
}
#[test] fn search_ignores_case_and_accents() {
    let mut r = row(1, 0); r.note = Some("Canción del Día".into()); r.monitor = Some("DP-1".into());
    assert!(matches_search(&r, "cancion dia")); assert!(matches_search(&r, "dp-1"));
    assert!(matches_search(&r, "")); assert!(!matches_search(&r, "hdmi"));
}
#[test] fn pending_delete_undo_and_commit() {
    let dir = tempfile::tempdir().unwrap(); let db = Db::open_in_memory().unwrap();
    let r = saved_row(&db, dir.path());   // inserta y crea los 3 ficheros
    let mut p = PendingDeletes::new();
    p.schedule(r.clone()); assert!(p.is_pending(r.id));
    assert_eq!(p.undo(r.id).map(|x| x.id), Some(r.id)); assert!(!p.is_pending(r.id));
    p.schedule(r.clone()); p.commit(&db, r.id).unwrap();
    assert!(db.get(r.id).is_err()); assert!(!r.path.exists() && !r.original_path.exists());
}
#[test] fn commit_all_on_close() {                         // Review Focus 3
    let dir = tempfile::tempdir().unwrap(); let db = Db::open_in_memory().unwrap();
    let (a, b) = (saved_row(&db, &dir.path().join("a")), saved_row(&db, &dir.path().join("b")));
    let mut p = PendingDeletes::new(); p.schedule(a.clone()); p.schedule(b.clone());
    std::fs::remove_file(&b.path).unwrap();            // fichero ya ausente: no es error
    p.commit_all(&db).unwrap();
    assert!(db.get(a.id).is_err() && db.get(b.id).is_err());
}
```

- [ ] **Step 2:** FAIL. **Step 3:** implementar. **Step 4:** PASS. **Step 5:** commit `feat: history model (day groups, search, undoable delete)`.

---

### Task 4: Atajos (acelerador, validación, conflictos)

**Files:** Create `src/shortcuts.rs`

**Interfaces — Produces:**
- `pub fn accel_from_key(key: gdk::Key, mods: gdk::ModifierType) -> Result<String, AccelError>` — usa `gtk::accelerator_name(key.to_lower(), mods & (CONTROL|SHIFT|ALT|SUPER))`; `pub enum AccelError { OnlyModifiers, NeedsModifier }` con `Display` en español ("Pulsa también una tecla", "Añade Ctrl, Alt, Shift o Super"). Sin modificador solo se aceptan `Print` y `F1`–`F12`.
- `pub struct Binding { pub source: String /* "gnome" | "custom" */, pub schema: String, pub key: String, pub name: String, pub accels: Vec<String> }`
- `pub fn find_conflicts(accel: &str, bindings: &[Binding], own_paths: &[&str]) -> Vec<Binding>` — compara normalizando (`<Primary>`≡`<Control>`, orden de modificadores, mayúsculas) con `gtk::accelerator_parse`; ignora las entradas propias (`key` = ruta de pashot).
- `pub fn read_bindings() -> Vec<Binding>` (impuro: lee con `gsettings` los esquemas `org.gnome.shell.keybindings`, `org.gnome.desktop.wm.keybindings`, `org.gnome.settings-daemon.plugins.media-keys` — claves de tipo `as` o `s` — y los atajos personalizados con su `name`).
- `pub fn display_accel(accel: &str) -> String` → texto legible (`"<Shift><Super>s"` → `"Mayús+Super+S"`) con `gtk::accelerator_get_label`.

- [ ] **Step 1: Tests que fallan** (requieren inicializar nada de pantalla: `accelerator_name/parse` son puros)

```rust
use gdk::ModifierType as M;
#[test] fn accel_conversion_and_validation() {
    assert_eq!(accel_from_key(gdk::Key::S, M::SHIFT_MASK | M::SUPER_MASK).unwrap(), "<Shift><Super>s");
    assert_eq!(accel_from_key(gdk::Key::Print, M::empty()).unwrap(), "Print");
    assert_eq!(accel_from_key(gdk::Key::F5, M::empty()).unwrap(), "F5");
    assert!(matches!(accel_from_key(gdk::Key::a, M::empty()), Err(AccelError::NeedsModifier)));
    assert!(matches!(accel_from_key(gdk::Key::Shift_L, M::SHIFT_MASK), Err(AccelError::OnlyModifiers)));
}
#[test] fn conflicts_normalized_and_skip_own() {
    let b = |key: &str, a: &str| Binding { source: "custom".into(), schema: "s".into(), key: key.into(), name: key.into(), accels: vec![a.into()] };
    let all = vec![b("/x/custom0/", "<Super><Shift>S"), b("/x/pashot/", "<Shift><Super>s"), b("/x/custom1/", "<Control>t")];
    let c = find_conflicts("<Shift><Super>s", &all, &["/x/pashot/"]);
    assert_eq!(c.len(), 1); assert_eq!(c[0].key, "/x/custom0/");
    assert!(find_conflicts("<Primary>t", &all, &[]).iter().any(|x| x.key == "/x/custom1/"));
}
```

- [ ] **Step 2:** FAIL. **Step 3:** implementar. **Step 4:** PASS. **Step 5:** commit `feat: shortcut capture, validation and conflict detection`.

---

### Task 5: Lanzador, atajo de la interfaz, CLI y migración

**Files:** Modify `src/setup.rs`, `src/main.rs`, `src/app.rs`, `install.sh`

**Interfaces — Consumes:** `Config` (Task 1), `shortcuts` (Task 4). **Produces:**
- `setup::HISTORY_KEYBINDING_PATH` (Global Constraints), `setup::DEFAULT_HISTORY_HOTKEY = "<Shift><Super>h"`.
- `setup::desktop_entry(exec)` ahora: `Exec=<exe> history`, `Actions=capture;` y sección `[Desktop Action capture]` con `Name=Capturar`, `Exec=<exe> capture`.
- `setup::set_custom_binding(path: &str, name: &str, command: &str, binding: &str) -> anyhow::Result<()>` (añade a la lista si falta) y `setup::get_custom_binding(path: &str) -> Option<String>`; `run` usa ambos para captura y para interfaz (`name = "Pashot (interfaz)"`, `command = "<exe> history"`).
- `setup::take_from_gnome(schema: &str, key: &str, cfg: &mut Config) -> anyhow::Result<()>` (vacía la clave, añade `"schema key"` a `restore_gnome`) y `setup::give_back_to_gnome(entry: &str, cfg: &mut Config) -> anyhow::Result<()>` (`gsettings reset`, la quita de la lista). `run` usa `take_from_gnome` en lugar del código actual de `Print`.
- `setup::ensure_history_shortcut() -> anyhow::Result<bool>` — si `pashot-history` no está en la lista: lo crea con `DEFAULT_HISTORY_HOTKEY`, o con binding `""` si hay conflicto (`find_conflicts` no vacío). Llamado en `Services::init`.
- CLI: `Cmd::History`; `Cmd::Setup { hotkey, history_hotkey: String /* default "<Shift><Super>h" */, .. }`.
- `app`: acciones `history` y `edit` (parámetro `i64`); `command-line` reconoce `history`; `connect_activate` → `history` (activación por D-Bus desde el lanzador). **`pashot` sin argumentos (autoarranque) no abre ninguna ventana**: el manejador de `command-line` no llama a `activate` cuando no hay subcomando. Las ventanas se crean en Task 8 (de momento `history` solo registra en log).
- `install.sh`: `PASHOT_HISTORY_HOTKEY` (por defecto `<Shift><Super>h`) → `--history-hotkey`.

- [ ] **Step 1: Tests que fallan**

```rust
#[test] fn desktop_entry_opens_interface_with_capture_action() {
    let d = desktop_entry(Path::new("/b/pashot"));
    assert!(d.contains("Exec=/b/pashot history\n"));
    assert!(d.contains("Actions=capture;\n"));
    assert!(d.contains("[Desktop Action capture]\nName=Capturar\nExec=/b/pashot capture\n"));
}
#[test] fn restore_entry_format() {
    let mut c = Config::default();
    record_taken("org.gnome.shell.keybindings", "show-screenshot-ui", &mut c);
    record_taken("org.gnome.shell.keybindings", "show-screenshot-ui", &mut c);
    assert_eq!(c.restore_gnome, vec!["org.gnome.shell.keybindings show-screenshot-ui".to_string()]);
}
```
(`pub fn record_taken(schema, key, cfg)` es la parte pura de `take_from_gnome`.)

- [ ] **Step 2:** FAIL. **Step 3:** implementar. **Step 4:** PASS + `bash -n install.sh`. **Step 5:** commit `feat: interface shortcut, launcher action and history command`.

---

### Task 6: Modelo del editor

**Files:** Create `src/editor_model.rs`

**Interfaces — Consumes:** `Db`, `CaptureRow`, `Document`, `render::flatten`, `save::THUMB_SIZE`. **Produces:**
- `pub struct EditorSession { pub row: CaptureRow, pub original: image::RgbaImage, pub doc: Document, baseline: Vec<Annotation> }`
- `EditorSession::load(row: CaptureRow) -> anyhow::Result<EditorSession>` — error (no pánico) si falta el original o el JSON es inválido; anotaciones ausentes → documento vacío.
- `fn is_dirty(&self) -> bool` (items ≠ baseline).
- `fn save(&mut self, db: &Db, thumbs: &Path, now: DateTime<Local>) -> anyhow::Result<()>` — `flatten` → sobrescribe `row.path` (escritura a temporal + rename), regenera miniatura en `row.thumb_path` (o `thumbs/<id>.png`), `update_after_edit`, actualiza `row.edited_at_ms` y baseline. No toca `original_path`.
- `fn current_image(&self) -> anyhow::Result<image::RgbaImage>` (para Copiar sin guardar).
- `pub fn fit(img: (u32, u32), area: (f64, f64)) -> (f64, f64, f64)` → `(escala, offset_x, offset_y)`, escala = `min(area/img, 1.0)`, centrado.
- `pub fn widget_to_image(p: (f64, f64), fit: (f64, f64, f64)) -> (f64, f64)`.

- [ ] **Step 1: Tests que fallan**

```rust
#[test] fn load_phase1_capture_roundtrip() {                // Review Focus 1
    let dir = tempfile::tempdir().unwrap(); let db = Db::open_in_memory().unwrap();
    let img = image::RgbaImage::from_pixel(200, 100, image::Rgba([255, 255, 255, 255]));
    let mut doc = Document::default();
    doc.push(Annotation { shape: Shape::Rect { r: Rect { x: 10., y: 10., w: 50., h: 50. } }, style: Style::default() });
    let s = save_capture(&db, dir.path(), &dir.path().join("t"), &img, &doc, "DP-1", now()).unwrap();
    let mut ed = EditorSession::load(db.get(s.id).unwrap()).unwrap();
    assert_eq!(ed.doc.items, doc.items); assert!(!ed.is_dirty());
    ed.doc.push(Annotation { shape: Shape::Counter { at: (150., 50.), n: 1 }, style: Style::default() });
    assert!(ed.is_dirty());
    let orig_before = std::fs::read(&ed.row.original_path).unwrap();
    ed.save(&db, &dir.path().join("t"), now()).unwrap();
    assert!(!ed.is_dirty());
    assert_eq!(std::fs::read(&ed.row.original_path).unwrap(), orig_before);
    let row = db.get(s.id).unwrap();
    assert_eq!(Document::from_json(row.annotations.as_deref().unwrap()).unwrap().items.len(), 2);
    assert!(row.edited_at_ms.is_some());
    assert_ne!(image::open(&row.path).unwrap().to_rgba8().get_pixel(150, 50), &image::Rgba([255, 255, 255, 255]));
}
#[test] fn load_missing_original_is_error_not_panic() {     // Review Focus 2
    let db = Db::open_in_memory().unwrap();
    let id = db.insert(&NewCapture { path: "/no/a.png".into(), original_path: "/no/a.orig.png".into(), thumb_path: None,
        created_at_ms: 1, width: 1, height: 1, monitor: "DP-1".into(), annotations: "{\"version\":1,\"items\":[]}".into() }).unwrap();
    assert!(EditorSession::load(db.get(id).unwrap()).is_err());
}
#[test] fn fit_never_upscales_and_centers() {
    assert_eq!(fit((100, 50), (400., 400.)), (1.0, 150., 175.));
    assert_eq!(fit((2000, 1000), (1000., 1000.)), (0.5, 0., 250.));
    assert_eq!(widget_to_image((100., 300.), (0.5, 0., 250.)), (200., 100.));
}
```

- [ ] **Step 2:** FAIL. **Step 3:** implementar. **Step 4:** PASS. **Step 5:** commit `feat: editor model (load, dirty, save, fit)`.

---

### Task 7: Barra compartida y tema

**Files:** Modify `src/overlay/toolbar.rs`, `src/overlay/session.rs`

**Interfaces — Produces:**
- `pub enum ToolbarMode { Overlay, Editor }`; `Toolbar::new(mode, on_tool, on_action, on_style)`. En `Editor`: sin asa de arrastre, acciones `[Undo, Redo] … [Copy, Save, Delete]` con tooltips "Copiar (Ctrl+C)", "Guardar (Ctrl+S)", "Borrar (Supr)"; `ToolbarAction` gana `Delete`. En `Overlay`: igual que hoy. Clase CSS `capt-toolbar` solo en `Overlay` (colores oscuros explícitos); en `Editor` usa clases de libadwaita (`toolbar`) y colores del tema.
- `session.rs`: eliminar `prev_scheme` y `set_color_scheme`.

- [ ] **Step 1:** implementar. **Step 2:** `cargo build --release` sin avisos; `cargo test --release` PASS. **Step 3:** prueba manual: la superposición se ve igual que antes con el sistema en tema claro y en oscuro. **Step 4:** commit `refactor: shared toolbar with editor mode; overlay no longer forces dark theme`.

---

### Task 8: Ventana e Historial

**Files:** Create `src/ui/mod.rs`, `src/ui/window.rs`, `src/ui/history.rs`; Modify `src/app.rs`, `src/main.rs`

**Interfaces — Consumes:** Tasks 1–3, 5. **Produces:**
- `ui::window::MainWindow::present(app: &adw::Application, services: Rc<Services>, open: Open)` donde `pub enum Open { LastTab, Edit(i64) }`; una sola instancia (si existe, la presenta). `MainWindow::refresh_history(&self)`; el servicio la llama tras guardar una captura nueva (`Services` guarda `RefCell<Option<Weak<…>>>` de la ventana).
- Ventana: `adw::ApplicationWindow` con `adw::ToolbarView` → `adw::HeaderBar` (título = `adw::ViewSwitcher` con `adw::ViewStack` pestañas "history" (icono `view-grid-symbolic`, "Historial") y "editor" (`document-edit-symbolic`, "Editor"); botón ⚙ `emblem-system-symbolic` "Ajustes (Ctrl+,)"), contenido envuelto en `adw::ToastOverlay`. Tamaño y pestaña inicial desde `Config`; se guardan al cerrar. Al cerrar: `PendingDeletes::commit_all`.
- `ui::history::HistoryView` — barra: `gtk::SearchEntry` (retardo 200 ms), `adw::ToggleGroup` (Todas/Hoy/Ayer/7 días/30 días), `gtk::DropDown` de monitores ("Todos" + `Db::monitors`). Contenido: `gtk::ListView` sobre `gio::ListStore` de objetos día (`glib::BoxedAnyObject` con `DayGroup`) — cada fila: etiqueta del día + `adw::WrapBox` de celdas. Celda = `gtk::Button` (plano) con `gtk::Picture` 160×100 de la miniatura (icono `image-missing-symbolic` si falta el fichero), etiqueta "HH:MM · W×H", icono de lápiz si `edited_at`, tooltip "dd/mm/aaaa HH:MM · monitor". Clic → callback `on_open(id)`. `gtk::GestureClick` botón 3 / tecla Menú → `gtk::PopoverMenu` con acciones `Editar`, `Copiar imagen`, `Abrir con…` (`gtk::FileLauncher`), `Mostrar en carpeta` (`gtk::FileLauncher::open_containing_folder`), `Borrar`. `Supr`/`Ctrl+C` sobre la celda enfocada. Estados vacíos con `adw::StatusPage` (textos de la spec; "Quitar filtros").
- `app.rs`: acciones `history`/`edit` → `MainWindow::present`.

- [ ] **Step 1:** implementar. **Step 2:** `cargo build --release` sin avisos; `cargo test --release` PASS. **Step 3:** prueba manual (instalar y reiniciar servicio): `pashot history` abre la ventana; capturas agrupadas Hoy/Ayer; filtros y búsqueda; menú contextual (copiar y pegar en otra app, abrir, mostrar en carpeta); borrar → toast → Deshacer la devuelve; borrar y esperar 5 s → ficheros eliminados; cerrar ventana con borrado pendiente → eliminado; estado vacío con filtros sin resultados. **Step 4:** commit `feat: interface window with history tab`.

---

### Task 9: Pestaña Editor y bandeja de recientes

**Files:** Create `src/ui/editor.rs`; Modify `src/ui/window.rs`

**Interfaces — Consumes:** Tasks 6, 7, `ToolState`, `overlay::keys::map_key`, `render::paint`. **Produces:**
- `ui::editor::EditorView` con `open(id: i64)`, `has_unsaved() -> bool`, `save()`, `clear()`; callback `on_deleted(id)`.
- Lienzo `gtk::DrawingArea` (expande): fondo con el original vía `render::surface_from_rgba` escalado con `fit`, anotaciones con `render::paint` en coordenadas de imagen; eventos con `GestureDrag` + `widget_to_image` → `ToolState::{press,motion,release}`; teclado con `EventControllerKey` + `IMMulticontext` (igual que la superposición); `map_key` → `OverlayKey::Tool(k)` a `ToolState::key`; `Copy` (Ctrl+C) copia `current_image`; `SaveOnly` (Ctrl+S) guarda; `Cancel` (Esc) → `ToolState::key(Escape)`; `Enter` solo en texto (salto de línea); `Nudge` ignorado.
- Barra `Toolbar::new(ToolbarMode::Editor, …)` arriba; pie con `"dd/mm/aaaa HH:MM · monitor · W × H"` + `" · editada dd/mm HH:MM"` si procede.
- Bandeja: `gtk::ScrolledWindow` horizontal con `gtk::ListView` horizontal (`Db::recent(30)`), miniaturas 96×60, la abierta con clase `accent`; clic → `open(id)` (con aviso si hay cambios).
- Aviso sin guardar: `adw::AlertDialog` "¿Guardar los cambios?" con respuestas `discard` "Descartar" (destructive), `cancel` "Cancelar", `save` "Guardar" (suggested) — al abrir otra captura, al borrar y al cerrar la ventana (`close-request` devuelve `Stop` hasta resolver). Pestaña con "•" (`adw::ViewStackPage::set_needs_attention` o título "Editor •").
- Estado vacío `adw::StatusPage` "Elige una captura del Historial"; archivo ausente → `StatusPage` "El archivo ya no existe" + botón "Quitar del historial" (borrado con deshacer).
- Historial `on_open(id)` → `editor.open(id)` + cambiar a la pestaña Editor.

- [ ] **Step 1:** implementar. **Step 2:** build sin avisos; tests PASS. **Step 3:** prueba manual: abrir captura de la fase 1 → anotaciones en su sitio; dibujar con varias herramientas y teclas; tildes en Texto; Guardar → miniatura del Historial actualizada, lápiz visible, original intacto; Copiar sin guardar → pegar muestra los cambios; cambiar de captura con cambios → diálogo; cerrar ventana con cambios → diálogo; bandeja cambia de captura; borrar desde el editor → vuelve al Historial con Deshacer. **Step 4:** commit `feat: editor tab with recent captures tray`.

---

### Task 10: Ajustes y diálogo de atajos

**Files:** Create `src/ui/settings.rs`, `src/ui/shortcut_dialog.rs`; Modify `src/ui/window.rs`

**Interfaces — Consumes:** Tasks 1, 4, 5. **Produces:**
- `ui::settings::show(parent: &impl IsA<gtk::Widget>, services: Rc<Services>)` → `adw::PreferencesDialog` con una página "General": grupo "Atajos" (dos `adw::ActionRow` con `adw::ShortcutLabel` del atajo actual leído con `get_custom_binding`, o "Desactivado", y botón "Cambiar"), grupo "Comportamiento" (`adw::SwitchRow` "Abrir la interfaz tras capturar", subtítulo "Abre la captura en el Editor al terminar", ligado a `Config.open_editor_after_capture`, se guarda al cambiar), grupo "Almacenamiento" (`adw::ActionRow` con la ruta de capturas + botón "Abrir carpeta"). `Ctrl+,` lo abre.
- `ui::shortcut_dialog::ask(parent, title: &str, on_done: impl Fn(Option<String>))` — `adw::Dialog` "Pulsa la nueva combinación" (subtítulo "Esc para cancelar · Retroceso para desactivar"), `EventControllerKey` → `accel_from_key`; error → texto rojo bajo el título y sigue esperando; `Esc` → cancela; `Retroceso` sin modificadores → `Some("")`.
- Tras elegir: `find_conflicts(accel, &read_bindings(), &[KEYBINDING_PATH, HISTORY_KEYBINDING_PATH])`. Conflicto `custom` → `adw::AlertDialog` "«Mayús+Super+S» ya lo usa «nombre»" [Cancelar] [Usar de todos modos]. Conflicto `gnome` → [Cancelar] [Quitárselo a GNOME] → `take_from_gnome`. Luego `set_custom_binding`. Si la combinación anterior estaba en `restore_gnome` y ya no la usa ningún atajo de pashot → `adw::AlertDialog` "¿Devolver «…» a GNOME?" [No] [Devolver] → `give_back_to_gnome`.

- [ ] **Step 1:** implementar. **Step 2:** build sin avisos; tests PASS. **Step 3:** prueba manual: cambiar atajo de captura a `<Control><Shift>s` y comprobar que funciona y el anterior no; elegir una combinación usada por un atajo de terminal → aviso con su nombre; elegir `Print` → ofrece quitárselo a GNOME; volver a `<Shift><Super>s` → ofrece devolver `Print`; Retroceso desactiva; el interruptor persiste tras reiniciar el servicio. **Step 4:** commit `feat: settings dialog with shortcut capture`.

---

### Task 11: Abrir tras capturar, refrescos, documentación y aceptación

**Files:** Modify `src/overlay/session.rs`, `src/app.rs`, `README.md`

**Interfaces — Consumes:** todo lo anterior. **Produces:**
- `Session::finish`: tras guardar con éxito (CopyAndSave, SaveOnly, SaveAs), `app.activate_action("edit", Some(&id.to_variant()))` si `Config::load_from(config::path())` tiene `open_editor_after_capture`; en todo caso notificar `refresh_history` si la ventana existe.
- README: sección "La interfaz" (atajo `Shift+Super+H`, pestañas, editar, bandeja, borrar con deshacer, ajustes, "abrir tras capturar"), tabla de atajos del editor, `install.sh` con `PASHOT_HISTORY_HOTKEY`, `config.toml` en "Dónde se guarda todo", hoja de ruta con fase 2 marcada.

- [ ] **Step 1:** implementar. **Step 2:** build sin avisos; tests PASS. **Step 3:** prueba manual de aceptación: con la opción desactivada, capturar no abre nada; activarla → capturar + Enter abre el Editor con esa captura; con la ventana abierta en Historial, una captura nueva aparece sola; `./install.sh` en limpio registra ambos atajos; el lanzador "Pashot" del menú abre la interfaz y su acción "Capturar" captura. **Step 4:** commit `feat: open editor after capture, live refresh, docs`.
