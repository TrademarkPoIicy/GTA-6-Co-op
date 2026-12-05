#!/usr/bin/env bash
# The Beginning of 6M: the one-line install for Linux.
#
#   curl -fsSL https://raw.githubusercontent.com/TrademarkPoIicy/The-Beginning-of-6M/main/tools/online/get.sh | bash
#
# gets the two small programs that need no game, into ~/6M: the test player
# (a second player steered with W A S D, for checking that a host can be
# reached) and the session server, with a "The Beginning of 6M: test player" desktop icon.
#
# To play you need Linux with an AMD card, a working VIctory xmem checkout
# (https://github.com/lobomfz/VIctory-xmem) and your own copy of the game.
# Give the checkout's path and it also gets the source, builds the game
# program with it built in against that checkout, and makes a "The Beginning of
# 6M" icon:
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
  echo "    To play (Linux, AMD card, a VIctory xmem checkout and your own copy of the game):"
  echo "    run this again with XMEM_GAME=/path/to/your/xmem/checkout in front of bash."
fi
