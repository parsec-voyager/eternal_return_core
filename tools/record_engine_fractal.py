"""Golden vectors for the engine's fractal module (an endless digit fractal: the add-on's fractal.py, with what it
takes of endless.py), from the add-on's Python on an endless fractal map's file: its settings, the exact settings
(endless.exact()), each level's base for a few anchors (the map's, after loops down and up, a deep one, a negative
one), which cells are alive, top_level(), the shapes' closest points, searches (from the map's camera and random
points, then nearer and nearer what's drawn, with and without a guess), crossings, level_range(), whole level builds
(their frames and every point the add-on writes), keep_background() and choose_digit(), and a flight: the add-on's own
calls (endless.prepare(), fractal.closest_point(), endless.scale_anchor() on loops down and then up past the start,
where its random digits are made up, endless.shift_anchor() on recenters, fractal.refresh() after each) with its random
digits recorded, each step's anchor, horizon, the levels built (frame, count, a digest of what's written) and the levels
held after.

    Blender -b <map.blend> --python-expr "import sys; sys.dont_write_bytecode=True" \\
        --python tools/record_engine_fractal.py -- <out.json> [<name>]

The add-on's modules come from $ETERNAL_RETURN (its eternal_return/ folder), else ~/workspaces/eternal_tide_blender's. The map
file is only read: its level objects are written in memory and nothing is saved. Floats as their 64 bits, whole
numbers of any size in decimal, fractions as [numerator, denominator]. A level's points as the add-on writes them
(float32: the cells' centers, their parents', both colors), digested: their float32 words w_j (per point x, y, z, the
parent's x, y, z, the color's r, g, b, a, the parent's) summed as w_j (j + 1) 0x9E3779B97F4A7C15 mod 2^64; three builds'
first points kept word for word too.
"""
import importlib
import json
import math
import os
import random
import struct
import sys
import types
from fractions import Fraction

import bpy
import mathutils
import numpy as np

