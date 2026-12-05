# GTA 6 Co-op (xmem online)

Story mode shared between friends, on the VIctory xmem layer. "xmem online"
is the name the part inside the layer goes by.

Story mode with friends, privately: each player runs their own game on their
own PC, and xmem shows the others in it, walking and driving. The game itself
is given no network by this (xmem keeps it offline, as always); what travels
between the players is xmem's own, sealed with the session's password, to a
session server that one of the players runs.

This is its own build with its own icon. The plain xmem icon starts the game
without any of it.

## Play

1. Start **xmem online** (the desktop icon, or `start.sh`) and load into the
   game.
2. Press `F1`. The first rows are **Online**:

   | Row | What to set |
   |---|---|
   | Session | `host` on one PC, `join` on the others |
   | Host address | on the joining PCs: the host's address |
   | Port | any free UDP port from 1024 to 65535, typed; the same number everywhere (47600 unless you change it) |
   | Open to the internet | the host: 1 to let friends outside the home network in (see below) |
   | Host's people for everyone | not set (as it comes): each game has its own people; 1: the host's are shown to all (new, heavy; everyone must set it) |
   | Players on the map | 1 (as it comes): each of the others has a blip on your map; 0: none |
   | Fighting between players | 1 (as it comes): players can hurt and kill each other; 0: not in your game, and not you |
   | Start beside the host | 1 (as it comes): joining, you are put about 5 m beside the host once; 0: you stay where you are |
   | Host's clock and weather | 1 (as it comes): everyone's game is kept at the host's time of day and weather; 0: each keeps its own |
   | Indicator | 1 (as it comes): a small tag under the clock of the game's map while a session is asked for; 0: none |
   | Player name | what the others see |
   | Session password | the same word for everyone; only those who have it get in |

   Text rows are typed: letters, digits, `-`, `_` and `.`; Backspace takes the
   last character off, Del clears the row.
3. That is all: the rows take effect at once (a typed row when you move off
   it), with no restart and no `F10`. The line "Now: ..." under the rows says
   where the session stands ("Now: hosting, in session, 2 players"). `F1`
   closes the menu.

The rows are kept in `run.conf`, so the next start joins the same session by
itself. `Session` set back to "not set" (Left/Right, or Del) ends it.

### Who can reach the host

