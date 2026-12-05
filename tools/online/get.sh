#!/usr/bin/env bash
# GTA 6 Co-op: the one-line install for Linux.
#
#   curl -fsSL https://raw.githubusercontent.com/TrademarkPoIicy/GTA-6-Co-op/main/tools/online/get.sh | bash
#
# gets the app into ~/SixM/SixM, with a "GTA 6 Co-op" icon in the applications
# menu
# and on the desktop: start your game first, on whatever VIctory layer runs
# it, load into the world, then the app; it finds the running game, attaches
# to it, and asks whether to host or to join. It changes the running game's
# code to attach, so save first.
#
# The layer in this repository (Linux, AMD card) also has it built in: give
# the path of a working VIctory xmem checkout
# (https://github.com/lobomfz/VIctory-xmem) and it also gets the source,
# builds the game program with it built in against that checkout, and makes a
# "GTA 6 Co-op (xmem build)" icon:
#
#   curl -fsSL https://raw.githubusercontent.com/TrademarkPoIicy/GTA-6-Co-op/main/tools/online/get.sh | XMEM_GAME=/path/to/xmem bash
#
# To take it away again: the same line with remove.sh in place of get.sh.
#
# SIXM_HOME=<folder> puts it elsewhere than ~/SixM; SIXM_DESKTOP=0 makes no
# icons. Nothing of the game is downloaded or included: only this
# project's own programs.
#
# The app's files and its folder keep the name the project went by for a
# day, SixM. Before that it was "The Beginning of 6M", and its app 6M: an
# install of that name (in ~/6M) is replaced by this one, and the answers it
# kept carry over.
set -euo pipefail
repo=${SIXM_REPO:-TrademarkPoIicy/GTA-6-Co-op}
dest=${SIXM_HOME:-$HOME/SixM}
need() { command -v "$1" > /dev/null || { echo "GTA 6 Co-op: this needs $1 installed"; exit 1; }; }
need curl
if [ "$(uname -s)" != Linux ] || [ "$(uname -m)" != x86_64 ]; then
  echo "GTA 6 Co-op: this installer is for 64-bit Linux (on Windows, see the README)"; exit 1
fi
mkdir -p "$dest"
# The app: the program, the part it puts into the running game, the script
# that runs them inside the game's own Wine, and the small program that
# moves saves by hand. Only those four files are taken out of the download.
echo "GTA 6 Co-op: getting the app into $dest/SixM"
need tar
curl -fL --progress-bar -o "$dest/SixM-linux.tar.gz.new" "https://github.com/$repo/releases/latest/download/SixM-linux.tar.gz"
tar -xzf "$dest/SixM-linux.tar.gz.new" -C "$dest" --no-same-owner SixM/SixM.exe SixM/sixm_hook.dll SixM/SixM.sh SixM/SixM-saves
rm -f "$dest/SixM-linux.tar.gz.new"
chmod +x "$dest/SixM/SixM.sh" "$dest/SixM/SixM-saves"
# An install from before the project's new name (the app 6M, in ~/6M): the
# answers it kept (among them where the game's saves are) carry over, and it
# goes. Not while a game runs or its watcher waits for one to close: it may
# be attached to that game and looking after the player's saves, so it is
# left until the game is closed.
before=$HOME/6M
before_left=
if [ -d "$before/6M" ] && [ "$before" != "$dest" ]; then
  if [ ! -f "$dest/SixM/sixm.txt" ] && [ -f "$before/6M/6m.txt" ]; then
    cp "$before/6M/6m.txt" "$dest/SixM/sixm.txt"
  fi
  if grep -qsE 'victory-image-|game_scarlett_master' /proc/[0-9]*/maps 2> /dev/null \
    || pgrep -f "6m-watch-of-" > /dev/null 2>&1; then
    before_left=1
  else
    for file in 6M.exe sixm_hook.dll sixm_hook.loaded.dll 6M.sh 6M-saves 6m-session.txt 6m-status.txt 6m.log \
      6m-tune.txt 6m.txt 6m-watch.txt 6m-after-result.txt 6m-after.txt; do
      rm -f "$before/6M/$file"
    done
    rmdir "$before/6M" 2> /dev/null || true
    rm -f "$before/icon.svg" "$before/test-player.sh" "$before/6M-linux.tar.gz.new" \
      "$before/bin/6M-test-player-linux" "$before/bin/6M-server-linux"
    rmdir "$before/bin" 2> /dev/null || true
    rmdir "$before" 2> /dev/null || true
    echo "GTA 6 Co-op: the earlier install (6M, in $before) is replaced by this one"
  fi