arguments = sys.argv[sys.argv.index("--") + 1:]
out = arguments[0]
package = types.ModuleType("eternal_return")
package.__path__ = [os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender/eternal_return"))]
sys.modules["eternal_return"] = package
fractal = importlib.import_module("eternal_return.fractal")
endless = importlib.import_module("eternal_return.endless")

bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
B = lambda a: [bits(x) for x in np.asarray(a, dtype=float).ravel()]
frac = lambda x: [str(Fraction(x).numerator), str(Fraction(x).denominator)]
rng = random.Random(20261204)
np_rng = np.random.default_rng(20261204)

name = arguments[1] if len(arguments) > 1 else next(o.name for o in bpy.data.objects if fractal.is_fractal(o))
obj = bpy.data.objects[name]
assert all(abs(obj.matrix_world[i][j] - (i == j)) == 0 for i in range(4) for j in range(4)), "the map's object at the origin"
settings = obj[endless.PROPERTY].to_dict()
settings["fractal"] = {k: v for k, v in settings["fractal"].items() if k != "eye"}
settings = json.loads(json.dumps(settings, default=lambda v: list(v)))
f = int(settings["factor"])
step = endless.exact(settings["step"])
start_anchor = endless.get_anchor(obj)
start_horizon = obj.get(endless.HORIZON)
camera_obj = bpy.context.scene.drone_rig.camera if hasattr(bpy.context.scene, "drone_rig") else None
camera_obj = camera_obj or bpy.data.objects["Drone_Camera"]
start = np.array(camera_obj.matrix_world.translation, dtype=np.float64)
config = json.loads(obj["scaling_config"].as_string())
tally = {}


def count(kind, what):
    tally.setdefault(kind, {}).setdefault(str(what), 0)
    tally[kind][str(what)] += 1


def set_anchor(anchor):
    endless.set_anchor(obj, tuple(anchor))
    return fractal.Lattice(obj)


def float32(v):
    """A point as Blender's mathutils keeps it (float32), and as float64 again"""
    return np.array(mathutils.Vector([float(x) for x in v]), dtype=np.float64)


# ----- the exact settings -----
values = [settings["step"], settings["fractal"]["cell"], settings["fractal"]["window"], settings["fractal"]["finest"],
          0.035, 1e-5, 2.0 ** -16, 123.456, 1 / 3, 0.1, 1e300, 5e-324, -2.5, 0.0, 1e22, 1e23, 9007199254740993.0,
          395.3581848144531, -313.9300537109375]
values += [rng.uniform(-1e4, 1e4) for _ in range(20)] + [math.ldexp(rng.random(), rng.randrange(-60, 60)) for _ in range(20)]
exacts = [[bits(v), frac(endless.exact(v))] for v in values]

# ----- the anchors: the map's, after loops down and up, a deep one, a negative one, the lattice's origin -----
deep = tuple(a * f ** 40 + rng.randrange(f ** 30) for a in start_anchor)
anchors = [start_anchor, tuple(a * f ** 5 for a in start_anchor), deep,
           tuple(divmod(a, f ** 3)[0] for a in start_anchor),
           (-start_anchor[0], start_anchor[1], -start_anchor[2] - 17), (0, 0, 0)]
anchor_texts = [" ".join(hex(a) for a in anchor) for anchor in anchors]

# ----- each anchor's bases, alive cells, top levels -----
bases, alive, top_levels, tops = [], [], [], []
for which, anchor in enumerate(anchors):
    lat = set_anchor(anchor)
    for level in list(range(-20, 9)) + [30, 61, 100]:
        index, into, into_f = lat.base(level)
        bases.append([which, level, [str(i) for i in index], [frac(v) for v in into], B(into_f), bits(float(lat.size(level)))])
    for level in (-12, -3, 0, 2, 5, 20):
        index = lat.base(level)[0]
        for offset in ([i, j, k] for i in range(-3, 4) for j in range(-3, 4) for k in range(-3, 4)):
            if rng.random() < 0.15:
                cell = [b + o for b, o in zip(index, offset)]
                alive.append([[str(c) for c in cell], lat.alive(cell)])
                count("alive", lat.alive(cell))
    for _ in range(10):
        cell = [rng.randrange(-f ** 60, f ** 60) for _ in range(3)]
        alive.append([[str(c) for c in cell], lat.alive(cell)])
        count("alive", lat.alive(cell))
    for extent in (1e-6, 0.01, 0.5, 1.0, 3.0, 8.0, 52.0, 100.0, 1000.0, 40000.0, 1e7, 0.3, 75.0 * 2.0 ** -7):
        top_levels.append([which, bits(extent), lat.top_level(extent)])
    for _ in range(4):
        point = start + np_rng.uniform(-30, 30, 3)
        radius = float(np_rng.choice([0.7, 6.0, 52.0, 600.0]))
        level = lat.top_level(radius)
        cells, digits, parents = lat.top(level, point, radius)
        tops.append([which, level, B(point), bits(radius), cells.ravel().tolist(), digits.tolist(), parents.tolist()])

# ----- the shapes' closest points -----
closest = {"triangle": [], "tetra": [], "octa": [], "box": []}
for _ in range(300):
    p = np_rng.normal(size=3) * np_rng.choice([0.1, 1.0, 5.0])
    a, b, c = (np_rng.normal(size=3) for _ in range(3))
    q = fractal.closest_on_triangles(p[None], a[None], b[None], c[None])[0]
    closest["triangle"].append([B(p), B(a), B(b), B(c), B(q)])
    half = float(np_rng.uniform(0.05, 2.0))
    closest["tetra"].append([B(p), bits(half), B(fractal.tetra_closest(p[None], np.array([half]))[0])])
    closest["octa"].append([B(p), bits(half), B(fractal.octa_closest(p[None], np.array([half]))[0])])
    halves = np_rng.uniform(0.05, 2.0, 3)
    closest["box"].append([B(p), B(halves), B(fractal.box_closest(p[None], halves[None])[0])])

# ----- searches: from the camera and random points, then nearer and nearer what's drawn -----
searches, bounded, crossings = [], [], []
for which in (0, 1, 2, 4):
    lat = set_anchor(anchors[which])
    eyes = [start] + [np_rng.uniform(-float(step) / 2, float(step) / 2, 3) for _ in range(3)]
    for e, eye in enumerate(eyes):
        guess = None
        for depth in range(18 if e == 0 else 10):
            point, distance = fractal.search_near(lat, eye, guess)
            searches.append([which, B(eye), None if guess is None else bits(guess), None if point is None else B(point),
                             bits(distance)])
            count("searches", "found" if point is not None else "none")
            if point is None:
                break
            if depth % 4 == 1:
                # A bound short of it finds nothing; one just past it finds the same
                for bound in (0.5 * distance, 1.01 * distance):
                    p2, d2 = fractal.search(lat, eye, bound)
                    bounded.append([which, B(eye), bits(bound), None if p2 is None else B(p2), bits(d2)])
            if depth % 3 == 0:
                # Moves toward what's drawn (through it), alongside it, and too short to reach it
                obj_anchor = anchors[which]
                for end in (eye + (point - eye) * 1.5, eye + (point - eye) * 0.3,
                            eye + np.cross(point - eye, [0.3, 0.5, 0.8]) * 2.0, eye + (eye - point) * 3.0):
                    s, t = float32(eye), float32(end)
                    endless.set_anchor(obj, tuple(obj_anchor))
                    fractal._distances.clear()
                    fractal._guesses.clear()
                    first = fractal.visible_distance(obj, s)[1]
                    found = fractal.crossing(obj, mathutils.Vector(s.tolist()), mathutils.Vector(t.tolist()))
                    crossings.append([which, B(s), B(t), bits(first), None if found is None else B(found)])
                    count("crossings", "hit" if found is not None else "none")
            guess = distance
            # Nearer: a third of the way to what's drawn left
            eye = point + (eye - point) * 0.35

# ----- level_range() -----
lat = set_anchor(anchors[0])
ranges = []
for distance in [10.0 ** e for e in np.arange(-9.0, 7.0, 0.37)] + [0.0, settings["fractal"]["finest"]]:
    for near in (0.0, 0.01, 0.5, 5.0):
        for pool in (None, 24, 16, 3):
            coarse, fine = fractal.level_range(lat, distance, near, pool)
            ranges.append([bits(distance), bits(near), pool, coarse, fine])

# ----- builds: what the add-on writes for a level -----
written = []
fractal.write_points = lambda mesh, points, parent_points, colors, parent_colors: written.append(
    (np.asarray(points), np.asarray(parent_points), np.asarray(colors, dtype=np.float32),
     np.asarray(parent_colors, dtype=np.float32)))
K = np.uint64(0x9E3779B97F4A7C15)
# A few builds' first points kept whole, word for word (the rest digested: the file's size)
WHOLE_POINTS = 500


def words(points, parent_points, colors, parent_colors):
    rows = np.concatenate([points.astype(np.float32), parent_points.astype(np.float32), colors.astype(np.float32),
                           parent_colors.astype(np.float32)], axis=1)
    return np.ascontiguousarray(rows).view(np.uint32).ravel()


def digest(arrays):
    w = words(*arrays).astype(np.uint64)
    with np.errstate(over="ignore"):
        k = np.arange(1, len(w) + 1, dtype=np.uint64) * K
        return int(np.sum(w * k, dtype=np.uint64))


pool = fractal.level_objects(obj)
holder = pool[0]
builds = []
whole_kept = 0
for which, eye_from in ((0, start), (1, start * 2.0), (2, None), (4, None)):
    lat = set_anchor(anchors[which])
    eye = eye_from if eye_from is not None else np_rng.uniform(-float(step) / 2, float(step) / 2, 3)
    point, distance = fractal.search_near(lat, eye, None)
    for depth in range(3):
        coarse, fine = fractal.level_range(lat, distance, 0.5, len(pool))
        levels = range(coarse, fine + 1) if depth == 0 else (fine - 1, fine)
        for level in levels:
            written.clear()
            fractal.build_level(lat, holder, level, eye)
            arrays = written[-1]
            entry = {"anchor": which, "level": level, "eye": B(eye), "frame": [frac(v) for v in fractal.frame_of(holder)],
                     "count": len(arrays[0]), "digest": str(digest(arrays))}
            if whole_kept < 3 and (level == fine or level == coarse) and which in (0, 4):
                whole_kept += 1
                entry["words"] = words(*arrays)[:WHOLE_POINTS * 14].tolist()
            builds.append(entry)
            count("builds", "whole" if "words" in entry else "digested")
        if point is None:
            break
        eye = point + (eye - point) * 0.2
        point, distance = fractal.search_near(lat, eye, distance)

# ----- keep_background() and choose_digit() -----
background = settings.get("random", {}).get("background") or [[0, 0, 0], [f - 1, f - 1, f - 1]]
backgrounds = []
for _ in range(60):
    anchor = tuple(rng.randrange(-f ** 50, f ** 50) for _ in range(3))
    last, depth = rng.choice([(9, 12), (5, 4), (47, 6), (3, 2)])
    kept = fractal.keep_background(anchor, background, last, last + depth, f)
    backgrounds.append([[str(a) for a in anchor], background, last, last + depth, f, [str(a) for a in kept]])
    count("keep_background", "changed" if tuple(kept) != anchor else "kept")


class Picks:
    """random.choice() for fractal.py, recording which of the kept digits it took"""

    def __init__(self):
        self.taken = []
        self.rng = random.Random(7)

    def choice(self, seq):
        i = self.rng.randrange(len(seq))
        self.taken.append(i)
        return seq[i]


picks = Picks()
fractal.random = picks
chosen = []
for _ in range(80):
    anchor = tuple(rng.randrange(-f ** 30, f ** 30) for _ in range(3))
    place = f ** rng.randrange(0, 34)
    drone = float32(np_rng.uniform(-float(step), float(step), 3) * rng.choice([0.01, 0.5, 1.0]))
    picks.taken.clear()
    new = fractal.choose_digit(obj, anchor, place, tuple(float(d) for d in drone))
    chosen.append([[str(a) for a in anchor], str(place), B(drone), list(picks.taken), [str(a) for a in new]])
    count("choose_digit", "chosen" if picks.taken else "kept")

# ----- a flight: dives and climbs with loops and recenters, the add-on's own calls -----
endless.set_anchor(obj, tuple(start_anchor))
if start_horizon is None:
    obj.pop(endless.HORIZON, None)
else:
    obj[endless.HORIZON] = start_horizon
for level_obj in pool:
    fractal.clear_level(level_obj)
fractal._distances.clear()
fractal._guesses.clear()
fractal._lattices.clear()
fake = types.SimpleNamespace(data=types.SimpleNamespace(clip_start=0.5))
fractal.drone_camera = lambda scene: fake
asked = []
original_at_most = fractal.distance_at_most


def at_most(o, eye):
    distance = original_at_most(o, eye)
    asked.append([B(eye), bits(distance)])
    return distance


fractal.distance_at_most = at_most
built = []
original_build = fractal.build_level


def build(lat, level_obj, level, eye):
    written.clear()
    original_build(lat, level_obj, level, eye)
    built.append({"level": level, "eye": B(eye), "frame": [frac(v) for v in fractal.frame_of(level_obj)],
                  "count": len(written[-1][0]), "digest": str(digest(written[-1]))})


fractal.build_level = build
flight = []


def held():
    return sorted([[o[fractal.LEVEL], [frac(v) for v in fractal.frame_of(o)]] for o in pool if fractal.LEVEL in o])


def record(op, camera, **extra):
    entry = {"op": op, "camera": B(np.array(camera)), "near": bits(fake.data.clip_start), "asked": list(asked),
             "built": list(built), "picks": list(picks.taken), "anchor": " ".join(hex(a) for a in endless.get_anchor(obj)),
             "horizon": obj.get(endless.HORIZON), "held": held()}
    entry.update(extra)
    flight.append(entry)
    asked.clear()
    built.clear()
    picks.taken.clear()
    count("flight", op)


def refresh(camera):
    fractal.refresh(obj, camera)


L = float(config.get("loop_factor", f))
min_scale, max_scale = float(config["min_scale"]), float(config["max_scale"])
camera = mathutils.Vector(start.tolist())
scale = 1.0
fake.data.clip_start = 0.5 * scale
picks.taken.clear()
endless.prepare(obj, camera)
record("prepare", camera)
for leg, steps in (("dive", 70), ("climb", 110)):
    for _ in range(steps):
        q = fractal.closest_point(obj, camera)
        eye = np.array(camera, dtype=np.float64)
        point, distance = fractal._distances[obj.name][1], fractal._distances[obj.name][2]
        closest_asked = [B(eye), None if point is None else B(point), bits(distance)]
        if leg == "dive":
            camera = camera + (q - camera) * 0.3
            scale *= 0.7
        else:
            camera = q + (camera - q) * 1.45
            scale *= 1.45
        fake.data.clip_start = 0.5 * scale
        if scale < min_scale or scale > max_scale:
            k = math.ceil(math.log(min_scale / scale, L)) if scale < min_scale else -math.ceil(math.log(scale / max_scale, L))
            loop_factor = L ** k
            camera = camera * loop_factor
            scale *= loop_factor
            fake.data.clip_start = 0.5 * scale
            looped_at = np.array(camera, dtype=np.float64)
            before = " ".join(hex(a) for a in endless.get_anchor(obj))
            horizon_before = obj.get(endless.HORIZON)
            remainder = endless.scale_anchor(obj, loop_factor, camera)
            if remainder:
                camera = camera + mathutils.Vector(remainder)
            refresh(camera)
            record("loop", camera, loop_factor=bits(loop_factor), looped_at=B(looped_at), before=before,
                   horizon_before=horizon_before, remainder=None if remainder is None else B(remainder),
                   closest=closest_asked)
            closest_asked = None
        steps_back = endless.recenter_steps(obj, camera)
        if any(steps_back):
            before = np.array(camera, dtype=np.float64)
            endless.shift_anchor(obj, steps_back)
            camera = camera - endless.along_axes(obj, [s * float(settings["step"]) for s in steps_back])
            refresh(camera)
            record("recenter", camera, steps=list(steps_back), before=B(before), closest=closest_asked)
            closest_asked = None
        refresh(camera)
        record("move", camera, closest=closest_asked)

with open(out, "w") as file:
    json.dump({"about": __doc__.strip().splitlines()[0], "map": os.path.basename(bpy.data.filepath), "name": name,
               "settings": settings, "anchor": " ".join(hex(a) for a in start_anchor), "horizon": start_horizon,
               "pool": len(pool), "config": config, "exact": exacts, "anchors": anchor_texts, "bases": bases,
               "alive": alive, "top_levels": top_levels, "tops": tops, "closest": closest, "searches": searches,
               "bounded": bounded, "crossings": crossings, "ranges": ranges, "builds": builds,
               "backgrounds": backgrounds, "chosen": chosen, "flight": flight}, file, separators=(",", ":"))
for kind, counts in tally.items():
    print(f"{kind}: " + ", ".join(f"{what} {n}" for what, n in sorted(counts.items())))
loops = [s for s in flight if s["op"] == "loop"]
print(f"{len(searches)} searches, {len(builds)} builds, {len(flight)} flight steps ({len(loops)} loops, "
      f"{sum(len(s['built']) for s in flight)} levels built in flight)")
print(f"{out}: {os.path.getsize(out)} bytes")
