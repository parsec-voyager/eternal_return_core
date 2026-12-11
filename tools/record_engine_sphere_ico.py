"""Golden vectors for the engine's sphere_ico module (an icosahedron sphere map's world, its stars and its plan, the CPU
side), from the add-on's Python (sphere_ico.py on sphere.py): canonical(), rosette_distance() and nearest_corner(), worlds
from the icosahedron's faces and corners down past 2^1024 (their text, fold, normal and kappa), and at points over them
the surface's offset, height and down, rays' hits, the chart backward from a guess, the nearest lattice point, the
anchor's moves, each level's data and rows, the uniform answers, the plan of a few cameras over each and the rows of the
two uniform buffers the shader reads, and the defines' numbers.

    <Blender's python> -I tools/record_engine_sphere_ico.py vectors/engine/sphere_ico.json <a built core's folder>

Floats are kept as their 64 bits (float32 rows as their 32), complex numbers as [real, imaginary], whole numbers as
decimal strings, fractions as "numerator/denominator". sphere.py's surface_offsets()/placed() and Below read the
folded anchor as the cube's (N, a, b), so they have no answer for this layout: not recorded. values_buffer() and
level_buffer() want a GPU: their rows are filled here by the same code, as record_engine_sphere_plan.py does.
Where the add-on raises, a case is left out (or noted "none" for a plan), the port answering None.
"""
import importlib, json, math, os, random, re, struct, sys, types
from fractions import Fraction
out = sys.argv[1]
REPO = os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender"))
if len(sys.argv) > 2:
    sys.path.insert(1, sys.argv[2])
package = types.ModuleType("eternal_return")
package.__path__ = [os.path.join(REPO, "eternal_return")]
sys.modules["eternal_return"] = package
sphere = importlib.import_module("eternal_return.sphere")
ico = importlib.import_module("eternal_return.sphere_ico")
chart = importlib.import_module("eternal_return.sphere_chart")
import numpy as np
np.seterr(all="ignore")

bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
bits32 = lambda x: struct.unpack("<I", struct.pack("<f", float(x)))[0]
hex32 = lambda xs: "".join("%08x" % bits32(x) for x in xs)
cbits = lambda z: [bits(complex(z).real), bits(complex(z).imag)]
vbits = lambda v: [bits(x) for x in np.asarray(v, dtype=float).reshape(-1)]
frac = lambda x: f"{Fraction(x).numerator}/{Fraction(x).denominator}"
rng = random.Random(20261205)
STARS = ico.STARS
FACES = chart.ICO_FACES
skipped = {"count": 0}


def unit():
    v = np.array([rng.gauss(0, 1) for _ in range(3)])
    return v / np.linalg.norm(v)


def tried(function, *args):
    """What the add-on answers, or the exception's name (and the case counted as left out)"""
    try:
        return function(*args), None
    except (OverflowError, ValueError, ZeroDivisionError, AssertionError) as error:
        if os.environ.get("RECORD_TRACE"):
            import traceback
            traceback.print_exc()
        skipped["count"] += 1
        return None, type(error).__name__


def anchor_json(A):
    """An anchor (face, weights) as its face and weights in decimal"""
    return {"face": list(A[0]), "weights": [str(w) for w in A[1]]}


def anchor_moved(A_new, A):
    """A new anchor against the old: its weights as differences where it's on the same face (deep down the weights are a
    thousand digits), as they are where not"""
    same = tuple(A_new[0]) == tuple(A[0])
    return {"face": list(A_new[0]), "same_face": same,
            "weights": [str(w - a) for w, a in zip(A_new[1], A[1])] if same else [str(w) for w in A_new[1]]}


def level_json(world, level):
    """A level's data: its words as float32 bits (hex), the cell indices mod 4 and 2^level's, the cell's distance from V"""
    d = STARS.level_data_exact(world, level)
    return {"words": hex32(d["words"]), "mod": list(d["mod"]), "to_corner": bits(d["to_corner"]), "cell": frac(d["cell"])}


def color(value):
    if value is None:
        return "mixed"
    if value is False:
        return "uncut"
    return vbits(value)


