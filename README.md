# The Beginning of 6M

Story mode shared between friends. Each player runs
their own game on their own PC, and the layer shows the others in it,
walking and driving. The game itself is given no network (the layer keeps it
offline, as it always has); what travels between players is the layer's own,
sealed with the session's password, to a session one of the players hosts.

This repository is [VIctory xmem](https://github.com/lobomfz/VIctory-xmem)
(itself [VIctory](https://github.com/Marvisak/VIctory) for Linux with an AMD
card) with The Beginning of 6M built in. It contains source code only: nothing of the game.
Every player needs their own lawfully obtained copy, the same build.

## Install

### The app

For every PC running the game on a VIctory layer, not only the layer in
this repository: start your game, load into the world, then open the app.
It finds the running game, attaches to it, and asks whether to host or to
join (the host's address, the port, a name, the session's password). Every
player runs it, the host too; each game then shows the others, and what
each player does goes both ways through the host.

While it is there, a small sign at the top left corner of the game's
window says so and where the session stands ("6M · hosting · 2 players"):
a green dot in a session, amber on the way in, red when something is
wrong, grey with no session, and for a few seconds who joined or left. It
takes no clicks and no keys. (It lies over the game's window: a game in
exclusive full screen on Windows hides it.)

**The host's story.** A host can share their story with those who join:
the app sends a copy of the host's newest save (the story's progress, the
money, the weapons, the character). A player who joins and asks for it
gets it put in place of their own saves once they close their game, and
their next Continue is in the host's story, with the host's things. Their
own saves are copied to a backup and set aside whole, never deleted, and
come back by themselves, every file as it was, when they close the game
after playing in the host's story: nothing to do, nothing to fix by hand.
Each player keeps their own settings. (The saves change only while the
game is closed, so that a running game never saves one story over the
other.)

**Together in the world.** A player who joins is put about 5 m beside the
host at the start of the session. Each of the others has a blip on the
game's map and radar. Players can fight: what you do to another player's
character (shoot, hit, run over) hurts that player in their own game and
can kill them. All three are new and not yet tried in a real game; each
has a switch (see the how-to).

**The host's people for everyone** (a switch, off until set: new and
heavy). The host's game tells the people near the host, and a joined game
shows those in place of its own people and traffic. The first part of one
world of people; not yet tried in a real game.

**The host's clock and weather.** While playing, everyone's game is kept at
the host's time of day and weather: the host's game tells them once a
second, a joined game is set to them (and has its own weather back when it
leaves). The rest of keeping the worlds alike while playing (people and
traffic, missions and cutscenes) is not there yet: see "Where it stands".

**New.** The app has attached to a real game and shown another player in
it; the story handover and the shared clock and weather have not yet been
tried in a real game. The app
changes the running game's code to attach, so save first: a crash is
possible.

**Linux**, one line: the app (in `~/6M/6M`), the test player and the
session server, with "The Beginning of 6M" and "The Beginning of 6M: test
player" icons in the applications menu and on the desktop:

```sh
curl -fsSL https://raw.githubusercontent.com/TrademarkPoIicy/The-Beginning-of-6M/main/tools/online/get.sh | bash
```

**Windows**, one line (PowerShell): the app and the test player (in
`%LOCALAPPDATA%\6M`), with "The Beginning of 6M" and "6M test player" icons
on the desktop:

```powershell
irm https://raw.githubusercontent.com/TrademarkPoIicy/The-Beginning-of-6M/main/tools/online/get.ps1 | iex
```

### Built into the layer

The layer in this repository (Linux, AMD card) also has it built in, with
Online rows in the game's F1 menu. Give the install line your set-up
VIctory xmem checkout; it then also builds the game program and makes a
"The Beginning of 6M (xmem build)" desktop icon:

```sh
curl -fsSL https://raw.githubusercontent.com/TrademarkPoIicy/The-Beginning-of-6M/main/tools/online/get.sh | XMEM_GAME=/path/to/xmem bash
```

### The test player

A second player steered with W A S D, needing no game: it asks for the
host's address, port and password, and a character then moves in the
host's game. It is how to check that a host can be reached before anything
else. Both install lines above get it, with its own icon.

### Uninstall

**Linux**, one line: removes what the install above put in `~/6M` and its
icons, and nothing else (not the xmem checkout, the game or saves):

```sh
curl -fsSL https://raw.githubusercontent.com/TrademarkPoIicy/The-Beginning-of-6M/main/tools/online/remove.sh | bash
```

**Windows**, one line (PowerShell): removes `%LOCALAPPDATA%\6M` and the two
icons on the desktop.

```powershell
irm https://raw.githubusercontent.com/TrademarkPoIicy/The-Beginning-of-6M/main/tools/online/remove.ps1 | iex
```

