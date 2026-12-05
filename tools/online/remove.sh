#!/usr/bin/env bash
# GTA 6 Co-op: the one-line uninstall for Linux.
#
#   curl -fsSL https://raw.githubusercontent.com/TrademarkPoIicy/GTA-6-Co-op/main/tools/online/remove.sh | bash
#
# takes away what the one-line install put there, and only that: in ~/SixM
# (or SIXM_HOME) the app (SixM/) with the small files it keeps beside it,
# the launcher's icon, the built game side (app/) and the fetched source
# (src/), and the desktop icons that point into it. The same for an install
# from before the project's new name (the app 6M, in ~/6M). It says each
# thing it removes. Close the game first if the app is attached to it.
#
# Left alone: the VIctory xmem checkout, the game, saves, and the Online
# lines the game's menu wrote into the checkout's run.conf (they do nothing
# without this; delete the VICTORY_ONLINE_ lines there if you like).
set -euo pipefail
dest=${SIXM_HOME:-$HOME/SixM}
before=$HOME/6M
gone=0
remove() {
  if [ -e "$1" ] || [ -L "$1" ]; then
    rm -rf -- "$1"
    echo "removed $1"
    gone=1
  fi
}
# If another player's story is in place of this player's saves, their own
# are put back first: <the app's folder> <its saves program> <its answers>.
# Stops everything, with nothing removed, if that cannot be done now.
own_saves_back() {
  local app=$1 tool=$1/$2 answers=$1/$3 saves= placed=
  if [ -f "$answers" ]; then
    saves=$(sed -n 's/^saves=//p' "$answers" | tail -n 1 | tr -d '\r')
  fi
  case "$saves" in [A-Za-z]:\\*) saves=${saves#??}; saves=${saves//\\//};; esac
  if [ -n "$saves" ] && [ -d "$saves" ] && [ -x "$tool" ]; then
    placed=$("$tool" status "$saves" 2> /dev/null | sed -n "s/^in place: \\(.*'s story\\) .*/\\1/p" || true)
  fi
  [ -n "$placed" ] || return 0
  # A game that runs has that story in its memory and would save it over
  # the player's own: the saves are changed only while no game runs.
  if grep -qsE 'victory-image-|game_scarlett_master' /proc/[0-9]*/maps 2> /dev/null; then
    echo "GTA 6 Co-op: $placed is in place of your own saves, and your game is running."
    echo "    Close the game (your own saves come back by themselves then), and run this again."
    echo "    Nothing was removed."
    exit 1
  fi
  echo "GTA 6 Co-op: $placed is in place of your own saves: putting yours back first."
  "$tool" back "$saves"
}
# One install, taken away by name: <its folder> <the app's folder in it>
# <the app's files...>.
take_away() {
  local home=$1 app=$1/$2 file
  shift 2
  # What earlier versions also put there: the test player and the server.
  for file in 6M-test-player-linux 6M-server-linux 6M-test-player-linux.new 6M-server-linux.new xmem-online-test.txt; do
    remove "$home/bin/$file"
  done
  rmdir "$home/bin" 2> /dev/null || true
  remove "$home/test-player.sh"
  remove "$home/icon.svg"
  # The app: its programs and the small files they keep beside them (the
  # session asked for, the status, the log, the tuning, the last answers,
  # what its watcher wrote).
  for file in "$@"; do
    remove "$app/$file"
  done
  rmdir "$app" 2> /dev/null || true
  remove "$home/SixM-linux.tar.gz.new"
  remove "$home/6M-linux.tar.gz.new"
  # The built game side: only a folder this project's install made.
  if [ -f "$home/app/BUILT-ON" ] && [ -f "$home/app/start.sh" ]; then remove "$home/app"; fi
  # The fetched source: only a clone of this project.
  if [ -d "$home/src/.git" ] && git -C "$home/src" remote get-url origin 2> /dev/null | grep -qE "/(GTA-6-Co-op|SixM|The-Beginning-of-6M)(\\.git)?/?$"; then
    remove "$home/src"
  fi
  # The folder itself, if nothing else is in it.
  if rmdir "$home" 2> /dev/null; then echo "removed $home"; else
    [ -d "$home" ] && echo "left $home: it holds other things ($(ls -A "$home" | head -3 | tr '\n' ' '))"
  fi
}
if [ ! -d "$dest" ] && [ ! -d "$before" ]; then
  echo "GTA 6 Co-op: nothing at $dest"
fi
# The saves first, for both installs, before anything is removed.
if [ -d "$dest" ]; then own_saves_back "$dest/SixM" SixM-saves sixm.txt; fi
if [ -d "$before" ] && [ "$before" != "$dest" ]; then own_saves_back "$before/6M" 6M-saves 6m.txt; fi
if [ -d "$dest" ]; then
  take_away "$dest" SixM SixM.exe sixm_hook.dll sixm_hook.loaded.dll SixM.sh SixM-saves \
    sixm-session.txt sixm-status.txt sixm.log sixm-tune.txt sixm.txt sixm-watch.txt sixm-after-result.txt sixm-after.txt
fi
if [ -d "$before" ] && [ "$before" != "$dest" ]; then
  take_away "$before" 6M 6M.exe sixm_hook.dll sixm_hook.loaded.dll 6M.sh 6M-saves \
    6m-session.txt 6m-status.txt 6m.log 6m-tune.txt 6m.txt 6m-watch.txt 6m-after-result.txt 6m-after.txt
fi
# The icons, in the applications menu and on the desktop, if they point
# into one of those folders.
apps=${XDG_DATA_HOME:-$HOME/.local/share}/applications
desktop=$(command -v xdg-user-dir > /dev/null && xdg-user-dir DESKTOP 2> /dev/null || true)
if [ -z "$desktop" ] || [ "${desktop%/}" = "${HOME%/}" ]; then desktop=$HOME/Desktop; fi
for where in "$apps" "$desktop" "$HOME/Desktop"; do
  for entry in "$where/SixM.desktop" "$where/6M-test-player.desktop" "$where/6M-app.desktop" "$where/xmem-online.desktop"; do
    if [ -f "$entry" ] && grep -qE "^Exec=.*($dest|$before)/" "$entry"; then remove "$entry"; fi
  done
done
if [ "$gone" = 1 ]; then echo "GTA 6 Co-op: uninstalled."; else echo "GTA 6 Co-op: nothing of it was installed here."; fi
