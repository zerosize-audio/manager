"""Draws the app icon: a bold zero, dead centre on a white squircle.

Run from the repository root: python3 packaging/icon/make_icon.py
Writes assets/icon/icon.png (window icon), icon.ico (Windows) and icon.icns (macOS).
"""
from PIL import Image, ImageDraw, ImageFont

S = 1024
INK = (10, 10, 12, 255)
WHITE = (255, 255, 255, 255)


def squircle(size, inset, radius):
    m = Image.new("L", (size, size), 0)
    ImageDraw.Draw(m).rounded_rectangle(
        (inset, inset, size - inset - 1, size - inset - 1), radius=radius, fill=255
    )
    return m


def draw(size=S):
    k = 4  # supersample
    n = size * k
    img = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    # macOS icon grid: the tile is ~80% of the canvas.
    inset = round(n * 0.098)
    tile = squircle(n, inset, round(n * 0.18))
    img.paste(WHITE, (0, 0), tile)
    d = ImageDraw.Draw(img)
    # A hairline edge so the white tile reads on white backgrounds.
    d.rounded_rectangle(
        (inset, inset, n - inset - 1, n - inset - 1),
        radius=round(n * 0.18),
        outline=(10, 10, 12, 40),
        width=max(1, round(n * 0.004)),
    )
    font = ImageFont.truetype("assets/fonts/Geist-VariableFont_wght.ttf", round(n * 0.56))
    font.set_variation_by_axes([600])
    # Centre the glyph's ink, not its advance box.
    box = d.textbbox((0, 0), "0", font=font)
    w, h = box[2] - box[0], box[3] - box[1]
    cx, cy = n / 2, n / 2
    d.text((cx - w / 2 - box[0], cy - h / 2 - box[1]), "0", font=font, fill=INK)
    return img.resize((size, size), Image.LANCZOS)


big = draw()
big.save("assets/icon/icon.png")
big.resize((256, 256), Image.LANCZOS).save("assets/icon/icon-256.png")
big.save("assets/icon/icon.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
big.save("assets/icon/icon.icns")
