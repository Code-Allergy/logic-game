#!/usr/bin/env python3
"""Regenerate web/icon-*.png (the home-screen icons) with Pillow.

A cyan AND-gate outline on the page's navy. The maskable icon keeps the
glyph inside the central 60% so any launcher mask leaves it whole.
"""
from PIL import Image, ImageDraw
import os

NAVY, CYAN = (10, 28, 61), (92, 214, 255)
OUT = os.path.join(os.path.dirname(__file__), "..", "web")

def icon(size, glyph, maskable):
    s = 4  # supersample
    n = size * s
    im = Image.new("RGB", (n, n), NAVY)
    d = ImageDraw.Draw(im)
    g = n * glyph
    x0, y0 = (n - g) / 2, (n - g) / 2
    w = max(2, int(g * 0.07))
    body = [x0 + g * .12, y0 + g * .12, x0 + g * .88, y0 + g * .88]
    # AND shape: flat left, round right
    mid = (body[0] + body[2]) / 2
    r = (body[3] - body[1]) / 2
    d.line([(body[0], body[1]), (mid, body[1])], CYAN, w)
    d.line([(body[0], body[3]), (mid, body[3])], CYAN, w)
    d.line([(body[0], body[1]), (body[0], body[3])], CYAN, w)
    d.arc([mid - r, body[1], mid + r, body[3]], -90, 90, CYAN, w)
    for fy in (.34, .66):
        y = body[1] + (body[3] - body[1]) * fy
        d.line([(x0, y), (body[0], y)], CYAN, w)
    my = (body[1] + body[3]) / 2
    d.line([(mid + r, my), (x0 + g, my)], CYAN, w)
    return im.resize((size, size), Image.LANCZOS)

for name, size, glyph in [("icon-192.png", 192, .8), ("icon-512.png", 512, .8),
                          ("icon-maskable-512.png", 512, .56),
                          ("apple-touch-icon.png", 180, .74)]:
    icon(size, glyph, "maskable" in name).save(os.path.join(OUT, name))
