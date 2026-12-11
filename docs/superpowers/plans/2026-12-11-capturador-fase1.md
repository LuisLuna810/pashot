# Capturador — Fase 1 (captura) Implementation Plan

> **Nota:** el proyecto se llamó «Capturador» durante el diseño y la fase 1; ahora se llama **pashot** (binario `pashot`, ID `io.github.LuisLuna810.pashot`, carpeta `~/Imágenes/Pashot`).

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Un binario `capturador` en Rust que, al pulsar un atajo de GNOME, congela los dos monitores, deja seleccionar y anotar en cualquiera de ellos con una barra de herramientas siempre visible, copia/guarda el resultado y lo registra (original + anotaciones reeditables + PNG final) en SQLite.

**Architecture:** `GtkApplication` de instancia única residente (id `io.github.capturador`); `capturador capture` reenvía la orden por D-Bus a la instancia viva. La captura se pide al portal Screenshot (`ashpd`, en un hilo tokio), se trocea por monitor y se muestra en una ventana a pantalla completa por monitor. Toda la lógica (geometría, colocación de barra, modelo de anotaciones, máquina de estados de interacción, guardado, BD) es Rust puro testeable; las capas GTK son finas.

**Tech Stack:** Rust estable, gtk4 0.11 (feature `v4_14`), libadwaita 0.9 (`v1_5`), ashpd 0.14 (tokio), tokio, async-channel, rusqlite 0.44 (`bundled`), image 0.25, serde/serde_json, chrono, clap 4, directories 6, anyhow, tracing + tracing-subscriber, tempfile (dev).

**Spec:** `docs/superpowers/specs/2026-12-11-capturador-design.md`

## Global Constraints

- Entorno objetivo: GNOME Shell 50 sobre Wayland, dos monitores 1920×1080 (`HDMI-1` en (0,0), `DP-1` en (1920,0)). Requiere `libgtk-4-dev libadwaita-1-dev` instalados por el usuario.
- ID de aplicación: `io.github.capturador`. Binario instalado con `cargo install --path .` en `~/.cargo/bin/capturador`.
- Capturas en `~/Imágenes/Capturador/AAAA/MM/AAAA-MM-DD_HH-MM-SS.png` (final) y `…_HH-MM-SS.orig.png` (original). Usar el directorio de imágenes XDG (`directories::UserDirs::picture_dir`), subcarpeta `Capturador`.
- Miniaturas en `~/.cache/capturador/thumbs/<id>.png`, lado mayor 320 px.
- BD en `~/.local/share/capturador/capturador.db`, migraciones con `PRAGMA user_version`.
- Captura por portal `org.freedesktop.portal.Screenshot` con `interactive=false`; nunca acceso directo a la pantalla.
- Una ventana a pantalla completa por monitor (`fullscreen_on_monitor`); la selección vive en el monitor donde empieza.
- Oscurecido de la superposición: negro al 40 %. Borde de selección y acento: `#0D9488`, 2 px.
- Margen de la barra respecto al borde del monitor y de la selección: 8 px. Botones ≥ 36×36 px.
- Teclas: R rect, E elipse, A flecha, L línea, P lápiz, M marcador, T texto, X pixelado, N contador; `Ctrl+Z` / `Ctrl+Shift+Z`; `Supr` borra anotación seleccionada; flechas mueven selección 1 px (`Shift` 10 px); `Enter`/`Ctrl+C` copiar+guardar+cerrar; `Ctrl+S` guardar sin copiar y cerrar; `Ctrl+Shift+S` "Guardar como" (+ historial) y cerrar, cancelar vuelve a la superposición; `Esc` primero deselecciona anotación, después cancela; `Enter` sin selección = monitor entero bajo el ratón.
- Sin red, sin privilegios. Transiciones ≤ 200 ms o ninguna.
- Iconos simbólicos de GNOME, tooltip "Nombre (Tecla)" en cada botón. Tema oscuro de libadwaita en la superposición.

## Review Focus

1. **Selección que ocupa el monitor entero (1920×1080) o toca un borde**: la barra debe quedar dentro del monitor y pulsable (va dentro de la selección). → test en Task 2.
2. **Selección en el monitor derecho (`DP-1`, offset x=1920)**: la imagen recortada debe ser la de ese monitor, no la del izquierdo ni desplazada. → test en Task 3.
3. **Teclear en la herramienta Texto**: las letras (R, E, A…) deben escribir texto, no cambiar de herramienta; `Esc` termina el texto sin cancelar la captura. → test en Task 5.
4. **Dos capturas dentro del mismo segundo**: no debe sobrescribirse ningún fichero. → test en Task 6.
5. **Selección degenerada (clic sin arrastrar, < 2 px)**: no debe crear una selección vacía ni guardar una imagen de 0 px; un clic simple no hace nada. → test en Task 5.

---

## File Structure

```
Cargo.toml
src/main.rs              CLI (clap): sin subcomando/daemon, capture, setup; arranca la app
src/app.rs               GtkApplication, instancia única, acciones "capture", hold() residente
src/paths.rs             rutas XDG y nombres de fichero sin colisión
src/geometry.rs          Rect/Size, mapeo lógico→píxel por monitor, colocación de la barra
src/db.rs                esquema, migraciones, insert/get de capturas
src/annotate/mod.rs      reexporta
src/annotate/model.rs    Annotation, Style, Document (undo/redo, selección, hit-test, serde)
src/annotate/render.rs   pintado Cairo de anotaciones + aplanado a RgbaImage
src/annotate/tools.rs    máquina de estados de herramientas (eventos puntero/tecla → Document)
src/capture/mod.rs
src/capture/portal.rs    petición ashpd → PathBuf del PNG completo
src/capture/slice.rs     carga PNG y recorta por monitor
src/overlay/mod.rs
src/overlay/state.rs     estado puro de la superposición: selección, monitor activo, acciones de salida
src/overlay/session.rs   crea una ventana por monitor, enruta eventos, finaliza
src/overlay/view.rs      DrawingArea por monitor: pinta fondo, oscurecido, selección, anotaciones
src/overlay/toolbar.rs   widgets de barra principal y de propiedades
src/save.rs              pipeline de guardado (original, final, miniatura, BD, portapapeles)
src/setup.rs             .desktop de autoarranque/lanzador e instrucciones de atajo
```

