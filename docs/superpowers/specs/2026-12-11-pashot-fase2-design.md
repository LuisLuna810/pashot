# pashot — Fase 2: interfaz (historial + editor + ajustes)

Fecha: 2026-12-11 · Continúa `2026-12-11-capturador-design.md` (fase 1, ya implementada y publicada
en https://github.com/LuisLuna810/pashot).

## Intención

Una ventana de pashot, que no está siempre abierta y se abre con su propio atajo, para:

1. **Ver y gestionar el historial** de capturas (buscar, filtrar, copiar, borrar).
2. **Editar** cualquier captura: reabrir sus anotaciones y seguir dibujando.
3. **Configurar** pashot: atajo de captura, atajo de la interfaz y "abrir la interfaz tras
   capturar".

El usuario la imagina con **dos pestañas**, Historial y Editor: tocar una foto del historial lleva
al Editor con esa foto, y con "abrir tras capturar" activada la captura recién hecha aparece en el
Editor lista para editar. El usuario aceptó este diseño ("vamos con esa, luego lo ajustamos"), así
que se puede iterar sobre detalles después.

## Decisiones del usuario

- La interfaz se abre con **su propio atajo**; no está siempre abierta.
- **Dos pestañas**: Historial y Editor, alternables. Clic en una foto del Historial → Editor con esa
  foto.
- **Ajustes** dentro de la interfaz: atajo de captura, atajo de la interfaz y la opción **"Abrir la
  interfaz tras capturar"**, **desactivada por defecto**.
- Con la opción activada, el flujo de captura **no cambia** (opción A): se selecciona y se puede
  anotar en la superposición como ahora; al terminar (Enter / Ctrl+S / Guardar como) se abre la
  interfaz en el Editor con esa captura.

## Decisiones propuestas por Claude, sin objeción del usuario

- **Portapapeles**: editar en la interfaz no lo toca; solo "Copiar" (botón o `Ctrl+C`) lo actualiza.
- **Ajustes** en un diálogo (botón ⚙ en la barra de título), no en una tercera pestaña.
- En el Historial, como el clic abre el Editor, **copiar / abrir con / mostrar en carpeta / borrar**
  van en el **menú contextual** (clic derecho o tecla Menú) y `Supr` borra la foto enfocada.
- Al abrir con el atajo se muestra la **última pestaña usada**.
- Atajo de la interfaz por defecto: **`<Shift><Super>h`** (h de historial).

## Objetivos

- Abrir la interfaz al instante (el servicio ya está residente).
- Historial con miles de capturas sin perder fluidez.
- Editor con las mismas herramientas, teclas y aspecto que la superposición.
- Cambiar los atajos sin salir de pashot ni tocar Ajustes de GNOME.
- Nunca perder trabajo: aviso de cambios sin guardar; borrar con deshacer.

## No objetivos (fase 2)

- Filtro por aplicación (fase 3, requiere extensión de GNOME Shell).
- OCR / búsqueda por el texto de la imagen.
- Recortar o redimensionar la captura en el editor (solo anotaciones).
- Zoom libre en el editor (la imagen se ajusta a la ventana; zoom queda para más adelante).
- Edición simultánea de varias capturas / pestañas múltiples de editor.

## Anti-objetivos

- Que editar una captura antigua altere el **original** (`.orig.png`): nunca se modifica.
- Que cambiar de foto, de pestaña o cerrar la ventana **descarte cambios sin avisar**.
- Que borrar sea instantáneo e irreversible.
- Que la interfaz quede abierta o consuma recursos cuando no se usa más allá del servicio residente.
- Que los atajos queden duplicados o en conflicto sin avisar.

## Arquitectura

Todo vive en el **mismo proceso residente** (`adw::Application`, id `io.github.LuisLuna810.pashot`).

- Nuevo subcomando **`pashot history`** → la instancia viva activa la acción `app.history` y
  presenta la ventana (la crea si no existe). El atajo de GNOME ejecuta `pashot history`.
- Acción interna `app.edit(id: i64)` → presenta la ventana en el Editor con esa captura. La usa
  "abrir tras capturar".
- **Una sola ventana** (`adw::ApplicationWindow`); cerrarla la destruye (el servicio sigue).

### Ventana

```
adw::ApplicationWindow (≈1100×720, redimensionable, recuerda tamaño)
└─ adw::ToolbarView
   ├─ adw::HeaderBar: [adw::ViewSwitcher: Historial | Editor]           [⚙ Ajustes]
   └─ adw::ViewStack
      ├─ "history": barra de filtros + cuadrícula
      └─ "editor":  barra de herramientas + lienzo + pie con metadatos
   └─ adw::ToastOverlay (deshacer borrado, errores)
```

### Pestaña Historial

```
[🔍 Buscar…      ] [Todas][Hoy][Ayer][7 días][30 días]   [Monitor: Todos ▾]
Hoy
┌────┐ ┌────┐ ┌────┐ ┌────┐ ┌────┐
└────┘ └────┘ └────┘ └────┘ └────┘
Ayer
┌────┐ ┌────┐
```

- Lista **virtualizada por días** (`gtk::ListView` cuyas filas son días; cada fila = cabecera +
  `adw::WrapBox` con las miniaturas de ese día, porque `GridView` no admite cabeceras de sección),
  ordenada de más reciente a más antigua, **agrupada por día** con cabeceras "Hoy", "Ayer" y luego
  fecha ("martes 9 de diciembre").
- Cada celda: miniatura (de `thumb_path`, cargada al mostrarse) y debajo hora + tamaño
  ("10:32 · 1280×720"). Tooltip con fecha completa y monitor.
- **Clic / Enter** en una celda → Editor con esa captura.
- **Menú contextual** (clic derecho, tecla Menú, pulsación larga): Editar, Copiar imagen, Abrir con
  la app predeterminada, Mostrar en carpeta, Borrar.
- **`Supr`** sobre la celda enfocada → borrar. **`Ctrl+C`** → copiar.
- **Filtros** (se combinan con AND):
  - Fecha, chips excluyentes: Todas (por defecto), Hoy, Ayer, 7 días, 30 días (días naturales en
    hora local; "7 días" = desde las 00:00 de hace 6 días hasta ahora).
  - Monitor: desplegable con "Todos" + los conectores presentes en la BD.
  - Búsqueda de texto (con retardo de 200 ms): coincide, sin distinguir mayúsculas ni tildes, con
    el nombre de fichero, el monitor y la nota. (Útil sobre todo cuando llegue la fase 3 con app y
    título de ventana; el campo de búsqueda debe ampliarse entonces a esas columnas.)
- **Estados vacíos** (nunca pantalla en blanco):
  - sin capturas: "Aún no hay capturas — pulsa ⟨atajo de captura⟩ para hacer la primera";
  - sin resultados: "Ninguna captura coincide con los filtros" + botón "Quitar filtros".
- **Fichero desaparecido** (borrado fuera de pashot): la celda muestra un icono de imagen rota; al
  abrirla, el Editor dice "El archivo ya no existe" y ofrece "Quitar del historial".
- La lista se **refresca sola** cuando se guarda una captura nueva o se edita una (el servicio
  notifica a la ventana si está abierta).

### Borrar con deshacer

- Borrar quita la captura de la vista y muestra un toast "Captura eliminada · Deshacer" (5 s).
- El borrado real (fila de BD + `.png` + `.orig.png` + miniatura) ocurre al expirar el toast, al
  cerrar la ventana o al salir del servicio. Si el proceso muere antes, la captura simplemente
  sigue existiendo (nunca se pierde nada por un fallo).
- Borrar la captura abierta en el Editor deja el Editor en su estado vacío.

### Pestaña Editor

```
[S R E A L P M T X N] | [colores] [grosor] [letra] | [↶ ↷]      [Copiar] [Guardar] [🗑]
┌──────────────────────────────────────────────────────────────────┐
│                 imagen ajustada al área, centrada                │
└──────────────────────────────────────────────────────────────────┘
11/12/2026 10:32 · DP-1 · 1280 × 720 · editada 11/12 11:05
[▢][▢][▣][▢][▢][▢][▢] …   ← bandeja de recientes
```

- **Bandeja de recientes** (inspirada en Snagit, que el usuario citó como referencia; decisión de
  Claude): tira horizontal de miniaturas bajo el lienzo con las ~30 capturas más recientes (la
  abierta resaltada); clic = abrir esa captura (con el aviso de cambios sin guardar si procede).
- Carga el **original** (`original_path`) y las anotaciones (`annotations`, JSON v1) como objetos
  editables; reutiliza `ToolState`, `Document` y `render::paint` de la fase 1 (mismas herramientas,
  teclas, estilos y selección/movimiento de anotaciones).
- La imagen se ajusta al área disponible manteniendo proporción, centrada; nunca se amplía por
  encima de 1:1 en capturas pequeñas. Los eventos del puntero se convierten a píxeles de imagen.
- Teclas: las de herramientas de la superposición (S R E A L P M T X N, Supr, Ctrl+Z/Ctrl+Shift+Z,
  Esc deselecciona / termina texto), más **`Ctrl+S` guardar** y **`Ctrl+C` copiar**. `Enter` no
  cierra nada (inserta salto de línea si se escribe texto).
- **Guardar**: aplana original + anotaciones → sobrescribe el `.png` final, regenera la miniatura,
  actualiza `annotations` y `edited_at` en la BD. El original no se toca. Toast "Guardado".
- **Copiar**: copia la versión actual (con los cambios aún sin guardar) al portapapeles.
- **Borrar**: igual que en el Historial (con deshacer) y vuelve al Historial.
- **Orden y deshacer al reeditar** (decisiones de Claude): una captura editada **no cambia de
  sitio** en el Historial (se ordena y agrupa por `created_at`); su celda muestra un pequeño icono
  de lápiz si tiene `edited_at`. Al reabrirla, las anotaciones guardadas son objetos editables
  (se pueden mover o borrar), pero **deshacer solo recorre los cambios de esta sesión** de edición;
  "sin cambios" = la lista de anotaciones es igual a la cargada o a la última guardada.
- **Cambios sin guardar**: título de la pestaña con "•"; al abrir otra captura, ir a Ajustes no
  cuenta, cerrar la ventana o borrar → diálogo "¿Guardar los cambios?" [Descartar] [Cancelar]
  [Guardar]. Cambiar de pestaña al Historial **no** pregunta (los cambios siguen ahí al volver).
- Sin captura abierta: estado vacío "Elige una captura del Historial".
- Las capturas de la fase 1 se editan igual (todas tienen `original_path` y `annotations`).

### Ajustes (diálogo `adw::PreferencesDialog`)

| Ajuste | Control | Dónde se guarda |
|---|---|---|
| Atajo de captura | fila con el atajo actual + "Cambiar" | atajo personalizado de GNOME `…/custom-keybindings/pashot/` |
| Atajo de la interfaz | fila con el atajo actual + "Cambiar" | atajo personalizado de GNOME `…/custom-keybindings/pashot-history/` |
| Abrir la interfaz tras capturar | interruptor, **desactivado por defecto** | `~/.config/pashot/config.toml` |
| Carpeta de capturas | solo lectura + "Abrir carpeta" | (informativo; cambiarla queda fuera de la fase 2) |

- **Cambiar atajo**: diálogo "Pulsa la nueva combinación" que captura la siguiente pulsación con
  modificadores y la convierte al formato de GNOME (`<Shift><Super>s`). `Esc` cancela, `Retroceso`
  desactiva el atajo. Se rechazan teclas solas sin modificador salvo `Print` y teclas F.
- **Conflictos** (decisión de Claude, coherente con `pashot setup` de la fase 1):
  - Con **otro atajo personalizado** (p. ej. de otra app): aviso con su nombre y opciones
    "Usar de todos modos" / "Cancelar". Nunca se modifica el otro atajo.
  - Con un **atajo propio de GNOME** (`org.gnome.shell.keybindings`,
    `org.gnome.desktop.wm.keybindings`, `org.gnome.settings-daemon.plugins.media-keys`): como GNOME
    tiene prioridad y el de pashot no funcionaría, las opciones son **"Quitárselo a GNOME"**
    (vacía esa clave; se anota en `config.toml` para poder devolvérselo) / "Cancelar". Si después
    pashot deja de usar esa combinación, se ofrece devolvérsela a GNOME (`gsettings reset`).
- Los atajos se **leen de GNOME** al abrir el diálogo (fuente de verdad: gsettings), así reflejan
  cambios hechos desde Ajustes de GNOME.

### Configuración

`~/.config/pashot/config.toml` (crate `toml` + serde; valores por defecto si falta o es inválido,
con aviso en el registro, nunca un fallo):

```toml
open_editor_after_capture = false
last_tab = "history"          # "history" | "editor"
window_width = 1100
window_height = 720
```

### Migración desde la fase 1 y lanzador (decisiones de Claude)

- Al arrancar, el servicio ya repara lanzador y permiso; ahora además **registra el atajo de la
  interfaz si no existe** (`<Shift><Super>h`, o sin atajo si esa combinación ya está ocupada, con
  aviso en el registro). No toca un atajo que el usuario haya cambiado o vaciado: solo lo crea si la
  entrada `pashot-history` no está en la lista.
- El **lanzador del menú de aplicaciones** ("Pashot") pasa a abrir la **interfaz**
  (`Exec=pashot history`) y añade una acción de escritorio "Capturar" (`pashot capture`). Activar la
  app sin argumentos también abre la interfaz. `ensure_launcher` ya reescribe el fichero si su
  contenido difiere, así que los usuarios de la fase 1 lo reciben al actualizar.

### Cambios en la fase 1

- `pashot setup` e `install.sh` registran también el atajo de la interfaz
  (`--history-hotkey`, por defecto `<Shift><Super>h`; `PASHOT_HISTORY_HOTKEY` en el script).
- `Session::finish`: tras guardar, si `open_editor_after_capture` → activar `app.edit(id)`.
- `Db`: nuevas consultas (listar con filtros, monitores distintos, actualizar tras edición, borrar).
- README: sección de la interfaz, sus atajos y ajustes.

## Base de datos

Sin cambios de esquema: la v1 ya tiene `annotations`, `edited_at`, `original_path`, `thumb_path`.
Índice existente en `created_at`. Nuevas operaciones en `Db`:

- `list(filter: &HistoryFilter) -> Vec<CaptureRow>` — orden `created_at DESC`.
- `monitors() -> Vec<String>` — conectores distintos.
- `update_after_edit(id, annotations_json, edited_at_ms)`.
- `delete(id)` (los ficheros los borra quien llama).

## Restricciones

- Las de la fase 1, salvo **libadwaita ≥ 1.7** (para `adw::WrapBox` y `adw::ToggleGroup`; la máquina
  tiene 1.10, Debian 13 trae 1.7) (Rust estable, GTK ≥ 4.14, sin red, sin privilegios, GNOME
  Wayland). `adw::PreferencesDialog`/`adw::AlertDialog` requieren libadwaita 1.5 (disponible: 1.10).
- Disco muy justo en la máquina de desarrollo: sin información de depuración en compilaciones de
  desarrollo, pruebas en `--release`.
- Iconos simbólicos; botones ≥ 36 px; todo accesible por teclado; tooltips "Nombre (Tecla)".
- **Tema** (decisión de Claude): la ventana sigue el tema claro/oscuro del sistema. La superposición
  deja de forzar el tema oscuro de toda la app (`StyleManager::set_color_scheme(ForceDark)`), que
  cambiaría también la ventana abierta; su barra ya usa colores explícitos oscuros. La barra de
  herramientas compartida usa en el Editor los colores del tema y en la superposición los oscuros.

## Lo que queda al implementador

- Estructura de módulos (sugerido `src/ui/` con `window.rs`, `history.rs`, `editor.rs`,
  `settings.rs`, `shortcut_dialog.rs`), y cómo compartir la barra de herramientas con la
  superposición (extraer los grupos herramientas/propiedades de `overlay/toolbar.rs` a un componente
  común).
- Carga de miniaturas (síncrona al enlazar celda es aceptable con miniaturas de 320 px).
- Detección de conflictos de atajos: qué esquemas/claves exactos consultar.
