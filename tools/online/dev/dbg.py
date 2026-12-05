#!/usr/bin/env python3
"""Client of the layer's test port (VICTORY_ONLINE_DEBUG=<port>): one line in, one line out.

As a program:  dbg.py [--port N] <line...>      e.g.  dbg.py base
As a module:   g = Game(); g.native(0x4504480)  (PLAYER_PED_ID: the player's id in two cells)

Numbers are hexadecimal; see crates/victory-loader/src/online/debug.rs for the lines.
"""
import socket, struct, sys

class Game:
    def __init__(self, port=47611):
        self.s = socket.create_connection(("127.0.0.1", port), timeout=30)
        self.f = self.s.makefile("rw", newline="\n")
        self.base, self.size = [int(x, 16) for x in self.cmd("base").split()]

    def cmd(self, line):
        self.f.write(line + "\n"); self.f.flush()
        out = self.f.readline().strip()
        if out.startswith("error"):
            raise RuntimeError(f"{line!r}: {out}")
        return out

    def native(self, rva, *cells):
        """Calls the script command handler at image offset `rva`: its four result cells."""
        r = self.cmd("native +%x %s" % (rva, " ".join("%x" % (c & (2**64 - 1)) for c in cells)))
        return [int(x, 16) for x in r.split()]

    def call(self, at, *args, absolute=False):
        """Calls a function (image offset, or an address with absolute=True). Floats go as f32."""
        toks = ["f:%r" % a if isinstance(a, float) else "%x" % (a & (2**64 - 1)) for a in args]
        r = self.cmd("call %s%x %s" % ("" if absolute else "+", at, " ".join(toks)))
        rax, xmm0 = [int(x, 16) for x in r.split()]
        return rax, xmm0

    def alloc(self, n): return int(self.cmd("alloc %x" % n), 16)
    def read(self, at, n): return bytes.fromhex(self.cmd("read %x %x" % (at, n)))
    def write(self, at, data): return self.cmd("write %x %s" % (at, data.hex()))
    def u64(self, at): return struct.unpack("<Q", self.read(at, 8))[0]
    def u32(self, at): return struct.unpack("<I", self.read(at, 4))[0]
    def f32s(self, at, n): return struct.unpack("<%df" % n, self.read(at, 4 * n))
    def id(self, entity): return [int(x, 16) for x in self.cmd("id %x" % entity).split()]

def f2u(x): return struct.unpack("<I", struct.pack("<f", x))[0]
def u2f(x): return struct.unpack("<f", struct.pack("<I", x & 0xffffffff))[0]
def vec(cells): return (u2f(cells[0]), u2f(cells[0] >> 32), u2f(cells[1]))
def vcells(v): return [f2u(v[0]) | f2u(v[1]) << 32, f2u(v[2])]

if __name__ == "__main__":
    args = sys.argv[1:]
    port = 47611
    if args[:1] == ["--port"]:
        port, args = int(args[1]), args[2:]
    g = Game(port)
    print(g.cmd(" ".join(args)) if args else "base %x size %x" % (g.base, g.size))
