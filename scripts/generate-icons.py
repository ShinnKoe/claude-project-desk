#!/usr/bin/env python3
"""Generate the icon set for Claude Project Desk.

Outputs:
  src-tauri/icons/icon.ico, icon.png, 32x32.png, 128x128.png, 128x128@2x.png
  src-tauri/icons/installer.ico
  src-tauri/icons/components/<name>.ico + .png
  src-tauri/icons/nsis-header.bmp, nsis-sidebar.bmp
  src/assets/icons/<name>.png + logo.png

Requires: Pillow (`python -m pip install pillow`).
"""
from __future__ import annotations

import math
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parent.parent
TAURI_ICONS = ROOT / "src-tauri" / "icons"
COMPONENTS_DIR = TAURI_ICONS / "components"
FRONTEND_ICONS = ROOT / "src" / "assets" / "icons"
ASSETS = ROOT / "src" / "assets"

S = 512  # master size for crisp downscaling
ICO_SIZES = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]


def font(size: int, bold: bool = True) -> ImageFont.FreeTypeFont:
    candidates = [
        r"C:\Windows\Fonts\segoeuib.ttf" if bold else r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arialbd.ttf" if bold else r"C:\Windows\Fonts\arial.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
    ]
    for candidate in candidates:
        if Path(candidate).exists():
            return ImageFont.truetype(candidate, size)
    return ImageFont.load_default()


def hex_rgb(value: str) -> tuple[int, int, int]:
    value = value.lstrip("#")
    return tuple(int(value[i : i + 2], 16) for i in (0, 2, 4))  # type: ignore[return-value]


def lerp(a: float, b: float, t: float) -> float:
    return a + (b - a) * t


def gradient_background(c1: str, c2: str, angle: str = "diag") -> Image.Image:
    a = hex_rgb(c1)
    b = hex_rgb(c2)
    img = Image.new("RGB", (S, S))
    px = img.load()
    for y in range(S):
        for x in range(S):
            if angle == "diag":
                t = (x + y) / (2 * S)
            elif angle == "vertical":
                t = y / S
            else:
                t = x / S
            # soft S-curve for a richer gradient
            t = t * t * (3 - 2 * t)
            px[x, y] = (
                int(lerp(a[0], b[0], t)),
                int(lerp(a[1], b[1], t)),
                int(lerp(a[2], b[2], t)),
            )
    return img


def rounded_mask(radius: int = 108, inset: int = 14) -> Image.Image:
    mask = Image.new("L", (S, S), 0)
    d = ImageDraw.Draw(mask)
    d.rounded_rectangle((inset, inset, S - inset, S - inset), radius=radius, fill=255)
    return mask


def base_icon(c1: str, c2: str, glyph: str, glyph_size: int = 250, glyph_c: str = "#ffffff", y_offset: int = 0) -> Image.Image:
    bg = gradient_background(c1, c2)
    # soft highlight in top-left
    sheen = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    sd = ImageDraw.Draw(sheen)
    sd.ellipse((-120, -190, 320, 220), fill=(255, 255, 255, 38))
    bg = Image.alpha_composite(bg.convert("RGBA"), sheen.filter(ImageFilter.GaussianBlur(40)))
    inner = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(inner)
    f = font(glyph_size)
    bbox = d.textbbox((0, 0), glyph, font=f)
    tw, th = bbox[2] - bbox[0], bbox[3] - bbox[1]
    tx = (S - tw) / 2 - bbox[0]
    ty = (S - th) / 2 - bbox[1] + y_offset
    # subtle drop shadow under glyph
    d.text((tx, ty + 10), glyph, font=f, fill=(0, 0, 0, 70))
    d.text((tx, ty), glyph, font=f, fill=glyph_c)
    # thin inner border
    d.rounded_rectangle((20, 20, S - 20, S - 20), radius=102, outline=(255, 255, 255, 44), width=4)
    out = Image.alpha_composite(bg, inner)
    out.putalpha(rounded_mask())
    return out


