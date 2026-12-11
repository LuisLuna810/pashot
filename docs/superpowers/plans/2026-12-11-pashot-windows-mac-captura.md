# pashot — Bloque 2: Windows/macOS (captura, superposición, guardado, bandeja, atajos, instalador) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Un `pashot.exe` (Windows) y un `pashot.app` (macOS) residentes, con icono en la bandeja, que al pulsar el atajo congelan todos los monitores, dejan seleccionar y anotar con la misma lógica que Linux, guardan en el historial común y copian al portapapeles; instalables con `pashot-setup.exe` / `pashot.dmg` generados por CI.

**Architecture:** Nuevo crate `crates/pashot-egui` (eframe/egui, backend glow). Reutiliza de `pashot-core` el estado de la superposición, la colocación de la barra, las herramientas, el guardado y el historial. Lo específico del sistema va en `platform/` y solo se compila en Windows/macOS; en Linux el crate compila con una captura de demostración (`PASHOT_DEMO_BACKGROUND`) para poder verlo y probarlo en local.

**Tech Stack:** eframe/egui 0.38 (glow), xcap 0.10, global-hotkey 0.11, tray-icon 0.28, auto-launch 0.6, arboard 3.7, tiny-skia 0.12 + ab_glyph 0.2 (fuente DejaVu Sans Bold incluida), interprocess 2.4; Inno Setup (Windows), `hdiutil` (macOS); GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-12-11-pashot-multiplataforma-design.md` (entrega 2a).

## Global Constraints

- Linux no cambia: `pashot-gtk` y sus 98 pruebas intactas. Commits sin `Co-Authored-By` de Claude.
- Mismo formato de datos que Linux (`save_capture` del núcleo, misma BD y JSON); rutas vía `directories` (Windows: `%USERPROFILE%\Pictures\Pashot`, `%APPDATA%\LuisLuna810\pashot\…`; macOS: `~/Pictures/Pashot`, `~/Library/Application Support/io.github.LuisLuna810.pashot`).
- Atajos por defecto: Windows `Ctrl+Alt+S` (captura) / `Ctrl+Alt+H` (interfaz, sin uso hasta el Bloque 3); macOS `⌘+Mayús+2` / `⌘+Mayús+1`. Guardados en `config.toml` (`capture_hotkey`, `history_hotkey`, formato `"ctrl+alt+s"` / `"super+shift+2"`).
- Superposición: oscurecido 40 %, borde `#0D9488` 2 px, tiradores 8 px, margen de barra 8 px, mismas teclas que Linux (`Enter`/`Ctrl+C`, `Ctrl+S`, `Ctrl+Shift+S`, `Esc`, flechas, letras de herramienta, `Ctrl+Z`/`Ctrl+Shift+Z`, `Supr`). En macOS, `⌘` hace de `Ctrl`.
- Disco local ~2 GB: compilar solo `-p pashot-egui` / `-p pashot-core` en release; no compilar targets de Windows/macOS en local.
- Sin administrador para instalar en Windows; macOS sin firmar (documentado).

## Review Focus

1. **Monitores con escalas distintas (100 % + 125 %)**: la captura de cada monitor debe coincidir con su ventana de superposición y el recorte con la selección. → tests de `platform::monitors_to_layout` en Task 3; no verificable por el usuario → marcado como no verificado.
2. **Atajo ya ocupado por el sistema u otra app**: el registro falla → aviso en la bandeja/notificación, la app sigue funcionando desde el menú de la bandeja. → Task 5.
3. **Segunda ejecución de `pashot.exe`** (doble clic con la app ya abierta, o `pashot capture`): no debe abrir otra instancia sino reenviar la orden. → test de protocolo en Task 5.
4. **Texto con tildes y saltos de línea en el aplanado de tiny-skia**: debe dibujarse (no recuadros vacíos). → test en Task 2.
5. **Cerrar la superposición sin guardar (Esc) o con error al guardar**: no debe quedar ninguna ventana a pantalla completa colgada. → Task 4 (cierre de todos los viewports en cualquier salida).

