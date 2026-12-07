#!/usr/bin/env python3
from __future__ import annotations

import math
from pathlib import Path
import struct
import zlib

SIZE = 32


def blend(dst: tuple[int, int, int, int], src: tuple[int, int, int, int]) -> tuple[int, int, int, int]:
    sr, sg, sb, sa = src
    dr, dg, db, da = dst
    if sa == 0:
        return dst
    if sa == 255:
        return src
    sa_f = sa / 255.0
    da_f = da / 255.0
    out_a = sa_f + da_f * (1.0 - sa_f)
    if out_a <= 0:
        return (0, 0, 0, 0)
    r = (sr * sa_f + dr * da_f * (1.0 - sa_f)) / out_a
    g = (sg * sa_f + dg * da_f * (1.0 - sa_f)) / out_a
    b = (sb * sa_f + db * da_f * (1.0 - sa_f)) / out_a
    return (int(round(r)), int(round(g)), int(round(b)), int(round(out_a * 255.0)))


def draw_icon(dot_color: tuple[int, int, int], attention_ring: bool = False) -> bytes:
    pixels = [[(0, 0, 0, 0) for _ in range(SIZE)] for _ in range(SIZE)]

    def put_aa(x: int, y: int, color: tuple[int, int, int], alpha_scale: float) -> None:
        if 0 <= x < SIZE and 0 <= y < SIZE and alpha_scale > 0:
            a = max(0, min(255, int(round(alpha_scale * 255.0))))
            pixels[y][x] = blend(pixels[y][x], (color[0], color[1], color[2], a))

    # Rounded square badge
    bg = (31, 35, 40)
    border = (86, 95, 107)
    cx, cy = 15.5, 15.5
    half = 12.0
    radius = 5.0
    for y in range(SIZE):
        for x in range(SIZE):
            dx = max(abs(x - cx) - (half - radius), 0.0)
            dy = max(abs(y - cy) - (half - radius), 0.0)
            dist = math.hypot(dx, dy) - radius
            if dist <= 0.75:
                alpha = max(0.0, min(1.0, 0.75 - dist))
                color = border if dist > -1.1 else bg
                put_aa(x, y, color, alpha)

    # Stylized "M" glyph
    glyph = (238, 241, 244)
    strokes = [
        ((9.5, 21.0), (9.5, 10.5)),
        ((9.5, 10.5), (15.5, 17.0)),
        ((15.5, 17.0), (21.5, 10.5)),
        ((21.5, 10.5), (21.5, 21.0)),
    ]
    for y in range(SIZE):
        for x in range(SIZE):
            min_d = 99.0
            for (x1, y1), (x2, y2) in strokes:
                vx, vy = x2 - x1, y2 - y1
                wx, wy = x - x1, y - y1
                denom = vx * vx + vy * vy
                t = max(0.0, min(1.0, (wx * vx + wy * vy) / denom)) if denom > 0 else 0.0
                px, py = x1 + t * vx, y1 + t * vy
                min_d = min(min_d, math.hypot(x - px, y - py))
            if min_d <= 1.85:
                alpha = max(0.0, min(1.0, 1.85 - min_d))
                put_aa(x, y, glyph, alpha)

    # Status dot at bottom-right
    dot_x, dot_y = 24.5, 24.5
    dot_r = 5.0
    if attention_ring:
        ring_r = 6.6
        for y in range(SIZE):
            for x in range(SIZE):
                d = math.hypot(x - dot_x, y - dot_y)
                if abs(d - ring_r) <= 1.2:
                    put_aa(x, y, (245, 185, 66), max(0.0, min(1.0, 1.2 - abs(d - ring_r))))

    for y in range(SIZE):
        for x in range(SIZE):
            d = math.hypot(x - dot_x, y - dot_y)
            if d <= dot_r + 1.4:
                if d > dot_r:
                    alpha = max(0.0, min(1.0, dot_r + 1.4 - d))
                    put_aa(x, y, (22, 24, 28), alpha)
                else:
                    put_aa(x, y, dot_color, 1.0)

    raw = bytearray()
    for row in pixels:
        raw.append(0)
        for r, g, b, a in row:
            raw.extend((r, g, b, a))
    return bytes(raw)


def encode_png(rgba_rows: bytes) -> bytes:
    def chunk(tag: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(tag + data) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", crc)

    ihdr = struct.pack(">IIBBBBB", SIZE, SIZE, 8, 6, 0, 0, 0)
    idat = zlib.compress(rgba_rows, level=9)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", idat) + chunk(b"IEND", b"")


def encode_ico(png_bytes: bytes) -> bytes:
    header = struct.pack("<HHH", 0, 1, 1)
    entry = struct.pack("<BBBBHHII", SIZE, SIZE, 0, 0, 1, 32, len(png_bytes), 6 + 16)
    return header + entry + png_bytes


def main() -> None:
    out_dir = Path(__file__).resolve().parents[1] / "assets" / "tray"
    out_dir.mkdir(parents=True, exist_ok=True)
    variants = {
        "tray_stopped": ((142, 150, 160), False),
        "tray_starting": ((230, 168, 50), False),
        "tray_running": ((87, 178, 114), False),
        "tray_attention": ((87, 178, 114), True),
        "tray_error": ((220, 82, 82), False),
    }
    for name, (color, attention) in variants.items():
        png = encode_png(draw_icon(color, attention))
        ico = encode_ico(png)
        (out_dir / f"{name}.png").write_bytes(png)
        (out_dir / f"{name}.ico").write_bytes(ico)


if __name__ == "__main__":
    main()
