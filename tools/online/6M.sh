#!/usr/bin/env bash
# The Beginning of 6M, the app, on Linux: start your game first (on whatever
# layer runs it), load into the world, then this. It runs the app (6M.exe,
# beside this script) inside the running game's own Wine, where it can see
# the game, attach to it and join or host a session.
#
# Usage: 6M.sh            finds the running game by itself
#        6M.sh <pid>      the game's process, if it is not found
#
# The saves: once the game has closed, what is due to them is done by
# itself (6M-saves, beside this script): a story you asked the app for is
# put in place; after a game in another player's story, your own saves are
# put back. The same when this is started with no game running.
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
  # No game: what is due to the saves is done now, unasked (the player's
  # own saves back after a game in another player's story).
  if [ -x "$here/6M-saves" ]; then
    said=$("$here/6M-saves" after "$here" 2>&1)
    if [ -n "$said" ]; then echo; echo "$said"; echo; fi
  fi
  echo "Start your game, load into the world, then start this again."
  finish 2
fi
# The saves are looked after once this game has closed, with nothing asked
# of the player: a story they asked the app for is put in place, or, after a
# game in another player's story, their own saves are put back. It is done
# here, outside Wine (which goes away with the game), by a small watcher
# that outlives this window; it says what it did in 6m-after-result.txt and
# as a desktop notice.
if [ -x "$here/6M-saves" ]; then
  export SIXM_NATIVE_WATCH=1
  if ! { [ "$(cat "$here/6m-watch.txt" 2> /dev/null)" = "$pid" ] && pgrep -f "6m-watch-of-$pid" > /dev/null; }; then
    echo "$pid" > "$here/6m-watch.txt"
    rm -f "$here/6m-after-result.txt"
    setsid nohup bash -c '
      # 6m-watch-of-'"$pid"'
      while kill -0 "$1" 2> /dev/null; do sleep 1; done
      sleep 2
      said=$("$2/6M-saves" after "$2" 2>&1)
      printf "%s\n" "$said" > "$2/6m-after-result.txt"
      rm -f "$2/6m-watch.txt"
      if [ -n "$said" ] && command -v notify-send > /dev/null; then
        notify-send -a "The Beginning of 6M" "The Beginning of 6M" "$said" 2> /dev/null
      fi
    ' 6m-watch "$pid" "$here" > /dev/null 2>&1 < /dev/null &
  fi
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
code=$?
# The game closed while the app ran: what the watcher did to the saves.
if [ -n "${SIXM_NATIVE_WATCH:-}" ] && ! kill -0 "$pid" 2> /dev/null; then
  for _ in $(seq 20); do [ -f "$here/6m-after-result.txt" ] && break; sleep 0.5; done
  said=$(cat "$here/6m-after-result.txt" 2> /dev/null)
  if [ -n "$said" ]; then echo; echo "$said"; fi
fi
finish "$code"