def rows_of(plan, camera, pixel_size, fog, sun, tiles, behind):
    """values_buffer()'s rows, as it fills them (without its GPU buffer), as float32 bits"""
    world = plan.world
    rows = {
        "uCamera": (*camera, world.kappa),
        "uNormal": (*plan.normal, world.rho),
        "uWalls": (*[sphere.clamp32(s) for s in plan.walls], 0.0),
        "uCornerOffset": (*[sphere.clamp32(s) for s in plan.charts.m_corner], 0.0),
        "uBase": (*sphere.srgb_to_linear(plan.base), float(len(plan.levels))),
        "uFog": fog[0], "uAir": fog[1], "uUp": fog[2], "uHaze": fog[3], "uClearAir": fog[4],
        "uSun": (*sun, 0.0),
        "uPixelSize": (*pixel_size, 0.0, 0.0),
        "uTiles": tuple(float(v) for v in tiles),
        "uMotif": (float(plan.base_cuts), 1.0, 1.0 if behind else 0.0, 0.0),
        "uPlanet": (0.0, 0.0, 0.0, 0.0),
        "uPlanetGrid": (1.0, 1.0, 1.0, 1.0),
    }
    for i, row in enumerate(sphere.reference_rows(plan.charts.anchor, plan.newton[0])):
        rows[f"uRefA{i}"] = row
    for i, row in enumerate(sphere.reference_rows(plan.charts.corner, plan.newton[1])):
        rows[f"uRefC{i}"] = row
    data = np.zeros((len(sphere.SPHERE_ROWS), 4), np.float32)
    for i, name in enumerate(sphere.SPHERE_ROWS):
        data[i] = [sphere.clamp32(v) for v in rows[name]]
    return hex32(data.reshape(-1))


def level_heads_of(plan, level_data):
    """level_buffer()'s first row of each level drawn (float32 bits, hex); the rest of a level's LEVEL_ROWS rows are
    made of its level data, checked here against the rows the add-on's code makes (so that the vectors keep the data
    once)"""
    anchor, corner = plan.charts.anchor, plan.charts.corner
    sign = plan.world.chart_sign
    data = np.zeros((len(plan.levels), sphere.LEVEL_ROWS, 4), np.float32)
    for i, (level, d) in enumerate(zip(plan.levels, plan.data)):
        kappas = (sign * math.ldexp(1.0, anchor.e_delta + level), sign * math.ldexp(1.0, corner.e_delta + level))
        rows = plan.motif.level_rows(plan.world, level, d, *kappas, level >= plan.fine_from)
        assert len(rows) == sphere.LEVEL_ROWS
        for k, row in enumerate(rows):
            data[i, k] = [sphere.clamp32(v) for v in row]
        mine = level_json(plan.world, level)
        words = hex32(data[i, 1:5].reshape(-1))
        assert words == mine["words"][:len(words)], (level, "words")
        assert hex32(data[i, 5, :2]) == mine["words"][len(words):], (level, "words 16, 17")
        assert [int(x) for x in data[i, 5, 2:]] == mine["mod"][:2], (level, "mod")
        assert data[i, 0, 2] == mine["mod"][2] and data[i, 0, 3] == np.float32(bits_float(mine["to_corner"])), (level, "row 0")
    return hex32(data[:, 0].reshape(-1))


def bits_float(b):
    return struct.unpack("<d", struct.pack("<Q", b))[0]


