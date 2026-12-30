#!/usr/bin/env python3
"""Generate pixel-exact DropShrink logo SVGs, README banner, and app icon layers.

Matches the canonical logo geometry:
  - Squircle background: #151A20 (rx = 236 / 1024)
  - Four symmetric 45-degree chamfered inward chevrons: #3DF9CA
  - Center rounded square core: #3DF9CA
  - Wordmark: Drop (#13181D) + Shrink (#0FE0B0)
"""
from __future__ import annotations

import math
from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / "assets"
PUBLIC = ROOT / "public"

SIZE = 1024
SCALE = 4
CANVAS = SIZE * SCALE

BG_HEX = "#151A20"
FG_HEX = "#3DF9CA"
BG_COLOR = (21, 26, 32, 255)      # #151A20
FG_COLOR = (61, 249, 202, 255)    # #3DF9CA
MONO_COLOR = (255, 255, 255, 255) # #FFFFFF

# Exact 10-vertex top-left inward chevron fitted to the canonical DropShrink PNG
# (0.9894 IoU vs original image, mirrored across center (512, 512)).
# Going clockwise starting from outer top-left corner:
TL_VERTS: list[tuple[float, float]] = [
    (144.0, 162.0),  # 0: outer top-left corner
    (396.0, 162.0),  # 1: top edge -> outer chamfer
    (482.0, 246.0),  # 2: outer chamfer -> right vertical edge
    (482.0, 416.0),  # 3: upper arm tip (meets inner 45-deg return)
    (352.0, 280.0),  # 4: inner top arm -> inner notch horizontal
    (266.0, 280.0),  # 5: inner right-angle notch corner
    (266.0, 356.0),  # 6: inner notch vertical -> inner left arm
    (404.0, 486.0),  # 7: left arm tip (meets bottom horizontal)
    (228.0, 486.0),  # 8: bottom horizontal -> outer chamfer
    (144.0, 414.0),  # 9: outer chamfer -> left vertical edge
]

# Corner rounding radii matching the canonical PNG curvature.
TL_RADII: list[float] = [
    64.0,  # 0: outer top-left
    58.0,  # 1: top-right outer chamfer start
    58.0,  # 2: top-right outer chamfer end
    24.0,  # 3: upper arm inward tip
    26.0,  # 4: inner notch top corner
    26.0,  # 5: inner right-angle corner
    26.0,  # 6: inner notch left corner
    24.0,  # 7: left arm inward tip
    58.0,  # 8: bottom-left outer chamfer start
    58.0,  # 9: bottom-left outer chamfer end
]

SQUIRCLE_RADIUS = 236.0
CORE_X0, CORE_Y0 = 446.0, 446.0
CORE_SIZE = 132.0
CORE_RADIUS = 30.0


def rounded_polygon_segments(
    verts: list[tuple[float, float]],
    radii: list[float],
) -> list[tuple[tuple[float, float], tuple[float, float], tuple[float, float]]]:
    """Return (arc_start, corner, arc_end) triples for quadratic corner rounding."""
    n = len(verts)
    segs = []
    for i in range(n):
        p_prev = verts[(i - 1) % n]
        p = verts[i]
        p_next = verts[(i + 1) % n]
        r = radii[i]
        v1 = (p_prev[0] - p[0], p_prev[1] - p[1])
        v2 = (p_next[0] - p[0], p_next[1] - p[1])
        l1 = math.hypot(*v1)
        l2 = math.hypot(*v2)
        u1 = (v1[0] / l1, v1[1] / l1)
        u2 = (v2[0] / l2, v2[1] / l2)
        dot = max(-1.0, min(1.0, u1[0] * u2[0] + u1[1] * u2[1]))
        ang = math.acos(dot)
        t = min(r / math.tan(ang / 2.0), l1 * 0.49, l2 * 0.49) if r > 0 and ang > 1e-3 else 0.0
        a = (p[0] + u1[0] * t, p[1] + u1[1] * t)
        b = (p[0] + u2[0] * t, p[1] + u2[1] * t)
        segs.append((a, p, b))
    return segs


def mirror_verts(verts: list[tuple[float, float]], flip_x: bool, flip_y: bool) -> list[tuple[float, float]]:
    return [
        (1024.0 - x if flip_x else x, 1024.0 - y if flip_y else y)
        for (x, y) in verts
    ]


def svg_path_from_verts(verts: list[tuple[float, float]], radii: list[float]) -> str:
    segs = rounded_polygon_segments(verts, radii)
    parts: list[str] = []
    for i, (a, p, b) in enumerate(segs):
        cmd = "M" if i == 0 else "L"
        parts.append(f"{cmd}{a[0]:.1f} {a[1]:.1f}")
        parts.append(f"Q{p[0]:.1f} {p[1]:.1f} {b[0]:.1f} {b[1]:.1f}")
    parts.append("Z")
    return " ".join(parts)


def raster_points(
    verts: list[tuple[float, float]],
    radii: list[float],
    pad_scale: float = 1.0,
    steps: int = 16,
) -> list[tuple[float, float]]:
    cx = CANVAS / 2.0
    segs = rounded_polygon_segments(verts, radii)
    pts: list[tuple[float, float]] = []
    for a, p, b in segs:
        for s in range(steps + 1):
            w = s / steps
            qx = (1 - w) ** 2 * a[0] + 2 * (1 - w) * w * p[0] + w ** 2 * b[0]
            qy = (1 - w) ** 2 * a[1] + 2 * (1 - w) * w * p[1] + w ** 2 * b[1]
            nx = cx + (qx * SCALE - cx) * pad_scale
            ny = cx + (qy * SCALE - cx) * pad_scale
            pts.append((nx, ny))
    return pts


