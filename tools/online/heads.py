#!/usr/bin/env python3
"""heads.py <game exe> <rva hex>...: the first 16 bytes of the title's code at each image offset.

For checking, before the layer calls a function of the title's by its offset, that the function
begins as the known build's does. Reads the user's own executable; prints nothing else of it."""
import struct, sys

def sections(data):
    pe = struct.unpack_from("<I", data, 0x3c)[0]
    count = struct.unpack_from("<H", data, pe + 6)[0]
    opt = struct.unpack_from("<H", data, pe + 20)[0]
    at = pe + 24 + opt
    for i in range(count):
        vsize, va, rsize, raw = struct.unpack_from("<IIII", data, at + 40 * i + 8)
        yield va, max(vsize, rsize), raw

def main():
    data = open(sys.argv[1], "rb").read()
    secs = list(sections(data))
    for token in sys.argv[2:]:
        rva = int(token, 16)
        for va, size, raw in secs:
            if va <= rva < va + size:
                head = data[raw + rva - va : raw + rva - va + 16]
                print(f"{rva:#010x}  " + ", ".join(f"0x{b:02x}" for b in head))
                break
        else:
            print(f"{rva:#010x}  not in a section")

if __name__ == "__main__":
    main()