Either way, if another player's story is in place of your saves, your own
are put back first (close the game for that). Nothing else was put on the
PC: no service, no registry entries, no start-up item. The app keeps what
it needs in its own folder (its log, the last answers without the
password), and what it put into the game is gone when the game closes.

## Where it stands

Early.

**The layer's built-in version**, seen working: hosting from the game's F1
menu, joining over a home network, over Tailscale and from the internet
(the host's router is asked to open the port), the others' characters
appearing and following on foot, the test player.

**The app**, in a real game (Linux, this layer): it has attached (every
command found), hosted, and shown a player who joined. On stand-ins for a
running game (programs whose threads call the two commands the app rides
on without pause, at the title's own places; `tools/online/dev/standin.sh`)
it is tried from end to end at every change: found by its code, its part
put in while those threads run (over a billion calls, none answered
wrong), hosting with a test player joining, joining a server, the
indicator over the stand-in's window, and the story handed from one
stand-in to another. **The story handover has been tried on stand-ins
only, the shared clock and weather between test programs only, and nothing
of the app has been run on Windows.** Its source:
`apps/sixm` (the app and the part it puts into the game),
`crates/victory-online-game` (the game side, shared with the built-in
version), `tools/online/6M.sh` (runs it inside the game's Wine on Linux).

**Not yet, either way:** each game is still its own world with the others
moving through it. Bringing the worlds together is being built in steps:
the host's story to those who join (there, with the app); the host's clock
and weather (there); one set of people (a first part is there, behind a
switch); players on the map and fighting between players (there); then
missions and cutscenes for two, and the people of the world reacting and
being hurt for all.
Vehicles in play have not been seen yet either.

How to host, join, test and tune: [tools/online/README.md](tools/online/README.md).
The code: `crates/victory-online` (the session: what is sent, the server, the
client, the router) and `crates/victory-online-game` (the game side).

GPL-3.0-or-later, as the layer it is built into. What follows is that
layer's own README.

---

# VIctory xmem

[VIctory](https://github.com/Marvisak/VIctory) on Linux with an AMD card.
A patched RADV maps the title's memory straight into the GPU, the way the
console shares it, so nothing is copied back and forth every frame.

This repository contains source code only. Use only a lawfully obtained copy of
the game; the project does not help obtain it and does not support unlawfully
obtained copies.

**Status:** VIctory xmem is maintained. A rewrite is being developed in a
separate private repository.

## Quick start

```sh
./setup.sh
./run.sh shaders
./run.sh play
```

- The first run asks for your game folder and writes `run.conf`. You can instead
  set `GAME=/path/to/your/dump` in it.
- The first `play` opens the game once to learn its pipelines: it presses
  Enter by itself, closes, prepares them all and opens again. Leave it alone
  until then: several minutes and roughly 8 GiB of cache (empirical). If
  interrupted, run `play` again to resume.
- With `VICTORY_WARM=0`, the game opens at once and builds pipelines at first
  use: missing geometry and stutter at first, improving as the cache fills.

## Requirements

Linux and an AMD GPU. `setup.sh` names missing tools and Mesas dependencies.
The full tool and `pkg-config` lists are in [docs/BUILD.md](docs/BUILD.md).

`wine` is required when Proton is not used. Proton is auto-detected unless
`USE_SYSTEM_WINE=1`; `PROTON=` overrides the detection.

## Build and update

`setup.sh` fetches and builds Mesa, vkd3d-proton, a patched Wine server (unless
Proton is used), the Windows SDK and VIctory itself. `./setup.sh fsr4` is the
optional FSR 4 step. `build.sh` builds the Windows target; `update.sh` merges
the latest `origin/main` and rebuilds. Before merging, it backs up the title's
saves and settings to `saves-backup/` in this checkout, keeping the newest 10
per data directory.

See [docs/BUILD.md](docs/BUILD.md) for versions, required packages and the
single-step rebuild commands.

## Running

| Command | Effect |
|---|---|
| `./run.sh shaders` | Translates every shader in `shaders.rpf` into the shader cache |
| `./run.sh warm` | Prepares pipelines |
| `./run.sh play` | Runs the game, preparing pipelines first unless `VICTORY_WARM=0` |

The launcher warns when GPU-accessible memory (GTT) is below 10240 MiB.
`KEEP_FREE` leaves 8192 MiB of RAM to the system by default, or 2048 MiB on
hosts with 18 GiB or less. Below 12288 MiB available for the game, it may swap
and stutter. A `systemd-inhibit sleep:idle` lock is held while the game runs.

### 16 GB of RAM

The title allocates a fixed amount of memory at start: about 12 GB on Series X
and 7.8 GB on Series S, the same on every preset. Here it is pinned RAM unless
it is paged to the card, so presets lower detail and card memory but not this.
It fits in 16 GB, but tightly:

- Raise the GPU's memory limit: `amdgpu.gttsize=11264 ttm.pages_limit=3145728`
  on the kernel command line (the launcher warns below 10240 MiB).
- Close what you can. Browsers and launchers come out of the same RAM.
- **Series S is the more stable choice**: it fits with room to spare. It uses
  the title's own upscaler and 1920x1080 output by default. Larger outputs stop
  it while it starts, and render scales above 2/3 once gameplay starts.
- **Series X needs `VICTORY_TILE_HEAP_MB=3977`.** Its streaming heap is
  6236 MiB against Series S's 3977 MiB, and the title fills it once the world
  loads. With Series S's size Series X fits, but it is still tighter and slower
  than Series S, and it may stream more than the smaller heap holds. It is the
  only profile with FSR 4 output and frame generation.
- Frame generation and ray tracing add to memory use: turn them off first when
  it is too tight.

## Configuration

Put settings in `run.conf`, or after the mode:

```sh
./run.sh play VICTORY_PRESET=medium
```

> **`VICTORY_*` variables set before `./run.sh` are cleared.** Put them after the
> mode instead.

Precedence, from lowest to highest:

1. Preset files
2. `run.conf`
3. `NAME=value` arguments after the mode

`F1` opens the in-game menu. It is on by default; `VICTORY_MENU=0` disables it.
In it, `F10` saves and restarts the game.
The menu edits `run.conf` directly, keeps comments and unknown lines, and saves
at once. Changes apply at the next start, except `VICTORY_PANEL`, which applies
immediately. Choosing a preset writes its name and clears explicit overrides
for the settings it owns; preset values are not copied into the file. An
existing `local/menu.conf` is migrated once, with a backup at
`local/run.conf.before-menu`.

> Settings without an explicit choices list only cycle `0|1` in the menu,
> including numeric ones. Edit `run.conf` for other values.

### Common settings

| Setting | Default | Effect |
|---|---|---|
| `CONSOLE` | `series-x` | `series-x` or `series-s` |
| `VICTORY_PRESET` | unset | `potato`, `low`, `medium`, `high`, `ultra` |
| `VICTORY_OUTPUT` | `2560x1440` | Output size; with FSR 4, 3840x2160 unless set; Series S: 1920x1080 unless set, and no larger ([#66](https://github.com/lobomfz/VIctory-xmem/issues/66)) |
| `VICTORY_FULLSCREEN` | unset | `1`: borderless fullscreen |
| `VICTORY_FRAME_INTERVAL_MS` | unset | 16.667 is 60 fps, 33.333 is 30 fps, 0 is no wait |
| `VICTORY_FSR_4K` | unset | FSR 4 (or FSR 3.1 fallback on RDNA 2/3) to the output size; requires `CONSOLE=series-x` and `./setup.sh fsr4` |
| `VICTORY_FIDELITYFX_FRAMEGEN` | unset | AMD frame generation over FSR 4 (or FSR 3.1 fallback on RDNA 2/3); `4`: experimental ML frame generation (FSR FG 4.x from the driver, direct path only; RDNA 4, run `./setup.sh win11` once for a Windows 11 prefix, and an amdxc64.dll shim with MLFG support from GE-Proton 11, Proton-EM 10.0-33+ or proton-cachyos (`./setup.sh fsr4` picks it); without it, falls back to the built-in 3.x generator on the direct path, never the proxy) |
| `VICTORY_BVH_BUILDER` | `1` | `0`: no ray tracing |
| `VICTORY_CARD_PULL` | unset | `0`: CPU reads GPU memory; `1`: GPU copies; unset auto |
| `VICTORY_PANEL` | `full` | `full`, `compact`, `fps`, `off`; `F3` hides, `Shift+F3` steps |
| `VICTORY_LOG` | `info` | `info`, `warn`, `error`, `off` |
| `VICTORY_KBM_PC` | unset | `1`: PC-style keyboard and mouse |
| `VICTORY_DUALSENSE` | unset | `1`: DualSense light bar, triggers and haptics |
| `VICTORY_DUALSHOCK` | unset | `1`: DualShock 4 light bar only |
| `VICTORY_WARM` | unset | `0`: no pipeline preparation |
| `KEEP_FREE` | `8192` | MiB of RAM left to the system; 2048 on hosts with 18 GiB or less |

The full reference, including ranges, defaults and diagnostics-only switches, is
in [docs/SETTINGS.md](docs/SETTINGS.md). `run.conf.default` is the source for
the menu: its sections, names and descriptions.

## Presets

Preset files are in `presets/`. Select one with `VICTORY_PRESET` or in the `F1`
menu. Individual settings override it. Presets do not set the output resolution.

| Preset | Intended hardware | Ray tracing | FSR 4 |
|---|---|---|---|
| `potato` | 8 GB cards, slow CPUs | off | performance |
| `low` | 8-12 GB cards | off | performance |
| `medium` | 12-16 GB cards | off | balanced |
| `high` | 16 GB cards | off | quality |
| `ultra` | 16 GB+ cards | on | quality |

Every preset sets `VICTORY_FSR_4K`, which requires `CONSOLE=series-x` and
`./setup.sh fsr4`. Exact values are in the preset files.

Measured on a 16 GB AMD GPU, 8-core AMD CPU, 32 GB RAM at 1080p, runs of 3-5
minutes (empirical):

| Preset | Avg FPS | Median | Min 5 s |
|---|---:|---:|---:|
| potato | 45.0 | 45.0 | 15.7 |
| low | 39.5 | 40.9 | 23.2 |
| medium | 35.8 | 36.1 | 14.9 |
| high | 34.8 | 34.8 | 21.2 |
| ultra | 28.5 | 27.4 | 15.8 |

The route and sample count varied. "Min 5 s" is the worst 5-second window, not a
per-frame 1% low.

## Controls

A controller works, as does the keyboard while the window has focus.

| Keys | Controller |
|---|---|
| W/A/S/D, I/J/K/L | Left stick, right stick |
| Arrows | D-pad |
| Enter, Backspace, X, Y | A, B, X, Y |
| Q/E, Z/C | Shoulders, triggers |
| F/H | Stick clicks |
| Esc, Tab | Menu, View |

`VICTORY_KBM_PC=1` adds a PC-style keyboard and mouse layout. The full layout,
mouse-lock keys, DualSense/DualShock details and controller settings are in
[docs/CONTROLS.md](docs/CONTROLS.md).

## Benchmark

```sh
./run.sh play VICTORY_BENCH=rt
./run.sh play VICTORY_BENCH=nort
```

`rt` runs with ray tracing on, `nort` with it off. `VICTORY_BENCH_MINUTES` sets
the length: 1 to 240, default 5. The run uses Series X, FSR 4 Quality to
3840x2160, no frame generation, intro skipped and the full panel.
The `F1` menu's benchmark rows start the same run.

Enter (and the first controller's A) is pressed once a second from 5 to 65
seconds. The game closes after the requested time. For runs of 2 minutes or
more, stats leave out the first 60 seconds.

`screenshot.png`, `bench_stats.txt` and `bench_results.txt` are saved under
`local/benchmark/<date>-rt|nort/`. Reported figures are average, slowest and
quickest whole second, 1% low, peak video memory and working set; no frame-time
log is made. The game restarts with your settings; a crash also writes results
and restarts. Uploading to the [PortWatch](https://portwatch-vi.xyz/lab/#report)
form is manual.

## Diagnostics and development

Build the diagnostics profile with `PROFILE=diag ./build.sh`. Page sampling, RT
timestamps, capture/replay, shader optimization switches and the Xbox frame
comparison are documented in
[docs/DIAGNOSTICS.md](docs/DIAGNOSTICS.md).

`tools/session-fps.sh [log] [min-draws]` summarizes in-world `stats: frame`
samples.

## Troubleshooting: Wine crashes and freezes

A crash in `ntdll.dll` (`RtlWakeAddressSingle`, a read near null) or a random
freeze, minutes or hours in, points to a known Wine wait-on-address race. It is
fixed by Wine commit `81e52628b` (2026-10-14). `tools/wake-race.sh` tests
whether your Wine or Proton has the fix.

## Patches

Changes to Mesa, vkd3d-proton and Wine are in `patches/`. Edit under
`deps/<name>`, rebuild with `./setup.sh <name>`, and save with
`tools/patch.sh <name>`.

## Repacks and third-party distributions

This project does not collaborate with, endorse or support repacks that include
proprietary code, assets, keys or cracks. Such a package is not this project,
and problems it causes are out of scope. Do not ask for, link to or distribute
them.

If you share a build, share this repository's source only and let each user
supply their own copy. Do not put proprietary files in a release archive.

## Credits

[VIctory](https://github.com/Marvisak/VIctory) by Marvisak and contributors,
through [avatarmanz](https://github.com/avatarmanz/VIctory-7900XTX),
[fxceless](https://github.com/fxceless/victory-fork),
[DexNom](https://github.com/DexNom/VIctory),
[Belobug](https://github.com/Belobug/VIctory-Belobug-AMD),
[FQY55kai](https://github.com/FQY55kai/ZJOU-VICTORY),
[myokex](https://github.com/myokex/victory-amd),
[triippywhale](https://github.com/triippywhale/VIctory-7900XTX),
[trustno1-coder](https://github.com/trustno1-coder/VIctory-NVIDIA),
[PastiiJay](https://github.com/PastiiJay/klbf-lab), Geckomacabre,
cxy0072019-sketch and [gassy](https://codeberg.org/erry/coasting/src/branch/sex).

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