def draw_emblem(
    draw: ImageDraw.ImageDraw,
    color: tuple[int, int, int, int],
    pad_scale: float = 1.0,
) -> None:
    for fx, fy in ((False, False), (True, False), (False, True), (True, True)):
        v = mirror_verts(TL_VERTS, fx, fy)
        pts = raster_points(v, TL_RADII, pad_scale=pad_scale)
        draw.polygon(pts, fill=color)

    cx = CANVAS / 2.0
    x0 = cx + (CORE_X0 * SCALE - cx) * pad_scale
    y0 = cx + (CORE_Y0 * SCALE - cx) * pad_scale
    x1 = cx + ((CORE_X0 + CORE_SIZE) * SCALE - cx) * pad_scale
    y1 = cx + ((CORE_Y0 + CORE_SIZE) * SCALE - cx) * pad_scale
    draw.rounded_rectangle(
        [x0, y0, x1, y1],
        radius=CORE_RADIUS * SCALE * pad_scale,
        fill=color,
    )


def build_logo_mark_svg() -> str:
    paths = []
    for fx, fy in ((False, False), (True, False), (False, True), (True, True)):
        d = svg_path_from_verts(mirror_verts(TL_VERTS, fx, fy), TL_RADII)
        paths.append(f'    <path d="{d}" />')
    body = "\n".join(paths)
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024" fill="none">
  <rect x="0" y="0" width="1024" height="1024" rx="{SQUIRCLE_RADIUS:.0f}" fill="{BG_HEX}" />
  <g fill="{FG_HEX}">
{body}
    <rect x="{CORE_X0:.0f}" y="{CORE_Y0:.0f}" width="{CORE_SIZE:.0f}" height="{CORE_SIZE:.0f}" rx="{CORE_RADIUS:.0f}" />
  </g>
</svg>
'''


def build_logo_full_svg() -> str:
    paths = []
    for fx, fy in ((False, False), (True, False), (False, True), (True, True)):
        d = svg_path_from_verts(mirror_verts(TL_VERTS, fx, fy), TL_RADII)
        paths.append(f'      <path d="{d}" />')
    body = "\n".join(paths)
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 640 520" width="640" height="520" fill="none">
  <g transform="translate(145, 20) scale(0.341796875)">
    <rect x="0" y="0" width="1024" height="1024" rx="{SQUIRCLE_RADIUS:.0f}" fill="{BG_HEX}" />
    <g fill="{FG_HEX}">
{body}
      <rect x="{CORE_X0:.0f}" y="{CORE_Y0:.0f}" width="{CORE_SIZE:.0f}" height="{CORE_SIZE:.0f}" rx="{CORE_RADIUS:.0f}" />
    </g>
  </g>
  <text x="320" y="472" text-anchor="middle" font-family="Inter, system-ui, -apple-system, Segoe UI, Roboto, sans-serif" font-size="90" font-weight="800" letter-spacing="-2">
    <tspan fill="#13181D">Drop</tspan><tspan fill="#0FE0B0">Shrink</tspan>
  </text>
</svg>
'''


def main() -> None:
    ASSETS.mkdir(parents=True, exist_ok=True)
    PUBLIC.mkdir(parents=True, exist_ok=True)

    # 1. Vector SVGs (mark + full + favicon)
    mark_svg = build_logo_mark_svg()
    (ASSETS / "logo-mark.svg").write_text(mark_svg, encoding="utf-8")
    (PUBLIC / "favicon.svg").write_text(mark_svg, encoding="utf-8")
    (ASSETS / "logo-full.svg").write_text(build_logo_full_svg(), encoding="utf-8")

    # 2. Desktop / default squircle icon (1024x1024 RGBA)
    base = Image.new("RGBA", (CANVAS, CANVAS), (0, 0, 0, 0))
    d = ImageDraw.Draw(base)
    d.rounded_rectangle([0, 0, CANVAS - 1, CANVAS - 1], radius=SQUIRCLE_RADIUS * SCALE, fill=BG_COLOR)
    draw_emblem(d, FG_COLOR, pad_scale=1.0)
    icon_out = base.resize((SIZE, SIZE), Image.LANCZOS)
    icon_out.save(ASSETS / "icon.png")

    # 3. Android adaptive background (full-bleed #151A20)
    bg = Image.new("RGBA", (SIZE, SIZE), BG_COLOR)
    bg.save(ASSETS / "android-icon-bg.png")

    # 4. Android adaptive foreground (safe-zone scaled emblem on transparent)
    fg = Image.new("RGBA", (CANVAS, CANVAS), (0, 0, 0, 0))
    draw_emblem(ImageDraw.Draw(fg), FG_COLOR, pad_scale=0.68)
    fg.resize((SIZE, SIZE), Image.LANCZOS).save(ASSETS / "android-icon-fg.png")

    # 5. Android monochrome (for Android 13+ themed icons)
    mono = Image.new("RGBA", (CANVAS, CANVAS), (0, 0, 0, 0))
    draw_emblem(ImageDraw.Draw(mono), MONO_COLOR, pad_scale=0.68)
    mono.resize((SIZE, SIZE), Image.LANCZOS).save(ASSETS / "android-icon-monochrome.png")

    print("TL path:", svg_path_from_verts(TL_VERTS, TL_RADII))
    print("Generated icons & SVGs successfully.")


if __name__ == "__main__":
    main()