Tests unitarios en módulos `#[cfg(test)]` del mismo fichero.

---

### Task 1: Esqueleto del proyecto, CLI y rutas

**Files:**
- Create: `Cargo.toml`, `src/main.rs`, `src/paths.rs`, `.gitignore`

**Interfaces:**
- Produces:
  - `paths::captures_root() -> anyhow::Result<PathBuf>` (`<picture_dir>/Capturador`)
  - `paths::data_dir() -> anyhow::Result<PathBuf>`, `paths::cache_dir() -> anyhow::Result<PathBuf>` (`directories::ProjectDirs::from("io.github", "", "capturador")`)
  - `paths::capture_paths(root: &Path, at: chrono::NaiveDateTime) -> CapturePaths` donde `pub struct CapturePaths { pub final_png: PathBuf, pub original_png: PathBuf }`; si ya existe `final_png`, añade sufijo `-2`, `-3`… al nombre base (tanto final como original).
  - CLI: `enum Cmd { Daemon, Capture, Setup { hotkey: String } }` (`--hotkey`, por defecto `Print`, formato de GNOME, p. ej. `<Control><Shift>s`); sin subcomando = `Daemon`.

- [ ] **Step 1: `git init`, `cargo init --name capturador`, añadir dependencias del Tech Stack a `Cargo.toml`** (gtk4 `features=["v4_14"]`, libadwaita `features=["v1_5"]`, rusqlite `features=["bundled"]`, image `default-features=false, features=["png"]`, serde `features=["derive"]`, clap `features=["derive"]`, tokio `features=["rt-multi-thread","macros"]`; dev: tempfile). `.gitignore` con `/target`.

- [ ] **Step 2: Tests que fallan en `src/paths.rs`**

```rust
#[test]
fn capture_paths_layout() {
    let root = tempfile::tempdir().unwrap();
    let at = chrono::NaiveDate::from_ymd_opt(2026,12,11).unwrap().and_hms_opt(10,32,5).unwrap();
    let p = capture_paths(root.path(), at);
    assert_eq!(p.final_png, root.path().join("2026/12/2026-12-11_10-32-05.png"));
    assert_eq!(p.original_png, root.path().join("2026/12/2026-12-11_10-32-05.orig.png"));
}
#[test]
fn capture_paths_same_second_no_collision() {
    let root = tempfile::tempdir().unwrap();
    let at = chrono::NaiveDate::from_ymd_opt(2026,12,11).unwrap().and_hms_opt(10,32,5).unwrap();
    let p1 = capture_paths(root.path(), at);
    std::fs::create_dir_all(p1.final_png.parent().unwrap()).unwrap();
    std::fs::write(&p1.final_png, b"x").unwrap();
    let p2 = capture_paths(root.path(), at);
    assert_eq!(p2.final_png, root.path().join("2026/12/2026-12-11_10-32-05-2.png"));
    assert_eq!(p2.original_png, root.path().join("2026/12/2026-12-11_10-32-05-2.orig.png"));
}
```

- [ ] **Step 3: `cargo test paths` → FAIL** (no compila / función inexistente).
- [ ] **Step 4: Implementar `paths.rs` y `main.rs`** (clap parse; de momento cada `Cmd` imprime su nombre).
- [ ] **Step 5: `cargo test paths` → PASS; `cargo run -- capture` imprime `Capture`.**
- [ ] **Step 6: Commit** `feat: project skeleton, CLI and capture paths`

---

### Task 2: Geometría y colocación de la barra

**Files:**
- Create: `src/geometry.rs`

**Interfaces:**
- Produces:
  - `#[derive(Clone, Copy, Debug, PartialEq)] pub struct Rect { pub x: f64, pub y: f64, pub w: f64, pub h: f64 }` con `Rect::from_points(a:(f64,f64), b:(f64,f64)) -> Rect` (normaliza), `contains(&self,(f64,f64))->bool`, `clamp_to(&self, bounds: Rect) -> Rect`, `right()`, `bottom()`.
  - `pub struct Size { pub w: f64, pub h: f64 }`
  - `pub enum Orientation { Horizontal, Vertical }`
  - `pub struct Placement { pub rect: Rect, pub orientation: Orientation, pub inside: bool }`
  - `pub fn place_toolbar(sel: Rect, bar_h: Size, bar_v: Size, monitor: Rect, margin: f64) -> Placement` — `bar_h` es el tamaño en horizontal, `bar_v` en vertical. Coordenadas locales del monitor.
  - `pub fn monitor_pixel_rect(logical: Rect, layout: Rect, image_w: u32, image_h: u32) -> (u32,u32,u32,u32)` — `layout` es la unión lógica de todos los monitores; factor = `image_w / layout.w` (y `image_h / layout.h`); devuelve (x,y,w,h) en píxeles de la imagen del portal, redondeado y recortado a la imagen.