def plan_json(world, camera, pixel_angle, clip_end, frames, level_data, brief=False):
    case = {"camera": vbits(camera), "pixel_angle": bits(pixel_angle), "clip_end": bits(clip_end)}
    try:
        plan = sphere.Plan(world, camera, pixel_angle, clip_end, STARS)
        anchor, corner = plan.charts.anchor, plan.charts.corner
        heads = level_heads_of(plan, level_data)
    except Exception as error:
        case["none"] = type(error).__name__
        return case
    case.update({
        "height": bits(plan.height), "extent": bits(plan.extent), "finest": plan.finest, "fine_from": plan.fine_from,
        "first": plan.first, "levels": plan.levels, "base": vbits(plan.base), "base_cuts": plan.base_cuts,
        "on_planet": bool(plan.on_planet), "newton": list(plan.newton), "walls": vbits(plan.walls),
        "m_corner": vbits(plan.charts.m_corner), "e_delta": [anchor.e_delta, corner.e_delta],
        "level_heads": heads,
    })
    if not brief:
        case.update({
            "reference_anchor": vbits(sphere.reference_rows(anchor, plan.newton[0])),
            "reference_corner": vbits(sphere.reference_rows(corner, plan.newton[1])),
        })
    # The sphere's rows for a frame: a calm one (fog zeros, as the fixture) and one with big fog numbers (clamped),
    # infinities and NaN (1e30 in the add-on's clamp32)
    sun = unit()
    calm = [(0.0,) * 4] * 5
    wild = [(rng.uniform(-1, 1), 1e31, -2e32, float("inf")), (float("nan"), 0.5, 1e-3, 7.0), (1.0, 2.0, 3.0, 4.0),
            (-1e30, 1e30, 5e29, -5e29), (0.1, 0.2, 0.3, float("-inf"))]
    case["frames"] = []
    for fog, behind, tiles in ((calm, False, (960.0, 540.0, 0.0, 0.0)), (wild, True, (1920.0, 1080.0, 8.0, 3.0)))[:frames]:
        size = (2.0 / tiles[0], 2.0 / tiles[1])
        case["frames"].append({"pixel_size": vbits(size), "fog": vbits(np.array(fog, dtype=float)), "sun": vbits(sun),
                               "tiles": vbits(tiles), "behind": behind,
                               "rows": rows_of(plan, camera, size, fog, sun, tiles, behind)})
        # the fold's matrix as the shader's mat4 (by columns)
        m4 = np.eye(4)
        m4[:3, :3] = world.G.astype(float)
        case["frames"][-1]["matrix"] = hex32(m4.T.ravel())
    return case


def lattice_point_of(world, d_in_steps):
    """A point of the sphere as the map's coordinates: the chart forward from the anchor, unfolded"""
    ref = world.charts().anchor
    D = complex(*d_in_steps) * (1.0 if world.N >= 16 else world.N / 16.0)
    return world.rho * (world.G.T @ ref.forward_difference(D))


