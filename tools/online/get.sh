#!/usr/bin/env bash
# The Beginning of 6M: the one-line install for Linux.
#
#   curl -fsSL https://raw.githubusercontent.com/TrademarkPoIicy/The-Beginning-of-6M/main/tools/online/get.sh | bash
#
# gets, into ~/6M:
#
# - the app (~/6M/6M, with a "The Beginning of 6M (app)" desktop icon): start
#   your game first, on whatever VIctory layer runs it, load into the world,
#   then the app; it finds the running game, attaches to it, and asks whether
#   to host or to join. New: it has not yet attached to a real game. It
#   changes the running game's code, so save first;
# - the two small programs that need no game: the test player (a second
#   player steered with W A S D, for checking that a host can be reached, with
#   a "The Beginning of 6M: test player" desktop icon) and the session server.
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
# desktop icons. Nothing of the game is downloaded or included: only this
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
terminal=$(command -v ptyxis || command -v gnome-terminal || command -v konsole || command -v xterm || true)
case "$terminal" in
  */ptyxis) run="$terminal --new-window --";;
  */gnome-terminal) run="$terminal --";;
  */konsole|*/xterm) run="$terminal -e";;
  *) run="";;
esac
if [ "${SIXM_DESKTOP:-1}" != 0 ] && [ -d "$HOME/Desktop" ]; then
  entry=$HOME/Desktop/6M-test-player.desktop
  {
    echo "[Desktop Entry]"
    echo "Type=Application"
    echo "Name=The Beginning of 6M: test player"
    echo "Comment=A second player in a host's game, steered from this keyboard with W A S D. Asks for the host's address and password."
    echo "Exec=${run:+$run }\"$dest/test-player.sh\""
    echo "Terminal=$([ -n "$run" ] && echo false || echo true)"
    echo "Categories=Game;"
  } > "$entry"
  chmod +x "$entry"
  command -v gio > /dev/null && gio set -t string "$entry" metadata::trusted true 2> /dev/null || true
  entry=$HOME/Desktop/6M-app.desktop
  {
    echo "[Desktop Entry]"
    echo "Type=Application"
    echo "Name=The Beginning of 6M (app)"
    echo "Comment=Start your game first, on any VIctory layer, then this: it attaches to the running game and hosts or joins a session."
    echo "Exec=${run:+$run }\"$dest/6M/6M.sh\""
    echo "Terminal=$([ -n "$run" ] && echo false || echo true)"
    echo "Categories=Game;"
  } > "$entry"
  chmod +x "$entry"
  command -v gio > /dev/null && gio set -t string "$entry" metadata::trusted true 2> /dev/null || true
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
  echo "    Test player: the \"The Beginning of 6M: test player\" desktop icon, or $dest/test-player.sh"
  echo "    Session server: $dest/bin/6M-server-linux --help"
  echo "    Built into the layer instead (Linux, AMD card, a VIctory xmem checkout):"
  echo "    run this again with XMEM_GAME=/path/to/your/xmem/checkout in front of bash."
fi
echo
echo "6M: the app is in $dest/6M. Start your game, load into the world, then the"
echo "    \"The Beginning of 6M (app)\" desktop icon, or $dest/6M/6M.sh"
echo "    New: it has not yet attached to a real game. Save first."