Algoritmo de `place_toolbar` (orden de preferencia, cada candidato debe caber entero dentro de `monitor` encogido por `margin`):
1. Horizontal debajo: `y = sel.bottom() + margin`, `x = sel.x` desplazado a la izquierda lo necesario para caber.
2. Horizontal encima: `y = sel.y - margin - bar_h.h`.
3. Vertical a la derecha: `x = sel.right() + margin`, `y = sel.y` desplazado para caber.
4. Vertical a la izquierda.
5. Dentro: horizontal, `y = sel.bottom() - margin - bar_h.h`, `x` como en 1 pero recortado a `monitor`; `inside = true`. Si la selección es más baja que la barra, igualmente se recorta al monitor (nunca fuera de pantalla).

- [ ] **Step 1: Tests que fallan**

```rust
const MON: Rect = Rect { x: 0.0, y: 0.0, w: 1920.0, h: 1080.0 };
const BH: Size = Size { w: 420.0, h: 44.0 };
const BV: Size = Size { w: 44.0, h: 420.0 };
fn inside_monitor(r: Rect) -> bool { r.x >= 8.0 && r.y >= 8.0 && r.right() <= 1912.0 && r.bottom() <= 1072.0 }

#[test] fn below_when_room() {
    let p = place_toolbar(Rect{x:100.,y:100.,w:500.,h:300.}, BH, BV, MON, 8.);
    assert_eq!(p.rect, Rect{x:100.,y:408.,w:420.,h:44.}); assert!(!p.inside);
}
#[test] fn above_when_selection_at_bottom() {
    let p = place_toolbar(Rect{x:100.,y:700.,w:500.,h:370.}, BH, BV, MON, 8.);
    assert_eq!(p.rect.y, 700. - 8. - 44.); assert!(!p.inside);
}
#[test] fn side_when_full_height() {
    let p = place_toolbar(Rect{x:200.,y:0.,w:1000.,h:1080.}, BH, BV, MON, 8.);
    assert!(matches!(p.orientation, Orientation::Vertical)); assert_eq!(p.rect.x, 1208.);
    assert!(inside_monitor(p.rect));
}
#[test] fn inside_when_fullscreen_selection() {   // Review Focus 1
    let p = place_toolbar(MON, BH, BV, MON, 8.);
    assert!(p.inside); assert!(inside_monitor(p.rect));
    assert_eq!(p.rect.bottom(), 1080. - 8.);
}
#[test] fn shifted_left_at_right_edge() {
    let p = place_toolbar(Rect{x:1800.,y:100.,w:100.,h:100.}, BH, BV, MON, 8.);
    assert!(inside_monitor(p.rect)); assert_eq!(p.rect.right(), 1912.);
}
#[test] fn monitor_pixel_rect_right_monitor() {
    let layout = Rect{x:0.,y:0.,w:3840.,h:1080.};
    assert_eq!(monitor_pixel_rect(Rect{x:1920.,y:0.,w:1920.,h:1080.}, layout, 3840, 1080), (1920,0,1920,1080));
    assert_eq!(monitor_pixel_rect(Rect{x:1920.,y:0.,w:1920.,h:1080.}, layout, 7680, 2160), (3840,0,3840,2160));
}
```

- [ ] **Step 2: `cargo test geometry` → FAIL.**
- [ ] **Step 3: Implementar `geometry.rs`.**
- [ ] **Step 4: `cargo test geometry` → PASS.**
- [ ] **Step 5: Commit** `feat: geometry and always-visible toolbar placement`

---

### Task 3: Captura por portal y troceado por monitor

**Files:**
- Create: `src/capture/mod.rs`, `src/capture/portal.rs`, `src/capture/slice.rs`

**Interfaces:**
- Consumes: `geometry::{Rect, monitor_pixel_rect}`.
- Produces:
  - `capture::portal::register_host_app() -> anyhow::Result<()>` — `ashpd::register_host_app("io.github.capturador")` (para que GNOME recuerde el permiso de captura); se llama una vez al arrancar, error solo se registra en log.
  - `capture::portal::grab_full_desktop() -> anyhow::Result<PathBuf>` — async; `Screenshot::request().interactive(false).modal(false).send().await?.response()?` → `uri` a ruta local.
  - `capture::portal::grab_blocking_on(rt: &tokio::runtime::Runtime) -> async_channel::Receiver<anyhow::Result<PathBuf>>` — lanza en el runtime tokio y entrega por canal para consumirlo desde el bucle de glib (`glib::spawn_future_local`).
  - `pub struct MonitorShot { pub connector: String, pub logical: Rect, pub image: image::RgbaImage }`
  - `capture::slice::slice_by_monitors(full: &image::RgbaImage, monitors: &[(String, Rect)]) -> Vec<MonitorShot>` — `layout` = unión de los `Rect`; usa `monitor_pixel_rect`.
  - `capture::slice::load_and_delete(path: &Path) -> anyhow::Result<image::RgbaImage>` — decodifica y borra el PNG temporal del portal.

- [ ] **Step 1: Test que falla en `slice.rs`** (Review Focus 2)

```rust
#[test]
fn right_monitor_gets_right_half() {
    let mut full = image::RgbaImage::new(3840, 1080);
    for (x, _, px) in full.enumerate_pixels_mut() {
        *px = if x < 1920 { image::Rgba([255,0,0,255]) } else { image::Rgba([0,0,255,255]) };
    }
    let mons = vec![("HDMI-1".into(), Rect{x:0.,y:0.,w:1920.,h:1080.}),
                    ("DP-1".into(),   Rect{x:1920.,y:0.,w:1920.,h:1080.})];
    let shots = slice_by_monitors(&full, &mons);
    assert_eq!(shots[1].connector, "DP-1");
    assert_eq!(shots[1].image.dimensions(), (1920,1080));
    assert_eq!(shots[1].image.get_pixel(0,0), &image::Rgba([0,0,255,255]));
    assert_eq!(shots[0].image.get_pixel(1919,1079), &image::Rgba([255,0,0,255]));
}
```