def draw_spark(d: ImageDraw.ImageDraw, cx: float, cy: float, r: float, fill: str | tuple, rays: int = 6, width: float = 0) -> None:
    """Draw an asterisk-like spark (Claude-style sunburst)."""
    for i in range(rays):
        angle = math.pi * i / rays + (math.pi / 6 if rays == 6 else 0)
        x1 = cx + math.cos(angle) * r
        y1 = cy + math.sin(angle) * r
        x2 = cx - math.cos(angle) * r
        y2 = cy - math.sin(angle) * r
        if width:
            d.line((x1, y1, x2, y2), fill=fill, width=int(width))
        else:
            d.line((x1, y1, x2, y2), fill=fill, width=int(r * 0.22))
    rr = r * 0.34
    d.ellipse((cx - rr, cy - rr, cx + rr, cy + rr), fill=fill)


def app_icon() -> Image.Image:
    bg = gradient_background("#7c5cff", "#18c8f5")
    sheen = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    sd = ImageDraw.Draw(sheen)
    sd.ellipse((-140, -200, 320, 220), fill=(255, 255, 255, 44))
    bg = Image.alpha_composite(bg.convert("RGBA"), sheen.filter(ImageFilter.GaussianBlur(46)))
    layer = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    # Big C
    f = font(300)
    bbox = d.textbbox((0, 0), "C", font=f)
    tx = 150 - bbox[0]
    ty = (S - (bbox[3] - bbox[1])) / 2 - bbox[1] + 4
    d.text((tx + 2, ty + 12), "C", font=f, fill=(8, 12, 30, 80))
    d.text((tx, ty), "C", font=f, fill=(255, 255, 255, 255))
    # Spark top-right
    draw_spark(d, 390, 150, 68, "#ffd6a3", rays=6, width=26)
    draw_spark(d, 390, 150, 21, "#ffffff", rays=6, width=16)
    # Code line accent bottom-right
    f2 = font(74)
    d.text((308, 336), "</>", font=f2, fill=(255, 255, 255, 228))
    d.rounded_rectangle((20, 20, S - 20, S - 20), radius=102, outline=(255, 255, 255, 50), width=4)
    out = Image.alpha_composite(bg, layer)
    out.putalpha(rounded_mask())
    return out


