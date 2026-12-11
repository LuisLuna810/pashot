# Capturador

Capturas de pantalla para GNOME/Wayland escritas en Rust: selecciona una zona en **cualquier
monitor**, anótala con una barra de herramientas que **siempre queda visible**, y cada captura se
guarda sola en un historial (original + anotaciones reeditables).

## Instalación

```sh
sudo apt install libgtk-4-dev libadwaita-1-dev   # dependencias de compilación
cargo install --path .                            # binario en ~/.cargo/bin/capturador
capturador setup                                  # lanzador, autoarranque y atajo (Impr Pant)
capturador &                                      # arranca el servicio sin cerrar sesión
```

Otro atajo: `capturador setup --hotkey '<Shift><Super>s'` (formato de GNOME). Volver a ejecutarlo
cambia el atajo; también se puede editar en *Ajustes → Teclado → Atajos personalizados*.

Si eliges `Print` y GNOME lo usa para su propia captura, `setup` pregunta antes de quitárselo
(se restaura con `gsettings reset org.gnome.shell.keybindings show-screenshot-ui`).

## Uso

`capturador capture` (o el atajo) congela todos los monitores. Arrastra para seleccionar; empezar en
otro monitor descarta la selección anterior. Arrastra los bordes para redimensionar y el interior
(herramienta Seleccionar) para mover.

| Tecla | Acción |
|---|---|
| `S` `R` `E` `A` `L` `P` `M` `T` `X` `N` | Seleccionar, rectángulo, elipse, flecha, línea, lápiz, marcador, texto, pixelar, contador |
| `Ctrl+Z` / `Ctrl+Shift+Z` | Deshacer / rehacer |
| `Supr` | Borrar la anotación seleccionada |
| Flechas (`Shift` ×10) | Mover la selección |
| `Enter` / `Ctrl+C` | Copiar, guardar y cerrar (sin selección: el monitor entero bajo el ratón) |
| `Ctrl+S` | Guardar sin copiar y cerrar |
| `Ctrl+Shift+S` | Guardar como… (además del historial) |
| `Esc` | Quitar la selección de la anotación; si no hay, cancelar |

Con la herramienta Texto, las letras escriben (no cambian de herramienta); `Esc` termina el texto.

## Dónde se guarda

- Imágenes: `~/Imágenes/Capturador/AAAA/MM/AAAA-MM-DD_HH-MM-SS.png` (final) y `….orig.png` (original).
- Miniaturas: `~/.cache/capturador/thumbs/`.
- Historial: `~/.local/share/capturador/capturador.db` (SQLite; incluye las anotaciones en JSON).

## Notas

- La captura se pide al portal de GNOME (`org.freedesktop.portal.Screenshot`); tarda ~0,5 s en
  responder, así que la superposición aparece ~0,6 s después del atajo.
- El proceso queda residente para que el portapapeles de Wayland siga disponible tras cerrar.
- Pruebas: `cargo test`.
