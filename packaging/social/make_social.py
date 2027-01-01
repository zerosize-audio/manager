"""Draws the repository's social card (GitHub's social preview, 1280 x 640).

Run from the repository root: python3 packaging/social/make_social.py
Reads docs/social-app.png and assets/icon/icon.png; writes docs/social.png.

docs/social-app.png is the synth list with nothing installed and no version numbers, so the
card doesn't go stale with every release: run the manager with
ZEROSIZE_MANAGER_NO_VERSIONS=1 in a 1200 x 860 window and take a screenshot.
Upload it in the repository's Settings > General > Social preview.
"""
from PIL import Image, ImageDraw, ImageFilter, ImageFont

W, H = 1280, 640
K = 2  # supersample
INK = (10, 10, 12)
INK2 = (60, 63, 70)
MUTED = (140, 144, 152)
ACCENT = (255, 122, 61)
WHITE = (255, 255, 255)


def font(mono, size, weight):
    name = "GeistMono" if mono else "Geist"
    f = ImageFont.truetype(f"assets/fonts/{name}-VariableFont_wght.ttf", round(size * K))
    f.set_variation_by_axes([weight])
    return f


def spaced(d, xy, text, f, fill, spacing):
    """Text with extra letter spacing, as the app's monospace captions."""
    x, y = xy
    for ch in text:
        d.text((x, y), ch, font=f, fill=fill)
        x += d.textlength(ch, font=f) + spacing * K
    return x


def wrap(d, text, f, width):
    lines, line = [], ""
    for word in text.split():
        trial = f"{line} {word}".strip()
        if d.textlength(trial, font=f) <= width * K:
            line = trial
        else:
            lines.append(line)
            line = word
    return lines + [line]


img = Image.new("RGB", (W * K, H * K), WHITE)
d = ImageDraw.Draw(img)
s = lambda v: round(v * K)  # noqa: E731

# The app, bleeding off the right and bottom edges, on a soft shadow.
shot = Image.open("docs/social-app.png").convert("RGB")
sw = s(790)
shot = shot.resize((sw, round(shot.height * sw / shot.width)), Image.LANCZOS)
sx, sy = s(600), s(96)
radius = s(18)
mask = Image.new("L", shot.size, 0)
ImageDraw.Draw(mask).rounded_rectangle((0, 0, *shot.size), radius=radius, fill=255)
shadow = Image.new("L", img.size, 0)
ImageDraw.Draw(shadow).rounded_rectangle(
    (sx, sy + s(14), sx + shot.width, sy + shot.height + s(14)), radius=radius, fill=60
)
shadow = shadow.filter(ImageFilter.GaussianBlur(s(28)))
img.paste(Image.new("RGB", img.size, INK), (0, 0), shadow)
img.paste(shot, (sx, sy), mask)
d.rounded_rectangle(
    (sx, sy, sx + shot.width, sy + shot.height), radius=radius, outline=(222, 223, 226), width=s(1)
)

# The left column.
x = s(72)
icon = Image.open("assets/icon/icon.png").convert("RGBA").resize((s(84), s(84)), Image.LANCZOS)
img.paste(icon, (x - s(8), s(64)), icon)
spaced(d, (x + s(92), s(94)), "ZEROSIZE", font(True, 19, 500), INK, 6)

title = font(False, 72, 600)
d.text((x, s(218)), "Zerosize", font=title, fill=INK)
d.text((x, s(300)), "Audio", font=title, fill=INK)

body = font(False, 25, 400)
y = s(408)
for line in wrap(d, "Installs and updates every zerosize-audio synth on your computer.", body, 470):
    d.text((x, y), line, font=body, fill=INK2)
    y += s(37)

cap = font(True, 15, 500)
d.ellipse((x, s(553), x + s(10), s(563)), fill=ACCENT)
spaced(d, (x + s(24), s(547)), "MACOS · WINDOWS · LINUX", cap, INK2, 4)
spaced(d, (x + s(24), s(577)), "VST3 · CLAP · AU", cap, MUTED, 4)

img.resize((W, H), Image.LANCZOS).save("docs/social.png", optimize=True)
