# Capturador — diseño

> **Nota:** el proyecto se llamó «Capturador» durante el diseño y la fase 1; ahora se llama **pashot** (binario `pashot`, ID `io.github.LuisLuna810.pashot`, carpeta `~/Imágenes/Pashot`).

Fecha: 2026-12-11

## Intención

Herramienta de capturas de pantalla para Linux, escrita en Rust, rápida y ligera, que sustituya a Flameshot
para el usuario y añada un historial buscable (al estilo de ShareX en Windows).

Motivo: Flameshot le falla al usuario en dos cosas concretas:

1. **No funciona bien con sus dos monitores**: solo deja seleccionar en uno de los dos.
2. **Con una selección muy grande (casi toda la pantalla) la barra de herramientas queda fuera de la
   pantalla** y no puede pulsar ningún botón (dibujar formas, etc.).

Prioridad explícita del usuario: *"lo primero e importante es que funcione"*. Los filtros del historial
se irán ajustando después.

## Entorno del usuario (verificado)

- Kali Linux, **GNOME Shell 50.2 sobre Wayland**.
- Dos monitores 1920×1080: `HDMI-1` en (0,0) a la izquierda y `DP-1` en (1920,0) a la derecha.
- `xdg-desktop-portal` 1.22 + `xdg-desktop-portal-gnome` 50 con la interfaz `org.freedesktop.portal.Screenshot` v2.
- Rust/cargo instalados (cargo 1.99). **No están instaladas** `libgtk-4-dev` ni `libadwaita-1-dev`.

Consecuencias de Wayland/GNOME que condicionan el diseño:

- Las apps no pueden leer la pantalla directamente: la captura se hace por el **portal de Screenshot**
  (`interactive=false`). La primera vez GNOME pide permiso; después, no.
- Una ventana no puede cubrir los dos monitores a la vez ni colocarse en coordenadas absolutas: se usa
  **una ventana a pantalla completa por monitor** (`fullscreen_on_monitor`).
- GNOME no permite registrar atajos globales desde la app: el atajo (p. ej. `Impr Pant`) se configura
  en *Ajustes → Teclado → Atajos personalizados* ejecutando `capturador capture`.
- Saber qué app estaba en primer plano no viene de serie en GNOME/Wayland: requiere una pequeña
  extensión de GNOME Shell (fase 3).
- En Wayland el contenido del portapapeles desaparece cuando el proceso que lo ofrece termina: la app
  debe seguir viva después de cerrar la superposición.

## Objetivos

- Capturar una zona de **cualquiera de los monitores** con el mismo atajo.
- Barra de herramientas **siempre visible y pulsable**, sea cual sea el tamaño de la selección.
- Anotar (anotaciones **editables** como en Flameshot: se pueden seleccionar, mover, cambiar de color
  o grosor y borrar con `Supr` mientras la superposición está abierta): rectángulo, elipse, flecha, línea, lápiz libre, marcador (resaltado translúcido), texto,
  pixelado, contador numerado; color y grosor; deshacer/rehacer.
- Copiar al portapapeles, guardar, o ambas, con teclado.
- **Reeditar** más tarde desde el historial las anotaciones de cualquier captura, y gestionarla (borrar, copiar, abrir).
- **Toda captura confirmada se guarda automáticamente** en disco y queda registrada en el historial.
- Historial con búsqueda y filtros (fecha primero; app después).
- Arranque instantáneo y bajo consumo.
- **Atajo de teclado configurable** para lanzar la captura (por defecto `Impr Pant`), que el propio
  capturador registra en GNOME (`capturador setup --hotkey …`) y se puede cambiar después.

## No objetivos (por ahora)

- Grabación de vídeo/GIF.
- Subida a la nube / enlaces compartibles.
- OCR (puede venir más adelante para buscar por texto).
- Soporte de X11, KDE u otros escritorios (no se rompe a propósito, pero no se prueba).
- Selecciones que crucen de un monitor a otro (fase 1: la selección vive en el monitor donde empieza).

## Anti-objetivos (sería un fracaso aunque "funcione")

- Que la barra de herramientas pueda quedar fuera de la pantalla o tapada.
- Que la captura funcione solo en un monitor. **Prueba de aceptación principal**: con el atajo, ambos
  monitores (HDMI-1 y DP-1) quedan cubiertos y oscurecidos, y se puede seleccionar, anotar y copiar
  en cada uno de ellos, con la imagen correcta y sin desplazamientos.
- Que tarde en aparecer (objetivo orientativo, no estricto: superposición visible en ~300 ms con el
  servicio en marcha; el portal ya consume parte de ese tiempo. Se mide y se registra en el log).
- Que pierda capturas: si el usuario confirmó, la imagen está en disco aunque luego cierre todo.
- Que el portapapeles quede vacío al cerrar la superposición.

## Enfoques considerados