- [ ] **Step 2: `cargo test slice` → FAIL.**
- [ ] **Step 3: Implementar `slice.rs` y `portal.rs`.**
- [ ] **Step 4: `cargo test slice` → PASS.**
- [ ] **Step 5: Prueba manual del portal**: añadir temporalmente a `Cmd::Capture` un `grab_full_desktop` que imprima la ruta y las dimensiones. Run: `cargo run -- capture`. Expected: la primera vez GNOME pide permiso; imprime una ruta y `3840x1080`. Repetir: no vuelve a pedir permiso (si lo pide siempre, anotarlo como bloqueante y avisar al usuario). Quitar el código temporal.
- [ ] **Step 6: Commit** `feat: portal screenshot and per-monitor slicing`

---

### Task 4: Modelo de anotaciones y render

**Files:**
- Create: `src/annotate/mod.rs`, `src/annotate/model.rs`, `src/annotate/render.rs`

**Interfaces:**
- Produces (coordenadas siempre en píxeles de la imagen original recortada; origen arriba-izquierda):
  - `#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)] pub struct Rgba(pub u8, pub u8, pub u8, pub u8)`
  - `#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)] pub struct Style { pub color: Rgba, pub width: f64, pub font_size: f64 }` — default: rojo `Rgba(229,57,53,255)`, width 4.0, font_size 24.0.
  - `#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)] #[serde(tag = "kind")] pub enum Shape { Rect{r: Rect}, Ellipse{r: Rect}, Arrow{a:(f64,f64), b:(f64,f64)}, Line{a:(f64,f64), b:(f64,f64)}, Pen{points: Vec<(f64,f64)>}, Marker{points: Vec<(f64,f64)>}, Text{at:(f64,f64), text: String}, Pixelate{r: Rect}, Counter{at:(f64,f64), n: u32} }` (`Rect` de geometry con serde derive)
  - `pub struct Annotation { pub shape: Shape, pub style: Style }` (serde)
  - `pub struct Document { pub items: Vec<Annotation>, pub selected: Option<usize>, undo: Vec<Vec<Annotation>>, redo: Vec<Vec<Annotation>> }` con:
    `push(&mut self, a: Annotation)`, `update(&mut self, idx: usize, a: Annotation)`, `remove_selected(&mut self) -> bool`, `translate(&mut self, idx: usize, dx: f64, dy: f64)`, `undo(&mut self) -> bool`, `redo(&mut self) -> bool`, `hit_test(&self, p:(f64,f64), tolerance: f64) -> Option<usize>` (de arriba abajo, el último dibujado gana), `next_counter(&self) -> u32` (máx n + 1, empieza en 1), `to_json(&self) -> String`, `from_json(s: &str) -> anyhow::Result<Document>`.
    Toda mutación guarda snapshot en `undo` y vacía `redo`. JSON: `{"version":1,"items":[...]}`.
  - `render::paint(cr: &cairo::Context, base: &image::RgbaImage, doc: &Document)` — pinta las anotaciones (no la base). Flecha: línea + cabeza triangular rellena de lado `max(12, 4*width)`. Marcador: trazo de ancho `max(16, 4*width)` con alpha 0.35. Texto: Pango, fuente "Sans", `font_size`. Contador: círculo relleno de radio `font_size*0.75` con número blanco centrado. Pixelado: bloques de `max(8, w/20)` px muestreando `base`.
  - `render::flatten(base: &image::RgbaImage, doc: &Document) -> anyhow::Result<image::RgbaImage>` — `cairo::ImageSurface` ARGB32 con la base, `paint`, y vuelta a RGBA (desmultiplicar alpha, BGRA→RGBA).

- [ ] **Step 1: Tests que fallan en `model.rs`**

```rust
fn rect(x:f64,y:f64,w:f64,h:f64) -> Annotation { Annotation{ shape: Shape::Rect{ r: Rect{x,y,w,h} }, style: Style::default() } }
#[test] fn undo_redo_roundtrip() {
    let mut d = Document::default(); d.push(rect(0.,0.,10.,10.)); d.push(rect(5.,5.,10.,10.));
    assert!(d.undo()); assert_eq!(d.items.len(), 1);
    assert!(d.redo()); assert_eq!(d.items.len(), 2);
    d.undo(); d.push(rect(1.,1.,1.,1.)); assert!(!d.redo());
}
#[test] fn hit_test_topmost_and_stroke() {
    let mut d = Document::default(); d.push(rect(0.,0.,100.,100.)); d.push(rect(50.,50.,100.,100.));
    assert_eq!(d.hit_test((50.,60.), 4.), Some(1));
    assert_eq!(d.hit_test((2.,30.), 4.), Some(0));
    assert_eq!(d.hit_test((300.,300.), 4.), None);
}
#[test] fn counter_increments() {
    let mut d = Document::default(); assert_eq!(d.next_counter(), 1);
    d.push(Annotation{ shape: Shape::Counter{ at:(1.,1.), n: 1 }, style: Style::default() });
    assert_eq!(d.next_counter(), 2);
}
#[test] fn json_roundtrip() {
    let mut d = Document::default(); d.push(rect(1.,2.,3.,4.));
    d.push(Annotation{ shape: Shape::Text{ at:(5.,5.), text:"hola ñ".into() }, style: Style::default() });
    let back = Document::from_json(&d.to_json()).unwrap();
    assert_eq!(back.items, d.items);
    assert!(d.to_json().contains("\"version\":1"));
}
```

Hit-test de `Rect`/`Ellipse`: cerca del borde (± tolerance + width/2) o dentro si el punto está a menos de tolerance del borde; `Pen/Marker/Line/Arrow`: distancia a segmentos; `Text`/`Counter`/`Pixelate`: dentro de su caja.

