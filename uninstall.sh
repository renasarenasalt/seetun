#!/bin/sh
# Removes what install.sh (or the .dmg) put on Linux and macOS.
# Your downloads and settings are kept.
#
#   curl -fsSL https://raw.githubusercontent.com/renasarenasalt/seetun/main/uninstall.sh | sh
set -eu

if pgrep -x seetun >/dev/null 2>&1; then
    echo "Seetun is running. Close it and run this again." >&2
    exit 1
fi

case "$(uname -s)" in
Linux)
    data="${XDG_DATA_HOME:-$HOME/.local/share}"
    config="${XDG_CONFIG_HOME:-$HOME/.config}"
    rm -f "$HOME/.local/bin/seetun" "$HOME/.local/bin/seetun-live" \
          "$data/applications/seetun.desktop" \
          "$data/icons/hicolor/512x512/apps/seetun.png" \
          "$config/autostart/seetun.desktop"
    ;;
Darwin)
    rm -rf "$HOME/Applications/Seetun.app" "/Applications/Seetun.app"
    rm -f "$HOME/Library/LaunchAgents/app.seetun.plist"
    ;;
*)
    echo "This script is for Linux and macOS. On Windows use uninstall.ps1." >&2
    exit 1
    ;;
esac
echo "Seetun was removed."
