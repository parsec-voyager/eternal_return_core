"""Golden vectors for the engine's sphere_ico_pieces module (the icosahedron sphere map's 3D frames: its chart, a level's
pieces round a lattice point, and what parts.py asks of the lattice), from the add-on's Python (parts_ico.py: IcoChart,
IcoPlacer, with parts_sphere.py's LocalPieces, Pieces and SphereLattice) on worlds from the globe down past 2^1024,
anchored inside a face, by an edge, at and by an icosahedron corner (where five faces meet). For each world: the chart's
measures (cells, the lattice point below and its key, whether a point is near the anchor, where the drone is in its
triangle, the distortion, cells' sizes, where a level built for another world is), coarse levels' points all over the
sphere placed in floats and with digits, and a few instanced levels, each as parts.settle() builds one (a lattice point
below the camera, a radius in cells, a level kept whole out to every point), with its pieces' counts, a sample of them,
their sums, the lattice rows they stand on, where the point is in the map (floats near the anchor, else decimals in the
placer's folded frame, with the fold) and the camera in the pieces' own units.

    <Blender's python> -I tools/record_engine_sphere_ico_pieces.py vectors/engine/sphere_ico_pieces.json <a built core's folder>

Floats are kept as their 64 bits (infinity too), whole numbers and fractions' parts as decimal strings, a Decimal as
[its digits as a whole number (a decimal string, no zeros at its end), its power of 10]. The pieces' solids come along
(parts.Shape's measures), so the vectors stand alone.
"""
import importlib, json, math, os, struct, sys, types
from fractions import Fraction
out = sys.argv[1]
REPO = os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender"))
HERE = os.path.dirname(os.path.abspath(__file__))
if len(sys.argv) > 2:
    sys.path.insert(1, sys.argv[2])
package = types.ModuleType("eternal_return")
package.__path__ = [os.path.join(REPO, "eternal_return")]
sys.modules["eternal_return"] = package
sphere = importlib.import_module("eternal_return.sphere")
sphere_ico = importlib.import_module("eternal_return.sphere_ico")
sphere_chart = importlib.import_module("eternal_return.sphere_chart")
parts = importlib.import_module("eternal_return.parts")
parts_sphere = importlib.import_module("eternal_return.parts_sphere")
parts_ico = importlib.import_module("eternal_return.parts_ico")
sphere_exact = importlib.import_module("eternal_return.sphere_exact")
surface = importlib.import_module("eternal_return.surface")
import numpy as np
np.seterr(all="ignore")

bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
B = lambda a: [bits(x) for x in np.asarray(a, dtype=float).ravel()]
cbits = lambda z: [bits(complex(z).real), bits(complex(z).imag)]
# Every so many pieces sampled whole; every piece is in the sums
SAMPLE_COUNT = 2
CHART = parts_ico.ICO
LATTICE = parts_ico.LATTICE
FACES = sphere_chart.ICO_FACES


def told(d):
    """A Decimal as the vectors keep it"""
    sign, digits, exponent = d.as_tuple()
    s = int("".join(map(str, digits)) or "0")
    if s == 0:
        return ["0", 0]
    while s % 10 == 0:
        s //= 10
        exponent += 1
    return [str(-s if sign else s), exponent]


def fraction(x):
    x = Fraction(x)
    return [str(x.numerator), str(x.denominator)]


def told_point(point):
    """A lattice point (corners, weights) as recorded"""
    return {"corners": [int(v) for v in point[0]], "weights": [fraction(w) for w in point[1]]}


def key_of(key):
    return [str(int(c)) for c in key]


