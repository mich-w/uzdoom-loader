#!/usr/bin/env python3
"""Draw the animated art of the README (docs/art/*.gif).

The torches of the logo come from Freedoom (BSD licence, see docs/art/CREDITS.md), read from its WAD; the
lettering and the fire are drawn here. Needs Pillow, NumPy and ImageMagick.

    scripts/readme_art.py [freedoom2.wad]   docs/art/logo.gif
    scripts/readme_art.py --demo FOLDER     docs/art/demo.gif (called by scripts/screenshots.sh)
"""
import struct
import subprocess
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

OUT = Path(__file__).resolve().parent.parent / "docs" / "art"
WAD = "/usr/share/games/doom/freedoom2.wad"
BACKGROUND = (13, 10, 12)


class Wad:
    """The lumps of a WAD; graphics as images in the game's palette."""

    def __init__(self, path):
        self.data = Path(path).read_bytes()
        _, count, start = struct.unpack_from("<4sii", self.data)
        self.lumps = {}
        for i in range(count):
            pos, size, name = struct.unpack_from("<ii8s", self.data, start + 16 * i)
            self.lumps[name.rstrip(b"\0").decode("latin1").upper()] = (pos, size)
        pal = self.raw("PLAYPAL")
        self.palette = [tuple(pal[i * 3 : i * 3 + 3]) for i in range(256)]

    def raw(self, name):
        pos, size = self.lumps[name]
        return self.data[pos : pos + size]

    def patch(self, name):
        """(image, x offset, y offset) of a sprite or other picture."""
        raw = self.raw(name)
        width, height, left, top_offset = struct.unpack_from("<HHhh", raw)
        image = Image.new("RGBA", (width, height))
        pixels = image.load()
        for x in range(width):
            pos = struct.unpack_from("<I", raw, 8 + 4 * x)[0]
            top = -1
            while raw[pos] != 255:
                top = top + raw[pos] if raw[pos] <= top else raw[pos]
                length = raw[pos + 1]
                for i in range(length):
                    if top + i < height:
                        pixels[x, top + i] = self.palette[raw[pos + 3 + i]] + (255,)
                pos += length + 4
        return image, left, top_offset

    def sprite(self, name, frame):
        """A sprite frame that looks the same from all sides."""
        return self.patch(f"{name}{frame}0")


def save(name, frames, durations, scale):
    """Write a looping GIF, `scale` screen pixels per pixel, all frames with one palette."""
    size = (frames[0].width * scale, frames[0].height * scale)
    strip = Image.new("RGB", (frames[0].width, frames[0].height * len(frames)), BACKGROUND)
    for i, frame in enumerate(frames):
        strip.paste(frame, (0, i * frame.height), frame if frame.mode == "RGBA" else None)
    palette = strip.quantize(255, dither=Image.Dither.NONE)
    out = []
    for i, frame in enumerate(frames):
        image = strip.crop((0, i * frame.height, frame.width, (i + 1) * frame.height)).quantize(palette=palette, dither=Image.Dither.NONE)
        out.append(image.resize(size, Image.Resampling.NEAREST))
    OUT.mkdir(parents=True, exist_ok=True)
    path = OUT / f"{name}.gif"
    out[0].save(path, save_all=True, append_images=out[1:], duration=durations, loop=0, optimize=False)
    # Pixels that don't change become transparent, which halves the file.
    subprocess.run(["magick", path, "-layers", "OptimizeTransparency", path], check=True)
    print(f"{path.name}: {size[0]}x{size[1]}, {len(out)} frames, {path.stat().st_size // 1024} KiB")


# ---- Logo ----

