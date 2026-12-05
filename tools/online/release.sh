#!/usr/bin/env bash
# Builds the files of a release into a folder: the app (6M-windows.zip,
# 6M-linux.tar.gz), and the test player and the session server, for Linux
# and for Windows. Built without debug info and
# with the builder's own folders renamed in them, so that nothing of the
# machine they were built on (user name, paths) is in the files.
#
# Usage: tools/online/release.sh <output folder>
# Needs this tree's deps/msvc (the Windows SDK of a VIctory xmem checkout:
# its deps folder, or a link to it).
set -euo pipefail
tree=$(cd "$(dirname "$(readlink -f "$0")")/../.." && pwd)
out=${1:?usage: release.sh <output folder>}
mkdir -p "$out"
sdk=$(readlink -f "$tree/deps/msvc")
[ -d "$sdk/VC" ] || { echo "no Windows SDK at $tree/deps/msvc"; exit 1; }
# cargo splits flags on spaces: a space-free name for the SDK.
link="${XDG_CACHE_HOME:-$HOME/.cache}/victory-msvc-$(printf %s "$sdk" | sha1sum | cut -c1-8)"
ln -sfn "$sdk" "$link"
# The folders to rename may hold spaces, which cargo's plain flags are split
# on: the flags are handed over one by one (separated by the unit separator).
sep=$'\x1f'
remap="--remap-path-prefix=$HOME/.cargo=/cargo${sep}--remap-path-prefix=$HOME/.rustup=/rustup${sep}--remap-path-prefix=$tree=/src${sep}--remap-path-prefix=$HOME=/home/user"
cd "$tree"
export CARGO_PROFILE_RELEASE_DEBUG=false
CARGO_PROFILE_RELEASE_STRIP=true CARGO_ENCODED_RUSTFLAGS="$remap" CARGO_TARGET_DIR="$tree/target/release-host" \
  cargo build --release --locked -p victory-online --bins --examples
export CC_x86_64_pc_windows_msvc=clang-cl CXX_x86_64_pc_windows_msvc=clang-cl AR_x86_64_pc_windows_msvc=llvm-lib
export CFLAGS_x86_64_pc_windows_msvc="--target=x86_64-pc-windows-msvc -Wno-unused-command-line-argument -fuse-ld=lld-link -winsysroot $link"
export CXXFLAGS_x86_64_pc_windows_msvc="$CFLAGS_x86_64_pc_windows_msvc"
# The C runtime is built into the Windows files (crt-static): a PC without
# Microsoft's Visual C++ runtime installed runs them all the same.
CARGO_BUILD_TARGET=x86_64-pc-windows-msvc CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER=lld-link \
  CARGO_ENCODED_RUSTFLAGS="-Clink-arg=/winsysroot:$link${sep}-Ctarget-feature=+crt-static${sep}$remap" CARGO_TARGET_DIR="$tree/target/release-win" \
  cargo build --release --locked -p victory-online -p sixm --bins --examples --lib
cp -f target/release-host/release/xmem-online-server "$out/6M-server-linux"
cp -f target/release-host/release/examples/shadow "$out/6M-test-player-linux"
cp -f target/release-win/x86_64-pc-windows-msvc/release/xmem-online-server.exe "$out/6M-server-windows.exe"
cp -f target/release-win/x86_64-pc-windows-msvc/release/examples/shadow.exe "$out/6M-test-player-windows.exe"
# The app: the program and the part it puts into the game, for Windows as
# they are (a zip), and for Linux with the script that runs them in the
# game's Wine (a tar).
app=$(mktemp -d "${XDG_CACHE_HOME:-$HOME/.cache}/6m-app.XXXXXX")
mkdir -p "$app/6M"
cp -f target/release-win/x86_64-pc-windows-msvc/release/sixm.exe "$app/6M/6M.exe"
cp -f target/release-win/x86_64-pc-windows-msvc/release/sixm_hook.dll "$app/6M/sixm_hook.dll"
# The saves' moves by hand (whose story is in place; the own saves back),
# for when no game runs.
cp -f target/release-win/x86_64-pc-windows-msvc/release/examples/story.exe "$app/6M/6M-saves.exe"
rm -f "$out/6M-windows.zip" "$out/6M-linux.tar.gz"
# Archives keep who owned the files: not the builder's name or numbers.
( cd "$app" && zip -q -X -r "$out/6M-windows.zip" 6M )
cp -f tools/online/6M.sh "$app/6M/6M.sh"
rm -f "$app/6M/6M-saves.exe"
cp -f target/release-host/release/examples/story "$app/6M/6M-saves"
tar --owner=0 --group=0 --numeric-owner -czf "$out/6M-linux.tar.gz" -C "$app" 6M
( cd "$out" && sha256sum 6M-windows.zip 6M-linux.tar.gz 6M-server-linux 6M-test-player-linux 6M-server-windows.exe 6M-test-player-windows.exe > SHA256SUMS.txt )
# Nothing of this machine in them.
# Looked for in the files themselves (the archives' contents too), as plain
# text and as the wide text Windows programs keep, and in the archives'
# lists of files.
user=$(id -un)
for file in "$out"/6M-* "$app"/6M/*; do
  if { strings -a "$file"; strings -a -el "$file"; } | grep -qiF -e "$user" -e "$tree"; then echo "WARNING: $file names this machine's user or folders"; fi
done
if { tar -tzvf "$out/6M-linux.tar.gz"; unzip -Z "$out/6M-windows.zip"; } | grep -qiF -e "$user"; then echo "WARNING: an archive's list of files names this machine's user"; fi
rm -rf "$app"
ls -la "$out"