def told(n, A, rho, hits=False, degenerate=False):
    world = ico.IcoWorld(n, A, rho)
    N = world.N
    nA = world.normal()
    e1 = np.cross(nA, (1.0, 0.0, 0.0) if abs(nA[0]) < 0.9 else (0.0, 1.0, 0.0))
    e1 /= np.linalg.norm(e1)
    entry = {"n": n, "A": anchor_json(world.A), "A_in": anchor_json(A), "rho": bits(rho), "text": world.text(),
             "A_f": [str(c) for c in world.A_f], "corners": list(world.corners), "G": vbits(world.G),
             "normal": vbits(nA), "kappa": bits(world.kappa),
             "to_corner": cbits(world.to_corner()) if n < 1000 else None,
             "cells": [[level, frac(world.cell(level))] for level in (0, 1, n, n + 5)],
             "level_cells": [], "dived": anchor_json((world.dived_anchor(7)[0], world.dived_anchor(7)[1])),
             "climbed": anchor_json(ico.IcoWorld.climbed_anchor(world.A, min(n, 2))),
             "points": [], "rays": [], "inverse": [], "moves": [], "plans": [], "level_data": {}, "rows": [],
             "uniform": []}
    for level in sorted({0, 2, n + 4}):
        C, ((kI, rI), (kJ, rJ)) = world.level_cell(level)
        entry["level_cells"].append([level, frac(C), str(kI), frac(rI), str(kJ), frac(rJ)])
    # The stars' level data, at the levels around the face and past it
    for level in sorted({0, 1, 5, n, n + 7, n + 40}):
        entry["level_data"][str(level)] = level_json(world, level)
        # the rows with made-up kappas (the plan's own are in its heads), and the corner's data
        d = STARS.level_data_exact(world, level)
        rows = STARS.level_rows(world, level, d, 0.25 * (level + 1), -0.5, bool(level % 2))
        corner = STARS.corner_level_data(world, level)
        if level not in (0, n, n + 7):
            continue
        entry["rows"].append({"level": level, "rows": [vbits(r) for r in rows], "corner_words": hex32(corner["words"]),
                              "corner_mod": list(corner["mod"]), "corner_to_corner": bits(corner["to_corner"])})
    # Whether a level is one color over a view of some size
    levels = sorted({0, 2, n - 8, n, n + 3, n + 12}) if n >= 8 else sorted({0, 1, n, n + 3, n + 12})
    for level in levels:
        if level < 0:
            continue
        for extent in (1e-300, 1e-9 * rho, 2.0 ** -20, 0.3 * rho, 40.0, 3.0e5):
            u, _ = tried(sphere.uniform, world, STARS, level, extent)
            if _ is None:
                entry["uniform"].append([level, bits(extent), color(u)])
    # Points over the sphere near the anchor (the chart forward from lattice offsets) and anywhere on it
    ps = []
    # (each off by a little more than a rounding's width of the lattices' ties: a point on a hexagon's edge is a toss-up
    # that D's last digits decide)
    for D in ((0.0, 0.0), (1.137, 0.4), (-2.3, 3.1), (0.5, -0.75), (40.25, 0.125), (-3.0, 17.9), (300.5, -200.25)):
        ps.append(lattice_point_of(world, (D[0] + 0.137, D[1] - 0.091)))
    ps = [ps[k] + rho * h * nA for k, h in ((0, 0.25), (1, 0.0), (2, 3.0), (3, -0.125), (4, 0.5), (5, 40.0), (6, 1e-6))]
    ps += [rho * size * unit() for size in (0.3, 5.0, 300.0)]
    if n <= 10:
        ps += [rho * N * (unit() * rng.uniform(0.5, 1.5) - nA), rho * N * (1.5 * unit() - nA)]
    for p in ps[:3] + ps[7:9]:
        point = {"p": vbits(p), "offset": vbits(sphere.surface_offset(world, p)), "height": bits(sphere.height(world, p)),
                 "down": vbits(sphere.down(world, p)), "nearest": []}
        for k in (0, 3):
            if k <= n:
                result, error = tried(world.nearest_vertex, p, 1 << k)
                if error is None:
                    A_new, offset = result
                    point["nearest"].append([k, anchor_moved(A_new, world.A), vbits(offset)])
        entry["points"].append(point)
    # Rays from over the surface: down at it, along it, away from it, and from inside
    for c in (ps[0], ps[5]):
        for r in (-nA, unit(), -nA + 0.5 * unit(), 1e-3 * (unit() - 2.0 * nA)):
            entry["rays"].append([vbits(c), vbits(r), bits(sphere.ray_hit(world, c, r))])
    # The chart backward from a guess: right, far too small, far too big
    ms = np.array([sphere.surface_offset(world, p) for p in ps[1:3]])
    for guess, jacobian, estimate in ((float(np.linalg.norm(ms, axis=1).max()) * 4.0, False, False), (1e-9, True, False),
                                      (2.0 ** 40, False, True)):
        result, error = tried(sphere.inverse_from_guess, world, ms, guess, jacobian, estimate)
        if error:
            continue
        charts, mf, R, found = result
        entry["inverse"].append({"m": vbits(ms), "guess": bits(guess), "jacobian": jacobian, "estimate": estimate,
                                 "e_delta": [charts.anchor.e_delta, charts.corner.e_delta], "mf": vbits(mf), "R": vbits(R),
                                 "D": [cbits(z) for z in found[0]],
                                 "J": [cbits(z) for z in np.asarray(found[1]).reshape(-1)] if jacobian else None,
                                 "corner": [bool(c) for c in found[-1]]})
    # The anchor's moves, one after the other on one world
    moving = ico.IcoWorld(n, A, rho)
    for k, p in enumerate((ps[0], ps[1], ps[5], ps[8])):
        reach = 1.0 if k % 2 == 0 else 2.5
        result, error = tried(sphere.recenter, moving, p, reach)
        if error:
            break
        entry["moves"].append({"move": "recenter", "p": vbits(p), "reach": bits(reach),
                               "offset": None if result is None else vbits(result), "text": moving.text()})
    sphere.dive(moving, 3)
    entry["moves"].append({"move": "dive", "k": 3, "text": moving.text(), "normal": vbits(moving.normal())})
    for k in (2, 5, n + 9):
        can = sphere.can_climb(moving, k)
        move = {"move": "climb", "k": k, "can": can, "p": vbits(ps[4])}
        if can:
            offset, error = tried(sphere.climb, moving, k, ps[4])
            if error:
                break
            move["offset"] = vbits(offset)
        move["text"] = moving.text()
        entry["moves"].append(move)
    # The plan, from a few heights over the anchor's point, one of them off to the side
    # (never exactly over the anchor's point: where the normal is an axis, the sample straight below the camera is the
    # anchor's point itself, an offset of exactly 0, which the chart's refit at a far view has no answer for, and
    # whether a normal's rounding of 1e-16 leaves the camera exactly on it is no thing to match)
    for k, (height, aside, rows) in enumerate(((0.3, 1e-3, 540), (6.0, 0.4, 540), (2000.0, 1e-3, 2160), (1e7, 1e-3, 1080))):
        if (k == 1 and not hits) or (k == 3 and n % 20 != 0 and n != 3):
            continue
        camera = height * rho * nA + aside * height * rho * e1
        pixel_angle = 2.0 * math.tan(math.radians(75.0) / 2.0) / rows
        entry["plans"].append(plan_json(world, camera, pixel_angle, 1.0e4 * max(height * rho, 1.0),
                                        (1, 0, 0, 0)[k] if not hits else 0, entry["level_data"], brief=k > 0))
    # Cameras and pictures that are no numbers, or none the sphere has: where the add-on raises and where it goes on
    angle = 2.0 * math.tan(math.radians(75.0) / 2.0) / 540
    for camera, pixel_angle, clip_end in () if not degenerate else (((math.nan, 0.0, 1.0), angle, 1e4), ((math.inf, 0.0, 0.0), angle, 1e4),
                                          (3.0 * rho * nA, math.nan, 1e4), (3.0 * rho * nA, 0.0, 1e4),
                                          (3.0 * rho * nA, angle, math.nan), (-0.5 * rho * nA + 0.3 * rho * e1, angle, 1e4)):
        entry["plans"].append(plan_json(world, np.array(camera), pixel_angle, clip_end, 0, entry["level_data"], True))
    return entry