# Outlines (the first polygon) and holes of the letters, 100 high.
GLYPHS = {
    "U": [[(0, 0), (28, 0), (28, 68), (35, 77), (45, 77), (52, 68), (52, 0), (80, 0), (80, 82), (63, 100), (17, 100), (0, 82)]],
    "Z": [[(0, 0), (78, 0), (78, 24), (35, 75), (78, 75), (78, 100), (0, 100), (0, 77), (42, 25), (0, 25)]],
    "D": [[(0, 0), (58, 0), (80, 21), (80, 79), (58, 100), (0, 100)], [(28, 24), (44, 24), (52, 33), (52, 67), (44, 76), (28, 76)]],
    "O": [[(18, 0), (64, 0), (82, 18), (82, 82), (64, 100), (18, 100), (0, 82), (0, 18)], [(35, 24), (47, 24), (54, 33), (54, 67), (47, 76), (35, 76), (28, 67), (28, 33)]],
    "M": [[(0, 0), (28, 0), (54, 42), (80, 0), (108, 0), (108, 100), (81, 100), (81, 45), (54, 86), (27, 45), (27, 100), (0, 100)]],
    "L": [[(0, 0), (28, 0), (28, 75), (68, 75), (68, 100), (0, 100)]],
    "A": [[(26, 0), (56, 0), (82, 100), (54, 100), (50, 82), (32, 82), (28, 100), (0, 100)], [(41, 28), (47, 62), (35, 62)]],
    "E": [[(0, 0), (68, 0), (68, 23), (28, 23), (28, 39), (60, 39), (60, 60), (28, 60), (28, 77), (68, 77), (68, 100), (0, 100)]],
    "R": [[(0, 0), (60, 0), (78, 16), (78, 47), (63, 60), (82, 100), (52, 100), (37, 65), (28, 65), (28, 100), (0, 100)], [(28, 23), (45, 23), (51, 29), (51, 38), (45, 44), (28, 44)]],
}


def lettering(text, size, top, height, flare, gap):
    """Mask of `text` centred in an image of `size`, and how far down in its letters each pixel is (0..1).
    The letters grow by `flare` towards both ends of the word."""
    over = 8
    unit = height / 100
    width = sum(max(x for x, _ in GLYPHS[c][0]) for c in text) + gap * (len(text) - 1)
    left = (size[0] / unit - width) / 2
    mask = Image.new("L", (size[0] * over, size[1] * over))
    draw = ImageDraw.Draw(mask)
    middle = size[0] / unit / 2

    def stretch(x):
        return 1 + flare * abs((x - middle) / (width / 2)) ** 1.5

    x0 = left
    for c in text:
        for k, polygon in enumerate(GLYPHS[c]):
            points = []
            for (ax, ay), (bx, by) in zip(polygon, polygon[1:] + polygon[:1]):
                for t in np.linspace(0, 1, 12, endpoint=False):
                    x, y = x0 + ax + (bx - ax) * t, ay + (by - ay) * t
                    points.append((x * unit * over, (top + y * unit * stretch(x)) * over))
            draw.polygon(points, fill=0 if k else 255)
        x0 += max(x for x, _ in GLYPHS[c][0]) + gap
    mask = np.array(mask.resize(size, Image.Resampling.BOX)) > 127
    rows, columns = np.mgrid[0 : size[1], 0 : size[0]]
    depth = (rows - top) / (height * np.vectorize(stretch)(columns / unit))
    return mask, depth.clip(0, 1)


def metal(mask, depth, stops, rng):
    """Brushed metal in the colours `stops` ((depth, colour), ...), lit from the top left."""
    at = [s[0] for s in stops]
    color = np.stack([np.interp(depth, at, [s[1][i] for s in stops]) for i in range(3)], -1)
    scratches = rng.normal(0, 7, mask.shape)
    scratches = (scratches + np.roll(scratches, 1, 1) + np.roll(scratches, 2, 1)) / 1.7
    color += scratches[..., None]
    inside = lambda dy, dx: np.roll(mask, (dy, dx), (0, 1))
    lit = mask & ~(inside(1, 0) & inside(0, 1))
    dark = mask & ~(inside(-1, 0) & inside(0, -1))
    color[lit] = color[lit] * 0.55 + np.array([255, 250, 235]) * 0.45
    color[dark] *= 0.45
    return color.clip(0, 255)


def fire_palette():
    stops = [(0, BACKGROUND), (0.16, (50, 9, 8)), (0.36, (140, 28, 8)), (0.58, (214, 82, 14)), (0.78, (240, 160, 40)), (0.93, (250, 220, 120)), (1, (255, 250, 220))]
    at = [s[0] for s in stops]
    return np.stack([np.interp(np.linspace(0, 1, 37), at, [s[1][i] for s in stops]) for i in range(3)], -1)


