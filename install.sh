#!/usr/bin/env bash
set -euo pipefail

BIN_DIR="$HOME/.local/bin"
LIB_DIR="$HOME/.local/lib/marcilio-dock"
AUTOSTART_DIR="$HOME/.config/autostart"
APPS_DIR="$HOME/.local/share/applications"
CONFIG_FILE="$HOME/.config/marcilio-dock/config.toml"

BIN_PATH="$LIB_DIR/marcilio-dock"
OLD_BIN_PATH="$BIN_DIR/marcilio-dock-bin"
WRAPPER_PATH="$BIN_DIR/marcilio-dock"
AUTOSTART_FILE="$AUTOSTART_DIR/marcilio-dock.desktop"
SETTINGS_DESKTOP="$APPS_DIR/marcilio-dock-settings.desktop"

uninstall() {
    echo "Removendo a Marcilio Dock..."
    pkill -x marcilio-dock 2>/dev/null || true
    pkill -f "$OLD_BIN_PATH" 2>/dev/null || true
    rm -f "$WRAPPER_PATH" "$OLD_BIN_PATH" "$AUTOSTART_FILE" "$SETTINGS_DESKTOP"
    rm -rf "$LIB_DIR"
    echo "Marcilio Dock removida."
    if [ -f "$CONFIG_FILE" ]; then
        echo "Configuração preservada em: $CONFIG_FILE"
    fi
}

if [ "${1:-}" = "--uninstall" ]; then
    uninstall
    exit 0
fi

if [ "${1:-}" = "--help" ] || [ "${1:-}" = "-h" ]; then
    echo "Uso: ./install.sh [--uninstall]"
    exit 0
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

for cmd in cargo pkg-config; do
    if ! command -v "$cmd" >/dev/null 2>&1; then
        echo "Erro: '$cmd' não encontrado. Instale as dependências no Fedora:" >&2
        echo "  sudo dnf install rust cargo gcc gtk4-devel gtk4-layer-shell-devel wayland-devel pkgconf-pkg-config" >&2
        exit 1
    fi
done

# Usa o sysroot local se existir e o sistema não tiver os pacotes -devel.
SYSROOT="${MARCILIO_DOCK_SYSROOT:-$HOME/.local/share/marcilio-dock-build/sysroot}"
LINKS="${MARCILIO_DOCK_LINKS:-$HOME/.local/share/marcilio-dock-build/links}"
if [ -d "$SYSROOT/usr/lib64/pkgconfig" ] && ! pkg-config --exists gtk4-layer-shell-0 2>/dev/null; then
    export PKG_CONFIG_PATH="$SYSROOT/usr/lib64/pkgconfig:/usr/lib64/pkgconfig:/usr/share/pkgconfig"
    export RUSTFLAGS="-L $SYSROOT/usr/lib64 -L $LINKS"
fi

echo "Compilando marcilio-dock (release)..."
cargo build --release --locked

mkdir -p "$BIN_DIR" "$LIB_DIR" "$AUTOSTART_DIR" "$APPS_DIR"
install -m755 target/release/marcilio-dock "$BIN_PATH"
# Nome antigo do binário: o processo passa a se chamar marcilio-dock.
rm -f "$OLD_BIN_PATH"

# Copia libgtk4-layer-shell local se disponível e não instalada no sistema.
if [ -d "$SYSROOT/usr/lib64" ] && ! ldconfig -p 2>/dev/null | grep -q libgtk4-layer-shell.so.0; then
    mkdir -p "$LIB_DIR"
    cp -a "$SYSROOT"/usr/lib64/libgtk4-layer-shell.so* "$LIB_DIR/" 2>/dev/null || true
fi

cat > "$WRAPPER_PATH" <<'EOF'
#!/bin/sh
if [ -d "$HOME/.local/lib/marcilio-dock" ]; then
    export LD_LIBRARY_PATH="$HOME/.local/lib/marcilio-dock${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
fi
: "${GSK_RENDERER:=cairo}"
export GSK_RENDERER
: "${MALLOC_ARENA_MAX:=2}"
export MALLOC_ARENA_MAX
exec "$HOME/.local/lib/marcilio-dock/marcilio-dock" "$@"
EOF
chmod +x "$WRAPPER_PATH"

cat > "$AUTOSTART_FILE" <<EOF
[Desktop Entry]
Type=Application
Name=Marcilio Dock
Comment=Inicia a Marcilio Dock ao entrar na sessão
Exec=$WRAPPER_PATH
Icon=marcilio-dock
Terminal=false
X-KDE-autostart-after=panel
OnlyShowIn=KDE;
EOF

cat > "$SETTINGS_DESKTOP" <<EOF
[Desktop Entry]
Type=Application
Version=1.5
Name=Marcilio Dock
GenericName=Configurações da Marcilio Dock
Comment=Abre a tela de configuração da Marcilio Dock
Exec=$WRAPPER_PATH --settings
Icon=marcilio-dock
Terminal=false
Categories=Settings;DesktopSettings;
Keywords=dock;marcilio;configuração;personalizar;
StartupNotify=true
StartupWMClass=marcilio-dock
EOF

echo "Marcilio Dock instalada em $WRAPPER_PATH"
echo "Para iniciar agora: $WRAPPER_PATH &"
