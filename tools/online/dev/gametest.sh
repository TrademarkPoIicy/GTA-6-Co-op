#!/usr/bin/env bash
# The app tried on the real game, on a display nobody sees: the game is
# started plain (this tree's build with its built-in online left off, so it
# is a game like any other to the app), the save is loaded, and the real app
# is used on it as a player would:
#
#   1. host:  the app finds the game, puts its part in, hosts a session and
#             shares the story; a test player joins and repeats the player
#             3 m to the side, which needs the game's own player to reach it
#             (one way) and puts a stand-in into the game (the other way).
#             The test player is also told the host's clock and weather.
#   2. join:  a session server and a test player run on this PC, the server
#             telling a clock of its own (03:00), the test player 150 m
#             away; the app joins that session: the game's player is put
#             beside the test player, the stand-in is made again, and the
#             game's clock follows.
#   3. story: the game is ended, an older save of this PC's own (the oldest
#             backup beside the newest) is put in place as if it were a
#             host's story, the game is started again and its Continue
#             taken: the player should be where that older save was. Then
#             the game is ended and the own saves are put back.
#             (STORY=0 leaves this part out.)
#
# At the end the game is ended and the saves are put back as they were
# before all of it (the game saves by itself while it runs). Pictures of the
# off-screen desktop and every log are kept in the work folder.
#
# Usage: gametest.sh <folder with SixM.exe, sixm_hook.dll and SixM.sh>
#        KEEP=1 gametest.sh ...   leaves the game running at the end
#                                 (end it with offscreen.sh stop; the saves
#                                 are then not put back by this script)
# One game at a time: offscreen.sh refuses while another runs.
set -u
tree=$(cd "$(dirname "$(readlink -f "$0")")/../../.." && pwd)
dev=$tree/tools/online/dev
game=${XMEM_GAME:-$(dirname "$(readlink -f "$tree/deps")")}
work=${WORK:-$HOME/.cache/xmem-online-dev}
run=$work/gametest
host=$tree/target/host/release
player=${PLAYER:-$host/examples/shadow}
server=${SERVER:-$host/xmem-online-server}
story=${STORY_TOOL:-$host/examples/story}
from=${1:?usage: gametest.sh <folder with SixM.exe, sixm_hook.dll and SixM.sh>}
data=$game/local/data
rm -rf "$run"
mkdir -p "$run/SixM"
cp -f "$from/SixM.exe" "$from/sixm_hook.dll" "$from/SixM.sh" "$run/SixM/" || exit 1
# The saves' tool beside the launcher (it looks after the saves once the
# game has closed): the release's, or this tree's build.
cp -f "$from/SixM-saves" "$run/SixM/" 2> /dev/null || cp -f "$story" "$run/SixM/SixM-saves" || exit 1
chmod +x "$run/SixM/SixM.sh" "$run/SixM/SixM-saves"
# Test players are let in by a switch in the app's kept answers.
echo "test=y" > "$run/SixM/sixm.txt"
said() { echo "[$(date +%H:%M:%S)] $*"; }
failed=0
check() { # check <what> <command...>
  local what=$1; shift
  if "$@" > /dev/null 2>&1; then said "ok    $what"; else said "FAIL  $what"; failed=1; fi
}
wait_for() { # wait_for <seconds> <pattern> <file>
  for _ in $(seq $(($1 * 2))); do grep -q -- "$2" "$3" 2> /dev/null && return 0; sleep 0.5; done
  return 1
}
# The game this script started: a process with the title's image in it that
# was started from this tree's build (another game, somebody else's test or
# the player's own, is never taken for it).
game_pid() {
  local pid
  for maps in /proc/[0-9]*/maps; do
    if grep -q 'victory-image-' "$maps" 2> /dev/null; then
      pid=${maps#/proc/}; pid=${pid%/maps}
      if tr '\0' '\n' < "/proc/$pid/environ" 2> /dev/null | grep -qxF "EXE=$tree/target/x86_64-pc-windows-msvc/release/victory.exe"; then
        echo "$pid"; return
      fi
    fi
  done
}
shot() { "$dev/offscreen.sh" shot "$1" > /dev/null 2>&1 && cp -f "$work/$1.png" "$work/$1-full.png" "$run/"; }
# The indicator as it is on the picture <name>: cut out where the part in
# the game said it put it.
indicator() {
  local at
  at=$(sed 's/\x1b\[[0-9;]*m//g' "$run/SixM/sixm.log" | sed -n 's/.*the indicator is shown over the game.* x=\([0-9-]*\) y=\([0-9-]*\).*/\1 \2/p' | tail -1)
  [ -n "$at" ] && [ -f "$run/$1-full.png" ] || return 1
  set -- "$1" $at
  magick "$run/$1-full.png" -crop "900x120+$(( $2 > 20 ? $2 - 20 : 0 ))+$(( $3 > 20 ? $3 - 20 : 0 ))" +repage "$run/$1-indicator.png"
}
# Where the test player says the game's player is (it stands 3 m beside).
place_of() { grep -o 'at \[[^]]*\]' "$1" | tail -1; }
pids=()
cleanup() { for pid in "${pids[@]}"; do kill "$pid" 2> /dev/null; done; }
trap cleanup EXIT

# Starts the game off-screen and takes its Continue: <label> names the
# pictures and the start's output.
start_game() {
  "$dev/offscreen.sh" start VICTORY_ONLINE=0 > "$run/start-$1.out" 2>&1 || { cat "$run/start-$1.out"; return 1; }
  cat "$run/start-$1.out"
  for _ in $(seq 240); do [ -n "$(game_pid)" ] && break; sleep 0.5; done
  [ -n "$(game_pid)" ] || { said "the game did not start: $work/game.log"; tail -5 "$work/game.log"; "$dev/offscreen.sh" stop; return 1; }
  # The start screen comes after about 95 s; Enter (the pad's A, with the
  # keyboard as the pad) takes its Continue.
  said "the game runs (process $(game_pid)); waiting for its start screen"
  sleep "${START_WAIT:-105}"
  shot "$1-1-start-screen"
  "$dev/offscreen.sh" keys 0d:120 > /dev/null 2>&1
  said "Enter pressed: loading the save"
  sleep "${LOAD_WAIT:-60}"
  shot "$1-2-in-the-world"
  check "the game is still running after loading" test -n "$(game_pid)"
}
end_game() {
  "$dev/offscreen.sh" stop
  for _ in $(seq 80); do [ -z "$(game_pid)" ] && break; sleep 0.5; done
  [ -z "$(game_pid)" ]
}

said "starting the game off-screen (its saves are backed up first)"
start_game first || exit 1
backup=$(sed -n 's/^saves: \(.*\.tar\.gz\)$/\1/p' "$run/start-first.out" | head -1)
[ -f "$backup" ] || { said "no backup of the saves was made: stopping"; "$dev/offscreen.sh" stop; exit 1; }
crashes=$data/7952987A/crashes.log
crashes_before=$(stat -c %s "$crashes" 2> /dev/null || echo 0)
ours_before=$([ -e "$data/7952987A/6m" ] && echo yes || echo no)

port=$((47700 + RANDOM % 200))
said "1. the app hosts (port $port)"
# The app's questions answered as a player would (host; not open to the
# internet; the story shared; the people near the player told; the port;
# the password; a name); its input stays open until this script has it
# leave.
mkfifo "$run/answers1"
"$run/SixM/SixM.sh" < "$run/answers1" > "$run/app1.log" 2>&1 &
app=$!
pids+=($app)
exec 7> "$run/answers1"
printf 'h\nn\ny\ny\n%s\ngametest-pw\nHostess\n' "$port" >&7
wait_for 40 "^attached: \|not attached\|could not" "$run/app1.log"
check "the app found the game by its code" grep -q "found: " "$run/app1.log"
check "its part went in and attached" grep -q "^attached: " "$run/app1.log"
sed -n 's/^attached: /      attached: /p' "$run/app1.log" | tr -d '\r'
check "every command of the game was found" bash -c "grep -q '^attached: \([0-9]*\) of \1 ' '$run/app1.log'"
check "it can make people and vehicles there" grep -q "people: true, vehicles: true" "$run/app1.log"
wait_for 15 "in_the_world=true" "$run/SixM/sixm-status.txt"
check "the part in the game runs among its scripts" grep -q "in_the_world=true" "$run/SixM/sixm-status.txt"
wait_for 20 "your story is shared\|your story is not shared: the\|your story is not shared: there" "$run/app1.log"
check "the game's saves were found and the story is shared" grep -q "your story is shared with those who join" "$run/app1.log"
grep "your story is" "$run/app1.log" | tail -1 | tr -d '\r' | sed 's/^/      /'
sleep 3
check "the game is still running after the attach" test -n "$(game_pid)"
shot 3-attached
"$player" "127.0.0.1:$port" --key gametest-pw --name Tester > "$run/player1.log" 2>&1 &
tester=$!
pids+=($tester)
wait_for 20 "Tester" "$run/app1.log"
check "a test player got into the app's session" grep -qi "joined" "$run/player1.log"
check "the app shows the test player" grep -q "Tester" "$run/app1.log"
# The game's player reaches the test player (it repeats where that player
# is, 3 m to the side), and the test player becomes a stand-in in the game.
wait_for "${WORLD_WAIT:-120}" "sending .* at \[" "$run/player1.log"
check "the game's own player reached the test player" grep -q "sending .* at \[" "$run/player1.log"
first_place=$(place_of "$run/player1.log")
said "      the player is $first_place"
wait_for 10 "the host's world" "$run/player1.log"
check "the host's clock and weather reached the test player" grep -q "the host's world: clock" "$run/player1.log"
grep "the host's world" "$run/player1.log" | tail -1 | tr -d '\r' | sed 's/^/      /'
weather=$(grep "the host's world" "$run/player1.log" | tail -1 | tr -d '\r' | sed -n 's/.*weather \([0-9a-f]*\) to \([0-9a-f]*\) at \([0-9.]*\).*/\1,\2,\3/p')
wait_for 30 "is here\|did not make\|no such character" "$run/SixM/sixm.log"
check "the game made a stand-in for the test player" grep -q "is here" "$run/SixM/sixm.log"
wait_for 12 "the host's people" "$run/player1.log"
check "the people near the game's player reached the test player" grep -q "the host's people: [0-9]* near the host" "$run/player1.log"
grep "the host's people" "$run/player1.log" | tail -1 | tr -d '\r' | sed 's/^/      /'
check "the game is still running while it tells its people" test -n "$(game_pid)"
sleep 2
shot 4-hosting-with-stand-in
check "the indicator is shown over the game" grep -q "the indicator is shown over the game" "$run/SixM/sixm.log"
indicator 4-hosting-with-stand-in
sleep 8
shot 4b-hosting-a-little-later
check "the game is still running with the stand-in in it" test -n "$(game_pid)"
printf '\n' >&7
exec 7>&-
wait "$app"
check "the app left when told" grep -q "left the session" "$run/app1.log"
kill "$tester" 2> /dev/null
sleep 4
check "the stand-in was taken out when the session ended" grep -q "is gone from here" "$run/SixM/sixm.log"
check "the game is still running after hosting" test -n "$(game_pid)"

said "2. the app joins (a server on port $((port + 1)) that tells the clock 03:00)"
"$server" --port $((port + 1)) --key gametest-pw2 --clock 03:00 ${weather:+--weather "$weather"} > "$run/server2.log" 2>&1 &
pids+=($!)
# The walker stands for the host: 150 m east of where the game's player is,
# so that the joining game's player is put beside it.
far=$(echo "$first_place" | sed -n 's/at \[\([-0-9.]*\), \([-0-9.]*\), \([-0-9.]*\)\]/\1 \2 \3/p' | awk '{printf "%.1f,%.1f,%.1f", $1 + 150, $2, $3}')
"$player" "127.0.0.1:$((port + 1))" --key gametest-pw2 --name Walker ${far:+--at "$far"} --circle 3 > "$run/player2.log" 2>&1 &
pids+=($!)
mkfifo "$run/answers2"
"$run/SixM/SixM.sh" < "$run/answers2" > "$run/app2.log" 2>&1 &
app=$!
pids+=($app)
exec 8> "$run/answers2"
# Join; the address; not the host's story (there is none); the host's
# people in place of the game's own (the server tells none: the game's own
# are turned off all the same); the port; the password; a name.
printf 'j\n127.0.0.1\nn\ny\n%s\ngametest-pw2\nGuest\n' $((port + 1)) >&8
wait_for 30 "Walker" "$run/app2.log"
check "the app saw its part is in already" grep -q "in this game already" "$run/app2.log"
check "the server took the game in" grep -q "Guest joined" "$run/server2.log"
check "the app shows who else is there" grep -q "Walker" "$run/app2.log"
# (The walker has no character of its own to be shown as: placed by --at, it
# stands for a host only by where it is.)
wait_for 20 "put beside the host" "$run/SixM/sixm.log"
check "the game's player was put beside the one who was there first" grep -q "the player is put beside the host" "$run/SixM/sixm.log"
sleep 16
said "      the walker is $(place_of "$run/player2.log"); it sees the game's player: $(grep ' is at ' "$run/player2.log" | tail -1 | tr -d '\r')"
shot 5a-put-beside-the-host
check "the game is still running after the move" test -n "$(game_pid)"
wait_for 10 "follow the host's" "$run/SixM/sixm.log"
check "the game's clock was set to the one the session tells" grep -q "this game's clock and weather follow the host's" "$run/SixM/sixm.log"
sleep 10
shot 5-joined-at-three-at-night
indicator 5-joined-at-three-at-night
check "the game is still running with its clock set" test -n "$(game_pid)"
printf '\n' >&8
exec 8>&-
wait "$app"
check "the app left when told" grep -q "left the session" "$run/app2.log"
sleep 3
check "the game is still running at the end" test -n "$(game_pid)"
check "the part in the game logged no error" bash -c "! grep -qi ' ERROR \|panic' '$run/SixM/sixm.log'"
check "the game recorded no crash" test "$(stat -c %s "$crashes" 2> /dev/null || echo 0)" = "$crashes_before"
shot 6-at-the-end
cp -f "$work/game.log" "$run/game-first.log" 2> /dev/null
cp -f "$run/SixM/sixm.log" "$run/sixm-first.log" 2> /dev/null

# An older save of this PC's own, to stand for a host's story.
older=$(ls -1t "$(dirname "$backup")"/victory-saves-7952987A-*.tar.gz 2> /dev/null | grep -vxF "$backup" | tail -1)
if [ "${STORY:-1}" != 0 ] && [ "${KEEP:-0}" != 1 ] && [ -n "$older" ] && [ -x "$story" ]; then
  said "3. the story (an older save of this PC's stands for a host's: $(basename "$older"))"
  end_game || { said "FAIL  the game did not end"; failed=1; }
  provider=$("$story" where "$data")
  mkdir -p "$run/host-data/7952987A" && tar xzf "$older" -C "$run/host-data/7952987A"
  host_provider=$("$story" where "$run/host-data")
  cp -a "$provider" "$run/own-before"
  "$story" ready "$provider" "$host_provider" Older > "$run/story.log" 2>&1
  "$story" place "$provider" >> "$run/story.log" 2>&1
  "$story" status "$provider" >> "$run/story.log" 2>&1
  sed 's/^/      /' "$run/story.log"
  check "the older save was put in place as a host's story" grep -q "in place: Older's story" "$run/story.log"
  if start_game story; then
    mkfifo "$run/answers3"
    "$run/SixM/SixM.sh" < "$run/answers3" > "$run/app3.log" 2>&1 &
    app=$!
    pids+=($app)
    exec 7> "$run/answers3"
    printf 'h\nn\nn\nn\n%s\ngametest-pw\nHostess\n' $((port + 2)) >&7
    wait_for 40 "^attached: \|not attached\|could not" "$run/app3.log"
    check "the app says whose story is in place" grep -q "You are in Older's story" "$run/app3.log"
    "$player" "127.0.0.1:$((port + 2))" --key gametest-pw --name Tester > "$run/player3.log" 2>&1 &
    tester=$!
    pids+=($tester)
    wait_for "${WORLD_WAIT:-120}" "sending .* at \[" "$run/player3.log"
    sleep 6
    story_place=$(place_of "$run/player3.log")
    said "      before, the player was $first_place"
    said "      in the story put in place, the player is $story_place"
    check "the game's Continue took the story put in place (the player is elsewhere)" test -n "$story_place" -a "$story_place" != "$first_place"
    grep "the host's world" "$run/player3.log" | tail -1 | tr -d '\r' | sed 's/^/      /'
    shot 7-in-the-story-put-in-place
    printf '\n' >&7
    exec 7>&-
    wait "$app"
    kill "$tester" 2> /dev/null
    cp -f "$work/game.log" "$run/game-story.log" 2> /dev/null
  else
    said "FAIL  the game did not start with the story in place"; failed=1
  fi
  # The game closes: the launcher's watcher puts the own saves back by
  # itself (a game was run in the story), with nothing asked.
  rm -f "$run/SixM/sixm-after-result.txt"
  end_game || { said "FAIL  the game did not end"; failed=1; }
  for _ in $(seq 40); do [ -f "$run/SixM/sixm-after-result.txt" ] && break; sleep 0.5; done
  sed 's/^/      /' "$run/SixM/sixm-after-result.txt" 2> /dev/null
  check "the own saves came back by themselves when the game closed" grep -q "Your own saves are back" "$run/SixM/sixm-after-result.txt"
  if [ -n "$("$story" status "$provider" | grep "in place: .*'s story")" ]; then
    said "      (put back by hand, since it was not done by itself)"
    "$story" back "$provider"
  fi
  check "every file of them as before the story" diff -r "$provider" "$run/own-before"
fi

if [ "${KEEP:-0}" = 1 ]; then
  said "the game is left running (KEEP=1): end it with $dev/offscreen.sh stop; the saves' backup is $backup"
else
  said "ending the game"
  end_game
  # The saves as they were before this run, unless another game has been
  # started meanwhile (then they are that game's to write).
  if [ -n "$(game_pid)" ] || systemctl --user list-units --state=active --no-legend 'um-*.scope' | grep -q .; then
    said "a game is running: the saves are NOT put back (backup: $backup)"
  else
    title=$data/7952987A
    aside=$(dirname "$backup")/after-gametest-$(date +%Y%m%d-%H%M%S)
    mkdir -p "$aside/storage"
    # What this run made beside the saves (the story's own folder) goes
    # aside too, unless it was there before.
    if [ "$ours_before" = no ] && [ -e "$title/6m" ]; then mv "$title/6m" "$aside/6m"; fi
    mv "$title/saves" "$aside/saves" && { [ ! -e "$title/storage/settings" ] || mv "$title/storage/settings" "$aside/storage/settings"; } \
      && tar xzf "$backup" -C "$title" && said "the saves are back as they were before the run (what the run left: $aside)" \
      || { said "FAIL  the saves could not be put back: backup $backup, what the run left $aside"; failed=1; }
  fi
fi
echo
if [ "$failed" = 0 ]; then said "PASSED"; else said "FAILED: see $run"; fi
exit "$failed"
