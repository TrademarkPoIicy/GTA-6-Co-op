#!/usr/bin/env bash
# The game on a display nobody sees, for trying xmem online without the
# player's screen: an off-screen GNOME session, this tree's build of the game
# in it (through the xmem checkout's run.sh, with its saves backed up first),
# keys and pictures.
#
#   offscreen.sh start [VAR=value...]   back up the saves, start the display and the game
#                                       (VICTORY_ONLINE=1, the test port 47611, keyboard as pad, muted)
#   offscreen.sh keys <vk hex>[:ms]...  key presses into the game (0d Enter, 70 F1, 26/28 Up/Down)
#   offscreen.sh shot <name>            a picture of the off-screen desktop: <work>/<name>.png
#   offscreen.sh log                    the game's output so far
#   offscreen.sh stop                   end the game and the display, unload the mute sink
#
# One game at a time: it refuses while another runs, and says so if another
# was started in the same moment. Work files go to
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
    # Its X display is the lowest one made from here on (a name may be one
    # an earlier desktop left behind); its bus is kept for the pictures.
    rm -f "$work/bus"
    touch "$work/x-before"
    sleep 0.1
    setsid dbus-run-session -- sh -c 'echo "$DBUS_SESSION_BUS_ADDRESS" > "$1/bus"; exec gnome-shell --headless --unsafe-mode --virtual-monitor 2560x1440 --wayland-display wl-xmem-online-dev' sh "$work" \
      > "$work/shell.log" 2>&1 &
    echo $! > "$work/shell.pid"
    for _ in $(seq 40); do
      new=$(find /tmp/.X11-unix -maxdepth 1 -name 'X*' -newer "$work/x-before" -printf '%f\n' 2> /dev/null | sort -V | head -1)
      [ -n "$new" ] && [ -s "$work/bus" ] && break
      sleep 0.5
    done
    [ -n "${new:-}" ] || { echo "the off-screen display did not come up: $work/shell.log"; exit 1; }
    echo ":${new#X}" > "$work/display"
    cd "$game" || exit 1
    setsid env -u WAYLAND_DISPLAY DISPLAY="$(display)" XAUTHORITY="$(auth)" \
      EXE="$tree/target/x86_64-pc-windows-msvc/release/victory.exe" \
      ./run.sh play MUTE=1 VICTORY_NATIVE_INPUT=0 VICTORY_ONLINE=1 VICTORY_ONLINE_DEBUG=47611 \
      "VICTORY_MENU_DEFS=Z:${tree//\//\\}\\run.conf.default" "$@" < /dev/null > "$work/game.log" 2>&1 &
    # Another game may have been started in the same moment (the check
    # above and the start are not one step): then this one was refused, and
    # the game that runs is somebody else's, not to be touched.
    for _ in $(seq 16); do
      grep -q "^already running" "$work/game.log" 2> /dev/null && break
      sleep 0.5
    done
    if grep -q "^already running" "$work/game.log" 2> /dev/null; then
      echo "another game was started first: this one was not started (the game that runs is not this script's)"
      kill -TERM -- "-$(cat "$work/shell.pid")" 2> /dev/null
      rm -f "$work/shell.pid" "$work/display" "$work/bus"
      exit 1
    fi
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
    # The whole off-screen desktop as it is drawn: the game's window and
    # what lies over it (the indicator). <name>-full.png is it at full size.
    [ -s "$work/bus" ] || { echo "no off-screen desktop"; exit 1; }
    out=$work/${2:-shot}
    gdbus call --address "$(cat "$work/bus")" --dest org.gnome.Shell.Screenshot \
      --object-path /org/gnome/Shell/Screenshot --method org.gnome.Shell.Screenshot.Screenshot \
      false false "$out-full.png" > /dev/null || { echo "no picture"; exit 1; }
    magick "$out-full.png" -resize 1280x720 "$out.png" && echo "$out.png"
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
    rm -f "$work/shell.pid" "$work/display" "$work/bus"
    ;;
  *) sed -n '2,16p' "$0";;
esac
