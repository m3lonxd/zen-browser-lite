#!/usr/bin/env bash
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at http://mozilla.org/MPL/2.0/.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

BIN="${1:-}"
if [[ -z "$BIN" ]]; then
  for candidate in \
    "$REPO_ROOT/engine/obj-x86_64-pc-linux-gnu/dist/bin/zen" \
    "$(dirname "$SCRIPT_DIR")/zen" \
    "$SCRIPT_DIR/zen"; do
    if [[ -x "$candidate" ]]; then
      BIN="$candidate"
      break
    fi
  done
fi

if [[ -z "$BIN" || ! -x "$BIN" ]]; then
  echo "Usage: $0 /path/to/zen" >&2
  exit 1
fi

BIN="$(readlink -f "$BIN")"
BIN_DIR="$(dirname "$BIN")"
LOCAL_BIN="$HOME/.local/bin"
APPS_DIR="$HOME/.local/share/applications"
ICON_DIR="$HOME/.local/share/icons/hicolor/scalable/apps"
mkdir -p "$LOCAL_BIN" "$APPS_DIR" "$ICON_DIR"

cat > "$LOCAL_BIN/zen-lite" <<EOF
#!/usr/bin/env bash
set -euo pipefail

BIN="$BIN"
PROFILE_DIR="\${XDG_DATA_HOME:-\$HOME/.local/share}/zen-lite/profile"

has_profile_arg=0
for arg in "\$@"; do
  case "\$arg" in
    -P|-p|--profile|-profile|--ProfileManager|-ProfileManager|--profile=*|-P=*|-p=*)
      has_profile_arg=1
      break
      ;;
  esac
done

export MOZ_APP_REMOTINGNAME=zen-lite

if [[ "\$has_profile_arg" -eq 0 ]]; then
  mkdir -p "\$PROFILE_DIR"
  exec "\$BIN" --class zen-lite --name zen-lite --profile "\$PROFILE_DIR" "\$@"
else
  exec "\$BIN" --class zen-lite --name zen-lite "\$@"
fi
EOF
chmod +x "$LOCAL_BIN/zen-lite"

ICON_VALUE="zen-lite"
OFFICIAL_ICON="$BIN_DIR/browser/chrome/icons/default/default128.png"
if [[ -f "$OFFICIAL_ICON" ]]; then
  ICON_VALUE="$OFFICIAL_ICON"
fi
for size in 16 32 48 64 128; do
  SRC_ICON="$BIN_DIR/browser/chrome/icons/default/default${size}.png"
  if [[ -f "$SRC_ICON" ]]; then
    ICON_PNG_DIR="$HOME/.local/share/icons/hicolor/${size}x${size}/apps"
    mkdir -p "$ICON_PNG_DIR"
    cp "$SRC_ICON" "$ICON_PNG_DIR/zen-lite.png"
  fi
done

cat > "$APPS_DIR/zen-lite.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Zen Browser Lite
GenericName=Web Browser
Comment=Unofficial low-memory Zen Browser build with Rust core
Exec=$LOCAL_BIN/zen-lite %u
Icon=$ICON_VALUE
Terminal=false
Categories=Network;WebBrowser;
MimeType=text/html;text/xml;application/xhtml+xml;x-scheme-handler/http;x-scheme-handler/https;
StartupWMClass=zen-lite
StartupNotify=true
EOF

update-desktop-database "$APPS_DIR" 2>/dev/null || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor" 2>/dev/null || true
command -v kbuildsycoca6 >/dev/null 2>&1 && kbuildsycoca6 || true
command -v kbuildsycoca5 >/dev/null 2>&1 && kbuildsycoca5 || true

if [[ -f "$BIN_DIR/application.ini" ]] && grep -q "updates.zen-browser.app" "$BIN_DIR/application.ini"; then
  # Legacy Lite builds that still point at upstream Zen must keep updates locked
  # until the user upgrades to a self-signed zen-updates build.
  if [[ -w "$BIN_DIR" && ! -e "$BIN_DIR/distribution/policies.json" ]]; then
    mkdir -p "$BIN_DIR/distribution"
    cat > "$BIN_DIR/distribution/policies.json" <<'EOF'
{
  "policies": {
    "DisableAppUpdate": true,
    "AppAutoUpdate": false,
    "BackgroundAppUpdate": false
  }
}
EOF
  fi
fi

echo "Installed $LOCAL_BIN/zen-lite and $APPS_DIR/zen-lite.desktop"
