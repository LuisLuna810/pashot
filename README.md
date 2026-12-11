# pashot

Herramienta de capturas de pantalla para **GNOME sobre Wayland**, escrita en Rust. Selecciona
una zona en **cualquiera de tus monitores**, anótala con una barra de herramientas que **siempre
queda visible y pulsable**, y cada captura se guarda sola en un historial con las anotaciones
reeditables.

Nace para resolver dos problemas de Flameshot en GNOME/Wayland: que solo deja seleccionar en un
monitor, y que con selecciones muy grandes la barra de herramientas queda fuera de la pantalla.

![Captura con anotaciones](docs/screenshots/captura.png)

*Al pulsar el atajo, todos los monitores se congelan: seleccionas una zona, anotas con la barra de
herramientas (que nunca se sale de la pantalla) y pulsas Enter.*

![Dos monitores](docs/screenshots/captura-dos-monitores.png)

![Historial](docs/screenshots/historial.png)

| Editor | Ajustes |
|---|---|
| ![Editor](docs/screenshots/editor.png) | ![Ajustes](docs/screenshots/ajustes.png) |

*Capturas con datos de ejemplo.*

## Características

- Congela **todos los monitores** a la vez; seleccionas en el que quieras.
- **Barra de herramientas que nunca se sale de la pantalla**: se coloca debajo, encima o a un lado
  de la selección y, si no cabe en ningún sitio, dentro de ella. Se puede arrastrar por su asa.
- Anotaciones **editables**: rectángulo, elipse, flecha, línea, lápiz, marcador, texto (con
  tildes), pixelado y contador numerado; color, grosor y tamaño de letra; mover, borrar,
  deshacer/rehacer.
- **Guardado automático** de cada captura: imagen final, original sin anotaciones y anotaciones en
  JSON, reeditables en cualquier momento.
- **Interfaz con historial y editor** (atajo propio, `Shift+Super+H`): capturas agrupadas por día,
  filtros y búsqueda, editor con las mismas herramientas y bandeja de recientes.
- Copia al portapapeles, que **sigue disponible tras cerrar** la captura.
- Ligera: un binario de ~5 MB que queda residente para abrir la captura al instante.

## Requisitos

- **Linux**: GNOME en sesión **Wayland** (probado en GNOME 50), con libadwaita ≥ 1.7 (Debian 13,
  Ubuntu 25.04, Fedora 42, Arch o posteriores).
- **Windows** 10/11 y **macOS** 11 o posterior: sin requisitos, el instalador lo incluye todo.

## Instalación

### Windows

