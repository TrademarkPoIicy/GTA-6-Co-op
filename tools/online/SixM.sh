#!/usr/bin/env bash
# GTA 6 Co-op, the app, on Linux: start your game first (on whatever
# layer runs it), load into the world, then this. It runs the app (SixM.exe,
# beside this script) inside the running game's own Wine, where it can see
# the game, attach to it and join or host a session.
#
# Usage: SixM.sh            finds the running game by itself
#        SixM.sh <pid>      the game's process, if it is not found
#
# The saves: once the game has closed, what is due to them is done by
# itself (SixM-saves, beside this script): a story you asked the app for is
# put in place; after a game in another player's story, your own saves are
# put back. The same when this is started with no game running.
here=$(cd "$(dirname "$(readlink -f "$0")")" && pwd)
finish() {
  echo
  if [ -t 0 ]; then read -r -p "Press Enter to close this window. " _; fi
  exit "$1"
}
if [ ! -f "$here/SixM.exe" ] || [ ! -f "$here/sixm_hook.dll" ]; then
  echo "SixM.exe and sixm_hook.dll belong beside this script: get them again."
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
  if [ -x "$here/SixM-saves" ]; then
    said=$("$here/SixM-saves" after "$here" 2>&1)
    if [ -n "$said" ]; then echo; echo "$said"; echo; fi
  fi
  echo "Start your game, load into the world, then start this again."
  finish 2
fi
# The saves are looked after once this game has closed, with nothing asked
# of the player: a story they asked the app for is put in place, or, after a
# game in another player's story, their own saves are put back. It is done
# here, outside Wine (which goes away with the game), by a small watcher
# that outlives this window; it says what it did in sixm-after-result.txt and
# as a desktop notice.
if [ -x "$here/SixM-saves" ]; then
  export SIXM_NATIVE_WATCH=1
  if ! { [ "$(cat "$here/sixm-watch.txt" 2> /dev/null)" = "$pid" ] && pgrep -f "sixm-watch-of-$pid" > /dev/null; }; then
    echo "$pid" > "$here/sixm-watch.txt"
    rm -f "$here/sixm-after-result.txt"
    setsid nohup bash -c '
      # sixm-watch-of-'"$pid"'
      while kill -0 "$1" 2> /dev/null; do sleep 1; done
      sleep 2
      said=$("$2/SixM-saves" after "$2" 2>&1)
      printf "%s\n" "$said" > "$2/sixm-after-result.txt"
      rm -f "$2/sixm-watch.txt"
      if [ -n "$said" ] && command -v notify-send > /dev/null; then
        notify-send -a "GTA 6 Co-op" "GTA 6 Co-op" "$said" 2> /dev/null
      fi
    ' sixm-watch "$pid" "$here" > /dev/null 2>&1 < /dev/null &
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
"$wine" "$here/SixM.exe" "$@"
code=$?
# The game closed while the app ran: what the watcher did to the saves.
if [ -n "${SIXM_NATIVE_WATCH:-}" ] && ! kill -0 "$pid" 2> /dev/null; then
  for _ in $(seq 20); do [ -f "$here/sixm-after-result.txt" ] && break; sleep 0.5; done
  said=$(cat "$here/sixm-after-result.txt" 2> /dev/null)
  if [ -n "$said" ]; then echo; echo "$said"; fi
fi
finish "$code"