def component_icon(kind: str) -> Image.Image:
    if kind == "claude":
        img = base_icon("#f3a17c", "#c65f3f", "", y_offset=0)
        layer = Image.new("RGBA", (S, S), (0, 0, 0, 0))
        d = ImageDraw.Draw(layer)
        draw_spark(d, 256, 262, 148, (0, 0, 0, 55), rays=6, width=44)
        draw_spark(d, 256, 252, 148, "#ffffff", rays=6, width=42)
        draw_spark(d, 256, 252, 42, "#ffffff", rays=6, width=26)
        out = Image.alpha_composite(img, layer)
        out.putalpha(rounded_mask())
        return out
    if kind == "studio":
        return base_icon("#2f7cf6", "#22b8f0", "</>", 176, y_offset=4)
    if kind == "git":
        img = base_icon("#12a67c", "#54d68b", "")
        layer = Image.new("RGBA", (S, S), (0, 0, 0, 0))
        d = ImageDraw.Draw(layer)
        w = 34
        # branch graph
        d.line((196, 150, 196, 370), fill=(255, 255, 255, 230), width=w)
        d.arc((196, 214, 352, 370), start=270, end=360, fill=(255, 255, 255, 230), width=w)
        d.line((316, 292, 316, 342), fill=(255, 255, 255, 230), width=w)
        for cx, cy in ((196, 138), (196, 382), (316, 342)):
            d.ellipse((cx - 48, cy - 48, cx + 48, cy + 48), fill=(255, 255, 255, 240))
            d.ellipse((cx - 20, cy - 20, cx + 20, cy + 20), fill=(16, 140, 105, 255))
        out = Image.alpha_composite(img, layer)
        out.putalpha(rounded_mask())
        return out
    if kind == "download":
        img = base_icon("#0ea5c4", "#38bdf8", "")
        layer = Image.new("RGBA", (S, S), (0, 0, 0, 0))
        d = ImageDraw.Draw(layer)
        d.line((256, 128, 256, 316), fill=(255, 255, 255, 240), width=44)
        d.line((166, 240, 256, 332, 346, 240), fill=(255, 255, 255, 240), width=44, joint="curve")
        d.line((152, 392, 360, 392), fill=(255, 255, 255, 240), width=38)
        out = Image.alpha_composite(img, layer)
        out.putalpha(rounded_mask())
        return out
    if kind == "profile":
        img = base_icon("#8b5cf6", "#d946ef", "")
        layer = Image.new("RGBA", (S, S), (0, 0, 0, 0))
        d = ImageDraw.Draw(layer)
        d.ellipse((184, 110, 328, 254), fill=(255, 255, 255, 240))
        d.pieslice((116, 276, 396, 560), start=180, end=360, fill=(255, 255, 255, 240))
        out = Image.alpha_composite(img, layer)
        out.putalpha(rounded_mask())
        return out
    if kind == "terminal":
        return base_icon("#1f2937", "#475569", ">_", 236, y_offset=2)
    if kind == "search":
        img = base_icon("#db2777", "#fb7185", "")
        layer = Image.new("RGBA", (S, S), (0, 0, 0, 0))
        d = ImageDraw.Draw(layer)
        d.ellipse((128, 112, 336, 320), outline=(255, 255, 255, 240), width=42)
        d.line((318, 304, 406, 392), fill=(255, 255, 255, 240), width=50)
        out = Image.alpha_composite(img, layer)
        out.putalpha(rounded_mask())
        return out
    if kind == "history":
        img = base_icon("#d97706", "#fbbf24", "")
        layer = Image.new("RGBA", (S, S), (0, 0, 0, 0))
        d = ImageDraw.Draw(layer)
        d.ellipse((116, 116, 396, 396), outline=(255, 255, 255, 240), width=36)
        d.line((256, 176, 256, 264, 324, 296), fill=(255, 255, 255, 240), width=34, joint="curve")
        out = Image.alpha_composite(img, layer)
        out.putalpha(rounded_mask())
        return out
    if kind == "settings":
        img = base_icon("#64748b", "#94a3b8", "")
        layer = Image.new("RGBA", (S, S), (0, 0, 0, 0))
        d = ImageDraw.Draw(layer)
        cx = cy = 256
        for i in range(8):
            ang = math.pi * i / 4
            x1, y1 = cx + math.cos(ang) * 118, cy + math.sin(ang) * 118
            x2, y2 = cx + math.cos(ang) * 178, cy + math.sin(ang) * 178
            d.line((x1, y1, x2, y2), fill=(255, 255, 255, 240), width=46)
        d.ellipse((cx - 146, cy - 146, cx + 146, cy + 146), fill=(255, 255, 255, 240))
        d.ellipse((cx - 62, cy - 62, cx + 62, cy + 62), fill=(92, 110, 136, 255))
        out = Image.alpha_composite(img, layer)
        out.putalpha(rounded_mask())
        return out
    raise ValueError(kind)


def save_png(img: Image.Image, path: Path, size: int) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    img.resize((size, size), Image.Resampling.LANCZOS).save(path)


