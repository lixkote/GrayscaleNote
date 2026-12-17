#!/bin/sh
# Builds GrayscaleNote for Linux and (with --install) installs it for the current user.
# Needs: rust/cargo, cmake, a C++ compiler and the X11/pango dev packages:
#   Arch/CachyOS: sudo pacman -S --needed cmake gcc dbus libx11 libxext libxft libxinerama libxcursor libxrender libxfixes pango glu mesa
#   Debian/Ubuntu: sudo apt install cmake g++ libx11-dev libxext-dev libxft-dev libxinerama-dev libxcursor-dev libxrender-dev libxfixes-dev libpango1.0-dev libgl1-mesa-dev libglu1-mesa-dev
set -e
cd "$(dirname "$0")"
cargo build --release --locked
mkdir -p dist
cp target/release/grayscalenote dist/grayscalenote
echo "Built dist/grayscalenote"

if [ "$1" = "--install" ]; then
  BIN="$HOME/.local/bin"
  APPS="$HOME/.local/share/applications"
  mkdir -p "$BIN" "$APPS"
  install -m755 dist/grayscalenote "$BIN/grayscalenote"
  for s in 16 24 32 48 64 128 256 512; do
    d="$HOME/.local/share/icons/hicolor/${s}x${s}/apps"
    mkdir -p "$d" && cp "assets/icon-$s.png" "$d/grayscalenote.png"
  done
  gtk-update-icon-cache -q "$HOME/.local/share/icons/hicolor" 2>/dev/null || true
  cat > "$APPS/grayscalenote.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=GrayscaleNote
Comment=Notes with ColorNote sync and sticky notes
Exec=$BIN/grayscalenote
Icon=grayscalenote
Terminal=false
Categories=Utility;
EOF
  update-desktop-database "$APPS" 2>/dev/null || true
  echo "Installed to $BIN/grayscalenote (+ menu entry)"
fi