| Enfoque | A favor | En contra |
|---|---|---|
| **GTK4 + libadwaita (gtk4-rs)** — *elegido* | Lo más fiable en GNOME/Wayland para ventanas a pantalla completa por monitor; aspecto nativo; sirve para la superposición y el historial; `GtkApplication` da instancia única por D-Bus | Más código |
| egui/eframe (winit + wgpu) | 100 % Rust, dibujo fácil, muy ligero | Pantalla completa en monitor concreto con varias ventanas en Wayland tiene rarezas: arriesga justo lo prioritario |
| Tauri (interfaz web) | Interfaz rica rápida | Más pesado; contradice "superliviano" |

Descartado también volver a sesión X11: no resuelve la barra y el usuario quiere su propia herramienta.
El usuario aceptó GTK4 al decir "comienza" tras la recomendación.

## Arquitectura

Un único binario `capturador` con subcomandos:

- `capturador` / `capturador daemon` — arranca la `GtkApplication` residente (sin ventana). Se lanza al
  iniciar sesión (fichero `.desktop` en `~/.config/autostart`).
- `capturador capture` — si el servicio ya está en marcha, `GtkApplication` (instancia única por D-Bus)
  le reenvía la orden y la superposición sale al instante; si no, arranca y captura.
- `capturador history` — abre la ventana del historial (misma instancia).

Mantener el proceso residente resuelve a la vez la velocidad de arranque y la persistencia del
portapapeles en Wayland.

### Flujo de captura

1. Llega `capture`. (Fase 3: se pregunta a la extensión de GNOME qué ventana tiene el foco.)
2. Petición al portal Screenshot con `interactive=false` → URI de un PNG del escritorio completo.
3. Se carga la imagen y se recorta un trozo por monitor según la geometría de `GdkMonitor`
   (posición lógica × factor de escala). Se borra el PNG temporal del portal.
4. Se abre una ventana sin decoración a pantalla completa en cada monitor, mostrando su trozo
   congelado y oscurecido (~40 % de negro encima).
5. El usuario arrastra para seleccionar en cualquier monitor. Empezar una selección en otro monitor
   descarta la anterior. La zona seleccionada se ve sin oscurecer, con borde del color de acento y
   tiradores en esquinas y lados para redimensionar; arrastrar dentro la mueve. Se muestra el tamaño
   en píxeles junto a la selección.
6. Al soltar aparece la barra de herramientas (ver colocación abajo). Se anota encima.
7. Acciones:
   - `Enter` o `Ctrl+C` → copia al portapapeles, guarda en el historial y cierra.
   - `Ctrl+S` → guarda en el historial **sin copiar** y cierra.
   - `Ctrl+Shift+S` → diálogo "Guardar como" (además del guardado en el historial) y cierra; si se
     cancela el diálogo se vuelve a la superposición sin perder nada.
   - `Enter` sin selección → captura el monitor entero bajo el ratón.
   - `Esc` → cancela sin guardar nada (si hay anotaciones, el primer `Esc` las deselecciona y el
     segundo cancela).
8. Guardado: PNG en `~/Imágenes/Capturador/AAAA/MM/AAAA-MM-DD_HH-MM-SS.png` (carpeta configurable),
   miniatura en `~/.cache/capturador/thumbs/`, fila en la base de datos.

### Colocación de la barra de herramientas (el problema 2 de Flameshot)

Algoritmo, siempre dentro de los límites del monitor de la selección con un margen de 8 px:

1. Debajo de la selección, fuera de ella, alineada a su borde izquierdo (desplazada si no cabe en ancho).
2. Si no cabe: encima, fuera.
3. Si no cabe: a la derecha o a la izquierda, fuera, en vertical.
4. Si no cabe por ningún lado (selección casi a pantalla completa): **dentro de la selección**, pegada
   a su borde inferior con margen, sobre un fondo opaco con sombra para que se lea sobre cualquier
   imagen.
5. Se recalcula al mover o redimensionar la selección.
6. La barra se puede arrastrar desde su asa para apartarla si tapa algo; el resultado final nunca
   incluye la barra (se dibuja en otra capa).

Barra de propiedades contextual (color, grosor, tamaño de letra) pegada a la principal, con la misma
regla de colocación.

### Criterios de interfaz (de ui-ux-pro-max, adaptados a escritorio GTK)

- Estilo **plano y sobrio**, tema oscuro de libadwaita en la superposición (se lee sobre cualquier
  captura); el historial sigue el tema del sistema.
- **Iconos simbólicos** de GNOME (nada de emojis), botones de al menos 36×36 px con 4–8 px de separación;
  cada botón con tooltip que muestra su nombre y atajo (p. ej. "Flecha (A)").
- Herramienta activa claramente marcada; foco de teclado visible.
- **Teclado primero**: una tecla por herramienta (R rectángulo, E elipse, A flecha, L línea, P lápiz,
  M marcador, T texto, X pixelado, N contador), `Ctrl+Z`/`Ctrl+Shift+Z`, flechas para mover la
  selección 1 px (`Shift` = 10 px).
- Transiciones cortas (150–200 ms) o ninguna; respetar "reducir animaciones" del sistema.
- Color de acento por defecto turquesa `#0D9488` para el borde de selección (configurable).
- En el historial: **deshacer en vez de confirmar** para borrar ("Captura eliminada · Deshacer" en un
  toast; el fichero se borra del todo al expirar el toast). Estado vacío y "sin resultados" con un
  mensaje útil, nunca una pantalla en blanco. Filtros como chips que hacen salto de línea, no se cortan.

