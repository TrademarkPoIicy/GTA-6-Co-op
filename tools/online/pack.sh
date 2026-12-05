#!/usr/bin/env bash
# Packs an installed xmem online folder into one file to give another player:
# the program, the launcher, the menu's settings list, the session server, the
# test player, the README, and the changes to xmem's source it was built from
# (source/, as the license asks). No game files; nothing of this PC's own
# (the GAME path, the desktop entry).
#
# Usage: tools/online/pack.sh [installed folder] [output file]
set -euo pipefail
tree=$(cd "$(dirname "$(readlink -f "$0")")/../.." && pwd)
game=$(dirname "$(readlink -f "$tree/deps")")
dest=${1:-$(dirname "$game")/xmem-online}
out=${2:-$(dirname "$dest")/xmem-online-for-friends.tar.gz}
[ -f "$dest/game/victory.exe" ] || { echo "nothing installed in $dest: run tools/online/install.sh"; exit 1; }
work=$(mktemp -d "${XDG_CACHE_HOME:-$HOME/.cache}/xmem-online-pack.XXXXXX")
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/xmem-online/source"
( cd "$dest" && cp -a game presets start.sh server.sh test-player.sh keys.sh xmem-online-server xmem-online-test-player \
    xmem-online-server-windows.exe xmem-online-test-player-windows.exe \
    run.conf.default README.md icon.svg BUILD BUILT-ON "$work/xmem-online/" )
[ -f "$dest/icon.png" ] && cp -a "$dest/icon.png" "$work/xmem-online/"
# The source changes: what differs from the xmem version named in BUILT-ON.
( cd "$tree"
  git diff -- . ':!crates/victory-hle' > "$work/xmem-online/source/online-tracked.patch"
  git diff -- crates/victory-hle > "$work/xmem-online/source/window.patch"
  git ls-files --others --exclude-standard -z | tar --null -T - -cf "$work/xmem-online/source/new-files.tar"
  git log -1 --format=%H > "$work/xmem-online/source/based-on" )
tar -czf "$out" -C "$work" xmem-online
echo "packed: $out ($(du -h "$out" | cut -f1))"
