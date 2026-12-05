#!/usr/bin/env bash
# The xmem online session server on its own: for a machine that does not run
# the game. The players then all choose "join" and this machine's address.
#
# Usage: server.sh [--port N] [--key PASSWORD] [--players N] [--internet]
#        XMEM_ONLINE_KEY=PASSWORD server.sh       (keeps it out of the process list)
#        server.sh --check    opens the port on the router, tries to join through the
#                             router's outside address, says how it went, closes it again
#   --internet asks the home router (UPnP) to let friends outside in while it runs.
here=$(cd "$(dirname "$(readlink -f "$0")")" && pwd)
exec "$here/xmem-online-server" "$@"
