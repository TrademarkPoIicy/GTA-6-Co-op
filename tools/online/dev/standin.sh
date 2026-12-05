#!/usr/bin/env bash
# The app, tried from end to end without a game: a stand-in game (standin.c,
# a program whose threads call the title's two ridden commands without pause,
# in a stand-in title image written by standin_title.py) runs in a Wine
# prefix of its own, and the real app is used on it as a player would:
#
#   1. host:  the app finds the stand-in by its code, puts its part in (the
#             commands' first bytes change while the threads run through
#             them), hosts a session; a test player joins it; the app leaves.
#   2. join:  a session server and a test player run on this PC; the app, its
#             part in the stand-in already, joins that session; leaves.
#   3. story: the stand-in has saves (made up here, laid out as the layer
#             keeps them); it hosts and shares its story. A second stand-in,
#             with saves of its own, joins and asks for the story: it is
#             fetched, and once that game is closed it is put in place, the
#             guest's own saves set aside whole. The guest's game is started
#             again (in the host's story), joins the host again, and is
#             closed: the guest's own saves come back by themselves, every
#             file as it was, with nothing asked.
#
# Where a desktop can be started off-screen (gnome-shell), the stand-in gets
# a window there and the indicator is looked for on it: pictures of that
# desktop are kept as <work>/indicator-*.png. Nothing is shown on the
# player's own screen.
#
# It passes if no call of the stand-in ever answered wrong, the part in the
# game ran among its "scripts", and both sessions held the players expected.
# What it cannot show is the game itself: the people and vehicles the game
# side makes there are the same code as in the layer's built-in version.
#
# Usage: standin.sh [folder with SixM.exe and sixm_hook.dll]
#        (default: this tree's build, target/x86_64-pc-windows-msvc/release)
#        STANDIN_MONITOR=2560x1440 STANDIN_WINDOW="2560 1440" STANDIN_PICTURE=<a .bmp>
#        gives the stand-in a window of that size without a frame, showing
#        that picture (one of the real game, to see the indicator as it is
#        there), on an off-screen desktop of that size.
# The game's own Wine prefix is not used and no running game is touched.
set -u
tree=$(cd "$(dirname "$(readlink -f "$0")")/../../.." && pwd)
game=${XMEM_GAME:-$(dirname "$(readlink -f "$tree/deps")")}
work=${WORK:-$HOME/.cache/xmem-online-dev}/standin
built=$tree/target/x86_64-pc-windows-msvc/release
host=$tree/target/host/release
mkdir -p "$work"
rm -rf "$work/SixM" "$work"/*.log
mkdir -p "$work/SixM"
# Test players are let in by a switch in the app's kept answers.
echo "test=y" > "$work/SixM/sixm.txt"
if [ -n "${1:-}" ]; then
  cp -f "$1/SixM.exe" "$1/sixm_hook.dll" "$work/SixM/" || exit 1
else
  cp -f "$built/sixm.exe" "$work/SixM/SixM.exe" && cp -f "$built/sixm_hook.dll" "$work/SixM/" || {
    echo "build the app first: PKG=sixm ./build.sh build"; exit 1; }
fi
player=${PLAYER:-$host/examples/shadow}
server=${SERVER:-$host/xmem-online-server}
[ -x "$player" ] && [ -x "$server" ] || {
  echo "build the test player and the server first:"
  echo "  CARGO_TARGET_DIR=$tree/target/host cargo build --release -p victory-online --bins --examples"; exit 1; }
python3 "$tree/tools/online/dev/standin_title.py" "$work/standin-title.dll" || exit 1
x86_64-w64-mingw32-gcc -O1 -o "$work/standin.exe" "$tree/tools/online/dev/standin.c" -lgdi32 || exit 1
# The checkout's Wine, in a prefix of this test's own.
wine=$(cd "$game" && source ./env.sh > /dev/null 2>&1 && echo "$WINE_BIN")
wineserver=$(cd "$game" && source ./env.sh > /dev/null 2>&1 && echo "$WINESERVER_BIN")
libs=$(cd "$game" && source ./env.sh > /dev/null 2>&1 && echo "${LD_LIBRARY_PATH:-}")
[ -x "$wine" ] || { echo "no Wine found through $game/env.sh"; exit 1; }
# Never the player's own screen: the off-screen desktop of this test, or none.
shown=()
in_wine() {
  env -u WINESERVERSOCKET -u DISPLAY -u WAYLAND_DISPLAY -u XAUTHORITY -u SIXM_NATIVE_WATCH "${shown[@]}" \
    SIXM_QUIET=1 WINEPREFIX="$work/prefix" WINESERVER="$wineserver" WINEDEBUG=-all \
    LD_LIBRARY_PATH="$libs" WINEDLLOVERRIDES="mscoree,mshtml=" "$wine" "$@"
}
picture() { # picture <name>: the off-screen desktop as it is now
  [ "${#shown[@]}" -gt 0 ] || return 1
  gdbus call --address "$(cat "$work/bus")" --dest org.gnome.Shell.Screenshot \
    --object-path /org/gnome/Shell/Screenshot --method org.gnome.Shell.Screenshot.Screenshot \
    false false "$work/$1.png" > /dev/null 2>&1
}
failed=0
check() { # check <what> <command...>
  local what=$1; shift
  if "$@" > /dev/null 2>&1; then echo "  ok    $what"; else echo "  FAIL  $what"; failed=1; fi
}
wait_for() { # wait_for <seconds> <pattern> <file>
  for _ in $(seq $(($1 * 4))); do grep -q -- "$2" "$3" 2> /dev/null && return 0; sleep 0.25; done
  return 1
}
port=$((47700 + RANDOM % 200))
pids=()
finish() {
  for pid in "${pids[@]}"; do kill "$pid" 2> /dev/null; done
  env WINEPREFIX="$work/prefix" "$wineserver" -k 2> /dev/null
  # The off-screen desktop's whole group (it was started as a session of its own).
  [ -f "$work/shell.pid" ] && kill -TERM -- "-$(cat "$work/shell.pid")" 2> /dev/null
  rm -f "$work/shell.pid"
}
trap finish EXIT

# A desktop nobody sees, for the stand-in's window and the indicator on it.
rm -f "$work"/indicator-*.png "$work/bus"
if [ "${SHOW:-1}" != 0 ] && command -v gnome-shell > /dev/null && command -v gdbus > /dev/null; then
  # Its X display is the lowest one made from here on (a name may be one an
  # earlier desktop left behind, so the names alone do not tell).
  touch "$work/x-before"
  sleep 0.1
  setsid dbus-run-session -- sh -c 'echo "$DBUS_SESSION_BUS_ADDRESS" > "$1/bus"; exec gnome-shell --headless --unsafe-mode --virtual-monitor "$2" --wayland-display wl-6m-standin' sh "$work" "${STANDIN_MONITOR:-1920x1080}" \
    > "$work/shell.log" 2>&1 &
  echo $! > "$work/shell.pid"
  new=
  for _ in $(seq 40); do
    new=$(find /tmp/.X11-unix -maxdepth 1 -name 'X*' -newer "$work/x-before" -printf '%f\n' 2> /dev/null | sort -V | head -1)
    [ -n "$new" ] && [ -s "$work/bus" ] && break
    sleep 0.5
  done
  if [ -n "$new" ]; then
    sleep 2
    shown=("DISPLAY=:${new#X}" "XAUTHORITY=$(ls -t "$XDG_RUNTIME_DIR"/.mutter-Xwaylandauth.* 2> /dev/null | head -1)")
    echo "an off-screen desktop for the stand-in's window: ${shown[0]}"
  else
    echo "no off-screen desktop came up ($work/shell.log): the indicator is not looked for"
  fi
fi

# Saves for the stand-ins, laid out as the layer keeps them: a story save,
# the player's container and the settings, each with something of its own.
saves_for() { # saves_for <data folder> <whose> <autosave version>
  local provider="$1/7952987A/saves/0009000000000001/00000000-0000-0000-0000-00007952987a"
  rm -rf "$1"
  for container in "SARC0015~f3ad35e1a05a7da0:$3" "Player~333dc56ddffd8ea0:108" "SettingsProfileSettings~0b4e25fca06268d0:27"; do
    local dir="$provider/${container%%:*}/v${container##*:}"
    mkdir -p "$dir"
    { echo "$2: ${container%%~*}"; head -c 300000 /dev/urandom; } > "$dir/0"
    head -c 296 /dev/urandom > "$dir/1"
    printf '%s\n' "${container%%~*}" > "$dir/manifest"
  done
  echo "$provider"
}
windows() { echo "Z:${1//\//\\}"; }
host_saves=$(saves_for "$work/host-data" "the host's" 662)
guest_saves=$(saves_for "$work/guest-data" "the guest's" 40)
rm -rf "$work/guest-own"; cp -a "$guest_saves" "$work/guest-own"

echo "the stand-in game (its own Wine prefix: $work/prefix)"
title="Z:${work//\//\\}\\standin-title.dll"
VICTORY_DATA_DIR=$(windows "$work/host-data") in_wine "$work/standin.exe" "$title" 400 ${shown[0]:+window ${STANDIN_WINDOW:-} ${STANDIN_PICTURE:+"$(windows "$STANDIN_PICTURE")"}} > "$work/game.log" 2>&1 &
pids+=($!)
wait_for 90 "stand-in game: process" "$work/game.log" || { echo "  FAIL  it did not start: $work/game.log"; cat "$work/game.log"; exit 1; }
wait_for 10 " 2 s:" "$work/game.log"
check "it runs, its commands as the title has them" grep -q "0 wrong, the commands begin 56 and 56" "$work/game.log"

echo "1. the app hosts"
# The app's questions answered as a player would: host; not open to the
# internet; the story not shared and the people not shown (those are part
# 3); the port; the password; a name.
mkfifo "$work/answers1" 2> /dev/null
( printf 'h\nn\nn\nn\n%s\nstandin-pw\nHostess\n' "$port"; sleep 30; printf '\n' ) > "$work/answers1" &
pids+=($!)
in_wine "$work/SixM/SixM.exe" < "$work/answers1" > "$work/app1.log" 2>&1 &
app=$!
pids+=($app)
wait_for 40 "attached:" "$work/app1.log"
check "the app found the stand-in by its code" grep -q "found: standin.exe" "$work/app1.log"
check "its part went in and attached" grep -q "^attached: " "$work/app1.log"
wait_for 10 "in_the_world=true" "$work/SixM/sixm-status.txt"
check "the part in the game runs among its scripts" grep -q "in_the_world=true" "$work/SixM/sixm-status.txt"
wait_for 5 "the commands begin e9 and e9" "$work/game.log"
check "both commands are ridden on" grep -q "the commands begin e9 and e9" "$work/game.log"
"$player" "127.0.0.1:$port" --key standin-pw --name Tester --at 0,0,0 --circle 3 > "$work/player1.log" 2>&1 &
tester=$!
pids+=($tester)
wait_for 20 "Tester" "$work/app1.log"
check "the app says it hosts" grep -qi "hosting" "$work/app1.log"
check "a test player got into the app's session" grep -qi "joined" "$work/player1.log"
check "the app shows the test player" grep -q "Tester" "$work/app1.log"
if [ "${#shown[@]}" -gt 0 ]; then
  wait_for 10 "the indicator is shown over the game" "$work/SixM/sixm.log"
  check "the indicator is shown over the stand-in's window" grep -q "the indicator is shown over the game" "$work/SixM/sixm.log"
  sleep 1
  picture indicator-1-hosting && echo "        picture: $work/indicator-1-hosting.png"
fi
wait "$app"
check "the app left when told" grep -q "left the session" "$work/app1.log"
if [ "${#shown[@]}" -gt 0 ]; then
  sleep 1
  picture indicator-2-no-session && echo "        picture: $work/indicator-2-no-session.png"
fi
check "the app says a thing once, not at every change of the answer time" \
  bash -c "[ \$(grep -c 'in session, 2 players' '$work/app1.log') -le 2 ]"
kill "$tester" 2> /dev/null

echo "2. the app joins"
"$server" --port $((port + 1)) --key standin-pw2 > "$work/server2.log" 2>&1 &
pids+=($!)
"$player" "127.0.0.1:$((port + 1))" --key standin-pw2 --name Walker --at 0,0,0 --circle 3 > "$work/player2.log" 2>&1 &
pids+=($!)
mkfifo "$work/answers2" 2> /dev/null
( printf 'j\n127.0.0.1\nn\nn\n%s\nstandin-pw2\nGuest\n' $((port + 1)); sleep 20; printf '\n' ) > "$work/answers2" &
pids+=($!)
in_wine "$work/SixM/SixM.exe" < "$work/answers2" > "$work/app2.log" 2>&1 &
app=$!
pids+=($app)
wait_for 30 "Walker" "$work/app2.log"
check "the app saw its part is in already" grep -q "in this game already" "$work/app2.log"
check "the server took the app's game in" grep -q "Guest joined" "$work/server2.log"
check "the app shows who else is there" grep -q "Walker" "$work/app2.log"
if [ "${#shown[@]}" -gt 0 ]; then
  sleep 1
  picture indicator-3-joined && echo "        picture: $work/indicator-3-joined.png"
fi
wait "$app"
check "the app left when told" grep -q "left the session" "$work/app2.log"
wait_for 15 "Guest left\|Guest is gone" "$work/server2.log" || true
check "the server saw it leave" grep -q "Guest left\|Guest is gone" "$work/server2.log"

echo "3. the story"
first=$(sed -n 's/^stand-in game: process \([0-9]*\).*/\1/p' "$work/game.log" | tr -d '\r' | head -1)
# The guest's game, with saves of its own, and the guest's own copy of the app.
VICTORY_DATA_DIR=$(windows "$work/guest-data") in_wine "$work/standin.exe" "$title" 200 > "$work/game-guest.log" 2>&1 &
guest_game=$!
pids+=($guest_game)
wait_for 30 "stand-in game: process" "$work/game-guest.log"
second=$(sed -n 's/^stand-in game: process \([0-9]*\).*/\1/p' "$work/game-guest.log" | tr -d '\r' | head -1)
rm -rf "$work/SixM-guest"; mkdir -p "$work/SixM-guest"
cp -f "$work/SixM/SixM.exe" "$work/SixM/sixm_hook.dll" "$work/SixM-guest/"
# The host: hosts again, this time sharing the story.
mkfifo "$work/answers3" 2> /dev/null
in_wine "$work/SixM/SixM.exe" --into "$first" < "$work/answers3" > "$work/app3.log" 2>&1 &
host_app=$!
pids+=($host_app)
exec 5> "$work/answers3"
printf 'h\nn\ny\ny\n%s\nstory-pw\nHostess\n' $((port + 2)) >&5
wait_for 30 "your story is shared" "$work/app3.log"
check "the host's story is shared (packed from its saves)" grep -q "your story is shared with those who join" "$work/app3.log"
# The guest: joins, asking to play in the host's story.
mkfifo "$work/answers4" 2> /dev/null
in_wine "$work/SixM-guest/SixM.exe" --into "$second" < "$work/answers4" > "$work/app4.log" 2>&1 &
guest_app=$!
pids+=($guest_app)
exec 6> "$work/answers4"
printf 'j\n127.0.0.1\ny\ny\n%s\nstory-pw\nGuest\n' $((port + 2)) >&6
wait_for 40 "To play in Hostess's story" "$work/app4.log"
check "the guest fetched it and is offered it" grep -q "To play in Hostess's story" "$work/app4.log"
check "nothing of the guest's saves has changed yet" diff -r "$guest_saves" "$work/guest-own"
# The guest says yes, then closes their game.
printf 's\n' >&6
wait_for 10 "Close your game now" "$work/app4.log"
in_wine taskkill /F /PID "$second" > /dev/null 2>&1
wait_for 20 "story is in place\|could not be put" "$work/app4.log"
check "once the guest's game closed, the story was put in place" grep -q "Hostess's story is in place" "$work/app4.log"
auto="SARC0015~f3ad35e1a05a7da0"
ours="$work/guest-data/7952987A/6m"
check "the guest's game now finds the host's save" cmp "$guest_saves/$auto/v662/0" "$host_saves/$auto/v662/0"
check "and the host's player container" cmp "$guest_saves/Player~333dc56ddffd8ea0/v108/0" "$host_saves/Player~333dc56ddffd8ea0/v108/0"
check "the guest keeps their own settings" diff -r "$guest_saves/SettingsProfileSettings~0b4e25fca06268d0" "$work/guest-own/SettingsProfileSettings~0b4e25fca06268d0"
check "the guest's own saves are set aside, whole" diff -r "$ours/own/$auto" "$work/guest-own/$auto"
check "with a copy from before the change" bash -c "diff -r '$ours'/backups/*/'$auto' '$work/guest-own/$auto'"
check "the host's saves were only read" bash -c "[ ! -e '$work/host-data/7952987A/6m' ]"
printf '\n' >&6
exec 6>&-
wait "$guest_app"
# The guest's game runs again (in the host's story) and saves there.
VICTORY_DATA_DIR=$(windows "$work/guest-data") in_wine "$work/standin.exe" "$title" 200 > "$work/game-guest2.log" 2>&1 &
guest_game=$!
pids+=($guest_game)
wait_for 30 "stand-in game: process" "$work/game-guest2.log"
third=$(sed -n 's/^stand-in game: process \([0-9]*\).*/\1/p' "$work/game-guest2.log" | tr -d '\r' | head -1)
mkdir -p "$guest_saves/$auto/v663" && echo "played on in the host's story" > "$guest_saves/$auto/v663/0"
# The guest joins the host again, in the host's story now; then the guest's
# game is closed: their own saves come back by themselves.
mkfifo "$work/answers5" 2> /dev/null
in_wine "$work/SixM-guest/SixM.exe" --into "$third" < "$work/answers5" > "$work/app5.log" 2>&1 &
guest_app=$!
pids+=($guest_app)
exec 6> "$work/answers5"
printf 'j\n127.0.0.1\ny\ny\n%s\nstory-pw\nGuest\n' $((port + 2)) >&6
wait_for 40 "in session" "$work/app5.log"
check "the app says whose story the guest is in, and that nothing is to do" grep -q "You are in Hostess's story" "$work/app5.log"
check "the guest is in the host's session again" grep -q "in session, [0-9]* players" "$work/app5.log"
check "the saves stay as they are while the game runs" cmp "$guest_saves/$auto/v662/0" "$host_saves/$auto/v662/0"
in_wine taskkill /F /PID "$third" > /dev/null 2>&1
wait_for 30 "Your own saves are back\|could not be changed" "$work/app5.log"
check "once the game closed, the guest's own saves came back by themselves" grep -q "Your own saves are back" "$work/app5.log"
check "every file of them as it was" diff -r "$guest_saves" "$work/guest-own"
check "what they played of the host's story is kept" bash -c "grep -q 'played on' '$ours'/stories/Hostess-*/'$auto'/v663/0"
printf '\n' >&6
exec 6>&-
wait "$guest_app"
printf '\n' >&5
exec 5>&-
wait "$host_app"

echo "the stand-in game afterwards"
sleep 2
last=$(grep " s: " "$work/game.log" | tail -1)
echo "  $last"
check "still running, both commands ridden on" bash -c "echo '$last' | grep -q 'begin e9 and e9'"
check "no call ever answered wrong" bash -c "! grep ' s: ' '$work/game.log' | grep -qv ' 0 wrong'"
check "the part in the game logged no error" bash -c "! grep -qi 'error\|panic' '$work/SixM/sixm.log'"
echo
if [ "$failed" = 0 ]; then echo "PASSED"; else echo "FAILED: the files are in $work"; fi
exit "$failed"