fi
# The launcher: in the applications menu (every desktop has one: look for
# "GTA 6 Co-op") and on the desktop itself, with the icon. A terminal opens with
# it, since it asks its questions there.
terminal=$(command -v ptyxis || command -v gnome-terminal || command -v kgx || command -v konsole \
  || command -v xfce4-terminal || command -v alacritty || command -v kitty || command -v foot || command -v xterm || true)
case "$terminal" in
  */ptyxis) run="$terminal --new-window --";;
  */gnome-terminal) run="$terminal --";;
  */xfce4-terminal) run="$terminal -x";;
  */kgx|*/konsole|*/alacritty|*/xterm) run="$terminal -e";;
  */kitty|*/foot) run="$terminal";;
  *) run="";;
esac
# The icon: two players, linked (an original drawing, kept here as text).
cat > "$dest/icon.svg" <<'SVG'
<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256">
  <!-- SixM: two players, linked. An original drawing. -->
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
if [ "${SIXM_DESKTOP:-1}" != 0 ]; then
  apps=${XDG_DATA_HOME:-$HOME/.local/share}/applications
  # The desktop folder, whatever it is called here.
  desktop=$(command -v xdg-user-dir > /dev/null && xdg-user-dir DESKTOP 2> /dev/null || true)
  if [ -z "$desktop" ] || [ "${desktop%/}" = "${HOME%/}" ]; then desktop=$HOME/Desktop; fi
  mkdir -p "$apps" "$desktop"
  launcher() { # launcher <file> <name> <comment> <what it runs>
    local where entry
    for where in "$apps" "$desktop"; do
      entry=$where/$1
      {
        echo "[Desktop Entry]"
        echo "Type=Application"
        echo "Name=$2"
        echo "Comment=$3"
        echo "Exec=${run:+$run }\"$4\""
        echo "Icon=$dest/icon.svg"
        echo "Terminal=$([ -n "$run" ] && echo false || echo true)"
        echo "Categories=Game;"
      } > "$entry"
      chmod +x "$entry"
      # On the desktop, an icon is only started once it is trusted.
      if command -v gio > /dev/null; then gio set -t string "$entry" metadata::trusted true 2> /dev/null || true; fi
    done
  }
  launcher SixM.desktop "GTA 6 Co-op" \
    "Start your game first, on any VIctory layer, then this: it attaches to the running game and hosts or joins a session." \
    "$dest/SixM/SixM.sh"
  # The icons of the project's earlier name.
  rm -f "$apps/6M-app.desktop" "$desktop/6M-app.desktop" "$apps/6M-test-player.desktop" "$desktop/6M-test-player.desktop"
  if command -v update-desktop-database > /dev/null; then update-desktop-database "$apps" 2> /dev/null || true; fi
  launchers="in the applications menu (look for \"GTA 6 Co-op\") and on the desktop ($desktop)"
else
  launchers=
fi
if [ -n "${XMEM_GAME:-}" ]; then
  need git
  need cargo
  if [ ! -x "$XMEM_GAME/run.sh" ] || [ ! -d "$XMEM_GAME/deps/msvc" ]; then
    echo "GTA 6 Co-op: $XMEM_GAME is not a set-up VIctory xmem checkout (run its ./setup.sh first)"; exit 1
  fi
  echo "GTA 6 Co-op: getting the source into $dest/src"
  if [ -d "$dest/src/.git" ]; then
    git -C "$dest/src" pull --ff-only
  else
    git clone --depth 1 "https://github.com/$repo" "$dest/src"
  fi
  # The checkout's own toolchain files and driver: the program is built against them.
  ln -sfn "$(cd "$XMEM_GAME" && pwd)/deps" "$dest/src/deps"
  XMEM_GAME=$(cd "$XMEM_GAME" && pwd) DESKTOP=${SIXM_DESKTOP:-1} "$dest/src/tools/online/install.sh" "$dest/app"
  echo
  echo "GTA 6 Co-op: installed. Start it with the \"GTA 6 Co-op (xmem build)\" desktop icon or $dest/app/start.sh;"
  echo "    in the game press F1: the first rows are Online (host or join)."
fi
echo
echo "GTA 6 Co-op: the app is in $dest/SixM. Start your game, load into the world, then"
echo "    \"GTA 6 Co-op\"${launchers:+ $launchers}, or $dest/SixM/SixM.sh"
if [ -n "$launchers" ]; then
  echo "    If the icon on the desktop will not start: right-click it, Allow Launching."
fi
echo "    It changes the running game's code to attach: save first."
if [ -n "$before_left" ]; then
  echo "    The earlier install (6M, in $before) is left while a game runs: close the game"
  echo "    and run this line again, and it goes."
fi
