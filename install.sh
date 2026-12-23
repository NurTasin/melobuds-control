#!/usr/bin/env bash
# Installer for MeloBuds Control (Linux).
#
# Host this script on GitHub and run:
#   curl -fsSL https://raw.githubusercontent.com/NurTasin/melobuds-control/refs/heads/main/install.sh | bash
#
# Options:
#   --local               Build and install from the current repository directory
#   --from-source         Force cloning and building from source instead of release tarball
#   --repo OWNER/REPO     GitHub repository slug (default: $MELOBUDS_REPO or NurTasin/melobuds-control)
#   --ref REF             Git branch/tag to build from (default: $MELOBUDS_REF or main)
#   --prefix DIR          Install prefix (default: $MELOBUDS_PREFIX or $HOME/.local)
#   --uninstall           Remove installed binaries, icons, and desktop entry
#   -h, --help            Show this help message
set -euo pipefail

APP_ID="melobuds-control"
GUI_BIN="melobuds-gui"
CLI_BIN="melobuds"

REPO="${MELOBUDS_REPO:-NurTasin/melobuds-control}"
REF="${MELOBUDS_REF:-main}"
PREFIX="${MELOBUDS_PREFIX:-$HOME/.local}"
MODE="auto"

usage() {
    sed -n '2,15p' "$0" 2>/dev/null || cat <<'EOF'
Usage: install.sh [OPTIONS]
  --local               Build and install from the current repository directory
  --from-source         Force building from source
  --repo OWNER/REPO     GitHub repository slug
  --ref REF             Git branch or tag (default: main)
  --prefix DIR          Install prefix (default: ~/.local)
  --uninstall           Remove installed files
  -h, --help            Show this help
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --local)       MODE="local"; shift ;;
        --from-source) MODE="source"; shift ;;
        --uninstall)   MODE="uninstall"; shift ;;
        --repo)        REPO="${2:?--repo requires OWNER/REPO}"; shift 2 ;;
        --ref)         REF="${2:?--ref requires a branch or tag}"; shift 2 ;;
        --prefix)      PREFIX="${2:?--prefix requires a directory}"; shift 2 ;;
        -h|--help)     usage; exit 0 ;;
        *) echo "Unknown option: $1" >&2; usage; exit 1 ;;
    esac
done

BIN_DIR="$PREFIX/bin"
APP_DIR="$PREFIX/share/applications"
ICON_BASE="$PREFIX/share/icons/hicolor"

log()  { printf '\033[1;36m==>\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33mwarn:\033[0m %s\n' "$*" >&2; }
die()  { printf '\033[1;31merror:\033[0m %s\n' "$*" >&2; exit 1; }

refresh_caches() {
    if command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
    fi
    if command -v gtk-update-icon-cache >/dev/null 2>&1; then
        gtk-update-icon-cache -f -t "$ICON_BASE" >/dev/null 2>&1 || true
    fi
}

do_uninstall() {
    log "Uninstalling MeloBuds Control from $PREFIX..."
    rm -f "$BIN_DIR/$GUI_BIN" "$BIN_DIR/$CLI_BIN"
    rm -f "$APP_DIR/$APP_ID.desktop"
    rm -f "$ICON_BASE/scalable/apps/$APP_ID.svg"
    for sz in 64 128 256 512; do
        rm -f "$ICON_BASE/${sz}x${sz}/apps/$APP_ID.png"
    done
    refresh_caches
    log "Uninstalled cleanly."
    exit 0
}

if [[ "$MODE" == "uninstall" ]]; then
    do_uninstall
fi

