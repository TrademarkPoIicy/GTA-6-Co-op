#!/usr/bin/env python3
"""Finds where a running game keeps a state that can be switched from outside
(the map shown or hidden, say): its memory is read while the state is one way,
then the other, then back, and what changed with it every time is listed.
Only reads (through /proc/<pid>/mem); the game is not stopped or changed.
For a game this tree's test scripts started, never the player's own.

  memdiff.py first <pid> <work folder>     the memory as it is now (state A)
  memdiff.py second <pid> <work folder>    now in state B: what differs is kept
  memdiff.py is <pid> <work folder> a|b    the state is A (or B) again: what does
                                           not follow is dropped; repeat at will
  memdiff.py list <pid> <work folder>      what is left, with what it holds now
  memdiff.py watch <pid> <address hex>...  those addresses' bytes, twice a second

Addresses inside the title's image are also given as image offsets.
"""
import os
import sys
import time

import numpy as np

CHUNK = 64 << 20


def regions(pid):
    """The game's memory that can be written: (start, end, name)."""
    out = []
    with open(f"/proc/{pid}/maps") as maps:
        for line in maps:
            parts = line.split(None, 5)
            span, perms = parts[0], parts[1]
            name = parts[5].strip() if len(parts) > 5 else ""
            if not perms.startswith("rw") or name.startswith(("[v", "/dev/", "/memfd:", "/SYSV")):
                continue
            start, end = (int(x, 16) for x in span.split("-"))
            out.append((start, end, name))
    return out


def image_base(pid):
    """Where the title's image begins, if it is there."""
    with open(f"/proc/{pid}/maps") as maps:
        for line in maps:
            if "victory-image-" in line:
                return int(line.split("-", 1)[0], 16)
    return None


def read(mem, start, end):
    """The bytes of a span, or None where it cannot be read."""
    parts = []
    at = start
    while at < end:
        want = min(CHUNK, end - at)
        try:
            got = os.pread(mem, want, at)
        except OSError:
            return None
        if len(got) != want:
            return None
        parts.append(np.frombuffer(got, dtype=np.uint8))
        at += want
    return np.concatenate(parts) if len(parts) != 1 else parts[0]


def first(pid, work):
    os.makedirs(work, exist_ok=True)
    for old in os.listdir(work):
        os.unlink(os.path.join(work, old))
    mem = os.open(f"/proc/{pid}/mem", os.O_RDONLY)
    total = 0
    for start, end, _ in regions(pid):
        data = read(mem, start, end)
        if data is None:
            continue
        np.save(os.path.join(work, f"a-{start:x}-{end:x}.npy"), data)
        total += end - start
    print(f"state A kept: {total >> 20} MB")


def second(pid, work):
    mem = os.open(f"/proc/{pid}/mem", os.O_RDONLY)
    where, was, now = [], [], []
    for name in sorted(os.listdir(work)):
        if not name.startswith("a-"):
            continue
        start, end = (int(x, 16) for x in name[2:-4].split("-"))
        data = read(mem, start, end)
        path = os.path.join(work, name)
        if data is not None:
            before = np.load(path)
            at = np.nonzero(before != data)[0]
            where.append(at.astype(np.uint64) + np.uint64(start))
            was.append(before[at])
            now.append(data[at])
        os.unlink(path)
    where, was, now = np.concatenate(where), np.concatenate(was), np.concatenate(now)
    np.savez(os.path.join(work, "left.npz"), where=where, a=was, b=now)
    print(f"{len(where)} bytes differ between A and B")


def state_is(pid, work, which):
    left = np.load(os.path.join(work, "left.npz"))
    where, a, b = left["where"], left["a"], left["b"]
    want = a if which == "a" else b
    mem = os.open(f"/proc/{pid}/mem", os.O_RDONLY)
    keep = np.zeros(len(where), dtype=bool)
    spans = regions(pid)
    for start, end, _ in spans:
        lo, hi = np.searchsorted(where, [np.uint64(start), np.uint64(end)])
        if lo == hi:
            continue
        data = read(mem, start, end)
        if data is None:
            continue
        at = (where[lo:hi] - np.uint64(start)).astype(np.int64)
        keep[lo:hi] = data[at] == want[lo:hi]
    np.savez(os.path.join(work, "left.npz"), where=where[keep], a=a[keep], b=b[keep])
    print(f"{int(keep.sum())} bytes follow the state (of {len(where)})")


def listing(pid, work, most=400):
    left = np.load(os.path.join(work, "left.npz"))
    where, a, b = left["where"], left["a"], left["b"]
    base = image_base(pid)
    spans = regions(pid)
    print(f"{len(where)} bytes left; the title's image begins at {base:#x}" if base else f"{len(where)} bytes left")
    for address, x, y in list(zip(where.tolist(), a.tolist(), b.tolist()))[:most]:
        name = next((n for s, e, n in spans if s <= address < e), "")
        offset = f" image+{address - base:#x}" if base and "victory-image-" in name else ""
        print(f"{address:#x}{offset}: A {x:#04x}  B {y:#04x}  {os.path.basename(name)}")


def watch(pid, addresses):
    mem = os.open(f"/proc/{pid}/mem", os.O_RDONLY)
    last = None
    while True:
        try:
            now = [os.pread(mem, 8, a).hex() for a in addresses]
        except OSError:
            print("the game is gone")
            return
        if now != last:
            print(time.strftime("%H:%M:%S"), " ".join(f"{a:#x}={v}" for a, v in zip(addresses, now)), flush=True)
            last = now
        time.sleep(0.5)


def main():
    args = sys.argv[1:]
    if len(args) >= 3 and args[0] == "first":
        first(int(args[1]), args[2])
    elif len(args) >= 3 and args[0] == "second":
        second(int(args[1]), args[2])
    elif len(args) >= 4 and args[0] == "is" and args[3] in ("a", "b"):
        state_is(int(args[1]), args[2], args[3])
    elif len(args) >= 3 and args[0] == "list":
        listing(int(args[1]), args[2])
    elif len(args) >= 3 and args[0] == "watch":
        watch(int(args[1]), [int(a, 16) for a in args[2:]])
    else:
        print(__doc__)
        sys.exit(2)


if __name__ == "__main__":
    main()