def face_anchor(face_index, weights, turn=0):
    """An anchor on a face of the icosahedron, its corners named from the face's `turn`th as the first (a rotation of
    its order: the same anchor to canonical()) and, odd turns, in the other direction"""
    face = list(FACES[face_index])
    w = list(weights)
    for _ in range(turn % 3):
        face, w = face[1:] + face[:1], w[1:] + w[:1]
    if turn >= 3:
        face, w = face[::-1], w[::-1]
    return tuple(face), list(w)


worlds = []
# (n, face, weights, turn, rho): inside a face, by an edge, at a corner and by one
cases = [
    (0, 7, (0, 0, 1), 4, 0.37),
    (3, 0, (3, 3, 2), 0, 1.0), (3, 5, (5, 3, 0), 2, 0.37), (3, 19, (6, 1, 1), 3, 1.0),
    (10, 3, (400, 300, 324), 0, 1.0), (10, 9, (524, 500, 0), 5, 0.37), (10, 14, (0, 1024, 0), 1, 1.0),
    (20, 4, (1 << 19, 1 << 18, (1 << 18)), 2, 1.0), (20, 16, ((1 << 20) - 1, 0, 1), 0, 1.0),
    (30, 2, ((1 << 30) // 3 + 1, (1 << 30) // 3, (1 << 30) - 2 * ((1 << 30) // 3) - 1), 4, 1.0),
    (30, 11, (1 << 30, 0, 0), 0, 0.37),
    (60, 6, ((1 << 60) // 7, (1 << 60) // 5, (1 << 60) - (1 << 60) // 7 - (1 << 60) // 5), 0, 1.0),
    (60, 18, (1, (1 << 60) - 2, 1), 3, 2.5),
    (200, 10, ((1 << 200) // 3 + 5, (1 << 200) // 5, (1 << 200) - (1 << 200) // 3 - 5 - (1 << 200) // 5), 5, 1.0),
    (200, 13, (0, 1 << 200, 0), 0, 1.0),
    (1100, 15, ((1 << 1100) // 3 + 5, (1 << 1100) // 5, (1 << 1100) - (1 << 1100) // 3 - 5 - (1 << 1100) // 5), 0, 1.0),
    # (by a corner, 2^1000 units from it: any nearer, a tangent offset of a rounding's width, 1e-17 of a map unit, is
    # more than 1e49 units there, since the chart takes a corner's neighborhood by the power 6/5: the normal's own
    # rounding, which the add-on's SVD and the port's polar steps leave 1e-16 apart, would decide which point a
    # point lifted over the anchor is over)
    (1100, 17, (1 << 1000, 0, (1 << 1100) - (1 << 1000)), 2, 0.37),
    (1100, 0, (1 << 1099, 1 << 1099, 0), 1, 1.0),
]
# The rosette's outline met: the folded anchor (N - i - j, i, j) with i just short of a rosette's tip along the face's
# first edge (87/256 of a triangle of level n - 8) and j a little off it
for n, kI, kJ in ((10, 0, 0), (30, 3, 1), (60, 5, 2), (200, 11, 0)):
    N = 1 << n
    i, j = 256 * kI + 87, 256 * kJ + 1
    cases.append((n, (3 * n) % 20, (N - i - j, i, j), n % 6, 1.0))
for k, (n, face, weights, turn, rho) in enumerate(cases):
    hit = k >= len(cases) - 4
    entry, error = tried(told, n, face_anchor(face, weights, turn), rho, hit, k in (2, 6, 12))
    if error:
        print("a world the add-on raises for:", n, face, error)
        continue
    worlds.append(entry)

# canonical(): faces' anchors in any order and with weights in any corner, and what isn't an anchor
canon = []
for _ in range(80):
    vertices = rng.sample(range(12), 3) if rng.random() < 0.6 else list(FACES[rng.randrange(20)])
    if rng.random() < 0.5:
        rng.shuffle(vertices)
    weights = [rng.choice((0, 0, 1, 2, 5, 1 << 70, 7)) for _ in range(3)]
    if rng.random() < 0.15:
        weights[rng.randrange(3)] = -3
    try:
        face, w = ico.canonical(vertices, weights)
        canon.append({"vertices": vertices, "weights": [str(x) for x in weights], "face": list(face), "w": [str(x) for x in w]})
    except (ValueError, TypeError):
        canon.append({"vertices": vertices, "weights": [str(x) for x in weights], "none": True})
for vertices, weights in (([0, 1, 99], [0, 0, 1]), ([0, 1, 99], [1, 0, 0]), ([-1, 1, 2], [1, 1, 0]), ([0, 0, 0], [0, 0, 0]),
                          ([0, 0, 0], [1, 2, 3]), ([5, 5, 6], [0, 3, 1]), ([7, 7, 7], [1, 0, 0])):
    try:
        face, w = ico.canonical(vertices, weights)
        canon.append({"vertices": vertices, "weights": [str(x) for x in weights], "face": list(face), "w": [str(x) for x in w]})
    except (ValueError, TypeError):
        canon.append({"vertices": vertices, "weights": [str(x) for x in weights], "none": True})
for f in FACES:
    for turn in range(3):
        v, w = face_anchor(FACES.index(f), (3, 0, 2), turn)
        face, wt = ico.canonical(v, w)
        canon.append({"vertices": list(v), "weights": [str(x) for x in w], "face": list(face), "w": [str(x) for x in wt]})

# rosette_distance(): over the plane and on its symmetry's lines (the sectors' edges, the tip and the outline's corner)
rosettes = []
points = [(rng.uniform(-0.6, 0.6), rng.uniform(-0.6, 0.6)) for _ in range(120)]
points += [(0.0, 0.0), (0.34, 0.0), (0.34, 1e-9), (0.2108, 0.0566), (-0.3, 0.0), (0.0, -0.3), (0.25, 0.25), (1e-300, -1e-300),
           (math.nan, 0.1), (0.1, math.inf), (-0.0, 0.2)]
for angle in range(0, 360, 15):
    for r in (0.1, 0.21, 0.3, 0.34, 0.5):
        points.append((r * math.cos(math.radians(angle)), r * math.sin(math.radians(angle))))
for qx, qy in points:
    d, sector = ico.rosette_distance(qx, qy)
    rosettes.append([bits(qx), bits(qy), bits(d), sector])

# nearest_corner(): in fractions, round halves and the three-way ties
corners = []
for _ in range(200):
    scale = rng.choice((1, 2, 8, 1 << 40))
    I = Fraction(rng.randint(-5 * scale, 5 * scale), scale) + Fraction(rng.randint(0, 3), 4)
    J = Fraction(rng.randint(-5 * scale, 5 * scale), scale) + Fraction(rng.randint(0, 3), 4)
    corners.append([frac(I), frac(J), *ico.nearest_corner(I, J)])
for I, J in ((Fraction(1, 2), Fraction(1, 2)), (Fraction(1, 3), Fraction(1, 3)), (Fraction(2, 3), Fraction(-1, 3)),
             (Fraction(-1, 2), Fraction(0)), (Fraction(3, 2), Fraction(-1, 2)), (Fraction(0), Fraction(0)), (Fraction(1, 2), Fraction(0))):
    corners.append([frac(I), frac(J), *ico.nearest_corner(I, J)])
corners = [[a, b, str(c), str(d)] for a, b, c, d in corners]


# The defines' numbers, from the add-on's own functions with a stand-in for the shader's info
class Info:
    def __init__(self):
        self.defined = {}

    def define(self, name, value):
        self.defined[name] = value


number = re.compile(r"-?\d+(?:\.\d+)?(?:e[+-]?\d+)?|-?inf|nan")
inside = lambda value: value.split("(", 1)[-1]
info = Info()
ico.chart_defines(info)
chart_defines = {name: vbits([float(x) for x in number.findall(inside(value))]) for name, value in info.defined.items()
                 if name not in ("SERIES_TABLE", "TERMS", "FOLD_STEPS")}
chart_defines["SERIES_TABLE"] = vbits([float(x) for x in re.findall(r"return (-?[\d.e+-]+);", info.defined["SERIES_TABLE"])][:-1])
chart_defines["TERMS"] = int(info.defined["TERMS"])
chart_defines["FOLD_STEPS"] = int(info.defined["FOLD_STEPS"])
star_info = Info()
sphere.star_defines(star_info)
shared = {name: vbits([float(x) for x in number.findall(inside(value))]) for name, value in star_info.defined.items()}
own_info = Info()
ico.star_defines(own_info)
star_defines = {name: vbits([float(x) for x in number.findall(inside(value))]) for name, value in own_info.defined.items()}

constants = {
    "layout": ico.IcoWorld.layout, "level_shift": ico.IcoWorld.level_shift, "chart_sign": ico.IcoWorld.chart_sign,
    "unit_angle": bits(ico.IcoWorld.unit_angle), "fold_steps": ico.IcoWorld.fold_steps,
    "ROSETTE_POINTS": ico.ROSETTE_POINTS, "ROSETTE_OUTER": bits(ico.ROSETTE_OUTER), "ROSETTE_INNER": bits(ico.ROSETTE_INNER),
    "BAR_SKEW": bits(ico.BAR_SKEW), "BAR_FROM": bits(ico.BAR_FROM), "LEVEL_ROWS": ico.LEVEL_ROWS,
    "name": STARS.name, "stars_layout": STARS.layout, "first_level": STARS.first_level,
    "finest_footprint": bits(STARS.finest_footprint), "base": vbits(STARS.base), "ROOT3_HALF": bits(ico.ROOT3_HALF),
    "faces": [list(f) for f in FACES], "walls": vbits(chart.ICO_WALLS),
    "chart_defines": chart_defines, "star_defines": star_defines, "shared_star_defines": shared,
    "cuts": [STARS.cuts(None, level) for level in (0, 1, 9)],
}
with open(out, "w") as f:
    json.dump({"about": __doc__.strip().splitlines()[0], "constants": constants, "canonical": canon, "rosette": rosettes,
               "nearest_corner": corners, "worlds": worlds}, f, separators=(",", ":"))
tally = {}
for w in worlds:
    for p in w["plans"]:
        key = "none" if "none" in p else "plan"
        tally[key] = tally.get(key, 0) + 1
    for u in w["uniform"]:
        key = "uniform " + (u[2] if isinstance(u[2], str) else "color")
        tally[key] = tally.get(key, 0) + 1
print(f"{len(worlds)} worlds", tally, f"{skipped['count']} cases the add-on raised for, left out")
print(f"{out}: {os.path.getsize(out)} bytes")