1. Descarga **`pashot-setup.exe`** de la [última versión](https://github.com/LuisLuna810/pashot/releases/latest).
2. Ábrelo. Como el instalador no está firmado, Windows puede mostrar «Windows protegió su PC»:
   pulsa **Más información → Ejecutar de todos modos**.
3. Siguiente → Instalar. No necesita permisos de administrador.

pashot queda en la bandeja del sistema (junto al reloj). **`Ctrl+Alt+S`** captura. Desde el icono
de la bandeja: Capturar, Abrir carpeta de capturas, Iniciar con el sistema y Salir. Se desinstala
desde *Configuración → Aplicaciones*.

### macOS

1. Descarga **`pashot.dmg`** de la [última versión](https://github.com/LuisLuna810/pashot/releases/latest)
   y arrastra **pashot** a *Aplicaciones*.
2. La primera vez, **clic derecho → Abrir** (la app no está firmada por Apple).
3. Concede **Grabación de pantalla** cuando lo pida (*Ajustes del Sistema → Privacidad y
   seguridad*) y vuelve a abrir pashot.

pashot vive en la barra de menús. **`⌘+⇧+2`** captura.

### Linux (GNOME)

```sh
git clone https://github.com/LuisLuna810/pashot.git
cd pashot
./install.sh
```

Y listo: **`Shift+Super+S`** para capturar y **`Shift+Super+H`** para abrir la interfaz.

El instalador lo hace todo:

1. Si faltan las dependencias de compilación (GTK 4 y libadwaita), las instala con el gestor de
   paquetes de tu distribución (apt, dnf, pacman o zypper). Te pregunta antes de usar `sudo`.
2. Si no tienes Rust, lo instala en tu usuario con [rustup](https://rustup.rs) (te pregunta antes).
3. Compila e instala pashot en `~/.cargo/bin/pashot`.
4. Configura lanzador, arranque automático, atajos de teclado y permiso de captura.
5. Arranca pashot.

Para elegir otros atajos desde el principio:

```sh
PASHOT_HOTKEY='<Control><Shift>s' PASHOT_HISTORY_HOTKEY='<Control><Shift>h' ./install.sh
```

(También se pueden cambiar después desde los Ajustes de la interfaz.) Con `PASHOT_YES=1` no
pregunta nada. Para **actualizar**, `git pull` y vuelve a ejecutar `./install.sh`.

### Qué se configura

| Qué | Dónde / cómo |
|---|---|
| Lanzador | `~/.local/share/applications/io.github.LuisLuna810.pashot.desktop` (abre la interfaz; clic derecho → «Capturar») |
| Arranque automático | `~/.config/autostart/io.github.LuisLuna810.pashot.desktop` |
| Atajos de teclado | Atajos personalizados de GNOME: `pashot capture` y `pashot history` |
| Permiso de captura | Se guarda en el portal de GNOME que pashot puede capturar |

**Sobre el permiso de captura.** En Wayland, GNOME solo deja capturar la pantalla a las apps con
permiso, y normalmente lo pide con un diálogo. Ese diálogo no puede salir para una app en segundo
plano como pashot, así que GNOME denegaría todas las capturas. Para evitarlo, pashot concede su
propio permiso al instalarse (y lo comprueba cada vez que arranca, por si se hubiera borrado).
Solo afecta a pashot; puedes retirarlo cuando quieras (ver *Solución de problemas*).

Ejecutar el instalador de nuevo es seguro: actualiza lo existente sin duplicar nada.

## Uso

Pulsa el atajo (o ejecuta `pashot capture`). Todos los monitores se congelan y se oscurecen.

1. **Arrastra** para seleccionar una zona en cualquier monitor. Empezar a arrastrar en otro sitio
   crea una selección nueva (un clic suelto no borra nada).
2. **Ajusta**: arrastra los bordes o esquinas para redimensionar; con la herramienta Seleccionar,
   arrastra el interior para mover la selección.
3. **Anota** con la barra de herramientas o con el teclado.
4. **Termina** con `Enter` (copia y guarda) o `Esc` (cancela).

### Atajos dentro de la captura

| Tecla | Acción |
|---|---|
| `S` | Seleccionar / mover (anotaciones y selección) |
| `R` `E` `A` `L` | Rectángulo, elipse, flecha, línea |
| `P` `M` | Lápiz, marcador (resaltado translúcido) |
| `T` | Texto (mientras escribes, las letras escriben; `Esc` termina el texto) |
| `X` `N` | Pixelar, contador numerado |
| `Supr` | Borrar la anotación seleccionada |
| `Ctrl+Z` / `Ctrl+Shift+Z` | Deshacer / rehacer |
| Flechas (`Shift` = ×10) | Mover la selección píxel a píxel |
| `Enter` o `Ctrl+C` | Copiar al portapapeles, guardar y cerrar |
| `Ctrl+S` | Guardar sin copiar y cerrar |
| `Ctrl+Shift+S` | Guardar como… (además del historial) |
| `Esc` | Deseleccionar la anotación; si no hay ninguna, cancelar |

Sin selección, `Enter` / `Ctrl+S` capturan el **monitor entero** que está bajo el ratón.

## La interfaz

Ábrela con **`Shift+Super+H`**, con `pashot history` o desde el menú de aplicaciones («Pashot»).
Tiene dos pestañas:

**Historial** — tus capturas agrupadas por día («Hoy», «Ayer», «martes 9 de diciembre»…).

- Filtros por fecha (Todas, Hoy, Ayer, 7 días, 30 días) y por monitor; búsqueda por nombre,
  monitor o fecha (`11/12/2026`), sin importar mayúsculas ni tildes.
- **Clic** en una captura → se abre en el Editor.
- **Clic derecho** (o tecla Menú): Editar, Copiar imagen, Abrir con la aplicación predeterminada,
  Mostrar en la carpeta, Borrar. Con una captura enfocada: `Supr` borra y `Ctrl+C` copia.
- **Borrar se puede deshacer**: aparece «Captura eliminada · Deshacer» durante 5 segundos; los
  ficheros se borran de verdad después.
- Las capturas editadas muestran un lápiz.

**Editor** — la captura con sus anotaciones, que puedes mover, borrar o ampliar con las mismas
herramientas y teclas que al capturar.

- **Guardar** (`Ctrl+S`) rehace la imagen final y la miniatura. El original sin anotaciones nunca
  se modifica, así que siempre puedes volver a editar.
- **Copiar** (`Ctrl+C`) copia la versión actual al portapapeles (aunque no la hayas guardado).
- **Borrar** la captura (con deshacer).
- Abajo, la **bandeja de recientes**: clic en una miniatura para saltar a esa captura.
- Si tienes cambios sin guardar, la pestaña muestra «Editor •» y pashot pregunta antes de cambiar
  de captura o cerrar.

**Ajustes** (botón ⚙ o `Ctrl+,`):

| Ajuste | Qué hace |
|---|---|
| Atajo de captura / de la interfaz | «Cambiar» y pulsa la nueva combinación (`Esc` cancela, `Retroceso` lo desactiva). Avisa si otra app o GNOME ya la usa y, si es de GNOME, ofrece quitársela (y devolvérsela cuando pashot deje de usarla). |
| Abrir la interfaz tras capturar | Desactivado por defecto. Si lo activas, al terminar una captura se abre en el Editor. |
| Carpeta de capturas | Muestra la ruta y la abre. |

## Cambiar el atajo de teclado

Lo más fácil: **Ajustes de la interfaz → Atajos de teclado → Cambiar**. También:

```sh
# Con pashot (formato de GNOME)
pashot setup --hotkey '<Control><Shift>s'
pashot setup --hotkey 'Print'            # Impr Pant (si GNOME lo usa, ver «El atajo no hace nada»)
pashot setup --history-hotkey '<Super>h' # atajo de la interfaz
```

- **Desde Ajustes**: *Ajustes → Teclado → Ver y personalizar atajos → Atajos personalizados →
  Pashot / Pashot (interfaz)*.
- **Desde la terminal**:
  ```sh
  gsettings set org.gnome.settings-daemon.plugins.media-keys.custom-keybinding:/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/pashot/ binding '<Shift><Super>s'
  ```

Formato: modificadores entre `< >` seguidos de la tecla, p. ej. `<Super>p`, `<Control><Alt>s`,
`<Shift><Super>s`, `Print`.

## Dónde se guarda todo

| Qué | Dónde |
|---|---|
| Capturas (imagen final) | `~/Imágenes/Pashot/AAAA/MM/AAAA-MM-DD_HH-MM-SS.png` |
| Original sin anotaciones | junto a la anterior, `….orig.png` |
| Miniaturas | `~/.cache/pashot/thumbs/<id>.png` |
| Historial (SQLite) | `~/.local/share/pashot/pashot.db` |
| Configuración | `~/.config/pashot/config.toml` |
| Binario | `~/.cargo/bin/pashot` |

La carpeta de imágenes es la de tu sistema (`xdg-user-dir PICTURES`): `~/Imágenes` en español,
`~/Pictures` en inglés. Si dos capturas caen en el mismo segundo, la segunda lleva sufijo `-2`.

El historial guarda por captura: rutas, fecha, tamaño, monitor y las anotaciones en JSON. Puedes
consultarlo con `sqlite3 ~/.local/share/pashot/pashot.db 'select id, path, monitor from captures'`.

## Solución de problemas

### «No se pudo capturar la pantalla: GNOME ha denegado la captura» / «Portal request didn't succeed»

pashot no tiene permiso de captura. GNOME intenta preguntarte con un diálogo, pero no puede
mostrarlo porque pashot corre en segundo plano, así que deniega la captura. pashot se concede el
permiso al arrancar, así que normalmente basta con reiniciar el servicio o repetir la
configuración:

```sh
pkill pashot; pashot &      # o bien: pashot setup
```

Comprobar el permiso:

```sh
gdbus call --session --dest org.freedesktop.impl.portal.PermissionStore \
  --object-path /org/freedesktop/impl/portal/PermissionStore \
  --method org.freedesktop.impl.portal.PermissionStore.Lookup screenshot screenshot
# Debe aparecer 'io.github.LuisLuna810.pashot': ['yes']
```

Retirarlo (pashot volverá a concedérselo la próxima vez que arranque, así que desinstálalo si no
quieres que lo tenga):

```sh
gdbus call --session --dest org.freedesktop.impl.portal.PermissionStore \
  --object-path /org/freedesktop/impl/portal/PermissionStore \
  --method org.freedesktop.impl.portal.PermissionStore.DeletePermission screenshot screenshot io.github.LuisLuna810.pashot
```

### El atajo no hace nada

1. **¿Está el servicio en marcha?** `pgrep -a pashot`. Si no, arráncalo con `pashot &` (o cierra
   sesión y vuelve a entrar).
2. **¿Funciona a mano?** Ejecuta `pashot capture`. Si eso abre la captura, el problema es el atajo.
3. **¿Otro programa usa el mismo atajo?** Si otro atajo personalizado (p. ej. Flameshot) o uno de
   GNOME usa la misma combinación, solo funciona uno. Revisa *Ajustes → Teclado → Atajos*.
4. **`Impr Pant`** lo usa la captura propia de GNOME. Ejecutado en una terminal,
   `pashot setup --hotkey Print` pregunta antes de quitárselo. Para devolvérselo:
   `gsettings reset org.gnome.shell.keybindings show-screenshot-ui`.

### Venía de Flameshot

Desactiva su atajo para que no compita con pashot (en *Ajustes → Teclado → Atajos
personalizados*), o elige otra combinación para pashot.

### Tarda medio segundo en aparecer

Es el portal de capturas de GNOME, que tarda ~0,5 s en entregar la imagen; pashot añade ~0,1 s.
En Wayland no hay una vía más rápida para apps normales.

### El portapapeles está vacío al pegar

En Wayland el contenido copiado desaparece si el programa que lo ofrece termina. pashot queda
residente para evitarlo: comprueba que el servicio sigue en marcha (`pgrep -a pashot`).

### Ver los registros

```sh
pkill pashot; pashot          # en primer plano, con los mensajes en la terminal
journalctl --user -b | grep -i pashot   # si arrancó automáticamente
```

Los avisos `radv is not a conformant Vulkan implementation` o `VK_SUBOPTIMAL_KHR` vienen del driver
gráfico de AMD y son inofensivos.

### La compilación falla con «gtk4 was not found» o «libadwaita-1 not found»

Faltan las cabeceras de GTK 4 / libadwaita. `install.sh` las instala solo; si tu gestor de
paquetes no es apt, dnf, pacman ni zypper, instala a mano los paquetes de desarrollo de GTK 4 y
libadwaita y vuelve a ejecutarlo. Si dice que tu libadwaita es anterior a 1.7, tu distribución es
demasiado antigua para pashot.

### ¿X11, KDE u otros escritorios?

No están soportados por ahora: pashot está hecho y probado para GNOME sobre Wayland.
Con monitores de **escalas distintas** (p. ej. portátil HiDPI + monitor normal) el recorte puede
desplazarse; con escalas iguales funciona bien.

## Desinstalar

```sh
pkill pashot
cargo uninstall pashot
rm ~/.local/share/applications/io.github.LuisLuna810.pashot.desktop \
   ~/.config/autostart/io.github.LuisLuna810.pashot.desktop
gdbus call --session --dest org.freedesktop.impl.portal.PermissionStore \
  --object-path /org/freedesktop/impl/portal/PermissionStore \
  --method org.freedesktop.impl.portal.PermissionStore.DeletePermission screenshot screenshot io.github.LuisLuna810.pashot
# Quita los atajos en Ajustes → Teclado → Atajos personalizados → Pashot y Pashot (interfaz)
# Opcional: tus capturas e historial
rm -r ~/Imágenes/Pashot ~/.local/share/pashot ~/.cache/pashot ~/.config/pashot
```

## Desarrollo

El repositorio es un *workspace* de Cargo:

| Crate | Qué es |
|---|---|
| `crates/pashot-core` | Lógica común sin interfaz: geometría y colocación de la barra, anotaciones y herramientas, estado de la captura, historial (SQLite), guardado, configuración. Con pruebas; compila en Linux, Windows y macOS. |
| `crates/pashot-gtk` | La app de Linux (GNOME/Wayland, GTK4): portal de capturas, atajos de GNOME, ventanas, dibujo con Cairo. |

```sh
cargo test --workspace     # todas las pruebas (Linux)
cargo test -p pashot-core  # solo el núcleo (cualquier sistema)
cargo run -p pashot-gtk -- capture
```

GitHub Actions ejecuta las pruebas del núcleo en Linux, Windows y macOS en cada cambio.

El diseño y los planes de implementación están en `docs/superpowers/`.
