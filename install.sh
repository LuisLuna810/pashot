#!/usr/bin/env bash
# Instala pashot y lo deja listo para usar: compila, instala el binario, configura lanzador,
# arranque automático, atajo de teclado y permiso de captura, y arranca el servicio.
#
#   ./install.sh                                  # atajo por defecto: Shift+Super+S
#   PASHOT_HOTKEY='<Control><Shift>s' ./install.sh
#   PASHOT_HISTORY_HOTKEY='<Control><Shift>h' ./install.sh
set -euo pipefail

HOTKEY="${PASHOT_HOTKEY:-<Shift><Super>s}"
HISTORY_HOTKEY="${PASHOT_HISTORY_HOTKEY:-<Shift><Super>h}"
cd "$(dirname "$0")"

info() { printf '\033[1;36m==>\033[0m %s\n' "$*"; }
fail() { printf '\033[1;31merror:\033[0m %s\n' "$*" >&2; exit 1; }

if [ "${XDG_SESSION_TYPE:-}" != "wayland" ] || [[ "${XDG_CURRENT_DESKTOP:-}" != *GNOME* ]]; then
    printf '\033[1;33maviso:\033[0m pashot está pensado para GNOME sobre Wayland (sesión actual: %s / %s).\n' \
        "${XDG_CURRENT_DESKTOP:-?}" "${XDG_SESSION_TYPE:-?}"
fi

command -v cargo >/dev/null || fail "no se encuentra cargo. Instala Rust: curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
command -v pkg-config >/dev/null || fail "no se encuentra pkg-config. En Debian/Ubuntu: sudo apt install pkg-config"
for lib in gtk4 libadwaita-1; do
    pkg-config --exists "$lib" || fail "falta $lib para compilar. En Debian/Ubuntu: sudo apt install libgtk-4-dev libadwaita-1-dev
       Fedora: sudo dnf install gtk4-devel libadwaita-devel · Arch: sudo pacman -S gtk4 libadwaita"
done

info "Compilando e instalando (puede tardar unos minutos la primera vez)…"
cargo install --path . --locked

BIN="$(command -v pashot || echo "$HOME/.cargo/bin/pashot")"
[ -x "$BIN" ] || fail "no se encuentra el binario instalado en $BIN"

info "Configurando lanzador, arranque automático, atajos (captura $HOTKEY, interfaz $HISTORY_HOTKEY) y permiso de captura…"
"$BIN" setup --hotkey "$HOTKEY" --history-hotkey "$HISTORY_HOTKEY" </dev/null

info "Arrancando el servicio…"
pkill -x pashot 2>/dev/null || true
mkdir -p "$HOME/.cache/pashot"
setsid -f "$BIN" >"$HOME/.cache/pashot/pashot.log" 2>&1

info "Listo. Pulsa $HOTKEY para capturar y $HISTORY_HOTKEY para abrir la interfaz."
case ":$PATH:" in
    *":$HOME/.cargo/bin:"*) ;;
    *) echo "Nota: añade ~/.cargo/bin a tu PATH para usar el comando 'pashot' en la terminal." ;;
esac