def anchor(n, kind):
    """An anchor on a world's icosahedron: inside a face, by an edge, at a corner and by one"""
    N = 1 << n
    if n == 0:
        return {"corner": (0, (1, 0, 0)), "corner 2": (11, (0, 0, 1))}[kind]
    if n == 3:
        return {"face": (3, (3, 3, 2)), "edge": (5, (4, 0, 4)), "corner": (9, (8, 0, 0)), "by corner": (16, (6, 1, 1))}[kind]
    # By a corner: a few units from it; in a world so deep that the chart there is smaller than a float's rounding of
    # the drone's place (a unit is 2^(-n / 5) map units close to a corner), as far from it as a unit is still about
    # 1e-7 of a map unit (the point below can't be told from the anchor inside that, in any host)
    k = 0 if n < 400 else n - 120
    return {"face": (3, (N - N // 3 - 1 - N // 5 - 2, N // 3 + 1, N // 5 + 2)), "edge": (8, (N - N // 3, 0, N // 3)),
            "corner": (12, (0, N, 0)), "by corner": (16, (N - 3 * 2 ** k, 2 ** (k + 1), 2 ** k))}[kind]


def world_of(n, kind, rho):
    f, weights = anchor(n, kind)
    return sphere_ico.IcoWorld(n, (FACES[f], list(weights)), rho)


def camera_over(world, step, height):
    """A map point `height` units over the surface `step` units along the anchor's face from the anchor (the drone is
    within a few units of the anchor: it follows it; a step that is no fraction of a cell, so no lattice point is a tie)"""
    N = world.N
    scale = 1.0 if world.n >= 3 else N / 8.0
    corners, weights = world.A
    order = sorted(range(3), key=lambda k: -weights[k])
    a, b = Fraction(step[0] * scale), Fraction(step[1] * scale)
    moved = list(weights)
    moved[order[0]] -= a + b
    moved[order[1]] += a
    moved[order[2]] += b
    points, normals = parts_ico.placed(world, [(corners, tuple(Fraction(w) for w in moved))])
    return points[0] + world.rho * height * normals[0]


# What each world is recorded at: its anchors by kind, and rho
WORLDS = [(0, ("corner", "corner 2"), 1.0), (3, ("face", "edge", "corner"), 0.37),
          (10, ("face", "edge", "by corner"), 1.0), (30, ("face", "edge", "corner"), 1.0),
          (60, ("face", "by corner", "corner"), 2.5), (200, ("face", "edge", "by corner"), 1.0),
          (1100, ("face", "edge", "by corner"), 0.37)]

# The map's pieces (the add-on's defaults, as the mesh vectors have them)
mesh_vectors = json.load(open(os.path.join(HERE, "..", "vectors", "engine", "mesh_giants.json")))
PIECES = mesh_vectors["maps"][0]["pieces"]
SETTINGS = {"pieces": PIECES}
SHAPE = parts.Shape(PIECES)
# A build's radius in cells (the setting's and half a cell more). The icosahedron's flat places are
# irrational floats, so where a lattice point is exactly a whole radius from the point they're round (the lattice's
# own edges through it: a point on an edge, or at a corner) which side of it the rounding puts it on is a tie broken
# by the order the places' sums are made in: radii between whole distances are recorded
BUILD = float(parts.setting(SETTINGS, "build")) + 0.5
FIRST = int(parts.setting(SETTINGS, "first_level"))


def sample_rows(count):
    """Rows spread over the pieces, the first and the last among them"""
    if count <= SAMPLE_COUNT:
        return list(range(count))
    return sorted({round(i * (count - 1) / (SAMPLE_COUNT - 1)) for i in range(SAMPLE_COUNT)})


def told_pieces(pieces, placer, camera):
    """What a level's pieces are, as recorded"""
    count = len(pieces.kinds)
    rows = sample_rows(count)
    point, up, cell = pieces.center_frame
    origin = pieces.origin(placer)
    if pieces._folded is None:
        origin_told = {"near": B(origin)}
    else:
        origin_told = {"exact": [told(c) for c in pieces._folded], "float": B(origin)}
    local, rounding = pieces.camera(camera, placer)
    scale = pieces.scale(pieces.world.rho)
    entry = {"origin": origin_told, "scale": bits(scale), "scale_log2": int(pieces.scale_log2),
             "local": B(local), "rounding": bits(rounding),
             "posts": int(np.sum(pieces.kinds == 0)), "beams": int(np.sum(pieces.kinds == 1)),
             "center": {"point": B(point), "up": B(up), "cell": bits(cell)},
             "middle_piece": None if pieces.middle_piece is None else int(pieces.middle_piece),
             "sample": {"rows": rows, "places": B(pieces.places[rows]), "sizes": B(pieces.sizes[rows]),
                        "frames": B(pieces.frames[rows]), "ups": B(pieces.ups[rows]), "tops": B(pieces.tops[rows]),
                        "distance_points": B(pieces.distance_points[rows]),
                        # The last sampled piece's lattice rows: their keys, and the points' places and normals on the sphere
                        "stand_rows": rows[-1:],
                        "stands": [[key_of(pieces.keys[r]) for r in pieces.piece_rows(row)] for row in rows[-1:]],
                        "points": [B(pieces.points[pieces.piece_rows(row)]) for row in rows[-1:]],
                        "normals": [B(pieces.normals[pieces.piece_rows(row)]) for row in rows[-1:]],
                        "scales": [B(pieces.edge_scales[row - pieces.vertex_count]) if row >= pieces.vertex_count
                                   else None for row in rows]},
             "sums": {"places": B(np.sum(pieces.places, axis=0)), "sizes": bits(np.sum(pieces.sizes)),
                      "frames": B(np.sum(pieces.frames, axis=0)), "points": B(np.sum(pieces.points, axis=0))}}
    # A level placed with digits: one of its edge pieces' lattice points placed exactly (the giant levels' pieces)
    if pieces._folded is not None and pieces.vertex_count < count and pieces.world.n <= 200:
        row = rows[-1] if rows[-1] >= pieces.vertex_count else count - 1
        stand = pieces.piece_rows(row)
        exact = placer()
        points, normals = pieces.exact_placed(stand, exact)
        with exact.context():
            entry["exact_stand"] = {"row": int(row), "digits": int(exact.digits),
                                    "points": [[told(c) for c in p] for p in points],
                                    "normals": [[told(c) for c in p] for p in normals]}
    return entry


def far_points(world):
    """Points of the coarse levels all over the sphere (a face's lattice points at levels 1 to 3), as world points:
    folded across a few walls, from the corner V or the anchor"""
    out = []
    for t in range(6):
        f = (7 * t + world.n) % 20
        level = 1 + t % 3
        M = 1 << level
        I = (3 * t + 1) % (M + 1)
        J = (2 * t + 1) % (M + 1 - I)
        key = CHART.topology().key(f, I, J, M)
        out.append(CHART.scaled(CHART.key_point(key, M), CHART.cell(world, level)))
    return out


def told_chart(world, q, h):
    """The chart's measures at a world, the camera q (map units) over it"""
    below = LATTICE.below(None, world, q)
    entry = {"camera": B(q), "below": {"base": [str(int(below.base[0])), str(int(below.base[1]))],
                                       "d": [bits(below.di), bits(below.dj)], "corners": [int(c) for c in below.corners]},
             "to_corner": bits(CHART.to_corner(world, below)), "levels": []}
    unit = LATTICE.unit_level(world)
    levels = sorted({3, 6, unit - 2, unit + 2} & set(range(1, unit + 8))) if unit > 8 else list(range(1, unit + 3))
    for level in levels:
        C = CHART.cell(world, level)
        M = 1 << level
        point = CHART.center_point(below, C)
        key = LATTICE.center(world, below, level)
        corners, side = CHART.cell_place(world, below, C, level)
        entry["levels"].append({
            "level": level, "cell": fraction(C), "point": told_point(point), "key": key_of(key),
            "world_point": told_point(CHART.scaled(CHART.key_point(key, M), C)),
            "on_level": bool(CHART.on_level(world, point, C)), "near": bool(CHART.near(world, point)),
            "corners": B(corners), "side": bits(side),
            "distortion": bits(CHART.distortion(world.n, level, CHART.to_corner(world, below))),
            "first_radius": "inf" if math.isinf(LATTICE.first_radius(world, level, BUILD, 0.0)) else bits(BUILD)})
    # Cells' sizes at the anchor: measured together, as parts.wanted_levels() asks for a batch
    # (a cell past a float's range is no one's size to measure: Python's float() of its distance raises)
    parts_ico.forget()
    batch = [k for k in levels if CHART.cell(world, k) < 2 ** 1000]
    sizes = CHART.cell_sizes(world, batch)
    parts_ico.forget()
    entry["sizes"] = {"levels": batch, "sizes": [bits(sizes[k]) for k in batch]}
    # Placed points of the icosahedron (floats): the level's points near the camera, and coarse levels' all over the sphere
    near_points = [CHART.scaled(CHART.key_point(LATTICE.center(world, below, k), 1 << k), CHART.cell(world, k))
                   for k in batch[-2:]]
    entry["placed"] = []
    for points in (near_points, far_points(world)):
        try:
            p, nrm = CHART.placed(world, points)
            entry["placed"].append({"points": [told_point(pt) for pt in points], "places": B(p), "normals": B(nrm)})
        except (ValueError, OverflowError, AssertionError):
            # A point folded across a wall far past the view: the add-on raises, the port answers None
            entry["placed"].append({"points": [told_point(pt) for pt in points], "none": True})
    # The same points with digits (the folded frame's decimals), for the drone at its height
    digits = sphere_exact.digits_for(world.n, 3.0 / world.rho)
    exact = CHART.placer(world, digits)
    entry["exact_placed"] = []
    for points in (near_points, far_points(world)[:4] if world.n <= 200 else far_points(world)[:1]):
        # (outside the placer's context, as parts.py calls it: the walls' normals are worked out at the ambient precision)
        ps, ns = exact.placed_points(points)
        entry["exact_placed"].append({"digits": digits, "points": [told_point(pt) for pt in points],
                                      "places": [[told(c) for c in p] for p in ps],
                                      "normals": [[told(c) for c in p] for p in ns], "turn": B(exact.turn)})
    return entry


worlds = []
for n, kinds, rho in WORLDS:
    for kind in kinds:
        world = world_of(n, kind, rho)
        entry = {"n": n, "anchor": {"face": [int(v) for v in world.A[0]], "weights": [str(int(w)) for w in world.A[1]]},
                 "rho": bits(rho), "kind": kind, "text": world.text(), "cases": []}
        # A drone at its height (3 units) and far below it, 1e-5 of a unit
        for number, (height, step) in enumerate(((3.0, (0.3137, 0.2171)), (1e-5, (1.7371, 0.4129)))):
            q = camera_over(world, step, height)
            h = max(abs(float(sphere.height(world, q))), 1e-300)
            below = LATTICE.below(None, world, q)
            placer = LATTICE.placer(world, h)
            view = float(parts.setting(SETTINGS, "window")) * 300.0 * h
            exact_from = parts.exact_ratio(SETTINGS, SHAPE, view / h)
            wanted = parts.wanted_levels(LATTICE, world, SETTINGS, h, 2.0 * exact_from * h, below)
            picks = ([wanted[len(wanted) // 2]] if number == 0 and wanted else []) + wanted[-1:]
            # Plus the coarsest level kept whole (every point) and a coarse one that isn't, at a small radius
            plan = [(level, BUILD) for level in picks]
            if number == 0:
                plan += [(FIRST, LATTICE.first_radius(world, FIRST, BUILD, 0.0)), (4, math.inf), (5, 3.5)]
                if n <= 3:
                    plan = [(1, math.inf), (2, math.inf), (4, BUILD)] + plan[:1]
            seen = set()
            for level, radius in plan:
                if (level, radius) in seen or level < 0:
                    continue
                seen.add((level, radius))
                center = LATTICE.center(world, below, level)
                pieces = parts_sphere.Pieces(CHART, world, level, center, radius, SETTINGS, SHAPE)
                told_one = told_pieces(pieces, placer, np.array(q))
                told_one.update({"h": bits(h), "camera": B(q), "level": int(level),
                                 "radius": "inf" if math.isinf(radius) else bits(radius), "key": key_of(center)})
                entry["cases"].append(told_one)
        entry["chart"] = told_chart(world, q, h)
        worlds.append(entry)
        print(f"ICO PIECES n={n} {kind}: {len(entry['cases'])} cases, origins {[list(c['origin'])[0] for c in entry['cases']]}")

# A level built for another world: where it is in this one's map (the climb and dive loops, a recentered anchor)
transforms = []
TRANSFORMS = [
    (10, (3, (700, 200, 124)), 11, (3, (1400, 400, 248))),
    (10, (3, (700, 200, 124)), 10, (3, (700, 200, 124))),
    (10, (3, (700, 200, 124)), 9, (3, (350, 100, 62))),
    (60, (8, (1 << 60, 0, 0)), 60, (8, (1 << 60, 0, 0))),
    (60, (8, ((1 << 60) - 5, 5, 0)), 60, (8, ((1 << 60) - 8, 8, 0))),
    (200, (16, ((1 << 200) - 11, 7, 4)), 203, (16, ((1 << 203) - 88, 56, 32))),
]
for n, a, then_n, then_a in TRANSFORMS:
    world = sphere_ico.IcoWorld(n, (FACES[a[0]], list(a[1])), 1.0)
    built = sphere_ico.IcoWorld(then_n, (FACES[then_a[0]], list(then_a[1])), 1.0)
    offset, scale = LATTICE.transform(world, world.text(), types.SimpleNamespace(transform=None, world_text=built.text()))
    transforms.append({"text": world.text(), "rho": bits(1.0), "then": built.text(), "offset": B(offset), "scale": bits(scale)})

shape = {"vertex_top": bits(SHAPE.heights[0]), "vertex_low": bits(SHAPE.floor[0]), "vertex_plan": bits(SHAPE.plan[0]),
         "edge_top": bits(SHAPE.heights[1]), "meet": bits(SHAPE.meet)}
constants = {"REDUCED": parts_sphere.REDUCED, "NEAR_SHIFT": parts_sphere.NEAR_SHIFT, "NEAR_N": parts_sphere.NEAR_N,
             "DISTORTION_LIMIT": bits(parts_sphere.DISTORTION_LIMIT), "SAG": bits(parts_sphere.SAG),
             "GLOBAL_POINTS": surface.GLOBAL_POINTS}
top = CHART.topology()
mesh = {"corners": [list(map(int, loop)) for loop in top.corners], "positions": B(top.positions), "sigma_lo": B(top.sigma_lo),
        "sigma_hi": B(top.sigma_hi), "bend": B(top.chart.bend_norms()),
        "whole": [bool(surface.is_whole(top, 1 << k)) for k in range(8)]}
with open(out, "w") as f:
    json.dump({"about": __doc__.strip().splitlines()[0], "constants": constants, "mesh": mesh, "pieces": PIECES,
               "shape": shape, "worlds": worlds, "transforms": transforms}, f, separators=(",", ":"))
print(f"{len(worlds)} worlds, {sum(len(w['cases']) for w in worlds)} cases")
print(f"{out}: {os.path.getsize(out)} bytes")
