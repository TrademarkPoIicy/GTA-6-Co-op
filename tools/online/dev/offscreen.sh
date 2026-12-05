#!/usr/bin/env bash
# The game on a display nobody sees, for trying xmem online without the
# player's screen: an off-screen GNOME session, this tree's build of the game
# in it (through the xmem checkout's run.sh, with its saves backed up first),
# keys and pictures.
#
#   offscreen.sh start [VAR=value...]   back up the saves, start the display and the game
#                                       (VICTORY_ONLINE=1, the test port 47611, keyboard as pad, muted)
#   offscreen.sh keys <vk hex>[:ms]...  key presses into the game (0d Enter, 70 F1, 26/28 Up/Down)
#   offscreen.sh shot <name>            a picture of the game's window: <work>/<name>.png
#   offscreen.sh log                    the game's output so far
#   offscreen.sh stop                   end the game and the display, unload the mute sink
#
# One game at a time: it refuses while another runs. Work files go to
# ${WORK:-~/.cache/xmem-online-dev} (not /tmp: that is emptied by a restart).
set -u
tree=$(cd "$(dirname "$(readlink -f "$0")")/../../.." && pwd)
game=${XMEM_GAME:-$(dirname "$(readlink -f "$tree/deps")")}
work=${WORK:-$HOME/.cache/xmem-online-dev}
mkdir -p "$work"
display() { cat "$work/display" 2>/dev/null; }
auth() { ls -t "$XDG_RUNTIME_DIR"/.mutter-Xwaylandauth.* 2>/dev/null | head -1; }
case "${1:-}" in
  start)
    shift
    if systemctl --user list-units --state=active --no-legend 'um-*.scope' | grep -q .; then
      echo "a game is running: close it first"; exit 1
    fi
    "$game/tools/backup-saves.sh" || { echo "the saves were not backed up: not starting"; exit 1; }
    ls /tmp/.X11-unix/ > "$work/x-before"
    setsid dbus-run-session -- gnome-shell --headless --unsafe-mode --virtual-monitor 2560x1440 \
      --wayland-display wl-xmem-online-dev > "$work/shell.log" 2>&1 &
    echo $! > "$work/shell.pid"
    for _ in $(seq 20); do
      new=$(ls /tmp/.X11-unix/ | grep -vxFf "$work/x-before" | sort -V | head -1)
      [ -n "$new" ] && break
      sleep 0.5
    done
    [ -n "${new:-}" ] || { echo "the off-screen display did not come up: $work/shell.log"; exit 1; }
    echo ":${new#X}" > "$work/display"
    cd "$game" || exit 1
    setsid env -u WAYLAND_DISPLAY DISPLAY="$(display)" XAUTHORITY="$(auth)" \
      EXE="$tree/target/x86_64-pc-windows-msvc/release/victory.exe" \
      ./run.sh play MUTE=1 VICTORY_NATIVE_INPUT=0 VICTORY_ONLINE=1 VICTORY_ONLINE_DEBUG=47611 \
      "VICTORY_MENU_DEFS=Z:${tree//\//\\}\\run.conf.default" "$@" < /dev/null > "$work/game.log" 2>&1 &
    echo "started on $(display); its output: $work/game.log (the start screen comes after about 95 s)"
    ;;
  keys)
    shift
    [ -f "$work/keys.exe" ] || x86_64-w64-mingw32-gcc -O1 -o "$work/keys.exe" "$tree/tools/online/dev/keys.c" || exit 1
    cd "$game" && source ./env.sh > /dev/null 2>&1
    export WINEDEBUG=-all WINESERVER="${WINESERVER_BIN:-wineserver}"
    env -u WAYLAND_DISPLAY DISPLAY="$(display)" XAUTHORITY="$(auth)" "$WINE_BIN" "$work/keys.exe" "$@" 2> /dev/null
    ;;
  shot)
    export DISPLAY="$(display)" XAUTHORITY="$(auth)"; unset WAYLAND_DISPLAY
    id=$(xwininfo -root -tree 2> /dev/null | grep -i 'grand theft\|victory' | head -1 | awk '{print $1}')
    [ -n "$id" ] || { echo "no game window"; exit 1; }
    # Twice: the first picture is often a frame behind.
    import -window "$id" "$work/${2:-shot}.png" 2> /dev/null
    import -window "$id" -resize 1280x720 "$work/${2:-shot}.png" && echo "$work/${2:-shot}.png"
    ;;
  log) cat "$work/game.log";;
  stop)
    for unit in $(systemctl --user list-units --state=active --no-legend 'um-play-*.scope' | awk '{print $1}'); do
      # Only a game this script started: its program is this tree's.
      if systemctl --user show "$unit" -p Description | grep -qF "$tree/target"; then
        systemctl --user stop "$unit"
      else
        echo "left alone: $unit is not this tree's game"
      fi
    done
    # The display's whole group (it was started as a session of its own).
    [ -f "$work/shell.pid" ] && kill -TERM -- "-$(cat "$work/shell.pid")" 2> /dev/null
    sink=$(pactl list short modules 2> /dev/null | awk '/sink_name=victory_mute/{print $1}')
    [ -n "$sink" ] && pactl unload-module "$sink"
    rm -f "$work/shell.pid" "$work/display"
    ;;
  *) sed -n '2,16p' "$0";;
esac
