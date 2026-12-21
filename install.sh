#!/bin/sh
# Installs or updates Seetun for the current user on Linux and macOS.
# No administrator rights needed.
#
#   curl -fsSL https://raw.githubusercontent.com/renasarenasalt/seetun/main/install.sh | sh
#
# Linux: the program goes to ~/.local/bin/seetun, with a menu entry and an icon.
# macOS: Seetun.app goes to ~/Applications.
# SEETUN_RELEASE_URL points the script at another folder of release files.
set -eu

release="${SEETUN_RELEASE_URL:-https://github.com/renasarenasalt/seetun/releases/latest/download}"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

fail() { echo "$1" >&2; exit 1; }

# Checks a file against the .sha256 file published next to it.
verify() {
    expected="$(cut -d ' ' -f 1 "$1.sha256")"
    if command -v sha256sum >/dev/null 2>&1; then actual="$(sha256sum "$1" | cut -d ' ' -f 1)"
    else actual="$(shasum -a 256 "$1" | cut -d ' ' -f 1)"; fi
    [ "$expected" = "$actual" ] || fail "The downloaded file does not match its checksum. Nothing was installed."
}

case "$(uname -s)" in
Linux)
    [ "$(uname -m)" = "x86_64" ] || fail "Only x86_64 Linux is published for now."
    if pgrep -x seetun >/dev/null 2>&1; then fail "Seetun is running. Close it and run the installer again."; fi
    echo "Downloading Seetun..."
    curl -fsSL "$release/seetun-linux-x86_64" -o "$tmp/seetun"
    curl -fsSL "$release/seetun-linux-x86_64.sha256" -o "$tmp/seetun.sha256"
    verify "$tmp/seetun"
    # The live wallpaper player (experimental). Seetun works without it.
    if curl -fsSL "$release/seetun-live-linux-x86_64" -o "$tmp/seetun-live" && curl -fsSL "$release/seetun-live-linux-x86_64.sha256" -o "$tmp/seetun-live.sha256"; then
        verify "$tmp/seetun-live"
    else
        rm -f "$tmp/seetun-live"
    fi
    curl -fsSL "$release/seetun-icon.png" -o "$tmp/seetun.png" || true

    bin="${HOME}/.local/bin"
    data="${XDG_DATA_HOME:-$HOME/.local/share}"
    mkdir -p "$bin" "$data/applications" "$data/icons/hicolor/512x512/apps"
    install -m 755 "$tmp/seetun" "$bin/seetun"
    [ -s "$tmp/seetun-live" ] && install -m 755 "$tmp/seetun-live" "$bin/seetun-live"
    [ -s "$tmp/seetun.png" ] && install -m 644 "$tmp/seetun.png" "$data/icons/hicolor/512x512/apps/seetun.png"
    cat > "$data/applications/seetun.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Seetun
Comment=Wallpaper manager for anime and games
Exec=$bin/seetun
Icon=seetun
Categories=Graphics;Utility;
Terminal=false
DESKTOP
    command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$data/applications" >/dev/null 2>&1 || true
    echo "Seetun was installed in $bin/seetun"
    case ":$PATH:" in *":$bin:"*) ;; *) echo "Add $bin to your PATH to start it with the command: seetun" ;; esac
    ;;
Darwin)
    [ "$(uname -m)" = "arm64" ] || fail "Only Apple silicon (arm64) is published for now."
    if pgrep -x seetun >/dev/null 2>&1; then fail "Seetun is running. Close it and run the installer again."; fi
    echo "Downloading Seetun..."
    curl -fsSL "$release/Seetun-macos-arm64.dmg" -o "$tmp/Seetun.dmg"
    curl -fsSL "$release/Seetun-macos-arm64.dmg.sha256" -o "$tmp/Seetun.dmg.sha256"
    verify "$tmp/Seetun.dmg"
    mkdir -p "$tmp/mount" "$HOME/Applications"
    hdiutil attach -nobrowse -quiet -mountpoint "$tmp/mount" "$tmp/Seetun.dmg"
    rm -rf "$HOME/Applications/Seetun.app"
    cp -R "$tmp/mount/Seetun.app" "$HOME/Applications/Seetun.app"
    hdiutil detach -quiet "$tmp/mount"
    # The app is not signed yet: remove the download mark so macOS lets it open.
    xattr -dr com.apple.quarantine "$HOME/Applications/Seetun.app" 2>/dev/null || true
    echo "Seetun was installed in ~/Applications/Seetun.app"
    ;;
*)
    fail "This script is for Linux and macOS. On Windows use install.ps1."
    ;;
esac
