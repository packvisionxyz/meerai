#!/usr/bin/env python3
from __future__ import annotations

import math
from pathlib import Path
import struct
import zlib

SIZE = 72
SAMPLES = 4

_MARK_RECTS = (
    (6.0, 12.0, 18.0, 60.0),
    (54.0, 12.0, 66.0, 60.0),
    (18.0, 24.0, 30.0, 36.0),
    (42.0, 24.0, 54.0, 36.0),
    (30.0, 36.0, 42.0, 48.0),
)


def _in_rect(x: float, y: float, r: tuple[float, float, float, float]) -> bool:
    return r[0] <= x < r[2] and r[1] <= y < r[3]


def _in_mark(x: float, y: float) -> bool:
    return any(_in_rect(x, y, rect) for rect in _MARK_RECTS)


def _sample_alpha(x: float, y: float, variant: str) -> float:
    base_alpha = {
        "tray_running": 1.0,
        "tray_stopped": 0.42,
        "tray_starting": 0.70,
        "tray_attention": 1.0,
        "tray_error": 1.0,
    }[variant]

    a = base_alpha if _in_mark(x, y) else 0.0

    if variant == "tray_starting":
        d = math.hypot(x - 58.0, y - 58.0)
        if d <= 12.5:
            a = 0.0
        if d <= 8.5:
            a = 1.0
    elif variant == "tray_attention":
        d = math.hypot(x - 60.0, y - 12.0)
        if d <= 13.0:
            a = 0.0
        if d <= 9.0:
            a = 1.0
    elif variant == "tray_error":
        d = math.hypot(x - 57.0, y - 57.0)
        if d <= 15.0:
            a = 0.0
        if d <= 11.5:
            in_bar = _in_rect(x, y, (55.2, 50.0, 58.8, 58.2))
            in_dot = _in_rect(x, y, (55.2, 60.6, 58.8, 64.0))
            a = 0.0 if (in_bar or in_dot) else 1.0

    return a


def draw_icon(variant: str) -> bytes:
    inv_s = 1.0 / SAMPLES
    inv_n2 = 1.0 / (SAMPLES * SAMPLES)
    raw = bytearray()
    for y in range(SIZE):
        raw.append(0)
        for x in range(SIZE):
            acc_a = 0.0
            for sy in range(SAMPLES):
                py = y + (sy + 0.5) * inv_s
                for sx in range(SAMPLES):
                    px = x + (sx + 0.5) * inv_s
                    acc_a += _sample_alpha(px, py, variant)
            a_byte = max(0, min(255, int(round(acc_a * inv_n2 * 255.0))))
            raw.extend((0, 0, 0, a_byte))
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
    variants = (
        "tray_stopped",
        "tray_starting",
        "tray_running",
        "tray_attention",
        "tray_error",
    )
    for name in variants:
        png = encode_png(draw_icon(name))
        ico = encode_ico(png)
        (out_dir / f"{name}.png").write_bytes(png)
        (out_dir / f"{name}.ico").write_bytes(ico)


if __name__ == "__main__":
    main()
