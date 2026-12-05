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
#
# It passes if no call of the stand-in ever answered wrong, the part in the
# game ran among its "scripts", and both sessions held the players expected.
# What it cannot show is the game itself: the people and vehicles the game
# side makes there are the same code as in the layer's built-in version.
#
# Usage: standin.sh [folder with 6M.exe and sixm_hook.dll]
#        (default: this tree's build, target/x86_64-pc-windows-msvc/release)
# The game's own Wine prefix is not used and no running game is touched.
set -u
tree=$(cd "$(dirname "$(readlink -f "$0")")/../../.." && pwd)
game=${XMEM_GAME:-$(dirname "$(readlink -f "$tree/deps")")}
work=${WORK:-$HOME/.cache/xmem-online-dev}/standin
built=$tree/target/x86_64-pc-windows-msvc/release
host=$tree/target/host/release
mkdir -p "$work"
rm -rf "$work/6M" "$work"/*.log
mkdir -p "$work/6M"
if [ -n "${1:-}" ]; then
  cp -f "$1/6M.exe" "$1/sixm_hook.dll" "$work/6M/" || exit 1
else
  cp -f "$built/sixm.exe" "$work/6M/6M.exe" && cp -f "$built/sixm_hook.dll" "$work/6M/" || {
    echo "build the app first: PKG=sixm ./build.sh build"; exit 1; }
fi
player=${PLAYER:-$host/examples/shadow}
server=${SERVER:-$host/xmem-online-server}
[ -x "$player" ] && [ -x "$server" ] || {
  echo "build the test player and the server first:"
  echo "  CARGO_TARGET_DIR=$tree/target/host cargo build --release -p victory-online --bins --examples"; exit 1; }
python3 "$tree/tools/online/dev/standin_title.py" "$work/standin-title.dll" || exit 1
x86_64-w64-mingw32-gcc -O1 -o "$work/standin.exe" "$tree/tools/online/dev/standin.c" || exit 1
# The checkout's Wine, in a prefix of this test's own.
wine=$(cd "$game" && source ./env.sh > /dev/null 2>&1 && echo "$WINE_BIN")
wineserver=$(cd "$game" && source ./env.sh > /dev/null 2>&1 && echo "$WINESERVER_BIN")
libs=$(cd "$game" && source ./env.sh > /dev/null 2>&1 && echo "${LD_LIBRARY_PATH:-}")
[ -x "$wine" ] || { echo "no Wine found through $game/env.sh"; exit 1; }
in_wine() {
  env -u WINESERVERSOCKET WINEPREFIX="$work/prefix" WINESERVER="$wineserver" WINEDEBUG=-all \
    LD_LIBRARY_PATH="$libs" WINEDLLOVERRIDES="mscoree,mshtml=" "$wine" "$@"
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
}
trap finish EXIT

echo "the stand-in game (its own Wine prefix: $work/prefix)"
title="Z:${work//\//\\}\\standin-title.dll"
in_wine "$work/standin.exe" "$title" 150 > "$work/game.log" 2>&1 &
pids+=($!)
wait_for 90 "stand-in game: process" "$work/game.log" || { echo "  FAIL  it did not start: $work/game.log"; cat "$work/game.log"; exit 1; }
wait_for 10 " 2 s:" "$work/game.log"
check "it runs, its commands as the title has them" grep -q "0 wrong, the commands begin 56 and 56" "$work/game.log"

echo "1. the app hosts"
# The app's questions answered as a player would: host; not open to the
# internet; test players let in; the port; the password; a name.
mkfifo "$work/answers1" 2> /dev/null
( printf 'h\nn\ny\n%s\nstandin-pw\nHostess\n' "$port"; sleep 30; printf '\n' ) > "$work/answers1" &
pids+=($!)
in_wine "$work/6M/6M.exe" < "$work/answers1" > "$work/app1.log" 2>&1 &
app=$!
pids+=($app)
wait_for 40 "attached:" "$work/app1.log"
check "the app found the stand-in by its code" grep -q "found: standin.exe" "$work/app1.log"
check "its part went in and attached" grep -q "^attached: " "$work/app1.log"
wait_for 10 "in_the_world=true" "$work/6M/6m-status.txt"
check "the part in the game runs among its scripts" grep -q "in_the_world=true" "$work/6M/6m-status.txt"
wait_for 5 "the commands begin e9 and e9" "$work/game.log"
check "both commands are ridden on" grep -q "the commands begin e9 and e9" "$work/game.log"
"$player" "127.0.0.1:$port" --key standin-pw --name Tester --at 0,0,0 --circle 3 > "$work/player1.log" 2>&1 &
tester=$!
pids+=($tester)
wait_for 20 "Tester" "$work/app1.log"
check "the app says it hosts" grep -qi "hosting" "$work/app1.log"
check "a test player got into the app's session" grep -qi "joined" "$work/player1.log"
check "the app shows the test player" grep -q "Tester" "$work/app1.log"
wait "$app"
check "the app left when told" grep -q "left the session" "$work/app1.log"
check "the app says a thing once, not at every change of the answer time" \
  bash -c "[ \$(grep -c 'in session, 2 players' '$work/app1.log') -le 2 ]"
kill "$tester" 2> /dev/null

echo "2. the app joins"
"$server" --port $((port + 1)) --key standin-pw2 > "$work/server2.log" 2>&1 &
pids+=($!)
"$player" "127.0.0.1:$((port + 1))" --key standin-pw2 --name Walker --at 0,0,0 --circle 3 > "$work/player2.log" 2>&1 &
pids+=($!)
mkfifo "$work/answers2" 2> /dev/null
( printf 'j\n127.0.0.1\n%s\nstandin-pw2\nGuest\n' $((port + 1)); sleep 20; printf '\n' ) > "$work/answers2" &
pids+=($!)
in_wine "$work/6M/6M.exe" < "$work/answers2" > "$work/app2.log" 2>&1 &
app=$!
pids+=($app)
wait_for 30 "Walker" "$work/app2.log"
check "the app saw its part is in already" grep -q "in this game already" "$work/app2.log"
check "the server took the app's game in" grep -q "Guest joined" "$work/server2.log"
check "the app shows who else is there" grep -q "Walker" "$work/app2.log"
wait "$app"
check "the app left when told" grep -q "left the session" "$work/app2.log"
wait_for 15 "Guest left\|Guest is gone" "$work/server2.log" || true
check "the server saw it leave" grep -q "Guest left\|Guest is gone" "$work/server2.log"

echo "the stand-in game afterwards"
sleep 2
last=$(grep " s: " "$work/game.log" | tail -1)
echo "  $last"
check "still running, both commands ridden on" bash -c "echo '$last' | grep -q 'begin e9 and e9'"
check "no call ever answered wrong" bash -c "! grep ' s: ' '$work/game.log' | grep -qv ' 0 wrong'"
check "the part in the game logged no error" bash -c "! grep -qi 'error\|panic' '$work/6M/6m.log'"
echo
if [ "$failed" = 0 ]; then echo "PASSED"; else echo "FAILED: the files are in $work"; fi
exit "$failed"
