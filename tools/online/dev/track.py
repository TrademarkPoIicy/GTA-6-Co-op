#!/usr/bin/env python3
"""track.py [seconds]: how the stand-ins move in the running game, read from its memory (read-only).

Prints, second by second, the player's speed, each stand-in's speed and how far apart they are, and
counts jumps (a stand-in put somewhere at once) and sudden stops. The stand-ins are taken to be the
other people of the player's own model, which is what the test player (test-player.sh) makes.
"""
import math, os, re, struct, sys, time

def game():
    for p in filter(str.isdigit, os.listdir("/proc")):
        try:
            cmd = open(f"/proc/{p}/cmdline", "rb").read().replace(b"\0", b" ")
            if b"victory.exe" in cmd and b" run " in cmd and b"play-wine" not in cmd and b"systemd-run" not in cmd:
                maps = open(f"/proc/{p}/maps").read()
                if "victory-image" in maps:
                    return int(p), maps
        except OSError:
            pass
    sys.exit("the game is not running")

pid, maps = game()
mem = open(f"/proc/{pid}/mem", "rb", buffering=0)
def rd(addr, n):
    out = b""
    while n:  # the title's memory is mapped in 64 KiB pieces: never read across one
        step = min(n, 0x10000 - (addr & 0xffff))
        mem.seek(addr); chunk = mem.read(step)
        if len(chunk) != step: raise OSError(f"short read at {addr:#x}")
        out += chunk; addr += step; n -= step
    return out
u32 = lambda a: struct.unpack("<I", rd(a, 4))[0]
u64 = lambda a: struct.unpack("<Q", rd(a, 8))[0]
starts = {}
for line in maps.splitlines():
    m = re.match(r"([0-9a-f]+)-[0-9a-f]+ .* (\S*victory-image-\S+)$", line)
    if m: starts[m.group(2)] = min(starts.get(m.group(2), 1 << 62), int(m.group(1), 16))
def image_size(a):
    try: return u32(a + u32(a + 0x3c) + 24 + 56)
    except OSError: return 0
base = max(starts.values(), key=image_size)  # the title: the largest image

def pos(e):
    x, y, z, sector = struct.unpack("<3fI", rd(e + 0x70, 16))
    sx, sy = struct.unpack("<hh", struct.pack("<I", sector))
    return (x + sx * 32, y + sy * 32, z)

me = u64(base + 0xab56e38)
if me < 0x10000: sys.exit("the player is not in the world")
key = u64(u64(me + 0x20) + 0x60)
pool = u64(base + 0xabbe7d8)
storage, stride, cap = struct.unpack("<QII", rd(pool, 16)); slots = u64(pool + 0x28); mask = u32(pool + 0x30)
same = []
for i, state in enumerate(struct.unpack("<%dI" % cap, rd(slots, 4 * cap))):
    e = storage + i * stride
    if state & mask == mask and e != me and rd(e + 0x30, 1)[0] == 3:
        try:
            if u64(u64(e + 0x20) + 0x60) == key: same.append(e)
        except OSError: pass
print(f"stand-ins (people of the player's model): {len(same)}")
seconds = float(sys.argv[1]) if len(sys.argv) > 1 else 15
rows, t0 = [], time.time()
while time.time() - t0 < seconds:
    try: rows.append((time.time() - t0, pos(me), [pos(e) for e in same]))
    except OSError: pass
    time.sleep(0.05)
def speeds(track):
    return [(t2, math.dist(p1[:2], p2[:2]) / max(t2 - t1, 1e-3), math.dist(p1, p2)) for (t1, p1), (t2, p2) in zip(track, track[1:])]
mine = speeds([(t, p) for t, p, _ in rows])
print(f"player: moved {sum(d for _, _, d in mine):.1f} m, top {max(s for _, s, _ in mine):.1f} m/s")
theirs = [speeds([(t, a[k]) for t, _, a in rows]) for k in range(len(same))]
for k, sp in enumerate(theirs):
    jumps = [(round(t, 1), round(d, 1)) for t, _, d in sp if d > 2.0]
    stops = sum(1 for (_, a, _), (_, b, _) in zip(sp, sp[1:]) if a > 1.0 and b < 0.3)
    print(f"stand-in {k}: moved {sum(d for _, _, d in sp):.1f} m; put somewhere at once {len(jumps)} times {jumps[:8]}; sudden stops {stops}")
print("sec  player m/s" + "".join(f"   stand-in {k} m/s  apart m" for k in range(len(same))))
for sec in range(int(seconds)):
    ps = [s for t, s, _ in mine if sec <= t < sec + 1]
    if not ps: continue
    line = f"{sec:3d}     {sum(ps) / len(ps):5.1f}"
    for k, sp in enumerate(theirs):
        a = [s for t, s, _ in sp if sec <= t < sec + 1] or [0]
        apart = [math.dist(p, s[k]) for t, p, s in rows if sec <= t < sec + 1]
        line += f"        {sum(a) / len(a):5.1f}        {sum(apart) / len(apart):5.1f}"
    print(line)
