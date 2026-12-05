#!/usr/bin/env bash
# Builds The Beginning of 6M (xmem online) from this source tree and puts it into its own folder:
# the game program, the session server, the launcher, the menu's settings
# file and presets, the icon and a desktop entry.
#
# Usage: tools/online/install.sh [folder]     (default: ../xmem-online beside the xmem checkout)
#        XMEM_GAME=/path/to/checkout ...      (the xmem checkout to run with; default: the one
#                                              this tree's deps link points into)
#        DESKTOP=0 ...                        (no desktop entry)
set -euo pipefail
tree=$(cd "$(dirname "$(readlink -f "$0")")/../.." && pwd)
game=${XMEM_GAME:-}
if [ -z "$game" ] && [ -L "$tree/deps" ]; then game=$(dirname "$(readlink -f "$tree/deps")"); fi
if [ -z "$game" ] || [ ! -x "$game/run.sh" ]; then
  echo "which xmem checkout does it run with? set XMEM_GAME"; exit 1
fi
dest=${1:-$(dirname "$game")/xmem-online}
cd "$tree"
echo "building the game program..."
./build.sh
echo "building the session server..."
CARGO_TARGET_DIR="$tree/target/host" cargo build --release --locked -p victory-online --bins --examples
mkdir -p "$dest/game" "$dest/presets"
# By rename, so a running game keeps the program it started with.
cp -f target/x86_64-pc-windows-msvc/release/victory.exe "$dest/game/victory.exe.new"
mv -f "$dest/game/victory.exe.new" "$dest/game/victory.exe"
cp -f target/host/release/xmem-online-server "$dest/xmem-online-server"
# The second player for trying it alone.
cp -f target/host/release/examples/shadow "$dest/xmem-online-test-player"
# The same two for Windows: neither needs the game, so a session can be
# served, or tried, from a Windows PC too.
echo "building the session server for Windows..."
PKG=victory-online ./build.sh build --bins --examples
cp -f target/x86_64-pc-windows-msvc/release/xmem-online-server.exe "$dest/xmem-online-server-windows.exe"
cp -f target/x86_64-pc-windows-msvc/release/examples/shadow.exe "$dest/xmem-online-test-player-windows.exe"
cp -f run.conf.default "$dest/run.conf.default"
cp -f presets/*.conf "$dest/presets/"
cp -f tools/online/start.sh tools/online/server.sh tools/online/test-player.sh tools/online/keys.sh tools/online/README.md "$dest/"
# The icon: two players, linked (an original drawing, kept here as text),
# and a picture of it for the desktop.
cat > "$dest/icon.svg" <<'SVG'
<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256">
  <!-- xmem online: two players, linked. An original drawing. -->
  <defs>
    <linearGradient id="g" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#16213e"/>
      <stop offset="1" stop-color="#0b0f1a"/>
    </linearGradient>
  </defs>
  <rect width="256" height="256" rx="48" fill="url(#g)"/>
  <path d="M 92,150 Q 128,112 164,150" fill="none" stroke="#3ddc97" stroke-width="6"/>
  <circle cx="84" cy="96" r="26" fill="#4cc9f0"/>
  <rect x="52" y="130" width="64" height="78" rx="26" fill="#4cc9f0"/>
  <circle cx="172" cy="96" r="26" fill="#f72585"/>
  <rect x="140" y="130" width="64" height="78" rx="26" fill="#f72585"/>
  <circle cx="128" cy="170" r="18" fill="#0b0f1a"/>
  <circle cx="128" cy="170" r="11" fill="#3ddc97"/>
</svg>
SVG
icon=$dest/icon.svg
if command -v magick >/dev/null && magick -background none "$dest/icon.svg" -resize 256x256 "$dest/icon.png" 2>/dev/null; then
  icon=$dest/icon.png
fi
printf '%s\n' "$game" > "$dest/GAME"
# The xmem version this source stands on (tools/online/BASE.txt), which the
# launcher compares with the checkout it runs with.
cat tools/online/BASE.txt > "$dest/BUILT-ON" 2>/dev/null || git -C "$tree" log -1 --format=%h > "$dest/BUILT-ON"
printf 'built %s from %s\n' "$(date +%Y-%m-%d\ %H:%M)" "$(git -C "$tree" describe --always --dirty 2>/dev/null || echo '?')" > "$dest/BUILD"
if [ "${DESKTOP:-1}" != 0 ] && [ -d "$HOME/Desktop" ]; then
  terminal=$(command -v ptyxis || command -v gnome-terminal || command -v konsole || command -v xterm || true)
  case "$terminal" in
    */ptyxis) run="$terminal --new-window --";;
    */gnome-terminal) run="$terminal --";;
    */konsole|*/xterm) run="$terminal -e";;
    *) run="";;
  esac
  entry=$dest/xmem-online.desktop
  {
    echo "[Desktop Entry]"
    echo "Type=Application"
    echo "Name=The Beginning of 6M (xmem build)"
    echo "Comment=xmem with story mode shared between friends; F1 in the game, then the Online rows. The plain xmem icon starts the game without it."
    echo "Exec=${run:+$run }\"$dest/start.sh\""
    echo "Icon=$icon"
    echo "Terminal=$([ -n "$run" ] && echo false || echo true)"
    echo "Categories=Game;"
  } > "$entry"
  chmod +x "$entry"
  cp -f "$entry" "$HOME/Desktop/xmem-online.desktop"
  # GNOME's desktop icons start only entries marked trusted.
  if command -v gio >/dev/null; then
    gio set -t string "$HOME/Desktop/xmem-online.desktop" metadata::trusted true 2>/dev/null || true
  fi
fi
echo "installed: $dest"