### Base de datos

SQLite (`rusqlite` con `bundled`) en `~/.local/share/capturador/capturador.db`:

```
captures(
  id INTEGER PRIMARY KEY,
  path TEXT NOT NULL,           -- ruta absoluta del PNG
  thumb_path TEXT,
  created_at INTEGER NOT NULL,  -- epoch ms, hora local derivable
  width INTEGER, height INTEGER,
  monitor TEXT,                 -- conector, p. ej. "DP-1"
  app_id TEXT,                  -- fase 3, p. ej. "google-chrome"
  window_title TEXT,            -- fase 3
  note TEXT,                    -- texto libre/etiquetas, futuro
  original_path TEXT NOT NULL,  -- PNG sin anotaciones
  annotations TEXT,             -- JSON de anotaciones
  edited_at INTEGER
)
índices: created_at, app_id
```

Migraciones simples con `PRAGMA user_version`.

**Las capturas son reeditables desde el historial** (requisito del usuario). Por cada captura se guarda:

- `original_path`: PNG original sin anotaciones (`…/AAAA-MM-DD_HH-MM-SS.orig.png`).
- `path`: PNG final con las anotaciones aplicadas (lo que se copia/comparte).
- `annotations`: JSON con la lista de anotaciones (tipo, geometría en píxeles de la imagen original,
  color, grosor, texto, versión del formato), en una columna `annotations TEXT` de `captures`.

Reeditar abre el mismo editor de la superposición en una ventana normal, con la imagen original y las
anotaciones cargadas como objetos editables. Al guardar se regenera el PNG final y la miniatura, y se
actualizan `annotations` y `edited_at INTEGER`. El modelo de anotaciones y el editor son, por tanto, un
componente compartido entre la superposición y el historial, y las anotaciones deben poder
serializarse desde la fase 1.

### Ventana del historial (fase 2)

Patrón "app shell" (sugerencia de ui-ux-pro-max): barra de búsqueda y filtros arriba, cuadrícula de
miniaturas virtualizada (`GtkGridView`) en el centro, panel de detalle a la derecha.

```
┌──────────────────────────────────────────────────────────────┐
│ [🔍 Buscar…        ] [Hoy][Ayer][7 días][Rango…] [App ▾][Mon ▾]│
├──────────────────────────────────────────┬───────────────────┤
│ Hoy                                      │  ┌─────────────┐  │
│ ┌────┐ ┌────┐ ┌────┐ ┌────┐              │  │  vista      │  │
│ │    │ │    │ │    │ │    │              │  │  previa     │  │
│ └────┘ └────┘ └────┘ └────┘              │  └─────────────┘  │
│ Ayer                                     │  11/12 10:32 · DP-1│
│ ┌────┐ ┌────┐                            │  Chrome · 1280×720 │
│ │    │ │    │                            │ [Editar][Copiar]   │
│ └────┘ └────┘                            │ [Abrir][Borrar]    │
└──────────────────────────────────────────┴───────────────────┘
```

Agrupado por día. Acciones del panel de detalle: **Editar** (reabre el editor con las anotaciones),
Copiar, Abrir, Carpeta, Borrar (borra original, final y miniatura, con Deshacer). Doble clic abre el
editor; `Ctrl+C` copia la seleccionada; arrastrar
una miniatura a otra app suelta el fichero.

## Fases

1. **Captura (prioridad)**: servicio residente, portal, superposición multi-monitor, selección,
   barra con colocación garantizada, anotaciones, copiar/guardar, guardado automático + fila en BD.
   Instrucciones para configurar el atajo de GNOME y el autoarranque.
2. **Historial**: ventana con cuadrícula, filtro por fecha y monitor, búsqueda, **reedición de
   anotaciones**, copiar/abrir, borrar con deshacer.
3. **Filtro por app**: extensión mínima de GNOME Shell que expone por D-Bus la ventana con foco
   (`wm_class` / `app_id`, título); el capturador la consulta antes de capturar y la guarda.

## Restricciones

- Rust estable; GTK4 ≥ 4.14 y libadwaita ≥ 1.5 (las de Kali actual). Requiere instalar
  `libgtk-4-dev libadwaita-1-dev` (lo hace el usuario con `sudo apt`).
- Nada de procesos/servicios con privilegios.
- Instalación: `cargo install --path .` (binario en `~/.cargo/bin/capturador`). Un subcomando
  `capturador setup` crea el `.desktop` de autoarranque y el lanzador, y muestra cómo poner el atajo
  de GNOME apuntando a `~/.cargo/bin/capturador capture`. ID de aplicación: `io.github.capturador`.
- Sin acceso a red.

## Decisiones dejadas al implementador

- Runtime asíncrono para `ashpd` (preferible integrarlo en el bucle principal de glib).
- Cómo dibujar (Cairo vía `gtk::DrawingArea` es suficiente y simple; `GskPath`/snapshot si conviene).
- Estructura interna de módulos, formato del fichero de configuración (TOML en `~/.config/capturador/`).
- Iconos concretos de cada herramienta.
