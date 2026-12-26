"""Draws the PS5 home screen and launch pictures of Nuvio RS. No image generator:
only the shape of the logo, stacked like sheets of coloured glass, one soft
light from the upper left, and film grain.

    python make_art.py [width] [output folder]      (3840 for the real ones)
"""
import os
import sys

import numpy as np
from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
W = int(sys.argv[1]) if len(sys.argv) > 1 else 3840
OUT = sys.argv[2] if len(sys.argv) > 2 else HERE
H = W * 9 // 16
F = np.float32

# Unit: the height of the picture. (0, 0) is the upper left corner.
Y, X = np.meshgrid((np.arange(H, dtype=F) + 0.5) / H, (np.arange(W, dtype=F) + 0.5) / H, indexing="ij")


def triangle(cx, cy, size, corner):
    """Distance to a play triangle with round corners; negative inside."""
    # Three half planes around the centre, pointing right like the logo.
    r = size * 0.5
    normals = [(-1.0, 0.0), (0.5, np.sqrt(3) / 2), (0.5, -np.sqrt(3) / 2)]
    inner = r - corner
    verts = [(2 * inner, 0.0), (-inner, np.sqrt(3) * inner), (-inner, -np.sqrt(3) * inner)]
    px, py = X - F(cx), Y - F(cy)
    inside = np.maximum.reduce([F(nx) * px + F(ny) * py - F(inner) for nx, ny in normals])
    edge = np.full_like(px, 1e9)
    for (ax, ay), (bx, by) in zip(verts, verts[1:] + verts[:1]):
        ex, ey = bx - ax, by - ay
        t = np.clip(((px - F(ax)) * F(ex) + (py - F(ay)) * F(ey)) / F(ex * ex + ey * ey), 0, 1)
        edge = np.minimum(edge, np.hypot(px - F(ax) - t * F(ex), py - F(ay) - t * F(ey)))
    return np.where(inside < 0, inside, edge).astype(F) - F(corner)


def smooth(a, b, x):
    t = np.clip((x - F(a)) / F(b - a), 0, 1)
    return t * t * (3 - 2 * t)


def lin(hexa):
    c = np.array([int(hexa[i:i + 2], 16) / 255 for i in (0, 2, 4)], dtype=F)
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4).astype(F)


def ramp(t, stops):
    """Colours in linear light along t."""
    out = np.zeros(t.shape + (3,), dtype=F)
    pos = [p for p, _ in stops]
    for ch in range(3):
        out[..., ch] = np.interp(t, pos, [lin(c)[ch] for _, c in stops])
    return out


GLASS = [(0.00, "35D6EE"), (0.26, "1E8FE0"), (0.50, "3B4FD8"), (0.74, "8B3FE0"), (1.00, "D14BE0")]


def background():
    base = np.zeros((H, W, 3), dtype=F) + lin("08090D")
    glow = np.exp(-(((X - 1.42) / 0.75) ** 2 + ((Y - 0.42) / 0.62) ** 2))
    base += glow[..., None] * lin("1B2350") * 0.55
    return base


