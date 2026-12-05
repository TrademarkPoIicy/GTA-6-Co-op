#!/usr/bin/env bash
# The Beginning of 6M: the one-line install for Linux.
#
#   curl -fsSL https://raw.githubusercontent.com/TrademarkPoIicy/The-Beginning-of-6M/main/tools/online/get.sh | bash
#
# gets, into ~/6M:
#
# - the app (~/6M/6M, with a "The Beginning of 6M" icon in the applications
#   menu and on the desktop): start
#   your game first, on whatever VIctory layer runs it, load into the world,
#   then the app; it finds the running game, attaches to it, and asks whether
#   to host or to join. It changes the running game's code to attach, so
#   save first;
# - the two small programs that need no game: the test player (a second
#   player steered with W A S D, for checking that a host can be reached, with
#   a "The Beginning of 6M: test player" icon) and the session server.
#
# The layer in this repository (Linux, AMD card) also has it built in: give
# the path of a working VIctory xmem checkout
# (https://github.com/lobomfz/VIctory-xmem) and it also gets the source,
# builds the game program with it built in against that checkout, and makes a
# "The Beginning of 6M" icon:
#
#   curl -fsSL https://raw.githubusercontent.com/TrademarkPoIicy/The-Beginning-of-6M/main/tools/online/get.sh | XMEM_GAME=/path/to/xmem bash
#
# To take it away again: the same line with remove.sh in place of get.sh.
#
# SIXM_HOME=<folder> puts it elsewhere than ~/6M; SIXM_DESKTOP=0 makes no
# icons. Nothing of the game is downloaded or included: only this
# project's own programs.
set -euo pipefail
repo=${SIXM_REPO:-TrademarkPoIicy/The-Beginning-of-6M}
dest=${SIXM_HOME:-$HOME/6M}
need() { command -v "$1" > /dev/null || { echo "6M: this needs $1 installed"; exit 1; }; }
need curl
if [ "$(uname -s)" != Linux ] || [ "$(uname -m)" != x86_64 ]; then
  echo "6M: this installer is for 64-bit Linux (on Windows, see the README)"; exit 1
fi
mkdir -p "$dest/bin"
echo "6M: getting the test player and the session server into $dest/bin"
for file in 6M-test-player-linux 6M-server-linux; do
  curl -fL --progress-bar -o "$dest/bin/$file.new" "https://github.com/$repo/releases/latest/download/$file"
  chmod +x "$dest/bin/$file.new"
  mv -f "$dest/bin/$file.new" "$dest/bin/$file"
done
# The app: the program, the part it puts into the running game, the script
# that runs them inside the game's own Wine, and the small program that
# moves saves by hand. Only those four files are taken out of the download.
echo "6M: getting the app into $dest/6M"
need tar
curl -fL --progress-bar -o "$dest/6M-linux.tar.gz.new" "https://github.com/$repo/releases/latest/download/6M-linux.tar.gz"
tar -xzf "$dest/6M-linux.tar.gz.new" -C "$dest" --no-same-owner 6M/6M.exe 6M/sixm_hook.dll 6M/6M.sh 6M/6M-saves
rm -f "$dest/6M-linux.tar.gz.new"
chmod +x "$dest/6M/6M.sh" "$dest/6M/6M-saves"
# Opened by a click, the test player asks for the host's address, port and
# password, then takes the keys.
cat > "$dest/test-player.sh" <<LAUNCH
#!/usr/bin/env bash
exec "$dest/bin/6M-test-player-linux" "\$@"
LAUNCH
chmod +x "$dest/test-player.sh"
# The launchers: one in the applications menu (every desktop has one: look
# for "6M"), and one on the desktop itself, with the icon. A terminal opens
# with each, since both ask their questions there.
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
  <!-- The Beginning of 6M: two players, linked. An original drawing. -->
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
  launcher 6M-app.desktop "The Beginning of 6M" \
    "Start your game first, on any VIctory layer, then this: it attaches to the running game and hosts or joins a session." \
    "$dest/6M/6M.sh"
  launcher 6M-test-player.desktop "The Beginning of 6M: test player" \
    "A second player in a host's game, steered from this keyboard with W A S D. Asks for the host's address and password." \
    "$dest/test-player.sh"
  if command -v update-desktop-database > /dev/null; then update-desktop-database "$apps" 2> /dev/null || true; fi
  launchers="in the applications menu (look for \"6M\") and on the desktop ($desktop)"
else
  launchers=
fi
if [ -n "${XMEM_GAME:-}" ]; then
  need git
  need cargo
  if [ ! -x "$XMEM_GAME/run.sh" ] || [ ! -d "$XMEM_GAME/deps/msvc" ]; then
    echo "6M: $XMEM_GAME is not a set-up VIctory xmem checkout (run its ./setup.sh first)"; exit 1
  fi
  echo "6M: getting the source into $dest/src"
  if [ -d "$dest/src/.git" ]; then
    git -C "$dest/src" pull --ff-only
  else
    git clone --depth 1 "https://github.com/$repo" "$dest/src"
  fi
  # The checkout's own toolchain files and driver: the program is built against them.
  ln -sfn "$(cd "$XMEM_GAME" && pwd)/deps" "$dest/src/deps"
  XMEM_GAME=$(cd "$XMEM_GAME" && pwd) DESKTOP=${SIXM_DESKTOP:-1} "$dest/src/tools/online/install.sh" "$dest/app"
  echo
  echo "6M: installed. Start it with the \"The Beginning of 6M\" desktop icon or $dest/app/start.sh;"
  echo "    in the game press F1: the first rows are Online (host or join)."
else
  echo
  echo "6M: the test player and the session server are in $dest/bin."
  echo "    Test player: the \"The Beginning of 6M: test player\" icon, or $dest/test-player.sh"
  echo "    Session server: $dest/bin/6M-server-linux --help"
  echo "    Built into the layer instead (Linux, AMD card, a VIctory xmem checkout):"
  echo "    run this again with XMEM_GAME=/path/to/your/xmem/checkout in front of bash."
fi
echo
echo "6M: the app is in $dest/6M. Start your game, load into the world, then"
echo "    \"The Beginning of 6M\"${launchers:+ $launchers}, or $dest/6M/6M.sh"
if [ -n "$launchers" ]; then
  echo "    If the icon on the desktop will not start: right-click it, Allow Launching."
fi
echo "    It changes the running game's code to attach: save first."