- [ ] **Step 2: Test que falla en `render.rs`**

```rust
#[test] fn flatten_draws_rect_border_only() {
    let base = image::RgbaImage::from_pixel(100, 100, image::Rgba([255,255,255,255]));
    let mut d = Document::default();
    d.push(Annotation{ shape: Shape::Rect{ r: Rect{x:10.,y:10.,w:50.,h:50.} },
        style: Style{ color: Rgba(0,0,255,255), width: 4.0, font_size: 24.0 } });
    let out = flatten(&base, &d).unwrap();
    assert_eq!(out.get_pixel(10, 30), &image::Rgba([0,0,255,255]));
    assert_eq!(out.get_pixel(35, 35), &image::Rgba([255,255,255,255]));
    assert_eq!(out.dimensions(), (100,100));
}
```

- [ ] **Step 3: `cargo test annotate` → FAIL.**
- [ ] **Step 4: Implementar `model.rs` y `render.rs`** (cairo/pango vía `gtk4::cairo` y `gtk4::pango` + `pangocairo`).
- [ ] **Step 5: `cargo test annotate` → PASS.**
- [ ] **Step 6: Commit** `feat: editable annotation model, JSON and cairo render`

---

### Task 5: Máquina de estados de herramientas y de la superposición

**Files:**
- Create: `src/annotate/tools.rs`, `src/overlay/mod.rs`, `src/overlay/state.rs`

**Interfaces:**
- Consumes: `Document`, `Annotation`, `Shape`, `Style`, `Rect`.
- Produces:
  - `pub enum Tool { Select, Rect, Ellipse, Arrow, Line, Pen, Marker, Text, Pixelate, Counter }` + `Tool::from_key(c: char) -> Option<Tool>` (r,e,a,l,p,m,t,x,n).
  - `pub struct ToolState { pub tool: Tool, pub style: Style, drag: Option<…>, pub editing_text: Option<usize> }` con
    `press(&mut self, doc: &mut Document, p:(f64,f64))`, `motion(&mut self, doc: &mut Document, p:(f64,f64))`, `release(&mut self, doc: &mut Document, p:(f64,f64))`,
    `key(&mut self, doc: &mut Document, k: Key) -> KeyResult` donde `pub enum Key { Char(char), Backspace, Delete, Escape, Enter, Undo, Redo }` y `pub enum KeyResult { Consumed, NotHandled }`.
    Reglas: con `editing_text = Some`, `Char` añade al texto, `Backspace` borra, `Enter` inserta salto de línea, `Escape` termina edición (Consumed); nada cambia de herramienta. Sin edición: `Char` que sea tecla de herramienta → cambia `tool` (Consumed); `Delete` → `remove_selected`; `Undo/Redo`. En `Tool::Select`, press sobre una anotación la selecciona y arrastrar la traslada; `Escape` con selección la quita (Consumed); sin selección → `NotHandled`. Formas con arrastre < 2 px en ambos ejes se descartan (salvo Text, Counter).
    Este `ToolState` es el componente compartido que reutilizará el editor del historial (fase 2): no debe depender de GTK.
  - `overlay::state::OverlayState { pub monitors: Vec<Rect>, pub active: Option<usize>, pub selection: Option<Rect>, pub doc: Document, pub tools: ToolState, phase: Phase }` (coordenadas de `selection` locales al monitor activo; `doc` en coordenadas locales a la selección, en píxeles de imagen).
    `pointer_press(&mut self, mon: usize, p:(f64,f64))`, `pointer_motion(..)`, `pointer_release(..)`, `key(&mut self, k: OverlayKey, pointer_monitor: usize) -> Outcome`.
    `pub enum OverlayKey { Tool(Key), Copy, SaveOnly, SaveAs, Cancel, Nudge{dx: f64, dy: f64} }`
    `pub enum Outcome { Continue, Finish(FinishAction), Abort }`, `pub enum FinishAction { CopyAndSave, SaveOnly, SaveAs }`.
    Reglas: antes de tener selección, arrastrar crea selección en ese monitor (`active = mon`); pulsar en otro monitor descarta selección y documento. Con selección: press en tirador (8 px alrededor de esquinas/lados) redimensiona; press dentro con `Tool::Select` y sin anotación debajo mueve la selección; en otro caso se delega en `tools` con coordenadas trasladadas a la selección. Selección < 2 px se descarta. `Copy` sin selección → selección = monitor entero de `pointer_monitor` y `Finish(CopyAndSave)`. `Cancel` primero se ofrece a `tools.key(Escape)`; si `NotHandled` → `Abort`. `Nudge` mueve la selección sin salir del monitor.

- [ ] **Step 1: Tests que fallan**