def sheets(img, cx, cy, size, count, step, strength=1.0):
    """Rings of the logo inside each other, the deepest one first."""
    for n in range(count):
        k = count - 1 - n  # 0 = in front
        s = size * (1 + step * k)
        d = triangle(cx + 0.020 * k * size, cy, s, s * 0.17)
        hole = triangle(cx - 0.012 * size + 0.020 * k * size, cy, s * 0.50, s * 0.095)
        ring = np.maximum(d, -hole)
        px = F(1.2 / H)
        cover = smooth(px, -px, ring)
        # The shadow it throws on what lies behind: wide, and down to the right.
        soft = F(0.085 * size)
        shade = np.exp(-np.clip(np.maximum(ring, 0), 0, None) / soft) * (1 - cover)
        img *= (1 - 0.62 * shade * strength)[..., None]
        # Colour runs with the light; every sheet further back is darker.
        u = ((X - F(cx)) * 0.42 + (Y - F(cy)) * 0.91) / F(s) * 0.62 + 0.5
        colour = ramp(np.clip(u, 0, 1), GLASS)
        depth = 0.66 ** k
        fall = 0.30 + 0.95 * np.exp(-(((X - F(cx - 0.35 * s)) ** 2 + (Y - F(cy - 0.62 * s)) ** 2) / F((0.95 * s) ** 2)))
        body = colour * (fall * depth * 0.62)[..., None]
        # Thickness: the rim catches light at the top left and loses it below.
        gy, gx = np.gradient(ring, F(1.0 / H))
        facing = np.clip(-(gx * F(-0.55) + gy * F(-0.83)) * -1, -1, 1)
        rim = np.exp(np.minimum(ring, 0) / F(0.0032 * size / 0.62)) * cover
        wide = np.exp(np.minimum(ring, 0) / F(0.030 * size / 0.62)) * cover
        body += (np.clip(facing, 0, 1) * (rim * 0.55 + wide * 0.13) * depth)[..., None] * (0.45 + colour)
        body *= (1 - np.clip(-facing, 0, 1) * wide * 0.45)[..., None]
        a = (cover * strength)[..., None]
        img = img * (1 - a) + body * a
    return img


def finish(img, name, seed):
    """Soft shoulder, grain that hides banding, sRGB."""
    img = img / (1 + img * 0.28)
    s = np.where(img <= 0.0031308, img * 12.92, 1.055 * np.maximum(img, 1e-7) ** (1 / 2.4) - 0.055)
    rng = np.random.default_rng(seed)
    fine = rng.standard_normal((H, W), dtype=F)
    # Clumps of about two pixels look like film; single pixels look like noise.
    fine = (fine + np.roll(fine, 1, 0) + np.roll(fine, 1, 1) + np.roll(fine, (1, 1), (0, 1))) * 0.5
    light = s.mean(axis=2, keepdims=True)
    s = s + fine[..., None] * (0.0028 + 0.0058 * np.sqrt(np.clip(light, 0, 1)))
    s = s + (rng.random((H, W, 3), dtype=F) - 0.5) / 255
    Image.fromarray((np.clip(s, 0, 1) * 255 + 0.5).astype(np.uint8)).save(os.path.join(OUT, name))
    print(name, W, H)


def selection():
    img = background()
    img = sheets(img, 1.235, 0.455, 0.40, 9, 0.40)
    # Room for the name and buttons of the console, and a quiet bottom edge.
    keep = smooth(-0.05, 1.02, X + 0.06 * Y)[..., None]
    img = img * keep + lin("08090D") * (1 - keep)
    low = 0.62 * smooth(0.62, 1.04, Y)[..., None]
    img = img * (1 - low) + lin("08090D") * low
    finish(img, "pic0.png", 7)


def launch():
    """What shows while the app starts: only the logo, in a pool of light."""
    img = np.zeros((H, W, 3), dtype=F) + lin("08090D")
    cx, cy = W / H / 2, 0.475
    r2 = ((X - F(cx)) / 0.62) ** 2 + ((Y - F(cy)) / 0.36) ** 2
    img += np.exp(-r2)[..., None] * lin("1C2455") * 0.34
    logo = Image.open(os.path.join(HERE, "..", "pkg", "assets", "app_logo_wordmark.png")).convert("RGBA")
    h = round(H * 0.135)
    w = round(logo.width * h / logo.height)
    logo = np.asarray(logo.resize((w, h), Image.LANCZOS), dtype=F) / 255
    x, y = round(W / 2 - w / 2), round(H * cy - h / 2)
    a = logo[..., 3:4]
    c = np.where(logo[..., :3] <= 0.04045, logo[..., :3] / 12.92, ((logo[..., :3] + 0.055) / 1.055) ** 2.4)
    part = img[y:y + h, x:x + w]
    img[y:y + h, x:x + w] = part * (1 - a) + c * a * 1.05
    finish(img, "pic1.png", 11)


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    selection()
    launch()