print_dep_help() {
    warn "Missing build dependencies. Install them for your distro and re-run:"
    if command -v dnf >/dev/null 2>&1; then
        warn "  sudo dnf install dbus-devel fontconfig-devel freetype-devel libxkbcommon-devel wayland-devel libX11-devel libXcursor-devel libXrandr-devel libXi-devel mesa-libEGL-devel"
    elif command -v apt-get >/dev/null 2>&1; then
        warn "  sudo apt-get install build-essential pkg-config libdbus-1-dev libfontconfig1-dev libfreetype-dev libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev libegl-dev"
    elif command -v pacman >/dev/null 2>&1; then
        warn "  sudo pacman -S base-devel dbus fontconfig freetype2 libxkbcommon wayland libx11 libxcursor libxrandr libxi mesa"
    elif command -v zypper >/dev/null 2>&1; then
        warn "  sudo zypper install gcc pkg-config dbus-1-devel fontconfig-devel freetype2-devel libxkbcommon-devel wayland-devel libX11-devel libXcursor-devel libXrandr-devel libXi-devel Mesa-libEGL-devel"
    fi
    if ! command -v cargo >/dev/null 2>&1; then
        warn "Install Rust toolchain:"
        warn "  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
    fi
}

check_build_deps() {
    if [[ -d "$HOME/.cargo/bin" ]]; then
        export PATH="$HOME/.cargo/bin:$PATH"
    fi
    local missing=0
    if ! command -v cargo >/dev/null 2>&1; then
        warn "cargo not found."
        missing=1
    fi
    if ! command -v pkg-config >/dev/null 2>&1 || ! pkg-config --exists dbus-1 2>/dev/null; then
        warn "dbus-1 development headers not found."
        missing=1
    fi
    if [[ "$missing" -ne 0 ]]; then
        print_dep_help
        exit 1
    fi
}

install_assets() {
    local src="$1"
    mkdir -p "$BIN_DIR" "$APP_DIR" "$ICON_BASE/scalable/apps"

    install -m 755 "$2" "$BIN_DIR/$GUI_BIN"
    if [[ -n "${3:-}" && -f "$3" ]]; then
        install -m 755 "$3" "$BIN_DIR/$CLI_BIN"
    fi

    # Install scalable SVG icon and PNG sizes when available
    if [[ -f "$src/assets/icons/$APP_ID.svg" ]]; then
        install -m 644 "$src/assets/icons/$APP_ID.svg" "$ICON_BASE/scalable/apps/$APP_ID.svg"
    fi
    for sz in 64 128 256 512; do
        if [[ -f "$src/assets/icons/png/$APP_ID-${sz}.png" ]]; then
            mkdir -p "$ICON_BASE/${sz}x${sz}/apps"
            install -m 644 "$src/assets/icons/png/$APP_ID-${sz}.png" "$ICON_BASE/${sz}x${sz}/apps/$APP_ID.png"
        fi
    done

    # Install desktop entry with absolute Exec/TryExec so app drawers find it even without ~/.local/bin in PATH
    local desktop_src="$src/packaging/$APP_ID.desktop"
    local desktop_dst="$APP_DIR/$APP_ID.desktop"
    if [[ -f "$desktop_src" ]]; then
        sed -e "s|^Exec=.*|Exec=$BIN_DIR/$GUI_BIN|" \
            -e "s|^TryExec=.*|TryExec=$BIN_DIR/$GUI_BIN|" \
            "$desktop_src" > "$desktop_dst"
        chmod 644 "$desktop_dst"
    else
        cat > "$desktop_dst" <<EOF
[Desktop Entry]
Type=Application
Name=MeloBuds Control
GenericName=Earbuds Controller
Comment=Control ANC, Transparency, EQ, LDAC, and settings for QCY MeloBuds earbuds
Exec=$BIN_DIR/$GUI_BIN
TryExec=$BIN_DIR/$GUI_BIN
Icon=$APP_ID
Terminal=false
Categories=AudioVideo;Audio;
Keywords=QCY;MeloBuds;HT08;Earbuds;Headphones;ANC;Transparency;EQ;LDAC;Bluetooth;
StartupNotify=true
StartupWMClass=melobuds-control
EOF
        chmod 644 "$desktop_dst"
    fi

    refresh_caches
}

TMPDIR_WORK=""
cleanup() {
    if [[ -n "$TMPDIR_WORK" && -d "$TMPDIR_WORK" ]]; then
        rm -rf "$TMPDIR_WORK"
    fi
}
trap cleanup EXIT

