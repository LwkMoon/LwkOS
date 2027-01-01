#!/usr/bin/env python3
"""Draws the sign of LwkMoon for the places that need a picture: the start menu, the start of the PC and the installer.

It is the one of shell/src/mark.rs. Needs Pillow. Run it from anywhere, it writes into iso/.
"""
import base64, io, pathlib, re
from PIL import Image, ImageChops, ImageDraw, ImageFilter

HERE = pathlib.Path(__file__).resolve().parent.parent / "iso"
SHARE = HERE / "config/includes.chroot/usr/share"
AMBER, CREAM, GOLD, DEEP, TILE = (244, 200, 119), (255, 227, 176), (233, 162, 61), (214, 142, 48), (27, 25, 22)
MORE = 6
CUT, SHADE, LIGHT, GLOW = (0.46, -0.30, 0.86), (0.36, -0.20, 0.93), (0.261, -0.978, 1.348), (0.337, -0.435, 0.272)
# Tip, handle, tip, and so on around the star.
STAR = [(0.538, -0.697), (0.555, -0.398), (0.754, -0.252), (0.508, -0.177), (0.358, 0.153), (0.354, -0.210), (0.160, -0.378), (0.401, -0.431)]


def parts(size, r, middle=None):
    """Masks at MORE times the size: crescent, shade, light, star and what glows of it."""
    n = size * MORE
    cx, cy = (v * MORE for v in (middle or (size / 2, size / 2)))
    r *= MORE

    def disc(place):
        x, y, own = place
        mask = Image.new("L", (n, n))
        ImageDraw.Draw(mask).ellipse([cx + (x - own) * r, cy + (y - own) * r, cx + (x + own) * r, cy + (y + own) * r], fill=255)
        return mask

    way = []
    for i in range(0, 8, 2):
        a, b, c = STAR[i], STAR[i + 1], STAR[(i + 2) % 8]
        for k in range(40):
            t = k / 40
            way.append(tuple(m + r * ((1 - t) ** 2 * a[j] + 2 * t * (1 - t) * b[j] + t * t * c[j]) for j, m in enumerate((cx, cy))))
    star = Image.new("L", (n, n))
    ImageDraw.Draw(star).polygon(way, fill=255)
    moon = ImageChops.subtract(disc((0, 0, 1)), disc(CUT))
    return moon, disc(SHADE), disc(LIGHT), star, ImageChops.multiply(star, disc(GLOW))


def small(mask, size):
    return mask.resize((size, size), Image.LANCZOS)


def sign(size, r, middle=None, full=1.0, star=1.0, glow=0.5):
    """`full` is how far the gold has risen, `star` how bright its star is."""
    moon, shade, light, own, lit = parts(size, r, middle)
    n = size * MORE
    color = Image.new("RGB", (n, n), AMBER)
    color.paste(CREAM, (0, 0), light)
    color.paste(DEEP, (0, 0), shade)
    color.paste(GOLD, (0, 0), ImageChops.multiply(shade, light))
    color.paste(GOLD, (0, 0), own)
    color.paste(CREAM, (0, 0), lit)
    cy = (middle or (size / 2, size / 2))[1]
    level = Image.new("L", (n, n))
    ImageDraw.Draw(level).rectangle([0, round((cy + r - 2 * r * full) * MORE), n, n], fill=255 if full > 0 else 0)
    seen = ImageChops.lighter(ImageChops.multiply(moon, level), own.point(lambda v: round(v * star)))
    out = Image.new("RGBA", (size, size), GOLD + (0,))
    if glow:
        soft = small(seen, size).filter(ImageFilter.GaussianBlur(r * 0.1))
        out.putalpha(soft.point(lambda v: round(v * glow)))
    if full < 1 or star < 1:
        line = ImageChops.lighter(rim(moon), rim(own))
        edge = Image.new("RGBA", (size, size), AMBER + (0,))
        edge.putalpha(small(line, size).point(lambda v: round(v * 0.55)))
        out = Image.alpha_composite(out, edge)
    body = color.resize((size, size), Image.LANCZOS).convert("RGBA")
    body.putalpha(small(seen, size))
    return Image.alpha_composite(out, body)


def rim(mask):
    """A thin line along the edge, on the inside."""
    return ImageChops.subtract(mask, mask.filter(ImageFilter.MinFilter(MORE + 1)))


def main():
    start = SHARE / "plymouth/themes/lwk"
    for i in range(33):
        # The moon fills up, and then its star lights up.
        sign(200, 80, full=min(1, i / 27), star=max(0, min(1, (i - 27) / 5))).save(start / f"moon-{i}.png", optimize=True)
    brand = HERE / "config/includes.chroot/etc/calamares/branding/lwkos"
    sign(256, 102).save(brand / "moon.png", optimize=True)
    sign(220, 88).save(brand / "welcome.png", optimize=True)
    menu = Image.open(SHARE / "grub/themes/lwk/background.png").convert("RGB")
    place = Image.new("RGB", (300, 300), menu.getpixel((5, 5)))
    own = sign(300, 81)
    place.paste(own, (0, 0), own)
    menu.paste(place, (960 - 150, 290 - 150))
    menu.save(SHARE / "grub/themes/lwk/background.png", optimize=True)
    icon = SHARE / "icons/hicolor/128x128/apps/lwk-install.png"
    plate = Image.new("RGBA", (128 * MORE, 128 * MORE))
    ImageDraw.Draw(plate).rounded_rectangle([6 * MORE, 6 * MORE, 122 * MORE, 122 * MORE], 30 * MORE, fill=TILE + (255,), outline=(44, 39, 32, 255), width=2 * MORE)
    plate = plate.resize((128, 128), Image.LANCZOS)
    Image.alpha_composite(plate, sign(128, 37)).save(icon, optimize=True)
    splash, data = HERE / "boot/splash.svg", io.BytesIO()
    sign(150, 60).save(data, "PNG", optimize=True)
    text = splash.read_text()
    splash.write_text(re.sub(r'base64,[^"]+', "base64," + base64.b64encode(data.getvalue()).decode(), text), newline="\n")


if __name__ == "__main__":
    main()