```rust
// tools.rs
#[test] fn text_tool_letters_do_not_switch_tool() {        // Review Focus 3
    let mut d = Document::default(); let mut t = ToolState::new(Tool::Text);
    t.press(&mut d, (10.,10.)); t.release(&mut d, (10.,10.));
    for c in "rea".chars() { assert!(matches!(t.key(&mut d, Key::Char(c)), KeyResult::Consumed)); }
    assert!(matches!(t.tool, Tool::Text));
    assert!(matches!(&d.items[0].shape, Shape::Text{ text, .. } if text == "rea"));
    assert!(matches!(t.key(&mut d, Key::Escape), KeyResult::Consumed));
    assert!(t.editing_text.is_none());
    assert!(matches!(t.key(&mut d, Key::Char('r')), KeyResult::Consumed));
    assert!(matches!(t.tool, Tool::Rect));
}
#[test] fn tiny_drag_creates_nothing() {
    let mut d = Document::default(); let mut t = ToolState::new(Tool::Rect);
    t.press(&mut d,(5.,5.)); t.motion(&mut d,(6.,6.)); t.release(&mut d,(6.,6.));
    assert!(d.items.is_empty());
}
#[test] fn select_and_move_annotation() {
    let mut d = Document::default(); let mut t = ToolState::new(Tool::Rect);
    t.press(&mut d,(0.,0.)); t.motion(&mut d,(50.,50.)); t.release(&mut d,(50.,50.));
    t.tool = Tool::Select;
    t.press(&mut d,(0.,25.)); t.motion(&mut d,(10.,25.)); t.release(&mut d,(10.,25.));
    assert!(matches!(d.items[0].shape, Shape::Rect{ r } if r.x == 10.));
    assert!(d.undo()); assert!(matches!(d.items[0].shape, Shape::Rect{ r } if r.x == 0.));
}

// state.rs
fn two_mons() -> OverlayState { OverlayState::new(vec![Rect{x:0.,y:0.,w:1920.,h:1080.}, Rect{x:1920.,y:0.,w:1920.,h:1080.}]) }
#[test] fn click_without_drag_makes_no_selection() {         // Review Focus 5
    let mut s = two_mons(); s.pointer_press(1,(100.,100.)); s.pointer_release(1,(100.,100.));
    assert!(s.selection.is_none());
}
#[test] fn selection_on_second_monitor() {
    let mut s = two_mons(); s.pointer_press(1,(100.,100.)); s.pointer_motion(1,(400.,300.)); s.pointer_release(1,(400.,300.));
    assert_eq!(s.active, Some(1)); assert_eq!(s.selection, Some(Rect{x:100.,y:100.,w:300.,h:200.}));
}
#[test] fn pressing_other_monitor_resets() {
    let mut s = two_mons(); s.pointer_press(1,(100.,100.)); s.pointer_motion(1,(400.,300.)); s.pointer_release(1,(400.,300.));
    s.pointer_press(0,(10.,10.)); s.pointer_motion(0,(60.,60.)); s.pointer_release(0,(60.,60.));
    assert_eq!(s.active, Some(0)); assert!(s.doc.items.is_empty());
}
#[test] fn enter_without_selection_takes_monitor_under_pointer() {
    let mut s = two_mons();
    assert!(matches!(s.key(OverlayKey::Copy, 1), Outcome::Finish(FinishAction::CopyAndSave)));
    assert_eq!(s.active, Some(1)); assert_eq!(s.selection, Some(Rect{x:0.,y:0.,w:1920.,h:1080.}));
}
#[test] fn escape_deselects_then_aborts() {
    let mut s = two_mons(); s.pointer_press(0,(0.,0.)); s.pointer_motion(0,(500.,500.)); s.pointer_release(0,(500.,500.));
    s.tools.tool = Tool::Rect; s.pointer_press(0,(10.,10.)); s.pointer_motion(0,(100.,100.)); s.pointer_release(0,(100.,100.));
    s.doc.selected = Some(0);
    assert!(matches!(s.key(OverlayKey::Cancel, 0), Outcome::Continue));
    assert!(matches!(s.key(OverlayKey::Cancel, 0), Outcome::Abort));
}
```

- [ ] **Step 2: `cargo test tools state` → FAIL.**
- [ ] **Step 3: Implementar `tools.rs` y `state.rs`.**
- [ ] **Step 4: `cargo test` → PASS (todo).**
- [ ] **Step 5: Commit** `feat: tool and overlay state machines`

---

### Task 6: Base de datos y pipeline de guardado

**Files:**
- Create: `src/db.rs`, `src/save.rs`

**Interfaces:**
- Consumes: `paths::{capture_paths, captures_root, data_dir, cache_dir}`, `render::flatten`, `Document::to_json`.
- Produces:
  - `pub struct Db(rusqlite::Connection)`; `Db::open(path: &Path) -> anyhow::Result<Db>`, `Db::open_in_memory() -> anyhow::Result<Db>` (ambos migran).
  - Esquema v1 exactamente el de la spec: `captures(id INTEGER PRIMARY KEY, path TEXT NOT NULL, thumb_path TEXT, created_at INTEGER NOT NULL, width INTEGER, height INTEGER, monitor TEXT, app_id TEXT, window_title TEXT, note TEXT, original_path TEXT NOT NULL, annotations TEXT, edited_at INTEGER)` + índices `idx_captures_created_at`, `idx_captures_app_id`; `PRAGMA user_version = 1`.
  - `pub struct NewCapture { pub path: PathBuf, pub original_path: PathBuf, pub thumb_path: Option<PathBuf>, pub created_at_ms: i64, pub width: u32, pub height: u32, pub monitor: String, pub annotations: String }`
  - `Db::insert(&self, c: &NewCapture) -> anyhow::Result<i64>`, `Db::set_thumb(&self, id: i64, p: &Path) -> anyhow::Result<()>`, `Db::get(&self, id: i64) -> anyhow::Result<CaptureRow>` (`CaptureRow` con todos los campos).
  - `pub struct SavedCapture { pub id: i64, pub final_png: PathBuf, pub image: image::RgbaImage }`
  - `save::save_capture(db: &Db, root: &Path, thumbs: &Path, original: &image::RgbaImage, doc: &Document, monitor: &str, now: chrono::DateTime<chrono::Local>) -> anyhow::Result<SavedCapture>` — escribe `.orig.png`, `flatten` → `.png`, inserta fila, genera miniatura (`image::imageops::thumbnail`, lado mayor 320) en `thumbs/<id>.png`, `set_thumb`. Si falla tras escribir ficheros, no deja fila a medias (escribir ficheros primero, insertar al final de su parte).

