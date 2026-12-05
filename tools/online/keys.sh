#!/usr/bin/env bash
# xmem online test player: a second player in a host's game, steered from
# this keyboard. Opens the program, which asks for the host's address, the
# port, the session password and a name, and then takes W A S D (held) to
# walk, Shift with them to run, Space to stop and Q to end.
#
# Nothing is shown here but text: the player moves in the host's game. The
# host needs xmem online hosting with "Test players" on (F1, Online rows).
here=$(cd "$(dirname "$(readlink -f "$0")")" && pwd)
exec "$here/xmem-online-test-player"