def fire(size, source, count, rng):
    """`count` frames (heat 0..36) of the fire effect of the PlayStation Doom: every pixel takes the heat below
    it, a little to the side and a little cooler. The same random numbers come round every `count` frames, so
    after a few rounds the fire repeats exactly: a seamless loop. Rising waves cool it unevenly, which makes
    tongues. `source`: heat of cells that always burn."""
    width, height = size
    rows, columns = np.mgrid[0:height, 0:width]
    waves = [(rng.integers(3, 15), rng.integers(1, 4), rng.uniform(0, 2 * np.pi), rng.choice([1, 2])) for _ in range(9)]
    heat = np.zeros((height, width), np.int16)
    steps = 2
    noise = rng.random((count * steps, 2, height, width))
    frames = []
    for t in range(count * 6):
        phase = 2 * np.pi * (t % count) / count
        wave = sum(np.cos(2 * np.pi * (kx * columns / width + ky * rows / height / 2) + start + rounds * phase) for kx, ky, start, rounds in waves)
        cooling = 0.52 + 0.2 * wave / np.sqrt(len(waves) / 2)
        for s in range(steps):
            side, cool = noise[t * steps % (count * steps) + s]
            heat = np.maximum(heat, source)
            below = np.vstack([heat[1:], heat[-1:]])
            moved = np.take_along_axis(below, (columns + (side * 3).astype(int) - 1) % width, 1)
            heat = np.maximum(moved - (cool < cooling).astype(np.int16), 0)
        frames.append(np.maximum(heat, source))
    assert (frames[-1] == frames[-1 - count]).all(), "the fire doesn't loop"
    return frames[-count:]


def logo(wad):
    rng = np.random.default_rng(1993)
    size = (320, 116)
    big, big_depth = lettering("UZDOOM", size, 14, 50, 0.3, 6)
    small, small_depth = lettering("LOADER", size, 84, 18, 0.0, 26)
    steel = [(0, (190, 200, 216)), (0.3, (108, 118, 138)), (0.5, (52, 52, 66)), (0.54, (120, 62, 34)), (0.8, (206, 122, 48)), (1, (250, 196, 96))]
    plate = [(0, (226, 226, 230)), (0.5, (140, 142, 150)), (0.55, (84, 84, 94)), (1, (176, 178, 186))]
    letters = np.where(big[..., None], metal(big, big_depth, steel, rng), metal(small, small_depth, plate, rng))
    mask = big | small
    shadow = np.zeros_like(mask)
    for dy in range(-2, 4):
        for dx in range(-2, 3):
            shadow |= np.roll(mask, (dy, dx), (0, 1))

    source = np.zeros((size[1], size[0]), np.int16)
    source[-1] = 36
    # The tops of the big letters burn too.
    tops = big & ~np.roll(big, 1, 0)
    tops[40:] = False
    source[tops] = 13
    torches = [wad.sprite("TRED", f)[0] for f in "ABCD"]
    palette = fire_palette()
    count = 24
    frames = []
    for t, heat in enumerate(fire(size, source, count, rng)):
        image = palette[heat // 2 * 2]
        image[shadow] = image[shadow] * 0.2
        image[mask] = letters[mask]
        frame = Image.fromarray(image.astype(np.uint8))
        for x, phase in ((2, 0), (size[0] - 23, 2)):
            torch = torches[(t // 2 + phase) % 4]
            frame.paste(torch, (x + (21 - torch.width) // 2, size[1] - torch.height + 1), torch)
        frames.append(frame)
    save("logo", frames, 80, 3)


def demo(folder):
    """docs/art/demo.gif from the frames `examples/screenshots.rs` wrote (converted to PNG)."""
    folder = Path(folder)
    durations = [int(ms) for ms in (folder / "frames.txt").read_text().split()]
    frames = [Image.open(folder / f"{i:03}.png").convert("RGB") for i in range(len(durations))]
    save("demo", frames, durations, 1)


def main():
    args = sys.argv[1:]
    if args[:1] == ["--demo"]:
        demo(args[1])
    else:
        logo(Wad(args[0] if args else WAD))


if __name__ == "__main__":
    main()