- [ ] **Step 1: Tests que fallan**

```rust
// db.rs
#[test] fn migrates_to_v1() {
    let db = Db::open_in_memory().unwrap();
    let v: i64 = db.0.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
    assert_eq!(v, 1);
}
#[test] fn reopen_is_idempotent() {
    let dir = tempfile::tempdir().unwrap(); let p = dir.path().join("c.db");
    Db::open(&p).unwrap(); Db::open(&p).unwrap();
}
// save.rs
#[test] fn save_writes_all_and_registers() {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open_in_memory().unwrap();
    let img = image::RgbaImage::from_pixel(640, 320, image::Rgba([1,2,3,255]));
    let mut doc = Document::default();
    doc.push(Annotation{ shape: Shape::Rect{ r: Rect{x:1.,y:1.,w:20.,h:20.} }, style: Style::default() });
    let now = chrono::Local.with_ymd_and_hms(2026,12,11,10,32,5).unwrap();
    let s = save_capture(&db, &dir.path().join("caps"), &dir.path().join("thumbs"), &img, &doc, "DP-1", now).unwrap();
    let row = db.get(s.id).unwrap();
    assert!(row.path.exists() && row.original_path.exists());
    assert_eq!(image::open(row.thumb_path.unwrap()).unwrap().width(), 320);
    assert_eq!(row.monitor.as_deref(), Some("DP-1"));
    assert_eq!(Document::from_json(row.annotations.as_deref().unwrap()).unwrap().items, doc.items);
    assert_eq!((row.width, row.height), (640, 320));
}
#[test] fn two_saves_same_second_keep_both() {                // Review Focus 4
    let dir = tempfile::tempdir().unwrap(); let db = Db::open_in_memory().unwrap();
    let img = image::RgbaImage::new(10,10); let doc = Document::default();
    let now = chrono::Local.with_ymd_and_hms(2026,12,11,10,32,5).unwrap();
    let a = save_capture(&db, dir.path(), &dir.path().join("t"), &img, &doc, "HDMI-1", now).unwrap();
    let b = save_capture(&db, dir.path(), &dir.path().join("t"), &img, &doc, "HDMI-1", now).unwrap();
    assert_ne!(a.final_png, b.final_png); assert!(a.final_png.exists() && b.final_png.exists());
}
```

- [ ] **Step 2: `cargo test db save` → FAIL.**
- [ ] **Step 3: Implementar `db.rs` y `save.rs`.**
- [ ] **Step 4: `cargo test` → PASS.**
- [ ] **Step 5: Commit** `feat: sqlite history and save pipeline with re-editable annotations`

---

### Task 7: App residente y superposición GTK multi-monitor

**Files:**
- Create: `src/app.rs`, `src/overlay/session.rs`, `src/overlay/view.rs`, `src/overlay/toolbar.rs`
- Modify: `src/main.rs`

**Interfaces:**
- Consumes: todo lo anterior.
- Produces:
  - `app::run(cmd: Cmd) -> glib::ExitCode` — `adw::Application` con id `io.github.capturador`, flags `HANDLES_COMMAND_LINE`; en `command-line` interpreta `capture` (activa acción `app.capture`) o nada (residente). Llama `app.hold()` una vez (guarda el guard en la app) para quedar residente; así el portapapeles sobrevive al cierre de la superposición. Al arrancar: `register_host_app()`, abre `Db`, crea runtime tokio (1 hilo de trabajo). Log de arranque con `tracing`.
  - Acción `capture`: ignora si ya hay sesión abierta; mide `Instant` desde la orden; `grab_blocking_on` → `load_and_delete` → `slice_by_monitors` con `gdk::Display::default().monitors()` (conector + geometría lógica) → `Session::open`. Registra `tracing::info!("overlay visible in {} ms")`.
  - `overlay::session::Session::open(app: &adw::Application, shots: Vec<MonitorShot>, db: Rc<Db>)` — una `gtk::ApplicationWindow` sin decoración por monitor con `fullscreen_on_monitor(&monitor)`, estilo oscuro (`adw::StyleManager` color scheme `ForceDark` mientras dure la sesión), cursor en cruz. Comparte `Rc<RefCell<OverlayState>>`. Controladores: `GestureDrag`/`GestureClick` y `EventControllerMotion` → `pointer_*` con el índice del monitor; `EventControllerKey` en todas las ventanas → mapear a `OverlayKey` (Ctrl+C/Enter→Copy, Ctrl+S→SaveOnly, Ctrl+Shift+S→SaveAs, Esc→Cancel, flechas→Nudge (Shift ×10), Ctrl+Z/Ctrl+Shift+Z→Undo/Redo, Supr, Backspace, letras→`Key::Char`). Tras cada evento `queue_draw` en todas las vistas y recolocar barra.
    Finalizar: recortar `MonitorShot.image` a la selección (en píxeles: escala imagen/lógico del monitor) → `save_capture` → si `CopyAndSave`: `gdk::Clipboard::set_texture` con el PNG final; `SaveAs`: `gtk::FileDialog::save` con nombre por defecto, copiar el PNG final allí; si se cancela, no cerrar la sesión. Cerrar todas las ventanas y restaurar el esquema de color. Errores al guardar → `adw::Toast`/diálogo y no cerrar (no perder la captura).
  - `overlay::view::MonitorView` — `gtk::DrawingArea` que pinta: textura del monitor; negro al 40 % fuera de la selección (o en todo si no hay selección o no es el monitor activo); borde `#0D9488` 2 px y 8 tiradores de 8×8; anotaciones con `render::paint` trasladadas/escaladas a la selección y recortadas a ella; etiqueta de tamaño "W × H" en píxeles junto a la selección.
  - `overlay::toolbar::Toolbar` — `gtk::Box` en un `gtk::Overlay` sobre la vista del monitor activo; botones con iconos simbólicos y tooltip "Nombre (Tecla)" para las 10 herramientas + deshacer/rehacer + copiar/guardar/cerrar; barra de propiedades contextual (8 colores predefinidos, grosor 2/4/8, tamaño de letra 16/24/36). Posición con `place_toolbar` (orientación según `Placement`), fondo opaco y sombra cuando `inside`. Asa de arrastre que fija un desplazamiento manual hasta la siguiente selección. Botones ≥ 36×36, separación 4 px, sin animaciones.

