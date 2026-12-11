# pashot — Bloque 3: interfaz en Windows/macOS (Historial, Editor, Ajustes) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** La ventana de pashot en Windows/macOS con las mismas pestañas y funciones que en Linux: Historial (días, filtros, búsqueda, menú contextual, borrar con confirmación y deshacer), Editor (herramientas, zoom, guardar/copiar/borrar, bandeja de recientes, aviso de cambios sin guardar) y Ajustes (atajos, "abrir tras capturar", inicio con el sistema, carpeta).

**Architecture:** Un viewport inmediato más (`pashot-window`) en `pashot-egui`, abierto con `Ctrl+Alt+H` / `⌘+⇧+1`, el menú de la bandeja ("Abrir pashot") o `pashot history`. Toda la lógica viene de `pashot-core` (`db`, `history_model`, `editor_model::{EditorSession, View}`, `annotate::tools`), igual que en Linux; aplanado con `SkiaFlattener`.

**Tech Stack:** el del Bloque 2. Compilación y pruebas en el Windows del usuario por SSH (`luisa@192.168.100.4`, `C:\Users\luisa\pashot-dev`); sin GitHub Actions.

**Spec:** `docs/superpowers/specs/2026-12-11-pashot-multiplataforma-design.md` (entrega 2b) y, para el comportamiento, `docs/superpowers/specs/2026-12-11-pashot-fase2-design.md`.

## Global Constraints

- Mismo comportamiento que la interfaz de Linux (ver spec de la fase 2); textos en español; commits sin `Co-Authored-By`.
- La ventana se abre maximizada; cerrarla la oculta (pashot sigue en la bandeja). Los borrados pendientes se confirman al cerrarla.
- Atajos en `config.toml` (`capture_hotkey`, `history_hotkey`, formato `global-hotkey`); al cambiarlos se vuelven a registrar en caliente; si el registro falla, se muestra "Esa combinación ya está en uso" y se mantiene el anterior.
- Nada de capturas de pantalla del escritorio del usuario: la verificación visual la hace el usuario.

## Review Focus

1. **Cerrar la ventana con cambios sin guardar** → pregunta Guardar / Descartar / Cancelar.
2. **Captura cuyo archivo se borró fuera de pashot** → el Editor muestra "El archivo ya no existe" con "Quitar del historial".
3. **Cambiar el atajo a una combinación ocupada** → aviso y se conserva el anterior.
4. **Historial con cientos de capturas** → miniaturas cargadas bajo demanda (solo las visibles).
5. **Abrir tras capturar** activado → la captura recién hecha aparece en el Editor.

---

### Task 1: Atajos desde una pulsación (puro)
- `hotkey_spec::from_egui(key: egui::Key, mods: egui::Modifiers) -> Result<String, AccelError>` → `"ctrl+alt+KeyS"`, `"super+shift+Digit2"`, `"F5"`…; rechaza solo modificadores y teclas sin modificador (salvo F1–F12 e Imprimir pantalla); `display` legible ya existe (`desktop::display_hotkey`).
- Pruebas RED→GREEN.

### Task 2: Ventana y Historial
- `ui/window.rs`: viewport inmediato maximizado con barra superior (pestañas Historial | Editor, botón Ajustes), avisos tipo toast con "Deshacer", diálogo modal reutilizable (confirmar borrado, cambios sin guardar).
- `ui/history.rs`: filtros (búsqueda, Todas/Hoy/Ayer/7 días/30 días, monitor), lista por días con rejilla de miniaturas (texturas cargadas al hacerse visibles y guardadas en caché), clic → Editor, menú contextual (Editar, Copiar imagen, Abrir con la aplicación predeterminada, Mostrar en la carpeta, Borrar), `Supr` sobre la seleccionada, estados vacíos.
- App: orden `History`, menú de bandeja "Abrir pashot", atajo de interfaz, `pashot history`.

### Task 3: Editor
- `ui/editor.rs`: barra (herramientas + colores/grosor/letra + deshacer/rehacer · Copiar/Guardar/Borrar), lienzo con `View` (Ctrl+rueda, rueda/Mayús+rueda, botón central, Ctrl±/0/1, controles en el pie), herramientas y teclas como en la captura (`Supr` sin selección borra la captura), pie con metadatos, bandeja de recientes, aviso de cambios sin guardar, "archivo ya no existe".
- "Abrir tras capturar": tras guardar una captura, si está activado, abre la ventana en el Editor con ella.

### Task 4: Ajustes
- Atajo de captura / de interfaz ("Cambiar" → "Pulsa la nueva combinación", `Esc` cancela, `Retroceso` desactiva; registro en caliente y aviso si está ocupada), "Abrir la interfaz tras capturar", "Iniciar con el sistema", carpeta de capturas (abrir).

### Task 5: Verificación y documentación
- Compilar y probar en el Windows del usuario; instalador local con Inno Setup; README (interfaz en Windows/macOS, atajos por sistema).
