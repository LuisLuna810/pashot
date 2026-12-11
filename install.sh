#!/usr/bin/env bash
# Instala pashot y lo deja listo para usar. Si faltan, instala las dependencias de compilación
# (con apt, dnf, pacman o zypper) y Rust, siempre preguntando antes. Después compila, instala el
# binario, configura lanzador, arranque automático, atajos y permiso de captura, y arranca el
# servicio.
#
#   ./install.sh
#   PASHOT_HOTKEY='<Control><Shift>s' PASHOT_HISTORY_HOTKEY='<Control><Shift>h' ./install.sh
#   PASHOT_YES=1 ./install.sh        # no preguntar (instala lo que falte directamente)
set -euo pipefail

HOTKEY="${PASHOT_HOTKEY:-<Shift><Super>s}"
HISTORY_HOTKEY="${PASHOT_HISTORY_HOTKEY:-<Shift><Super>h}"
cd "$(dirname "$0")"

info() { printf '\033[1;36m==>\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33maviso:\033[0m %s\n' "$*"; }
fail() { printf '\033[1;31merror:\033[0m %s\n' "$*" >&2; exit 1; }

# Pregunta sí/no (por defecto sí). Sin terminal o con PASHOT_YES=1, responde que sí.
confirm() {
    if [ "${PASHOT_YES:-}" = "1" ] || [ ! -t 0 ]; then return 0; fi
    printf '%s [S/n] ' "$1"
    read -r answer
    case "${answer,,}" in n|no) return 1 ;; *) return 0 ;; esac
}

if [ "${XDG_SESSION_TYPE:-}" != "wayland" ] || [[ "${XDG_CURRENT_DESKTOP:-}" != *GNOME* ]]; then
    warn "pashot está pensado para GNOME sobre Wayland (sesión actual: ${XDG_CURRENT_DESKTOP:-?} / ${XDG_SESSION_TYPE:-?})."
fi

# 1. Dependencias de compilación (GTK 4 y libadwaita con cabeceras).
deps_ok() { command -v pkg-config >/dev/null && pkg-config --exists gtk4 libadwaita-1 && command -v cc >/dev/null; }
if ! deps_ok; then
    if command -v apt-get >/dev/null; then
        cmd=(sudo apt-get install -y build-essential pkg-config libgtk-4-dev libadwaita-1-dev)
    elif command -v dnf >/dev/null; then
        cmd=(sudo dnf install -y gcc pkgconf-pkg-config gtk4-devel libadwaita-devel)
    elif command -v pacman >/dev/null; then
        cmd=(sudo pacman -S --needed --noconfirm base-devel gtk4 libadwaita)
    elif command -v zypper >/dev/null; then
        cmd=(sudo zypper install -y gcc pkg-config gtk4-devel libadwaita-devel)
    else
        fail "faltan GTK 4 y libadwaita (con cabeceras) y no reconozco tu gestor de paquetes. Instálalos y vuelve a ejecutar."
    fi
    info "Faltan dependencias de compilación. Se instalarán con:"
    echo "    ${cmd[*]}"
    confirm "¿Instalarlas ahora?" || fail "no se puede compilar sin ellas."
    "${cmd[@]}"
    deps_ok || fail "siguen faltando dependencias (¿tu distribución trae libadwaita ≥ 1.7?)."
fi
pkg-config --atleast-version=1.7 libadwaita-1 || fail "pashot necesita libadwaita ≥ 1.7 (tienes $(pkg-config --modversion libadwaita-1))."

# 2. Rust.
if ! command -v cargo >/dev/null; then
    [ -x "$HOME/.cargo/bin/cargo" ] && export PATH="$HOME/.cargo/bin:$PATH"
fi
if ! command -v cargo >/dev/null; then
    info "Falta Rust. Se instalará con rustup (https://rustup.rs) en tu usuario, sin sudo."
    confirm "¿Instalar Rust ahora?" || fail "no se puede compilar sin Rust."
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
    export PATH="$HOME/.cargo/bin:$PATH"
fi

# 3. Compilar e instalar.
info "Compilando e instalando (la primera vez tarda unos minutos)…"
# Instalaciones anteriores a la reorganización en workspace usaban el paquete "pashot".
if cargo install --list | grep -q '^pashot v'; then
    cargo uninstall pashot >/dev/null
fi
cargo install --path crates/pashot-gtk --locked

BIN="$HOME/.cargo/bin/pashot"
[ -x "$BIN" ] || BIN="$(command -v pashot)" || fail "no se encuentra el binario instalado"

# 4. Configurar y arrancar.
info "Configurando lanzador, arranque automático, atajos y permiso de captura…"
"$BIN" setup --hotkey "$HOTKEY" --history-hotkey "$HISTORY_HOTKEY" </dev/null

info "Arrancando el servicio…"
pkill -x pashot 2>/dev/null || true
mkdir -p "$HOME/.cache/pashot"
setsid -f "$BIN" >"$HOME/.cache/pashot/pashot.log" 2>&1

info "Listo. $HOTKEY para capturar · $HISTORY_HOTKEY para abrir la interfaz."
case ":$PATH:" in
    *":$HOME/.cargo/bin:"*) ;;
    *) echo "Nota: añade ~/.cargo/bin a tu PATH para usar el comando 'pashot' en la terminal." ;;
esac
