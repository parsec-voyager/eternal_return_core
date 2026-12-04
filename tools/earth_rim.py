#!/usr/bin/env python3
"""earth_rim.py <both eyes' picture>...: how thick the air's blue rim is on each side of the globe, in each eye

Of a headset picture of the Earth from orbit (tools/quest_earth.sh: <out>/earth_orbit.full.png, the two eyes side by
side). The rim is the sky's (earth_sky.gdshader: the planet's air round its disc) and the globe is the tiles': drawn
from the same place they are concentric, and the rim is as thick on the left as on the right, the same in both eyes.
A sky worked out from one point for both eyes (main.gd --sky-one-eye: what a sky shader did) shows as a rim that
differs between the eyes (4 December 2026, 8,900 km up: 5 and 5 px in the left eye, 2 and 7 in the right; each eye
its own: 4 and 7 in both, the ellipsoid's own lopsidedness). A headset's own screenshot is one view and can't show it.
Needs ffmpeg."""
import statistics
import subprocess
import sys


def row(image, y, width):
    raw = subprocess.run(["ffmpeg", "-loglevel", "error", "-i", image, "-vf", f"crop={width}:1:0:{y}", "-f", "rawvideo",
                          "-pix_fmt", "rgb24", "-"], capture_output=True, check=True).stdout
    return [(raw[3 * i], raw[3 * i + 1], raw[3 * i + 2]) for i in range(width)]


def rim(pixel):
    """The air's rim: light blue, brighter than the tiles' sea beside it"""
    r, g, b = pixel
    return b > 205 and 110 < g < 205 and r < 150 and b - r > 95


def measure(image, width=4128, rows=range(760, 1360, 24)):
    out = {}
    for eye, (x0, x1) in {"left eye": (0, width // 2), "right eye": (width // 2, width)}.items():
        lefts, rights = [], []
        for y in rows:
            pixels = row(image, y, width)[x0:x1]
            # The globe's chord with its rim: the widest run that isn't space
            best, start = (0, 0, 0), None
            for i, pixel in enumerate(pixels + [(0, 0, 0)]):
                if sum(pixel) >= 70:
                    start = i if start is None else start
                elif start is not None:
                    best = max(best, (i - start, start, i))
                    start = None
            length, a, b = best
            if length < 600:
                continue
            left = right = 0
            for i in range(a, a + 60):
                if rim(pixels[i]):
                    left += 1
                elif left and i - a > 3:
                    break
            for i in range(b - 1, b - 61, -1):
                if rim(pixels[i]):
                    right += 1
                elif right and b - i > 3:
                    break
            lefts.append(left)
            rights.append(right)
        out[eye] = (statistics.median(lefts), statistics.median(rights), len(lefts)) if lefts else None
    return out


for image in sys.argv[1:]:
    for eye, found in measure(image).items():
        print(f"{image}: {eye}: " + ("no globe found" if found is None else f"rim {found[0]} px on the left, {found[1]} on the right ({found[2]} rows)"))