- [ ] **Step 1: Implementar `app.rs` y `main.rs`** (`Cmd::Daemon`/`Capture` → `app::run`).
- [ ] **Step 2: Implementar `session.rs`, `view.rs`, `toolbar.rs`.**
- [ ] **Step 3: `cargo build --release` → compila sin warnings; `cargo test` → PASS.**
- [ ] **Step 4: Prueba de aceptación manual principal** (Global Constraints, monitores del usuario). Run: `target/release/capturador &` y luego `target/release/capturador capture`. Expected, verificando cada punto:
  - ambos monitores (HDMI-1 y DP-1) quedan congelados y oscurecidos;
  - se puede seleccionar en DP-1 y, empezando otra en HDMI-1, se descarta la primera;
  - la imagen de cada monitor es la suya (sin desplazamientos);
  - con selección de pantalla completa la barra aparece dentro, abajo, y todos los botones responden;
  - dibujar cada herramienta, seleccionar y mover una flecha, `Supr`, `Ctrl+Z`;
  - `Enter` → se cierra, el portapapeles contiene la imagen (pegar en otra app) **incluso después de cerrar la superposición**, y existen `.png`, `.orig.png`, miniatura y fila en la BD (`sqlite3 ~/.local/share/capturador/capturador.db 'select id,path,monitor from captures'`);
  - el log muestra "overlay visible in N ms" (anotar N; objetivo orientativo ~300).
- [ ] **Step 5: Commit** `feat: resident app and multi-monitor capture overlay`

---

### Task 8: `capturador setup`, atajo e instalación

**Files:**
- Create: `src/setup.rs`, `README.md`
- Modify: `src/main.rs`

**Interfaces:**
- Produces: `setup::desktop_entry(exec: &Path) -> String`, `setup::autostart_entry(exec: &Path) -> String`, `setup::merge_keybinding_list(existing: &str, path: &str) -> String` (añade `path` a la lista GVariant `['…']` de gsettings sin duplicar ni borrar otras; maneja `@as []`), `setup::run(hotkey: &str) -> anyhow::Result<()>`.
  - Lanzador `~/.local/share/applications/io.github.capturador.desktop` (`Name=Capturador`, `Exec=<exe> capture`, `Icon=applets-screenshooter-symbolic`, `Categories=Utility;Graphics;`).
  - Autoarranque `~/.config/autostart/io.github.capturador.desktop` (`Exec=<exe>`, `X-GNOME-Autostart-enabled=true`, `NoDisplay=true`).
  - Intenta crear el atajo personalizado de GNOME vía `gsettings` (`org.gnome.settings-daemon.plugins.media-keys custom-keybindings`, entrada `/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/capturador/` con `name='Capturador'`, `command='<exe> capture'`, `binding=<hotkey>`), añadiéndola a la lista existente sin borrar otras. Volver a ejecutar `capturador setup --hotkey …` cambia el atajo (actualiza la misma entrada). Si el atajo elegido es `Print` y GNOME lo usa para su propia captura (`org.gnome.shell.keybindings show-screenshot-ui`), imprime cómo liberarlo (`gsettings set org.gnome.shell.keybindings show-screenshot-ui "[]"`) y pregunta antes de tocarlo. El atajo también se puede cambiar después en Ajustes → Teclado → Atajos personalizados. Siempre imprime los pasos manuales equivalentes.

- [ ] **Step 1: Test que falla**

```rust
#[test] fn entries_point_to_exe() {
    let e = std::path::Path::new("/home/u/.cargo/bin/capturador");
    let d = desktop_entry(e);
    assert!(d.contains("Exec=/home/u/.cargo/bin/capturador capture"));
    assert!(d.starts_with("[Desktop Entry]"));
    assert!(autostart_entry(e).contains("Exec=/home/u/.cargo/bin/capturador\n"));
}
#[test] fn keybinding_list_merge() {
    let me = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/capturador/";
    assert_eq!(merge_keybinding_list("@as []", me), format!("['{me}']"));
    let other = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/custom0/";
    assert_eq!(merge_keybinding_list(&format!("['{other}']"), me), format!("['{other}', '{me}']"));
    assert_eq!(merge_keybinding_list(&format!("['{me}']"), me), format!("['{me}']"));
}
```

- [ ] **Step 2: `cargo test setup` → FAIL. Step 3: implementar. Step 4: `cargo test` → PASS.**
- [ ] **Step 5: README** en español: instalar dependencias (`sudo apt install libgtk-4-dev libadwaita-1-dev`), `cargo install --path .`, `capturador setup`, teclas, dónde se guardan las capturas.
- [ ] **Step 6: Prueba manual**: `cargo install --path . && capturador setup`; cerrar sesión y volver a entrar (o lanzar `capturador &`); pulsar `Impr Pant` → aparece la superposición en ambos monitores. Después `capturador setup --hotkey '<Control><Shift>s'` → `Ctrl+Shift+S` la abre y `Impr Pant` ya no.
- [ ] **Step 7: Commit** `feat: setup command, autostart and README`