The line under the Online rows tells the host what to give out ("Friends join
192.168.1.20 at home; from outside: 203.0.113.7").

- **Same home network:** the joining PCs use the host's home address, the
  first one on that line.
- **Over the internet:** the host sets **Open to the internet** to 1. While
  hosting, the router is then asked (UPnP) to pass the session's UDP port in
  to the host's PC, and to stop when the host stops; the line shows the
  address the friends outside use. Set a session password with it: the port
  is open to anyone who finds it, and the password is what keeps them out.
- If the line says the router did not open the port (UPnP is off in the
  router, or it has none), forward the UDP port to the host's PC in the
  router's own settings and give out the router's outside address.
- If it says the router's own address is not a public one, there is another
  router or the internet provider in front, and nothing on the home network
  can let friends in. Then either everyone joins one private network
  (Tailscale, ZeroTier, WireGuard) and uses the host's address in it, or the
  session server runs on a machine everyone can reach (below).
- The host's firewall must let the UDP port in:

  ```sh
  sudo firewall-cmd --add-port=47600/udp
  ```

If the game ends without the session being stopped, the router keeps the
port open until the time it gave runs out (twenty minutes to two hours; a
few routers keep it until told otherwise: `Open to the internet` on and off
again closes it).

### Checking the way in from outside, alone

1. **From this PC, in ten seconds** (no game running on the port):

   ```sh
   ./server.sh --check
   ```

   It opens the port on the router, tries to join through the router's
   outside address, says `OPEN`, `NO ANSWER` or `NOT OPEN`, and closes the
   port again. `OPEN` settles it. `NO ANSWER` often only means the router
   does not hand its own outside address back in to the home network.
2. **Really from outside:** a second computer that is not on the home
   network, most simply a laptop on a phone's hotspot. Host with **Open to
   the internet** on (or run `./server.sh --internet`), and on the laptop run
   the test player against the address the host is shown:

   ```sh
   ./test-player.sh --server 203.0.113.7:47600
   ```

   (On Windows: `xmem-online-test-player-windows.exe 203.0.113.7:47600`, with
   `--key PASSWORD` if the session has one.) "Joined" means friends outside
   get in; with the game hosting, a stand-in appears.

### A server that is not a player

`server.sh` runs the session server alone (a home server, a rented one);
everyone then chooses `join`.

```sh
XMEM_ONLINE_KEY=yourpassword ./server.sh --port 47600
```

## A second player steered from the keyboard

For a PC that cannot run the game (or to try a session from somewhere
else): the test player with `--keys` joins as a player you steer. It sends
only what the keys say; it shows no picture: the player moves in the host's
game.

On the host: xmem online hosting, and **Test players** set to 1 in the
Online rows (off, test players are turned away; players with the game are
not affected). The line under the rows then says who is in and from where:
"Sam, Laptop (test, from the home network)".

On the other PC: `keys.sh` asks which way to the host (home network, the
internet, Tailscale) and starts it; the addresses, port and password are in
a file `settings` beside it:

```sh
HOME_ADDR=192.168.1.20
OUTSIDE_ADDR=203.0.113.7
PRIVATE_ADDR=100.64.0.5
PORT=47600
KEY=the-session-password
NAME=Laptop
```

Or by hand: `./xmem-online-test-player HOST-ADDRESS:47600 --key PASSWORD --keys`
(Windows: `xmem-online-test-player-windows.exe ...`).

It appears in the host's game beside the host's character, as a copy of it.
W A S D or the arrow keys walk it north, west, south and east while held;
with Shift it runs; 1 2 3 set walk, run or sprint for good; Space stops; Q
ends.

## Setting it up on another PC

Each player needs, on their own PC:

1. **Their own copy of the game**, build 1.0.2.1 (the same build for
   everyone). It is not part of this folder and is not to be passed along.
2. **Regular xmem, working**: Linux with an AMD card, the VIctory xmem
   checkout set up (`./setup.sh`) and the game starting from it. It should be
   at the version in this folder's `BUILT-ON` file
   (`git -C <checkout> log -1 --format=%h` says which it is at).
3. **This folder**, anywhere. Tell it where their xmem checkout is, once:

   ```sh
   echo "/path/to/their/xmem/checkout" > GAME
   ```

   Then `./start.sh` starts the game with xmem online in it.
4. **From the host:** the address to join, the port (47600 unless changed)
   and the session password.

The folder holds no game files: only xmem's own program (built with the
online part), its menu's settings list, the launcher and the session server.
`source/` has the changes to xmem's source that this build was made from, as
its license (GPL-3.0-or-later) asks of anyone who passes the program on.

## Trying it alone

`test-player.sh` is a second player that needs no second person or second
game: it joins the session this PC hosts and repeats what you do, 3 m to
your right and a second later, as a copy of your character.

1. Start xmem online, load into the game, `F1`, Session: `host` (the line
   under the rows then says "Now: hosting, in session, 1 player"), `F1`.
2. In a terminal:

   ```sh
   ./test-player.sh
   ```

   A stand-in named Shadow appears beside you. Walk, run, get into a vehicle
   and drive: it does the same a second later. `./test-player.sh --circle 4`
   makes it walk a circle around where you stood instead.
3. `Ctrl+C` ends it; the stand-in leaves a few seconds later.

## The app

A program of its own that does the same for a game that is already
running, on whatever VIctory layer runs it, so that a player does not need
this layer's build. **New: it has not yet attached to a real game, and
nothing of it has been run on Windows.** It changes the running game's code
to attach, so save first.

