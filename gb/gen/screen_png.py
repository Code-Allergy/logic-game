#!/usr/bin/env python3
"""Render a stored Screen memory (256 wide, Gray palette, one byte per
pixel) to a PNG of the Game Boy's 160 x 144 picture:

    python3 gb/gen/screen_png.py screen.bin out.png [scale]

(`screen.bin` from a `run` script's {"store": {"part": "screen", "file":
"screen.bin"}}.)"""
import struct
import sys
import zlib

src, dst = sys.argv[1], sys.argv[2]
scale = int(sys.argv[3]) if len(sys.argv) > 3 else 2
d = open(src, "rb").read()
W, H = 160, 144
rows = []
for y in range(H):
    line = bytes(v for x in range(W) for v in [(d[y * 256 + x] & 3) * 85] * scale)
    rows += [b"\x00" + line] * scale


def chunk(t, data):
    return struct.pack(">I", len(data)) + t + data + struct.pack(">I", zlib.crc32(t + data) & 0xFFFFFFFF)


open(dst, "wb").write(b"\x89PNG\r\n\x1a\n"
                      + chunk(b"IHDR", struct.pack(">IIBBBBB", W * scale, H * scale, 8, 0, 0, 0, 0))
                      + chunk(b"IDAT", zlib.compress(b"".join(rows))) + chunk(b"IEND", b""))
