#!/usr/bin/env bash
# A second player for trying xmem online alone: it joins the session this PC
# hosts and repeats what you do, 3 m to your right and a second later, as a
# copy of your character. So with one game you can see a stand-in walk, run,
# get into a vehicle and drive.
#
#   1. Start xmem online, load into the game, F1 -> Session: host (it starts at once).
#   2. Run this (it reads the port and the password from xmem's run.conf).
#   3. Ctrl+C ends it; the stand-in leaves the game a few seconds later.
#
# Usage: test-player.sh [--circle METRES] [--side METRES] [--delay MS] [--name NAME]
#        --circle 4   walks a circle of 4 m around where you stood, instead of repeating you
#        test-player.sh --server HOST[:PORT] ...   (a session that is not on this PC)
here=$(cd "$(dirname "$(readlink -f "$0")")" && pwd)
game=${XMEM_GAME:-$(cat "$here/GAME" 2>/dev/null)}
# The session's port and password, as the game's menu saved them.
if [ -f "$game/run.conf" ]; then
  VICTORY_ONLINE_PORT=$(sed -n 's/^VICTORY_ONLINE_PORT=//p' "$game/run.conf" | tail -n 1)
  VICTORY_ONLINE_KEY=$(sed -n 's/^VICTORY_ONLINE_KEY=//p' "$game/run.conf" | tail -n 1)
fi
server=127.0.0.1:${VICTORY_ONLINE_PORT:-47600}
if [ "${1:-}" = --server ]; then
  server=$2; shift 2
else
  # The session lives in the xmem online build of the game only: say so if
  # that is not what is running, instead of asking a port nobody listens on.
  running=$(systemctl --user list-units --state=active --no-legend 'um-play-*.scope' 2>/dev/null | awk '{print $1; exit}')
  if [ -z "$running" ]; then
    echo "note: no game is running. Start the \"xmem online\" icon and load into the game;"
    echo "      this keeps asking and joins by itself once the session is there."
  elif ! systemctl --user show "$running" -p Description 2>/dev/null | grep -qF "$here/game/victory.exe"; then
    echo "note: the game that is running is NOT xmem online, so nothing hosts a session:"
    echo "      $(systemctl --user show "$running" -p Description 2>/dev/null | grep -o '/[^" ]*victory.exe' | head -1)"
    echo "      Close it and start the \"xmem online\" icon. This keeps asking and joins by itself then."
  elif ! grep -q '^VICTORY_ONLINE_SESSION=host' "$game/run.conf" 2>/dev/null; then
    echo "note: xmem online is running but is not hosting: in the game, F1, Session: host."
  fi
fi
exec "$here/xmem-online-test-player" "$server" --key "${VICTORY_ONLINE_KEY:-}" --name Shadow "$@"
