#!/usr/bin/env python3
"""Generate crisp 1024x1024 DropShrink app icon layers (desktop + Android adaptive)."""
from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / "assets"

SIZE = 1024
SCALE = 4
CANVAS = SIZE * SCALE

BG_COLOR = (21, 26, 32, 255)      # #151A20
FG_COLOR = (61, 249, 202, 255)    # #3DF9CA
MONO_COLOR = (255, 255, 255, 255)


def draw_emblem(draw: ImageDraw.ImageDraw, color: tuple[int, int, int, int], pad_scale: float = 1.0) -> None:
    """Draw the 4 inward compression chevrons + center core."""
    def pt(x: float, y: float) -> tuple[float, float]:
        cx = CANVAS / 2.0
        nx = cx + (x * SCALE - cx) * pad_scale
        ny = cx + (y * SCALE - cx) * pad_scale
        return (nx, ny)

    def r_rect(x0: float, y0: float, x1: float, y1: float, rad: float) -> None:
        p0 = pt(x0, y0)
        p1 = pt(x1, y1)
        draw.rounded_rectangle([p0[0], p0[1], p1[0], p1[1]], radius=rad * SCALE * pad_scale, fill=color)

    # 4 corner L-chevron blocks (outer corner rounded, inner notch pointing inward)
    # Top-left
    draw.polygon([pt(180, 180), pt(430, 180), pt(452, 325), pt(325, 325), pt(325, 452), pt(180, 430)], fill=color)
    # Top-right
    draw.polygon([pt(844, 180), pt(594, 180), pt(572, 325), pt(699, 325), pt(699, 452), pt(844, 430)], fill=color)
    # Bottom-left
    draw.polygon([pt(180, 844), pt(430, 844), pt(452, 699), pt(325, 699), pt(325, 572), pt(180, 594)], fill=color)
    # Bottom-right
    draw.polygon([pt(844, 844), pt(594, 844), pt(572, 699), pt(699, 699), pt(699, 572), pt(844, 594)], fill=color)

    # Soften outer corners of each chevron
    r_rect(180, 180, 430, 325, 38)
    r_rect(180, 180, 325, 430, 38)
    r_rect(594, 180, 844, 325, 38)
    r_rect(699, 180, 844, 430, 38)
    r_rect(180, 699, 430, 844, 38)
    r_rect(180, 594, 325, 844, 38)
    r_rect(594, 699, 844, 844, 38)
    r_rect(699, 594, 844, 844, 38)

    # Center compressed core
    r_rect(444, 444, 580, 580, 34)


def main() -> None:
    ASSETS.mkdir(parents=True, exist_ok=True)

    # 1. Desktop / default squircle icon (1024x1024 RGBA)
    base = Image.new("RGBA", (CANVAS, CANVAS), (0, 0, 0, 0))
    d = ImageDraw.Draw(base)
    d.rounded_rectangle([0, 0, CANVAS - 1, CANVAS - 1], radius=224 * SCALE, fill=BG_COLOR)
    draw_emblem(d, FG_COLOR, pad_scale=1.0)
    icon_out = base.resize((SIZE, SIZE), Image.LANCZOS)
    icon_out.save(ASSETS / "icon.png")

    # 2. Android adaptive background (full-bleed #151A20)
    bg = Image.new("RGBA", (SIZE, SIZE), BG_COLOR)
    bg.save(ASSETS / "android-icon-bg.png")

    # 3. Android adaptive foreground (safe-zone scaled emblem on transparent)
    fg = Image.new("RGBA", (CANVAS, CANVAS), (0, 0, 0, 0))
    draw_emblem(ImageDraw.Draw(fg), FG_COLOR, pad_scale=0.72)
    fg.resize((SIZE, SIZE), Image.LANCZOS).save(ASSETS / "android-icon-fg.png")

    # 4. Android monochrome (for themed icons on Android 13+)
    mono = Image.new("RGBA", (CANVAS, CANVAS), (0, 0, 0, 0))
    draw_emblem(ImageDraw.Draw(mono), MONO_COLOR, pad_scale=0.72)
    mono.resize((SIZE, SIZE), Image.LANCZOS).save(ASSETS / "android-icon-monochrome.png")

    print("Generated assets/icon.png, android-icon-bg.png, android-icon-fg.png, android-icon-monochrome.png")


if __name__ == "__main__":
    main()