---

## File Structure

```
crates/pashot-egui/Cargo.toml
crates/pashot-egui/assets/DejaVuSans-Bold.ttf (+ LICENSE de la fuente)
crates/pashot-egui/src/main.rs          CLI (capture | history | sin nada = residente), instancia única, arranque de eframe
crates/pashot-egui/src/app.rs           eframe::App raíz (ventana raíz invisible): eventos de atajos/bandeja/IPC → captura
crates/pashot-egui/src/render.rs        SkiaFlattener (pashot_core::Flattener) con tiny-skia + ab_glyph
crates/pashot-egui/src/keys.rs          egui::Key + Modifiers → OverlayKey (puro, con pruebas)
crates/pashot-egui/src/overlay/mod.rs   sesión: un viewport por monitor, entrada → OverlayState, finalizar
crates/pashot-egui/src/overlay/paint.rs pintado con egui::Painter (captura, oscurecido, selección, anotaciones, etiqueta)
crates/pashot-egui/src/overlay/toolbar.rs barra (herramientas, acciones, colores, grosor, letra) con place_toolbar
crates/pashot-egui/src/platform/mod.rs  Monitor {name, logical: Rect, scale}, capture_all() -> Vec<MonitorShot>
crates/pashot-egui/src/platform/{capture,hotkeys,tray,autostart,ipc}.rs
installer/windows/pashot.iss, installer/macos/{Info.plist,build-app.sh}
.github/workflows/ci.yml (jobs egui-windows, egui-macos con artefactos), .github/workflows/release.yml
```

---

### Task 1: Crate `pashot-egui` y CI

- Crate con eframe (`default-features = false, features = ["glow", "default_fonts", "wayland", "x11"]`), binario `pashot`; ventana raíz invisible que no hace nada aún; `cargo build --release -p pashot-egui` en Linux.
- CI: jobs `egui (windows-latest)` y `egui (macos-latest)` que compilan en release y suben `pashot.exe` / el binario macOS como artefactos.
- [ ] build local OK · [ ] CI verde en Windows y macOS · [ ] commit `feat(egui): crate skeleton and CI builds for Windows and macOS`

### Task 2: Aplanado con tiny-skia (`SkiaFlattener`)

- `pub struct SkiaFlattener;` que implementa `pashot_core::Flattener` con el mismo aspecto que Cairo: rect/elipse con borde, flecha con cabeza (lado `max(12, 4·grosor)`), línea, lápiz, marcador (ancho `max(16, 4·grosor)`, alfa 0,35), texto (DejaVu Sans Bold, `font_size` px, varias líneas), contador (círculo de radio `0,75·font_size` con número blanco), pixelado (bloques de `max(8, w/20)`).
- Pruebas (las mismas que las de Cairo en `pashot-gtk`): borde del rectángulo sin relleno; colores de la base exactos; pixelado promedia; marcador translúcido; texto dibuja píxeles oscuros (también `"canción ñ\nsegunda"`); sin línea fantasma entre contador y elipse.
- [ ] tests RED→GREEN · [ ] commit `feat(egui): tiny-skia flattener matching the Cairo renderer`

### Task 3: Captura y monitores

- `platform::Monitor { name: String, logical: Rect, scale: f64 }`, `platform::monitors_to_layout(raw: &[(String, i32, i32, u32, u32, f32)]) -> Vec<Monitor>` (puro: de píxeles físicos y escala a geometría lógica).
- `platform::capture_all() -> anyhow::Result<Vec<MonitorShot>>`: en Windows/macOS con `xcap::Monitor::all()` + `capture_image()`; en Linux, imagen de `PASHOT_DEMO_BACKGROUND` troceada con `slice_by_monitors` (desarrollo).
- Pruebas: dos monitores 100 %/100 %; 100 % + 125 % (posiciones y tamaños lógicos correctos, sin solaparse); monitor a la izquierda con x negativa.
- [ ] tests RED→GREEN · [ ] commit `feat(egui): monitor layout and screen capture backend`

