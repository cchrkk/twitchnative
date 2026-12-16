"""Draws the twitchnative apps icons (purple chat bubble with a play mark)."""
from PIL import Image, ImageDraw, ImageFilter

S = 1024


def rounded_mask(size, box, radius):
    m = Image.new("L", (size, size), 0)
    ImageDraw.Draw(m).rounded_rectangle(box, radius=radius, fill=255)
    return m


def main():
    # Background: Twitch purple gradient.
    bg = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    grad = Image.new("RGBA", (S, S))
    gd = ImageDraw.Draw(grad)
    top = (145, 70, 255)
    bot = (110, 48, 224)
    for y in range(S):
        t = y / (S - 1)
        gd.line([(0, y), (S, y)], fill=(int(top[0] + (bot[0] - top[0]) * t), int(top[1] + (bot[1] - top[1]) * t), int(top[2] + (bot[2] - top[2]) * t), 255))
    mask = rounded_mask(S, (32, 32, S - 32, S - 32), 230)
    bg.paste(grad, (0, 0), mask)

    # Soft shadow under the bubble.
    shadow = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    sd = ImageDraw.Draw(shadow)
    sd.rounded_rectangle((236, 272, 820, 704), radius=130, fill=(40, 10, 90, 120))
    shadow = shadow.filter(ImageFilter.GaussianBlur(28))
    bg.alpha_composite(shadow)

    # Speech bubble.
    bub = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    bd = ImageDraw.Draw(bub)
    white = (248, 246, 255, 255)
    bd.rounded_rectangle((212, 232, 812, 692), radius=132, fill=white)
    bd.polygon([(322, 680), (292, 806), (470, 684)], fill=white)
    bg.alpha_composite(bub)

    # Play triangle in the bubble, purple.
    d = ImageDraw.Draw(bg)
    d.rounded_rectangle((390, 330, 634, 594), radius=92, fill=(122, 55, 236, 255))
    d.polygon([(478, 392), (582, 462), (478, 532)], fill=white)

    # A small live dot on the bubble's corner for character.
    d.ellipse((736, 560, 812, 636), fill=(255, 255, 255, 255))
    d.ellipse((758, 582, 790, 614), fill=(145, 70, 255, 255))

    bg.save("art/icon-1024.png")
    bg.resize((512, 512), Image.LANCZOS).save("crates/tw-app/pkg/largeIcon.png")
    bg.resize((256, 256), Image.LANCZOS).save("crates/tw-app/pkg/icon.png")
    print("icons written")


if __name__ == "__main__":
    main()
