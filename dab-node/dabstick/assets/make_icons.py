"""Renders the application icons from the radio emoji (U+1F4FB).

usage: python make_icons.py path/to/NotoEmoji[wght].ttf

Needs Pillow and the monochrome Noto Emoji font (SIL Open Font License):
https://fonts.google.com/noto/specimen/Noto+Emoji
"""
import pathlib
import sys

from PIL import Image, ImageDraw, ImageFont

GLYPH = "\U0001F4FB"
SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]
SUPERSAMPLE = 4

# name: (tile top colour, tile bottom colour, glyph colour)
ICONS = {
    "dabstick-gui": ((20, 184, 166), (15, 118, 110), (255, 255, 255)),
    "dabstick": ((51, 65, 85), (15, 23, 42), (74, 222, 128)),
}


def render(font_path, size, top, bottom, glyph_colour):
    big = size * SUPERSAMPLE
    gradient = Image.new("RGB", (1, big))
    for y in range(big):
        mix = y / (big - 1)
        gradient.putpixel((0, y), tuple(round(a + (b - a) * mix) for a, b in zip(top, bottom)))
    tile = gradient.resize((big, big)).convert("RGBA")
    mask = Image.new("L", (big, big), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, big - 1, big - 1), radius=big * 0.22, fill=255)
    tile.putalpha(mask)

    font = ImageFont.truetype(font_path, round(big * 0.66))
    font.set_variation_by_axes([700 if size <= 32 else 500])  # heavier strokes survive small sizes
    left, top_edge, right, bottom_edge = font.getbbox(GLYPH)
    position = ((big - (right - left)) / 2 - left, (big - (bottom_edge - top_edge)) / 2 - top_edge)
    ImageDraw.Draw(tile).text(position, GLYPH, font=font, fill=glyph_colour)
    return tile.resize((size, size), Image.LANCZOS)


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    out = pathlib.Path(__file__).parent
    for name, colours in ICONS.items():
        images = [render(sys.argv[1], size, *colours) for size in SIZES]
        images[-1].save(out / f"{name}.ico", append_images=images[:-1],
                        sizes=[(size, size) for size in SIZES])
        images[-1].save(out / f"{name}.png")
        print(f"wrote {name}.ico and {name}.png")


if __name__ == "__main__":
    main()
