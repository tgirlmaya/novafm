#!/usr/bin/env bash
set -euo pipefail

APP_NAME="NovaFM"
APP_ID="nova-fm"
DOWNLOAD_URL="https://github.com/tgirlmaya/novafm/releases/latest/download/appinstall"

INSTALL_DIR="$HOME/.local/opt/$APP_ID"
BIN_PATH="$INSTALL_DIR/$APP_ID"
DESKTOP_DIR="$HOME/.local/share/applications"

mkdir -p "$INSTALL_DIR" "$DESKTOP_DIR"

if command -v curl >/dev/null 2>&1; then
  curl -fL "$DOWNLOAD_URL" -o "$BIN_PATH"
elif command -v wget >/dev/null 2>&1; then
  wget -O "$BIN_PATH" "$DOWNLOAD_URL"
else
  echo "Please install curl or wget, then try again." >&2
  exit 1
fi

chmod +x "$BIN_PATH"

cat > "$DESKTOP_DIR/$APP_ID.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=$APP_NAME
Exec=$BIN_PATH
Terminal=false
Categories=Utility;
EOF

echo "Installed $APP_NAME. Search for it in your apps menu."