1. Start your game and load into the world.
2. Start the app: on Windows `SixM.exe`, on Linux `SixM.sh` (which runs
   `SixM.exe` inside the running game's own Wine). `sixm_hook.dll` must be
   beside it: it is the part that goes into the game.
3. It looks for the game among the running programs (by its code, not its
   name; `--into <name or process number>` names it if it is not found),
   puts its part in, and asks: host or join, the host's address, the port,
   a name, the session's password. Then it shows where the session stands.
   Enter leaves the session.

Every player runs it, the host too. Do not use it on a game started with
the built-in version: one of the two is enough, and the second is refused.

While its part is in the game, the indicator says so under the clock of
the game's map, at the left foot of the picture: a small tag with a dot
and the name. "Co-op" with a grey dot: there, no session. "Co-op · …" with an
amber dot: on the way into one. "Co-op · 2" with a green dot: in a session
of two players (a host's game and a joined one alike). "Co-op · !" with a
red dot: something is wrong; the app's window says what. For a few seconds
after someone joined or left it says that instead: "+Ann", "−Bo". It is a
small window of its own laid over the game's: it takes no clicks and no
keys, follows the game's window, and is shown only while the game is the
window in front. To have none, write `indicator=n` into
`sixm.txt` beside the app before starting it.

Without a game, `tools/online/dev/standin.sh` tries the app from end to
end on a stand-in for a running one, in a Wine prefix of its own: finding
it, attaching while its threads run through the commands that change,
hosting with a test player joining, and joining a server.

Beside the app, in its own folder: `sixm.log` (what the part in the game
found and did), `sixm-status.txt` and `sixm-session.txt` (how the app and the
part in the game talk), `sixm.txt` (the last answers, without the password),
and `sixm-tune.txt` if you make one (see "Tuning how the stand-ins move").

## Other systems

The session does not care what system a player is on: the Windows and Linux
builds of the server and the test player in this folder talk to each other
(`xmem-online-server-windows.exe`, `xmem-online-test-player-windows.exe`).

The game itself is another matter. What runs the game is the layer, and each
kind of PC has its own build of it: this one (xmem) is for Linux with an AMD
card; Windows and NVIDIA cards use other VIctory builds. For a player on one
of those to join, the online part has to be in their game too: built into
that build of the layer, or put into the running game by the app (above),
which is what the app is for. Its game-side code is the same for all of
them (it depends on the game build, 1.0.2.1, not on the system). Until the
app has been seen working there, only players on xmem can be seen in the
game.

Whatever the system, every player needs their own copy of the game, the
same build.

## The host's story

With the app, a host can hand their story to those who join.

- **The host** answers yes to "Share your story with those who join". The
  app then says "your story is shared (... KB, your newest save)": what is
  sent is a copy of the newest save on disk, packed again each time the
  game saves. Only players with the session's password can fetch it.
- **A player who joins** answers yes to "Play in the host's story". The
  story is fetched (a second or two) and kept beside their saves; nothing
  changes yet. The app then offers it: type `s` and Enter, **then close
  the game**. Once the game is closed the app puts the host's story in
  place of the player's saves, and says so. Start the game again, press
  Continue: it is the host's story, with the host's money, weapons and
  character. Start the app again and join the host.
- **Back to your own story: nothing to do.** When the game is closed after
  playing in the host's story, the player's own saves are put back by
  themselves, every file as it was, and a notice says so. (If the PC went
  down in between, it happens the next time the app is started.) To be in
  the host's story again another day, take it again with `s`.

What happens to the saves, all beside the game's saves folder, in `6m/`
(the folder keeps the name it had while the project was called 6M, so that
saves set aside by an earlier version are found where they are):
the player's own are copied to `6m/backups/<when>/` (the newest ten are
kept) and then moved, whole, to `6m/own/`; what was played of a host's
story goes to `6m/stories/<host>-<when>/` when the player leaves it.
Nothing is deleted, and the settings are left alone (each player keeps
their own). The saves are changed only while the game is closed, so a
running game never saves one story over the other; that is why joining a
story costs one restart of the game, and why the player's own saves return
at the closing of the game and not at the moment the session ends. A small
watcher does both by itself once the game has closed: on Windows a copy of
the app without a window, on Linux the launcher outside Wine (it runs
`SixM-saves after`).

If the app says the game's saves were not found, the layer keeps them
somewhere unusual: write `saves_folder=<the folder the save containers are
in>` into `sixm.txt`.

Without the app and without a game running, the `story` program does the
same moves by hand (`cargo run -p victory-online --example story`): `story
where <the layer's data folder>`, `status`, `place`, `back`.

This is the first step of bringing the worlds together. In the real game
(one PC: an older save of its own stood for a host's) the game's Continue
took the story put in place, and the player's own saves came back by
themselves when that game was closed. Between two players' PCs it has not
been tried yet. After it, each game still runs
its own world from that save on: what one player does in a mission does
not yet happen in the other's.

## The host's people for everyone

The first part of one set of people and traffic for all. With it on (the
app asks; the menu's "Host's people for everyone" row,
`VICTORY_ONLINE_CROWD=1`), on the host's side and on the side of those
who join:

- the host's game tells the session the people near the host: up to 20,
  the nearest within 70 m, five times a second, each as a player's state
  is told (where they are, how they move, what they look like, the vehicle
  they sit in);
- a joined game turns its own people and traffic off (the six density
  commands, asked at every step) and shows the host's instead, those
  within 150 m of its own player, each as another player's stand-in is
  shown.

- the host's empty vehicles (nobody at the wheel) near the host are told
  too, up to 12, and a joined game makes each and keeps it where the
  host's stands; one the joined player gets into is theirs to drive;
- the people shown can be hurt: what a joined player does to one of them
  (shoots, hits, runs over) is sent to the host's game, which takes it
  off the health of the one themselves, as done by that player's stand-in
  there, so that they know whom to run from or answer; how they then
  move, fall and die is the host's game's, told back like the rest.

What it is not yet: a joined player far from the host has an empty city
around them; people a mission makes are told like any others, but nothing
of what they are doing beyond walking, running, driving and dying. Off
until switched on, because it is new and heavy (some tens of stand-ins).
The host's side (telling the people) has been seen in the real game; the
showing in a joined game needs two full games and has not.

## The others on the map

Each of the other players has a blip on the game's map and radar, kept
where they are (on foot or in a vehicle), whether or not they are near
enough to be seen. `VICTORY_ONLINE_MAP=0` (the menu's "Players on the map"
row; `map=n` in the app's `sixm.txt`) takes them away.

How it is done, for whoever works on it: the title makes blips for the
script that asks, keeps them with that script and takes them away when it
ends, so the game side picks one script (the one whose commands it rides
on most), and makes, moves and removes blips only while riding on that
one; if that script ends, another is picked and the blips are made again.
Which blip styles this build has is found by trying a list of names
(`BLIP_STYLE_FRIENDLY` first; a style it has not makes no blip); the last
on the list, `BLIP_STYLE_DEBUG_PINK`, is one the title's own code uses.
The log (`sixm.log`) says which style was taken. In the real game the first
of the list was taken (`BLIP_STYLE_FRIENDLY`) and a blip made; how it
looks on the radar has not been looked at yet.

## Fighting between players

A player can hurt and kill another. What your own character does to
another player's stand-in in your game (shooting it, hitting it, running
it over) is sent to that player's game as damage and taken off their
health there; their game alone decides whether they die, and when they
do, their stand-in falls in yours. What else befalls a stand-in in your
game (your world's traffic, a fall) is not passed on, and is mended. A
stand-in's health is kept at its player's. When the player lives again,
the stand-in is made anew.

Not there yet: the other player's aiming and shooting are not shown (you
are hurt without seeing the shots), nor their weapon in hand.
`VICTORY_ONLINE_FIGHT=0` (the menu's "Fighting between players" row;
`fight=n` in the app's `sixm.txt`) turns it off for a player: stand-ins in
their game cannot be hurt, and nothing done in the others' games hurts
them. Not yet tried between two real games (it needs two).

## Starting beside the host

A player who joins is put about 5 m to the host's side, once, at the start
of the session: not if they are within 30 m already, and not while in a
vehicle (it waits up to a minute and a half for them to be on foot, then
leaves them be). Moved far, they are held still for a moment until the
ground there is loaded, then set on it. `VICTORY_ONLINE_BESIDE=0` (the
menu's "Start beside the host" row; `beside=n` in the app's `sixm.txt`) turns
it off. Seen in the real game (a player moved 150 m to the side of the
one who was there first, set on the ground there).

## The host's clock and weather

While a session runs, the host's game tells its clock and its weather once
a second, and every joined game is set to them: the clock when it is more
than a minute and a half of the game's time off (it runs by itself in
between), the weather whenever it differs, held there so that the joined
game's own weather does not wander. A game that leaves the session has its
weather given back. Only the game on the host's own PC is believed about
the world. `VICTORY_ONLINE_CLOCK=0` (the menu's row; `clock=n` in the app's
`sixm.txt`) turns it off for that player.

For trying it alone, a server that is not in a game can tell a world of its
own: `xmem-online-server --clock 03:00 [--weather <type>[,<next>,<mix>]]`
(weather types by their hashes in hex, as the test player prints a host's:
"the host's world: clock 14:32, weather ... to ... at 0.25").

Seen in the real game both ways: a host's game told its clock and
weather, and a joined game was set to a told clock (night at 03:00).

## The indicator

So that a player in the game can tell that it is on: a small tag right
under the clock of the game's own map (the map is at the left foot of the
picture, its clock in its right top corner), there while a session is
asked for (with the app: from the moment its part is in the game). It is
kept as short as the clock: a dot for how it goes (green in a session,
amber on the way in, red when something is wrong, grey with no session),
the name, and how many players are in the session ("Co-op · 2"; "Co-op · …"
on the way in, "Co-op · !" when something is wrong, which the app's window
or the menu then says in full). For a few seconds after someone joined or
left it says that instead ("+Ann", "−Bo", a number in place of the name
for several). The menu's **Indicator** row (`VICTORY_ONLINE_INDICATOR`)
turns it off and on without touching the session.

It is made to read as a small part of the game's own interface: under the
clock and ending where the clock ends, on the same see-through grey ground
with rounded ends, in the same plain white letters with a thin dark line
round them, a little smaller than the clock (26 high with letters of 17 on
a picture 1440 high, where the clock is 31 with letters of 21). The
clock's place, size and colours were measured on a picture of the game
(2560 by 1440) and are kept in proportion on a picture of another size.
It comes and goes with the game's clock. The pad's down button brings the
game's HUD up (its clock, its bars and the money) for some eleven seconds,
or until it is pressed again; the tag is there exactly then, and at no
other time, clear of the game's bars at the top left and of its money at
the top right. (The map itself can stay up without the clock, in a car:
the tag goes with the clock, not with the map.) Who joined or left while
it was away is said the next time it is there. Whether the HUD is up is
read from the game's own table of its interface's states; on a build of
the game where that table is not where it is known to be, the tag is there
all the time instead.

It is drawn by a window of its own over the game's, the same way on every
layer; the game does not draw it. Its picture says for every pixel how
much of the game shows through, and its letters are drawn larger and
shrunk, which is what makes its round ends and its letters smooth at every
size. It never becomes the active window and the mouse passes through it.
A game in exclusive full screen on Windows would hide it, and a game whose
picture is shown with black bars at the sides has it a little off the
clock.

## How the others are placed in time

A player's game reads where its player is (and the vehicle they sit in)
about 30 times a second, with the speed the game itself has for them, and
each reading carries the moment it was read. The others show the player a
tenth of a second in the past, between the two readings around that
moment, by the readings' own times: so a reading sent a little late, or
two sent close together, do not make the stand-in speed up and slow down.
(Before 0.9.0 a reading was timed by when it was sent, up to a twentieth
of a second off, and the speed was worked out from the way gone between
two readings: that is what made another player's driving look uneven.) A
reading told again with nothing newer (a paused game) keeps the player
where they were.

## Tuning how the stand-ins move

`local/online-tune.txt` in the xmem checkout, if it is there, changes how the
stand-ins are walked and driven while the game runs (it is read again within
a second of being saved): `name=value` lines. The names and their defaults
are in `crates/victory-loader/src/online/world.rs` (`Tune`): `lead_s`,
`lead_min_m`, `every_ms`, `retell_m`, `walk_ms`, `run_ms`, `sprint_ms`,
`catch_up`, `warp_m`, `car_warp_m`, `car_pull`. `tools/online/dev/track.py`
prints how the stand-ins really moved, from the running game.

## What the others see, and what they do not

Carried over: where each player is and where they look, their pace (still,
walk, run, sprint), their character and its outfit, the vehicle they drive
(its model, place, tilt and speed), and who rides with whom.

Not carried over: shots and harm (nobody can hurt anybody), wanted levels,
each game's own traffic and people, weather and time of day, missions, the
vehicle's paint and damage. Each game stays its own world with the others
moving through it.

Everyone needs the same game build (1.0.2.1) and their own copy of the game.

## Build

`tools/online/install.sh` in the xmem online source tree builds the game
program and the server and puts them, with this file and the launcher, into
this folder. After regular xmem is updated ("update it"), merge the same
upstream version into the `xmem-online` branch and run it again: the program
and the checkout's graphics driver go together. `BUILT-ON` names the xmem
version this build was made on.

## Diagnostics

The game's log (`local/run/last.log` in the xmem checkout) has the lines that
begin `online:`: whether the layer found this game build, who came and went,
what could not be made. `VICTORY_ONLINE_DEBUG=<port>` after the mode opens a
test port on this machine only; see `crates/victory-loader/src/online/debug.rs`.