# Detect running directly inside a cloned repo
SCRIPT_DIR=""
if [[ -n "${BASH_SOURCE[0]:-}" && -f "${BASH_SOURCE[0]}" ]]; then
    SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
fi

if [[ "$MODE" == "auto" && -n "$SCRIPT_DIR" && -f "$SCRIPT_DIR/Cargo.toml" && -f "$SCRIPT_DIR/crates/melobuds-gui/Cargo.toml" ]]; then
    MODE="local"
fi

if [[ "$MODE" == "local" ]]; then
    SRC_DIR="${SCRIPT_DIR:-$PWD}"
    [[ -f "$SRC_DIR/Cargo.toml" ]] || die "Run --local from inside the MeloBuds Control repository."
    check_build_deps
    log "Building release binaries from $SRC_DIR..."
    (cd "$SRC_DIR" && cargo build --release -p melobuds-gui -p melobuds-cli)
    log "Installing to $PREFIX..."
    install_assets "$SRC_DIR" "$SRC_DIR/target/release/$GUI_BIN" "$SRC_DIR/target/release/$CLI_BIN"
else
    TMPDIR_WORK="$(mktemp -d)"
    ARCH="$(uname -m)"
    INSTALLED=0

    # Try prebuilt GitHub Release tarball first when MODE=auto
    if [[ "$MODE" == "auto" && "$ARCH" == "x86_64" ]]; then
        RELEASE_URL="https://github.com/$REPO/releases/latest/download/melobuds-control-linux-x86_64.tar.gz"
        if command -v curl >/dev/null 2>&1 && curl -fsIL "$RELEASE_URL" >/dev/null 2>&1; then
            log "Downloading prebuilt release from $RELEASE_URL..."
            curl -fsSL "$RELEASE_URL" -o "$TMPDIR_WORK/release.tar.gz"
            mkdir -p "$TMPDIR_WORK/release"
            tar -xzf "$TMPDIR_WORK/release.tar.gz" -C "$TMPDIR_WORK/release"
            if [[ -f "$TMPDIR_WORK/release/$GUI_BIN" ]]; then
                install_assets "$TMPDIR_WORK/release" "$TMPDIR_WORK/release/$GUI_BIN" "$TMPDIR_WORK/release/$CLI_BIN"
                INSTALLED=1
            fi
        fi
    fi

    if [[ "$INSTALLED" -eq 0 ]]; then
        command -v git >/dev/null 2>&1 || die "git is required to build from source."
        check_build_deps
        log "Cloning https://github.com/$REPO.git ($REF)..."
        git clone --depth 1 --branch "$REF" "https://github.com/$REPO.git" "$TMPDIR_WORK/src"
        log "Building release binaries (this may take a couple of minutes the first time)..."
        (cd "$TMPDIR_WORK/src" && cargo build --release -p melobuds-gui -p melobuds-cli)
        log "Installing to $PREFIX..."
        install_assets "$TMPDIR_WORK/src" "$TMPDIR_WORK/src/target/release/$GUI_BIN" "$TMPDIR_WORK/src/target/release/$CLI_BIN"
    fi
fi

log "Installed MeloBuds Control!"
echo "  GUI binary:     $BIN_DIR/$GUI_BIN"
echo "  CLI binary:     $BIN_DIR/$CLI_BIN"
echo "  Desktop entry:  $APP_DIR/$APP_ID.desktop"
echo "  Icon:           $ICON_BASE/scalable/apps/$APP_ID.svg"
echo ""
echo "You can now launch \"MeloBuds Control\" from your app drawer."
if [[ ":$PATH:" != *":$BIN_DIR:"* ]]; then
    warn "$BIN_DIR is not in your PATH (the app drawer entry still works). Add it with:"
    echo "  export PATH=\"$BIN_DIR:\$PATH\""
fi
echo ""
echo "To uninstall later:"
echo "  bash <(curl -fsSL https://raw.githubusercontent.com/$REPO/refs/heads/$REF/install.sh) --uninstall"
