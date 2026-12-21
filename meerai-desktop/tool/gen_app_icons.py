#!/usr/bin/env python3
from __future__ import annotations

import math
from pathlib import Path
import struct
import zlib


def _clamp01(v: float) -> float:
    if v <= 0.0:
        return 0.0
    if v >= 1.0:
        return 1.0
    return v


def _lerp(a: float, b: float, t: float) -> float:
    return a + (b - a) * t


def _lerp_rgb(c0: tuple[int, int, int], c1: tuple[int, int, int], t: float) -> tuple[float, float, float]:
    return (
        _lerp(c0[0], c1[0], t),
        _lerp(c0[1], c1[1], t),
        _lerp(c0[2], c1[2], t),
    )


def _rounded_rect_sdf(x: float, y: float, cx: float, cy: float, half: float, radius: float) -> float:
    dx = max(abs(x - cx) - (half - radius), 0.0)
    dy = max(abs(y - cy) - (half - radius), 0.0)
    return math.hypot(dx, dy) - radius


_MARK_RECTS = (
    (14.0, 17.6, 21.2, 46.4),
    (42.8, 17.6, 50.0, 46.4),
    (21.2, 24.8, 28.4, 32.0),
    (35.6, 24.8, 42.8, 32.0),
    (28.4, 32.0, 35.6, 39.2),
)


def _in_mark(u: float, v: float) -> bool:
    for x0, y0, x1, y1 in _MARK_RECTS:
        if x0 <= u < x1 and y0 <= v < y1:
            return True
    return False


def _sample_icon(u_norm: float, v_norm: float, margin_frac: float) -> tuple[float, float, float, float]:
    content_scale = 1.0 - 2.0 * margin_frac
    u = ((u_norm - margin_frac) / content_scale) * 60.0 + 2.0
    v = ((v_norm - margin_frac) / content_scale) * 60.0 + 2.0

    dist = _rounded_rect_sdf(u, v, 32.0, 32.0, 30.0, 14.0)
    if dist > 0.75:
        return (0.0, 0.0, 0.0, 0.0)

    outer_alpha = _clamp01(0.75 - dist)
    t_bg = _clamp01(((u - 2.0) + (v - 2.0)) / 120.0)
    bg_r, bg_g, bg_b = _lerp_rgb((0x14, 0x19, 0x23), (0x0B, 0x0D, 0x10), t_bg)

    if _in_mark(u, v):
        t_m = _clamp01((v - 17.6) / (46.4 - 17.6))
        mr, mg, mb = _lerp_rgb((0x5E, 0xEA, 0xD4), (0x2D, 0xD4, 0xBF), t_m)
        return (mr, mg, mb, outer_alpha)

    return (bg_r, bg_g, bg_b, outer_alpha)


def render_rgba(size: int, margin_frac: float = 0.095) -> bytes:
    samples = 4 if size <= 64 else (2 if size <= 256 else 1)
    inv_s = 1.0 / samples
    inv_n2 = 1.0 / (samples * samples)
    raw = bytearray()
    for y in range(size):
        raw.append(0)
        for x in range(size):
            acc_r = acc_g = acc_b = acc_a = 0.0
            for sy in range(samples):
                vn = (y + (sy + 0.5) * inv_s) / size
                for sx in range(samples):
                    un = (x + (sx + 0.5) * inv_s) / size
                    r, g, b, a = _sample_icon(un, vn, margin_frac)
                    acc_r += r * a
                    acc_g += g * a
                    acc_b += b * a
                    acc_a += a
            a_out = acc_a * inv_n2
            if a_out <= 1e-6:
                raw.extend((0, 0, 0, 0))
            else:
                r_out = int(round(min(255.0, acc_r * inv_n2 / a_out)))
                g_out = int(round(min(255.0, acc_g * inv_n2 / a_out)))
                b_out = int(round(min(255.0, acc_b * inv_n2 / a_out)))
                a_byte = int(round(min(255.0, a_out * 255.0)))
                raw.extend((r_out, g_out, b_out, a_byte))
    return bytes(raw)


def encode_png(size: int, rgba_rows: bytes) -> bytes:
    def chunk(tag: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(tag + data) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", crc)

    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    idat = zlib.compress(rgba_rows, level=6)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", idat) + chunk(b"IEND", b"")


def encode_ico(images: list[tuple[int, bytes]]) -> bytes:
    header = struct.pack("<HHH", 0, 1, len(images))
    offset = 6 + 16 * len(images)
    entries = bytearray()
    payload = bytearray()
    for size, png_bytes in images:
        dim = 0 if size >= 256 else size
        entries.extend(struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(png_bytes), offset))
        payload.extend(png_bytes)
        offset += len(png_bytes)
    return header + bytes(entries) + bytes(payload)


def main() -> None:
    desktop_root = Path(__file__).resolve().parents[1]
    mac_dir = desktop_root / "macos" / "Runner" / "Assets.xcassets" / "AppIcon.appiconset"
    win_ico = desktop_root / "windows" / "runner" / "resources" / "app_icon.ico"
    app_png = desktop_root / "assets" / "app_icon.png"

    mac_sizes = (16, 32, 64, 128, 256, 512, 1024)
    rendered: dict[int, bytes] = {}
    for size in mac_sizes:
        png = encode_png(size, render_rgba(size, margin_frac=0.095))
        rendered[size] = png
        (mac_dir / f"app_icon_{size}.png").write_bytes(png)

    ico_entries = [
        (size, encode_png(size, render_rgba(size, margin_frac=0.03)))
        for size in (16, 32, 48, 256)
    ]
    win_ico.write_bytes(encode_ico(ico_entries))
    app_png.write_bytes(rendered[256])
    print("Generated Meerai app icons.")


if __name__ == "__main__":
    main()
