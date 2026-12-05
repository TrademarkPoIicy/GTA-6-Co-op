#!/usr/bin/env bash
# xmem online: regular xmem, started with the online build of the game.
#
# The same settings, saves and prepared shaders as the plain xmem icon; only
# the program differs (this folder's game/victory.exe), and the F1 menu gets
# an Online section. Nothing inside the xmem checkout is changed, so the plain
# xmem icon starts the game without any of this, as before.
#
# In the game: F1, then the Online rows (host or join, address, name,
# password). What they ask for takes effect at once; no restart, no F10.
#
# Usage: start.sh [play|shaders|warm] [VAR=value...]   (play by default)
#        XMEM_GAME=/path/to/checkout start.sh          (another xmem checkout)
here=$(cd "$(dirname "$(readlink -f "$0")")" && pwd)
finish() {
  echo
  if [ -t 0 ]; then read -r -p "Press Enter to close this window. " _; fi
  exit "$1"
}
game=${XMEM_GAME:-$(cat "$here/GAME" 2>/dev/null)}
game=${game:-$(dirname "$here")/Xmum 0.1}
if ! game=$(cd "$game" 2>/dev/null && pwd) || [ ! -x "$game/run.sh" ]; then
  echo "No xmem checkout found (looked for \"$game\"): set XMEM_GAME, or write its path into $here/GAME."
  finish 1
fi
exe=$here/game/victory.exe
if [ ! -f "$exe" ]; then echo "xmem online is not built yet: see $here/README.md"; finish 1; fi
# The build's own version, against the checkout it runs with: the program and
# the checkout's graphics driver go together.
built=$(cat "$here/BUILT-ON" 2>/dev/null)
has=$(git -C "$game" log -1 --format=%h 2>/dev/null)
if [ -n "$built" ] && [ -n "$has" ] && [ "$built" != "$has" ]; then
  echo "note: xmem online was built on xmem $built, and this xmem is at $has."
  echo "      If the game misbehaves, build xmem online again (README.md)."
  echo
fi
win() { printf 'Z:%s' "${1//\//\\}"; }
mode=${1:-play}
if [ "$#" -gt 0 ]; then shift; fi
echo "xmem online ($(cat "$here/BUILD" 2>/dev/null || echo '?')): F1 in the game, then the Online rows."
echo
starter=$game/launcher/start.sh
[ -x "$starter" ] || starter=$game/run.sh
EXE="$exe" exec "$starter" "$mode" VICTORY_ONLINE=1 "VICTORY_MENU_DEFS=$(win "$here/run.conf.default")" "$@"
