#!/usr/bin/env python3
"""Generate Quickbar source + tray template PNGs (stdlib only)."""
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
    print("wrote", path)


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
    a = 0
    pad = w * 0.18
    cell = (w - pad * 2) / 2.0
    gap = w * 0.14
    for row in (0, 1):
        for col in (0, 1):
            tx0 = pad + col * cell
            ty0 = pad + row * cell
            ts = cell - gap
            if tx0 <= x < tx0 + ts and ty0 <= y < ty0 + ts:
                a = 255
    return 0, 0, 0, a


if __name__ == "__main__":
    icons = os.path.join(ROOT, "src-tauri", "icons")
    write_png(os.path.join(icons, "icon-source.png"), 1024, 1024, app_pixel)
    write_png(os.path.join(icons, "tray-template.png"), 44, 44, tray_pixel)
    write_png(os.path.join(icons, "tray-template@2x.png"), 88, 88, tray_pixel)
