#!/usr/bin/env python3
"""Generate Quickbar source + macOS menu-bar template tray icons (stdlib only).

Tray templates follow Apple menu-bar sizing: 18×18 @1x and 36×36 @2x, with
even transparent padding so the glyph is centered (avoids sitting high).
"""
import os
import struct
import zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def chunk(tag, data):
    return (
        struct.pack(">I", len(data))
        + tag
        + data
        + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
    )


def write_png(path, w, h, rgba_fn):
    raw = bytearray()
    for y in range(h):
        raw.append(0)
        for x in range(w):
            r, g, b, a = rgba_fn(x, y, w, h)
            raw += bytes(
                (
                    max(0, min(255, int(r))),
                    max(0, min(255, int(g))),
                    max(0, min(255, int(b))),
                    max(0, min(255, int(a))),
                )
            )
    png = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(bytes(raw), 9))
        + chunk(b"IEND", b"")
    )
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as f:
        f.write(png)
    print("wrote", path, f"{w}x{h}")


def app_pixel(x, y, w, h):
    t = y / max(h - 1, 1)
    r = 91 + (138 - 91) * t
    g = 140 + (92 - 140) * t
    b = 255
    m = min(x, y, w - 1 - x, h - 1 - y)
    a = 255 if m > w * 0.02 else int(255 * m / (w * 0.02))
    for row in (0, 1):
        for col in (0, 1):
            tx0 = int(w * 0.22 + col * w * 0.31)
            ty0 = int(h * 0.22 + row * h * 0.31)
            ts = int(w * 0.22)
            if tx0 <= x < tx0 + ts and ty0 <= y < ty0 + ts:
                r = g = b = 255
    return r, g, b, a


def tray_pixel(x, y, w, h):
    """2×2 grid glyph, centered with ~16–18% transparent margin on each side."""
    a = 0.0
    # Uniform inset so the mark sits in the middle of the 18pt menu-bar slot.
    margin = w * 0.17
    inner = w - margin * 2
    gap = inner * 0.18
    cell = (inner - gap) / 2.0
    for row in (0, 1):
        for col in (0, 1):
            tx0 = margin + col * (cell + gap)
            ty0 = margin + row * (cell + gap)
            # Soft 0.5px edge for template anti-alias feel on integer grid.
            if tx0 <= x < tx0 + cell and ty0 <= y < ty0 + cell:
                # Distance to edge for light AA
                dx = min(x - tx0, tx0 + cell - x)
                dy = min(y - ty0, ty0 + cell - y)
                edge = min(dx, dy)
                cov = 1.0 if edge >= 0.6 else max(0.0, edge / 0.6)
                a = max(a, cov)
    return 0, 0, 0, int(255 * a)


if __name__ == "__main__":
    app_icons = os.path.join(ROOT, "macos", "Resources")
    tray = os.path.join(ROOT, "macos", "Sources", "Quickbar", "Resources")
    os.makedirs(app_icons, exist_ok=True)
    os.makedirs(tray, exist_ok=True)
    write_png(os.path.join(app_icons, "icon-source.png"), 1024, 1024, app_pixel)
    # macOS menu bar template: 18pt @1x / 36px @2x
    write_png(os.path.join(tray, "tray-template.png"), 18, 18, tray_pixel)
    write_png(os.path.join(tray, "tray-template@2x.png"), 36, 36, tray_pixel)
