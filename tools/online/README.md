# The Beginning of 6M (xmem online)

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

## Other systems

The session does not care what system a player is on: the Windows and Linux
builds of the server and the test player in this folder talk to each other
(`xmem-online-server-windows.exe`, `xmem-online-test-player-windows.exe`).

The game itself is another matter. What runs the game is the layer, and each
kind of PC has its own build of it: this one (xmem) is for Linux with an AMD
card; Windows and NVIDIA cards use other VIctory builds. For a player on one
of those to join, the online part has to be built into that build of the
layer too. Its game-side code is the same for all of them (it depends on the
game build, 1.0.2.1, not on the system); the menu hookup differs per build.
Until that is done for a build, only players on xmem can be seen in the game.

Whatever the system, every player needs their own copy of the game, the
same build.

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