def save_ico(img: Image.Image, path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    img.save(path, format="ICO", sizes=ICO_SIZES)


def make_bmp(img: Image.Image, size: tuple[int, int], path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    img.convert("RGB").save(path, format="BMP")


def make_nsis_images(app: Image.Image) -> None:
    # Header 150x57
    header = Image.new("RGB", (150, 57), (11, 13, 18))
    hd = ImageDraw.Draw(header)
    for x in range(150):
        t = x / 150
        hd.line((x, 0, x, 57), fill=(int(15 + 18 * t), int(17 + 10 * t), int(28 + 32 * t)))
    hd.rectangle((0, 54, 150, 57), fill=(124, 92, 255))
    header.paste(app.resize((40, 40), Image.Resampling.LANCZOS), (10, 7), app.resize((40, 40), Image.Resampling.LANCZOS))
    hd.text((58, 13), "Claude Project Desk", font=font(10), fill=(255, 255, 255))
    hd.text((58, 31), "Studio + Claude", font=font(8, bold=False), fill=(179, 190, 220))
    header.save(TAURI_ICONS / "nsis-header.bmp", format="BMP")

    # Sidebar 164x314
    side = Image.new("RGB", (164, 314), (9, 11, 17))
    sd = ImageDraw.Draw(side)
    for y in range(314):
        t = y / 314
        col = (int(13 + 22 * t), int(14 + 10 * t), int(26 + 42 * t))
        sd.line((0, y, 164, y), fill=col)
    # glow accents
    glow = Image.new("RGBA", (164, 314), (0, 0, 0, 0))
    gd = ImageDraw.Draw(glow)
    gd.ellipse((-70, -60, 130, 140), fill=(124, 92, 255, 90))
    gd.ellipse((70, 200, 250, 390), fill=(24, 200, 245, 70))
    side = Image.alpha_composite(side.convert("RGBA"), glow.filter(ImageFilter.GaussianBlur(28))).convert("RGB")
    sd = ImageDraw.Draw(side)
    logo = app.resize((92, 92), Image.Resampling.LANCZOS)
    side.paste(logo, (36, 46), logo)
    sd.text((20, 162), "CLAUDE", font=font(22), fill=(255, 255, 255))
    sd.text((20, 190), "PROJECT DESK", font=font(16), fill=(170, 190, 255))
    sd.rounded_rectangle((20, 226, 144, 228), radius=1, fill=(124, 92, 255))
    sd.text((20, 242), "Studio code + Claude", font=font(10, bold=False), fill=(200, 210, 235))
    sd.text((20, 260), "Tự đăng nhập. Tự chat.", font=font(10, bold=False), fill=(150, 165, 200))
    sd.text((20, 286), "v0.2.7-beta.1", font=font(9, bold=False), fill=(110, 124, 160))
    side.save(TAURI_ICONS / "nsis-sidebar.bmp", format="BMP")


def main() -> None:
    TAURI_ICONS.mkdir(parents=True, exist_ok=True)
    COMPONENTS_DIR.mkdir(parents=True, exist_ok=True)
    FRONTEND_ICONS.mkdir(parents=True, exist_ok=True)

    app = app_icon()
    save_ico(app, TAURI_ICONS / "icon.ico")
    save_ico(app, TAURI_ICONS / "installer.ico")
    save_png(app, TAURI_ICONS / "icon.png", 512)
    save_png(app, TAURI_ICONS / "32x32.png", 32)
    save_png(app, TAURI_ICONS / "128x128.png", 128)
    save_png(app, TAURI_ICONS / "128x128@2x.png", 256)
    save_png(app, ASSETS / "logo.png", 256)
    save_png(app, ASSETS / "logo-64.png", 64)
    make_nsis_images(app)

    components = ["studio", "claude", "git", "download", "profile", "terminal", "search", "history", "settings"]
    for name in components:
        img = component_icon(name)
        save_ico(img, COMPONENTS_DIR / f"{name}.ico")
        save_png(img, COMPONENTS_DIR / f"{name}.png", 256)
        save_png(img, FRONTEND_ICONS / f"{name}.png", 128)

    print("Icons generated:")
    for path in sorted(TAURI_ICONS.rglob("*")):
        if path.is_file():
            print(" -", path.relative_to(ROOT))


if __name__ == "__main__":
    main()