### Task 4: Superposición

- `keys::map(key: egui::Key, mods: egui::Modifiers, text: Option<&str>) -> Option<OverlayKey>` (puro; `mods.command` = Ctrl en Windows y ⌘ en macOS) con pruebas equivalentes a las de `pashot-gtk/overlay/keys.rs`.
- Sesión: por cada monitor un viewport inmediato (`ViewportBuilder::with_position/with_inner_size/with_decorations(false)/with_always_on_top/with_taskbar(false)`, `with_fullscreen(true)` en Windows y sin pantalla completa nativa en macOS); textura de la captura; entrada de puntero → `OverlayState::pointer_*`; teclado y `Event::Text` → `map`; barra con `place_toolbar`; pintado con `egui::Painter` (anotaciones en coordenadas de imagen → pantalla).
- Finalizar: recorte con `OverlayState::export`, `save_capture(…, &SkiaFlattener)`, portapapeles con `arboard` (CopyAndSave), "Guardar como" con `rfd` (diálogo nativo); en cualquier salida (Enter, Esc, error) se cierran todos los viewports.
- Verificación local: ejecutar en Linux con `PASHOT_DEMO_BACKGROUND`/`PASHOT_DEMO_SCENE` y hacer una captura de pantalla de prueba.
- [ ] tests de `keys` RED→GREEN · [ ] prueba local con demo · [ ] commit `feat(egui): multi-monitor capture overlay`

### Task 5: Residente, bandeja, atajos, instancia única, arranque automático

- `platform::ipc`: socket local con nombre `pashot-<usuario>`; mensajes de una línea `capture` / `history` / `ping`; `fn send(cmd) -> bool` (true si había instancia viva) y servidor en un hilo que reenvía al bucle de egui (`ctx.request_repaint()`). Prueba: ida y vuelta de mensajes con un nombre de socket de prueba.
- `platform::hotkeys`: parseo `"ctrl+alt+s"` ⇄ `global_hotkey::hotkey::HotKey` (prueba), registro de los dos atajos; si falla, notificación "El atajo … ya está en uso" y se sigue.
- `platform::tray`: icono con menú Capturar (muestra el atajo), Abrir carpeta de capturas, Iniciar con el sistema (casilla, `auto-launch`), Salir.
- Primer arranque: activa el inicio automático (`auto-launch`).
- Solo Windows/macOS (`cfg(any(windows, target_os = "macos"))`); en Linux el crate funciona solo con `pashot capture` vía IPC.
- [ ] tests RED→GREEN · [ ] commit `feat(egui): resident app with tray, global hotkeys, single instance and autostart`

### Task 6: Instaladores y publicación

- `installer/windows/pashot.iss` (Inno Setup): instalación por usuario en `%LOCALAPPDATA%\Programs\pashot`, acceso en el menú Inicio, opción marcada "Iniciar pashot al encender", ejecutar al terminar, desinstalador; versión desde `Cargo.toml`.
- `installer/macos/build-app.sh` + `Info.plist` (`LSUIElement=true` para no mostrar icono en el Dock, `NSScreenCaptureUsageDescription`), `pashot.app` → `pashot.dmg` con `hdiutil`. Universal (arm64 + x86_64) con `lipo` si el tiempo de CI lo permite; si no, solo arm64.
- CI: en cada push, artefactos `pashot-setup.exe` y `pashot.dmg`; `release.yml` en etiquetas `v*` publica ambos en Releases.
- README: sección de instalación por sistema (Windows: descargar `pashot-setup.exe` → SmartScreen "Más información → Ejecutar de todos modos"; macOS: `.dmg` → arrastrar → clic derecho → Abrir → permitir "Grabación de pantalla").
- [ ] CI genera ambos instaladores · [ ] el usuario instala y prueba en Windows · [ ] commit `build: Windows installer, macOS app bundle and release workflow`
