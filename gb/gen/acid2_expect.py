#!/usr/bin/env python3
"""The picture `dmg-acid2` should draw, as the `Screen` memory holds it.

    python3 gb/gen/acid2_expect.py gb/roms/suites/dmg-acid2/dmg-acid2-dmg.png gb/roms/acid2.bin

The reference is a 160 x 144 greyscale PNG with two bits per pixel (0
black .. 3 white), which is the Screen's Gray palette. The output is one
byte per screen word for rows 0-143 of the 256-wide screen: 160 pixels,
then 96 zeros (where the beam paints black).
"""

import struct
import sys
import zlib


def pixels(path):
    d = open(path, "rb").read()
    assert d[:8] == b"\x89PNG\r\n\x1a\n", "not a PNG"
    at, idat, head = 8, b"", None
    while at < len(d):
        n, kind = struct.unpack(">I4s", d[at:at + 8])
        body = d[at + 8:at + 8 + n]
        if kind == b"IHDR":
            head = struct.unpack(">IIBBBBB", body)
        elif kind == b"IDAT":
            idat += body
        at += 12 + n
    w, h, depth, colour, _, _, interlace = head
    assert (depth, colour, interlace) == (2, 0, 0), f"expected 2-bit greyscale, got {head}"
    raw = zlib.decompress(idat)
    stride = (w * depth + 7) // 8
    rows, prev = [], bytes(stride)
    for y in range(h):
        f = raw[y * (stride + 1)]
        line = bytearray(raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        for i in range(stride):
            a = line[i - 1] if i else 0
            b, c = prev[i], (prev[i - 1] if i else 0)
            if f == 1:
                line[i] = (line[i] + a) & 255
            elif f == 2:
                line[i] = (line[i] + b) & 255
            elif f == 3:
                line[i] = (line[i] + (a + b) // 2) & 255
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[i] = (line[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        prev = bytes(line)
        rows.append([line[x // 4] >> (6 - 2 * (x % 4)) & 3 for x in range(w)])
    return rows


if __name__ == "__main__":
    out = bytearray()
    for row in pixels(sys.argv[1]):
        out += bytes(row) + bytes(256 - len(row))
    open(sys.argv[2], "wb").write(out)
