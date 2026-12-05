#!/usr/bin/env python3
"""Writes a stand-in for the title's image, for trying the app's attach
without a game: a library as large as the app expects the title to be, empty
but for the two commands the game side rides on, at the title's own places,
beginning as the title's do and carrying their ids. Each takes the script
context and writes 42 to the first result cell (or, asked with a negative
count, its id to the first argument cell, as the title's do).

Nothing of the game is in it: the bytes below are written here.

Usage: standin_title.py <output file>
"""
import struct
import sys

# (place in the image, id, how it begins): as crates/victory-online-game has them.
COMMANDS = [
    (0x3C07510, 0xD1F0E9882BD42914, bytes([0x56, 0x57, 0x48, 0x83, 0xEC, 0x38])),  # DOES_ENTITY_EXIST
    (0x3E85810, 0x582C0998B0981713, bytes([0x56, 0x48, 0x83, 0xEC, 0x20])),  # GET_GAME_TIMER
]
IMAGE_SIZE = 0x4701000
PAGE = 0x1000


def command(command_id: int, head: bytes) -> bytes:
    """A command handler: `head`, then the check of the count and both ways out."""
    room = head[-1]
    leave = bytes([0x48, 0x83, 0xC4, room]) + (b"\x5f" if len(head) == 6 else b"") + b"\x5e\xc3"
    answer = bytes([0x48, 0x8B, 0x46, 0x08, 0x48, 0xC7, 0x00, 0x2A, 0x00, 0x00, 0x00]) + leave
    # cmp dword [rcx+10h], 0 ; mov rsi, rcx ; js <the id's way>
    code = head + bytes([0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xCE, 0x78, len(answer)]) + answer
    # mov rax, [rsi] ; movabs rcx, id ; mov [rax], rcx
    code += bytes([0x48, 0x8B, 0x06, 0x48, 0xB9]) + struct.pack("<Q", command_id) + bytes([0x48, 0x89, 0x08]) + leave
    return code


def main() -> None:
    out = sys.argv[1]
    # The image in order: nothing, a page with a command, nothing, a page
    # with the other, nothing. (name, place, size, bytes or None)
    sections = []
    at = PAGE
    for k, (place, command_id, head) in enumerate(sorted(COMMANDS)):
        page = place & ~(PAGE - 1)
        sections.append((b".pad%d" % k, at, page - at, None))
        data = bytearray(2 * PAGE)
        code = command(command_id, head)
        data[place - page : place - page + len(code)] = code
        sections.append((b".cmd%d" % k, page, 2 * PAGE, bytes(data)))
        at = page + 2 * PAGE
    sections.append((b".rest", at, IMAGE_SIZE - at, None))

    headers_size = 0x400
    raw_at = headers_size
    table = b""
    body = b""
    for name, place, size, data in sections:
        if data is None:
            # Nothing in the file: empty memory, readable.
            table += struct.pack("<8sIIIIIIHHI", name, size, place, 0, 0, 0, 0, 0, 0, 0x40000080)
        else:
            table += struct.pack("<8sIIIIIIHHI", name, size, place, len(data), raw_at, 0, 0, 0, 0, 0x60000020)
            body += data
            raw_at += len(data)

    dos = bytearray(0x40)
    dos[0:2] = b"MZ"
    struct.pack_into("<I", dos, 0x3C, 0x40)
    coff = struct.pack("<4sHHIIIHH", b"PE\0\0", 0x8664, len(sections), 0, 0, 0, 0xF0, 0x2022)
    optional = struct.pack(
        "<HBBIIIIIQIIHHHHHHIIIIHHQQQQII",
        0x20B, 14, 0,  # PE32+, linker version
        4 * PAGE, 0, 0,  # sizes of code and data (informational)
        0,  # no entry point: nothing runs when it is loaded
        PAGE,  # base of code
        0x1_8000_0000,  # preferred base
        PAGE, 0x200,  # alignment in memory and in the file
        6, 0, 0, 0, 6, 0,  # system, image and subsystem versions
        0,  # reserved
        IMAGE_SIZE, headers_size, 0,  # size of image and headers, checksum
        3, 0x0100,  # console subsystem; data pages are not code
        0x100000, 0x1000, 0x100000, 0x1000,  # stack and heap, reserve and commit
        0, 16,  # loader flags, number of directories
    ) + bytes(16 * 8)
    assert len(optional) == 0xF0, hex(len(optional))
    headers = bytes(dos) + coff + optional + table
    assert len(headers) <= headers_size
    with open(out, "wb") as f:
        f.write(headers.ljust(headers_size, b"\0") + body)


if __name__ == "__main__":
    main()
