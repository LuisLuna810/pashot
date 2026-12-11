# pashot — Windows y macOS

Fecha: 2026-12-11 · Parte de pashot ya publicado (https://github.com/LuisLuna810/pashot), que hoy
solo funciona en GNOME/Wayland con GTK4.

## Intención

Que pashot "así como está" funcione también en **Windows** y **macOS**, con una instalación igual
de simple que en Linux. El usuario usa Linux y Windows a diario; macOS lo probará otra persona, así
que debe quedar **compilado, empaquetado y casi listo**, aunque sin verificación propia.

## Decisiones del usuario

- **Enfoque C**: Linux sigue con la interfaz GTK4 actual, sin cambios de comportamiento. Windows y
  macOS tienen una interfaz nueva hecha con **egui/eframe**. Ambas comparten la lógica común.
- Windows debe quedar probado por el usuario; macOS, "casi listo" para que lo pruebe un tercero.
- Instalación simple.
- Sin la línea `Co-Authored-By` de Claude en los commits.

## Decisiones propuestas por Claude (a confirmar al aprobar este documento)

- **Paridad de funciones** en Windows/macOS con Linux: superposición multi-monitor con selección,
  barra que nunca se sale de la pantalla y anotaciones editables; guardado automático e historial;
  interfaz con Historial y Editor (zoom, bandeja de recientes, borrar con confirmación y deshacer);
  Ajustes (atajos y "abrir tras capturar"). Mismas teclas.
- **Icono en la bandeja del sistema** (área de notificación en Windows, barra de menús en macOS) con
  "Capturar", "Abrir pashot", "Ajustes" y "Salir": en esos sistemas una app residente sin ventana
  necesita una forma visible de abrirla y cerrarla.
- **Atajos por defecto**: `Ctrl+Mayús+S` captura y `Ctrl+Mayús+H` abre la interfaz en Windows;
  `⌘+Mayús+2` y `⌘+Mayús+H` en macOS (⌘+Mayús+3/4/5 son del sistema). Configurables en Ajustes.
- **Instalación**:
  - Windows: `pashot-setup.exe` (instalador con Inno Setup) desde GitHub Releases. Instala en el
    perfil del usuario (sin administrador), crea acceso en el menú Inicio, activa el arranque
    automático y arranca pashot. Desinstalable desde "Aplicaciones instaladas".
  - macOS: `pashot.dmg` con `pashot.app` (arrastrar a Aplicaciones). Sin firma ni notarización (no
    hay cuenta de desarrollador de Apple): la primera vez hay que abrirlo con clic derecho → Abrir,
    y conceder "Grabación de pantalla". Se documenta.
  - Linux: sin cambios (`install.sh`).
- **Compilación en GitHub Actions** para Windows (x86_64) y macOS (Apple Silicon y Intel), con
  publicación automática de los instaladores al crear una etiqueta `vX.Y.Z`. Motivo extra: la
  máquina de desarrollo no puede compilar para macOS y tiene muy poco disco.

## Orden de trabajo y compatibilidad (decisiones de Claude tras la revisión)

1. **Primero, la reestructuración en Linux** (workspace de 3 crates, `Flattener`, teclas abstractas)
   sin ningún cambio visible. Se entrega y **el usuario la verifica en GNOME antes de empezar con
   egui**. `install.sh` pasa a `cargo install --path crates/pashot-gtk` y sigue funcionando con
   `git pull && ./install.sh`.
2. Después, Windows/macOS en dos entregas: (a) captura, superposición, guardado, historial en disco,
   bandeja, atajos e instalador; (b) interfaz Historial/Editor/Ajustes.
3. **CI**: en cada push se compilan Windows y macOS y se adjuntan como artefactos descargables (para
   probar sin esperar a una versión); las etiquetas `vX.Y.Z` publican los instaladores en Releases.
4. **Compatibilidad entre sistemas**: el formato (original, JSON, PNG final) es el mismo y una
   captura se puede reeditar en cualquier sistema. Las anotaciones quedan en la misma posición; el
   texto puede verse con métricas ligeramente distintas (Pango en Linux, ab_glyph en
   Windows/macOS). Linux no cambia su forma de dibujar.
5. "Mismas teclas" = las teclas dentro de la captura y del editor (herramientas, Enter, Esc,
   deshacer…). Los atajos globales por defecto son propios de cada sistema (ver Decisiones).

## Objetivos

- Mismo comportamiento y teclas en los tres sistemas; mismas carpetas lógicas (Imágenes/Pashot,
  datos y configuración en las rutas estándar de cada sistema, vía `directories`).
- Linux no empeora: mismo binario, mismas funciones, mismas pruebas.
- Un solo repositorio; la lógica común se escribe y se prueba una vez.

## No objetivos

- Firmar/notarizar en macOS o firmar el ejecutable de Windows (aviso de SmartScreen la primera vez:
  "Más información → Ejecutar de todos modos"; se documenta).
- X11, KDE u otros escritorios Linux.
- Paquetes de tiendas (winget, Homebrew cask, Microsoft Store) — posible más adelante.
- Sincronizar historial entre equipos.

## Anti-objetivos

- Romper o cambiar el comportamiento en Linux.
- Duplicar la lógica de dominio (selección, colocación de la barra, anotaciones, historial) en las
  dos interfaces: solo la parte visual se escribe dos veces.
- Que en Windows/macOS haya que instalar a mano dependencias (GTK, Rust…) para usar pashot.

## Arquitectura

Workspace de Cargo con tres crates:

```
crates/pashot-core   Lógica sin interfaz (Rust puro, con pruebas):
                     geometry, annotate::{model, tools}, overlay::state (+ teclas abstractas),
                     db, save (sin el aplanado), paths, config, history_model, editor_model (View,
                     fit, sesión de edición), demo::Scene.
crates/pashot-gtk    Binario `pashot` para Linux (lo que existe hoy): portal, GNOME (gsettings),
                     render con Cairo, ventanas GTK. Solo se compila en Linux.
crates/pashot-egui   Binario `pashot` para Windows y macOS: eframe/egui, captura con `xcap`,
                     atajos globales con `global-hotkey`, bandeja con `tray-icon`, arranque
                     automático con `auto-launch`, portapapeles con `arboard`, render con
                     `tiny-skia` (+ `ab_glyph` y una fuente incluida para el texto).
```

- El aplanado (dibujar anotaciones sobre la imagen al guardar) lo hace cada interfaz con su motor
  (Cairo en Linux, tiny-skia en Windows/macOS) a través de un rasgo de `pashot-core`
  (`trait Flattener { fn flatten(&self, base, doc) -> RgbaImage }`) que recibe `save_capture` y
  `EditorSession::save`. Así el formato guardado (original + JSON + PNG final) es idéntico en todos
  los sistemas y las capturas se pueden editar en cualquiera.
- `overlay::keys` hoy depende de GDK; se separa en una enumeración de teclas propia en el núcleo y
  un traductor por interfaz (GDK en Linux, egui en Windows/macOS).

### Windows/macOS (`pashot-egui`)

- **Proceso residente** con icono de bandeja; **instancia única** (un segundo `pashot capture` /
  `pashot history` reenvía la orden a la instancia viva por un socket local / tubería con nombre).
- **Captura**: `xcap` lista monitores (posición, tamaño, escala) y captura cada uno; se reutiliza
  `slice`/geometría del núcleo para mapear lógico↔píxel.
- **Superposición**: una ventana sin bordes, siempre encima, del tamaño exacto de cada monitor
  (viewports de eframe), mostrando su captura congelada y oscurecida; selección, barra
  (`place_toolbar` del núcleo), anotaciones y teclas como en Linux. En macOS se usa ventana sin
  bordes del tamaño del monitor (no la pantalla completa nativa, que crea un "Space" con animación);
  quedar por encima de la barra de menús puede requerir ajustar el nivel de la ventana con código
  específico de macOS — **riesgo principal de macOS, a verificar por quien lo pruebe**.
- **Interfaz** (Historial / Editor / Ajustes) con la misma estructura que en Linux, en una ventana
  maximizada.
- **Atajos**: registrados con `global-hotkey`; guardados en `config.toml` (`capture_hotkey`,
  `history_hotkey`). Si el sistema u otra app ya usa la combinación, el registro falla y Ajustes lo
  muestra ("Esa combinación ya está en uso").
- **Arranque automático**: `auto-launch` (clave Run de Windows / LaunchAgent en macOS).
- **Permisos en macOS**: si falta "Grabación de pantalla", aviso con botón que abre Ajustes del
  Sistema en esa sección.

## Restricciones

- Rust estable; Linux mantiene GTK ≥ 4.14 / libadwaita ≥ 1.7.
- La máquina de desarrollo (Kali) tiene ~500 MB libres: compilar para Windows en local no es viable
  sin liberar espacio; las versiones de Windows/macOS se compilan en GitHub Actions.
- Sin red en la app; sin privilegios de administrador para instalar.
- Las pruebas de `pashot-core` corren en los tres sistemas en CI.

## Lo que queda al implementador

- Reparto exacto de módulos entre crates y nombres de rasgos.
- Mecanismo de instancia única (crate concreto).
- Detalles visuales de egui (tema oscuro/claro según el sistema, iconos dibujados como en Linux).
- Estructura de los workflows de CI y del script de Inno Setup / empaquetado `.app`.
