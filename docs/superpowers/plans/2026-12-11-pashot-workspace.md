# pashot — Bloque 1: workspace y núcleo común Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Separar pashot en un workspace (`pashot-core` sin interfaz + `pashot-gtk` para Linux) sin ningún cambio visible en Linux, y probar el núcleo en Linux, Windows y macOS en GitHub Actions.

**Architecture:** Los módulos sin GTK pasan tal cual (con `git mv`) a `crates/pashot-core`; el aplanado de anotaciones se inyecta con el rasgo `Flattener` (Cairo en Linux). `crates/pashot-gtk` contiene el binario `pashot` actual y depende del núcleo.

**Tech Stack:** el actual; GitHub Actions (`ubuntu-latest`, `windows-latest`, `macos-latest`).

**Spec:** `docs/superpowers/specs/2026-12-11-pashot-multiplataforma-design.md` (sección "Orden de trabajo", punto 1).

## Global Constraints

- Ningún cambio de comportamiento en Linux: mismo binario `pashot`, mismas rutas, mismo formato de datos, mismas 98 pruebas (repartidas entre crates) en verde.
- Commits **sin** `Co-Authored-By` de Claude.
- Disco local ~450 MB: solo `cargo test --release` / `cargo build --release`; no compilar otros targets en local.
- `install.sh` sigue funcionando con `git pull && ./install.sh` (instala `crates/pashot-gtk`).
- `pashot-core` no puede depender de gtk4, gdk, cairo, pango, libadwaita ni ashpd.

## Review Focus

1. **Usuario que actualiza con `git pull && ./install.sh`**: debe instalar y arrancar igual que antes. → Task 3 lo ejecuta.
2. **Capturas guardadas antes de la reestructuración**: se siguen abriendo y editando (mismo esquema y JSON). → sin cambios de formato; test `load_phase1_capture_roundtrip` se mantiene.
3. **CI en Windows/macOS**: el núcleo debe compilar y pasar las pruebas sin GTK (rutas con `\`, separadores, zonas horarias). → Task 3.

---

## File Structure

```
Cargo.toml                         [workspace] members = crates/*, [profile.*] (movidos aquí)
crates/pashot-core/Cargo.toml      anyhow chrono directories image rusqlite serde serde_json toml tracing; dev: tempfile
crates/pashot-core/src/lib.rs      APP_ID, APP_NAME, BIN_NAME, Flattener; pub mod …
crates/pashot-core/src/{geometry,db,paths,config,history_model,editor_model,save,demo}.rs
crates/pashot-core/src/annotate/{mod,model,tools}.rs
crates/pashot-core/src/overlay/{mod,state}.rs
crates/pashot-core/src/capture/{mod,slice}.rs
crates/pashot-gtk/Cargo.toml       [[bin]] name = "pashot"; depende de pashot-core + gtk4 libadwaita ashpd …
crates/pashot-gtk/src/…            el resto (main, app, setup, shortcuts, capture/portal, overlay/{keys,session,toolbar,view}, annotate/render, ui/*)
install.sh, README.md, .github/workflows/ci.yml
```

---

### Task 1: Núcleo `pashot-core` con `Flattener`

**Files:** Create `Cargo.toml` (workspace), `crates/pashot-core/{Cargo.toml,src/lib.rs}`; `git mv` de los módulos listados; Modify `save.rs`, `editor_model.rs`, `history_model.rs` (tests).

**Interfaces — Produces:**
- `pashot_core::{APP_ID, APP_NAME, BIN_NAME}` (mismos valores).
- `pub trait Flattener { fn flatten(&self, base: &image::RgbaImage, doc: &annotate::model::Document) -> anyhow::Result<image::RgbaImage>; }`
- `save::save_capture(db, root, thumbs, original, doc, monitor, now, flattener: &dyn Flattener)` (nuevo último parámetro).
- `EditorSession::save(&mut self, db, thumbs, now, flattener: &dyn Flattener)`, `EditorSession::current_image(&self, flattener: &dyn Flattener)`.
- `#[cfg(test)] pub struct TestFlattener` en `lib.rs` (Counter → cuadrado relleno de lado 2·`counter_radius`, Rect → borde de 4 px; resto sin dibujar) para las pruebas del núcleo.
- Las referencias `crate::APP_NAME` etc. en los módulos movidos pasan a `crate::` del núcleo (mismos nombres).

- [ ] **Step 1:** crear workspace y crate; `git mv` de `geometry.rs db.rs paths.rs config.rs history_model.rs editor_model.rs save.rs demo.rs annotate/model.rs annotate/tools.rs overlay/state.rs capture/slice.rs`.
- [ ] **Step 2:** adaptar `save`/`editor_model` al rasgo y las pruebas al `TestFlattener` (las aserciones de píxeles siguen: contador en (150,50) → píxel (163,50) no blanco).
- [ ] **Step 3:** `cargo test --release -p pashot-core` → PASS (todas las pruebas movidas).
- [ ] **Step 4:** commit `refactor: extract pashot-core (UI-free logic) with a Flattener trait`.

### Task 2: `pashot-gtk` (Linux) sobre el núcleo

**Files:** `git mv src crates/pashot-gtk/src`; Create `crates/pashot-gtk/Cargo.toml`; Modify imports (`crate::geometry` → `pashot_core::geometry`, etc.), `annotate/render.rs` (`pub struct CairoFlattener; impl Flattener`), llamadas a `save_capture` / `EditorSession::{save,current_image}` con `&CairoFlattener`.

- [ ] **Step 1:** mover y ajustar imports (módulos re-exportados donde convenga para minimizar cambios).
- [ ] **Step 2:** `cargo build --release` sin avisos; `cargo test --release --workspace` → PASS, mismo total de pruebas que antes (98).
- [ ] **Step 3:** commit `refactor: Linux GTK app as pashot-gtk on top of pashot-core`.

### Task 3: Instalador, documentación, CI y verificación en Linux

**Files:** Modify `install.sh` (`cargo install --path crates/pashot-gtk --locked`), `README.md` (sección Desarrollo: estructura de crates, `cargo test --workspace`); Create `.github/workflows/ci.yml`.

- CI: job `core` en matriz `ubuntu-latest`, `windows-latest`, `macos-latest`: `cargo test -p pashot-core --release`. (El crate GTK necesita libadwaita ≥ 1.7, que no traen los runners; no se compila en CI en este bloque.)

- [ ] **Step 1:** cambios; `bash -n install.sh`.
- [ ] **Step 2:** `./install.sh` en local → instala, configura y arranca; `pashot capture` y `pashot history` funcionan; log sin errores.
- [ ] **Step 3:** commit `build: install from the workspace; CI tests the core on Linux, Windows and macOS`; push; comprobar que el workflow pasa en los tres sistemas.
- [ ] **Step 4:** el usuario verifica en GNOME que todo sigue igual (captura, historial, editor, ajustes). Hasta su visto bueno no empieza el Bloque 2.
