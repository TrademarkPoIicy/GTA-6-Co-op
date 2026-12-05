#!/usr/bin/env bash
# The Beginning of 6M, the app, on Linux: start your game first (on whatever
# layer runs it), load into the world, then this. It runs the app (6M.exe,
# beside this script) inside the running game's own Wine, where it can see
# the game, attach to it and join or host a session.
#
# Usage: 6M.sh            finds the running game by itself
#        6M.sh <pid>      the game's process, if it is not found
here=$(cd "$(dirname "$(readlink -f "$0")")" && pwd)
finish() {
  echo
  if [ -t 0 ]; then read -r -p "Press Enter to close this window. " _; fi
  exit "$1"
}
if [ ! -f "$here/6M.exe" ] || [ ! -f "$here/sixm_hook.dll" ]; then
  echo "6M.exe and sixm_hook.dll belong beside this script: get them again."
  finish 1
fi
# The running game: a Wine process that has the title's image mapped.
pid=${1:-}
if [ -z "$pid" ]; then
  for maps in /proc/[0-9]*/maps; do
    if grep -qE 'victory-image-|game_scarlett_master' "$maps" 2> /dev/null; then
      pid=${maps#/proc/}
      pid=${pid%/maps}
      break
    fi
  done
fi
if [ -z "$pid" ] || [ ! -r "/proc/$pid/environ" ]; then
  echo "The game is not running (or is run by another user)."
  echo "Start your game, load into the world, then start this again."
  finish 2
fi
# Its own Wine: the same server, prefix and settings. Not what Wine keeps
# for one process alone (its server socket, its loader's bookkeeping).
while IFS= read -r -d '' kv; do
  case "$kv" in
    WINESERVERSOCKET=*|WINELOADERNOEXEC=*|WINEPRELOADRESERVE=*|WINELOADER=*) ;;
    WINE*=*|LD_LIBRARY_PATH=*|PROTON*=*|STEAM_COMPAT*=*|DISPLAY=*|WAYLAND_DISPLAY=*|XAUTHORITY=*) export "$kv";;
  esac
done < "/proc/$pid/environ"
wine=
if [ -n "${WINESERVER:-}" ] && [ -x "${WINESERVER%/*}/wine" ]; then
  wine=${WINESERVER%/*}/wine
else
  # From the game's own loader: <wine>/lib/.../wine64-preloader -> <wine>/bin/wine
  loader=$(readlink "/proc/$pid/exe" 2> /dev/null)
  root=${loader%%/lib/*}
  if [ -n "$root" ] && [ -x "$root/bin/wine" ]; then wine=$root/bin/wine; fi
fi
if [ -z "$wine" ]; then wine=$(command -v wine || true); fi
if [ -z "$wine" ]; then echo "The Wine the game runs in was not found."; finish 1; fi
export WINEDEBUG=-all
shift 2> /dev/null || true
"$wine" "$here/6M.exe" "$@"
finish $?
