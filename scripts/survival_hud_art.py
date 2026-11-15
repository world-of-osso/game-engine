#!/usr/bin/env python3
"""Draw the survival needs HUD's own art (docs/specs/survival-needs-hud.md).

The heart and the water drop have no Retail icon, so they are drawn here from geometry
(no addon or Retail image is copied): godot/ui/survival/heart.png (a standalone heart on
transparency) and godot/ui/survival/drop.png (a round icon, as the HUD shows the Retail
bowl and fire icons).

Usage: python3 scripts/survival_hud_art.py [out_dir]
"""

import math
import struct
import sys
import zlib
from pathlib import Path

SIZE = 64
SUPERSAMPLE = 4


def write_png(path: Path, pixels: list[list[tuple[float, float, float, float]]]) -> None:
    rows = b"".join(
        b"\x00"
        + bytes(
            channel
            for r, g, b, a in row
            for channel in (
                round(min(max(r, 0.0), 1.0) * 255),
                round(min(max(g, 0.0), 1.0) * 255),
                round(min(max(b, 0.0), 1.0) * 255),
                round(min(max(a, 0.0), 1.0) * 255),
            )
        )
        for row in pixels
    )

    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    header = struct.pack(">IIBBBBB", SIZE, SIZE, 8, 6, 0, 0, 0)
    path.write_bytes(
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(rows, 9))
        + chunk(b"IEND", b"")
    )


def render(shade) -> list[list[tuple[float, float, float, float]]]:
    """Average `shade(u, v)` (u right, v down, 0..1) over SUPERSAMPLE² points per pixel,
    alpha-weighted so edges keep their colour."""
    image = []
    step = 1.0 / (SIZE * SUPERSAMPLE)
    for y in range(SIZE):
        row = []
        for x in range(SIZE):
            r = g = b = a = 0.0
            for sy in range(SUPERSAMPLE):
                for sx in range(SUPERSAMPLE):
                    u = (x * SUPERSAMPLE + sx + 0.5) * step
                    v = (y * SUPERSAMPLE + sy + 0.5) * step
                    cr, cg, cb, ca = shade(u, v)
                    r, g, b, a = r + cr * ca, g + cg * ca, b + cb * ca, a + ca
            samples = SUPERSAMPLE * SUPERSAMPLE
            if a > 0.0:
                row.append((r / a, g / a, b / a, a / samples))
            else:
                row.append((0.0, 0.0, 0.0, 0.0))
        image.append(row)
    return image


def mix(a, b, t):
    t = min(max(t, 0.0), 1.0)
    return tuple(x + (y - x) * t for x, y in zip(a, b))


def heart_inside(u: float, v: float, grow: float = 0.0) -> bool:
    # (x² + y² − 1)³ − x² y³ ≤ 0, y up, scaled into the square.
    x = (u - 0.5) / (0.31 + grow)
    y = (0.47 - v) / (0.31 + grow)
    return (x * x + y * y - 1.0) ** 3 - x * x * y**3 <= 0.0


def heart(u: float, v: float):
    if not heart_inside(u, v, 0.03):
        return (0.0, 0.0, 0.0, 0.0)
    if not heart_inside(u, v):
        return (0.22, 0.04, 0.03, 1.0)
    body = mix((0.93, 0.36, 0.26), (0.55, 0.09, 0.07), (v - 0.15) / 0.75)
    # A soft highlight on the upper left lobe.
    glow = math.exp(-(((u - 0.34) / 0.1) ** 2 + ((v - 0.3) / 0.07) ** 2))
    return (*mix(body, (1.0, 0.86, 0.78), glow * 0.75), 1.0)


def drop_inside(u: float, v: float, grow: float = 0.0) -> bool:
    cx, cy, radius, tip = 0.5, 0.6, 0.24 + grow, 0.13 - grow * 1.6
    x, y = u - cx, v - cy
    if math.hypot(x, y) <= radius:
        return True
    if v < tip or y > 0.0:
        return False
    # Between the tip and the circle's tangent points the width shrinks linearly.
    height = cy - tip
    tangent = radius * radius / height
    tangent_y = -tangent
    tangent_half = math.sqrt(max(radius * radius - tangent * tangent, 0.0))
    if y < tangent_y:
        width = tangent_half * (v - tip) / (cy + tangent_y - tip)
        return abs(x) <= width
    return False


def drop(u: float, v: float):
    dx, dy = u - 0.5, v - 0.5
    distance = math.hypot(dx, dy)
    # A round icon: the HUD rings frame a disc, so nothing is drawn outside it.
    if distance > 0.5:
        return (0.0, 0.0, 0.0, 0.0)
    background = mix((0.12, 0.2, 0.33), (0.03, 0.05, 0.1), distance / 0.5)
    if not drop_inside(u, v, 0.03):
        return (*background, 1.0)
    if not drop_inside(u, v):
        return (0.02, 0.1, 0.22, 1.0)
    water = mix((0.72, 0.9, 1.0), (0.13, 0.45, 0.82), (v - 0.15) / 0.7)
    glow = math.exp(-(((u - 0.42) / 0.06) ** 2 + ((v - 0.56) / 0.12) ** 2))
    return (*mix(water, (1.0, 1.0, 1.0), glow * 0.85), 1.0)


def main() -> None:
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parents[1] / "godot/ui/survival"
    out.mkdir(parents=True, exist_ok=True)
    write_png(out / "heart.png", render(heart))
    write_png(out / "drop.png", render(drop))


if __name__ == "__main__":
    main()
