#!/usr/bin/env bash
# The Beginning of 6M: the one-line uninstall for Linux.
#
#   curl -fsSL https://raw.githubusercontent.com/TrademarkPoIicy/The-Beginning-of-6M/main/tools/online/remove.sh | bash
#
# takes away what the one-line install put there, and only that: in ~/6M (or
# SIXM_HOME) the app (6M/) with the small files it keeps beside it, the
# downloaded programs, the launcher, the built game side (app/) and the
# fetched source (src/), and the desktop icons that point into it. It says
# each thing it removes. Close the game first if the app is attached to it.
#
# Left alone: the VIctory xmem checkout, the game, saves, and the Online
# lines the game's menu wrote into the checkout's run.conf (they do nothing
# without this; delete the VICTORY_ONLINE_ lines there if you like).
set -euo pipefail
dest=${SIXM_HOME:-$HOME/6M}
gone=0
remove() {
  if [ -e "$1" ] || [ -L "$1" ]; then
    rm -rf -- "$1"
    echo "removed $1"
    gone=1
  fi
}
if [ ! -d "$dest" ]; then
  echo "6M: nothing at $dest"
else
  # The downloaded programs and their launcher, by name.
  for file in 6M-test-player-linux 6M-server-linux 6M-test-player-linux.new 6M-server-linux.new xmem-online-test.txt; do
    remove "$dest/bin/$file"
  done
  rmdir "$dest/bin" 2> /dev/null || true
  remove "$dest/test-player.sh"
  # The app, by name: its programs and the small files they keep beside them
  # (the session asked for, the status, the log, the tuning, the last answers).
  # If another player's story is in place of this player's saves, the
  # uninstall does not touch that: the saves are put back first, by hand
  # (6M-saves back <saves folder>, or 6M.sh with no game running).
  placed=
  saves=
  if [ -f "$dest/6M/6m.txt" ]; then
    saves=$(sed -n 's/^saves=//p' "$dest/6M/6m.txt" | tail -n 1 | tr -d '\r')
  fi
  case "$saves" in [A-Za-z]:\\*) saves=${saves#??}; saves=${saves//\\//};; esac
  if [ -n "$saves" ] && [ -d "$saves" ] && [ -x "$dest/6M/6M-saves" ]; then
    placed=$("$dest/6M/6M-saves" status "$saves" 2> /dev/null | sed -n "s/^in place: \\(.*'s story\\) .*/\\1/p" || true)
  fi
  if [ -n "$placed" ]; then
    echo "6M: $placed is in place of your own saves (yours are set aside, safe, in the folder 6m beside"
    echo "    the game's saves). Put them back first: close the game, then run"
    echo "      \"$dest/6M/6M-saves\" back \"$saves\""
    echo "    and run this again. Nothing was removed."
    exit 1
  fi
  for file in 6M.exe sixm_hook.dll sixm_hook.loaded.dll 6M.sh 6M-saves 6m-session.txt 6m-status.txt 6m.log 6m-tune.txt 6m.txt; do
    remove "$dest/6M/$file"
  done
  rmdir "$dest/6M" 2> /dev/null || true
  remove "$dest/6M-linux.tar.gz.new"
  # The built game side: only a folder this project's install made.
  if [ -f "$dest/app/BUILT-ON" ] && [ -f "$dest/app/start.sh" ]; then remove "$dest/app"; fi
  # The fetched source: only a clone of this project.
  if [ -d "$dest/src/.git" ] && git -C "$dest/src" remote get-url origin 2> /dev/null | grep -q "The-Beginning-of-6M"; then
    remove "$dest/src"
  fi
  # The folder itself, if nothing else is in it.
  if rmdir "$dest" 2> /dev/null; then echo "removed $dest"; else
    [ -d "$dest" ] && echo "left $dest: it holds other things ($(ls -A "$dest" | head -3 | tr '\n' ' '))"
  fi
fi
# The desktop icons, if they point into that folder.
for entry in "$HOME/Desktop/6M-test-player.desktop" "$HOME/Desktop/6M-app.desktop" "$HOME/Desktop/xmem-online.desktop"; do
  if [ -f "$entry" ] && grep -q "^Exec=.*$dest/" "$entry"; then remove "$entry"; fi
done
if [ "$gone" = 1 ]; then echo "6M: uninstalled."; else echo "6M: nothing of it was installed here."; fi
