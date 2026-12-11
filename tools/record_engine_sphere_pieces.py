"""Golden vectors for the engine's sphere_pieces module (the cube sphere map's 3D frames: its chart, a level's pieces
round a lattice point, and what parts.py asks of the lattice), from the add-on's Python (parts_sphere.py: CubeChart,
LocalPieces, Pieces, SphereLattice) on worlds from the globe down past 2^1024, anchored inside a face, by an edge,
at and by a cube corner. For each world: the chart's measures (cells, the lattice point below and its key, whether a
point is near the anchor, where the drone is in its cell, the distortion, cells' sizes, where a level built for
another world is) and a few instanced levels, each as parts.settle() builds one (a lattice point below the camera, a
radius in cells, a level kept whole out to every point), with its pieces' counts, a sample of them, their sums, the
lattice rows they stand on, where the point is in the map (floats near the anchor, else decimals), and the camera in
the pieces' own units.

    <Blender's python> -I tools/record_engine_sphere_pieces.py vectors/engine/sphere_pieces.json <a built core's folder>

Floats are kept as their 64 bits (infinity too), whole numbers and fractions' parts as decimal strings, a Decimal as
[its digits as a whole number (a decimal string, no zeros at its end), its power of 10]. The pieces' solids come along
(parts.Shape's measures), so the vectors stand alone.
"""
import decimal, importlib, json, math, os, struct, sys, types
from decimal import Decimal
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
sphere_exact = importlib.import_module("eternal_return.sphere_exact")
parts = importlib.import_module("eternal_return.parts")
parts_sphere = importlib.import_module("eternal_return.parts_sphere")
surface = importlib.import_module("eternal_return.surface")
import numpy as np
np.seterr(all="ignore")

bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
B = lambda a: [bits(x) for x in np.asarray(a, dtype=float).ravel()]
cbits = lambda z: [bits(complex(z).real), bits(complex(z).imag)]
# Every so many pieces sampled whole; every piece is in the sums
SAMPLE_COUNT = 3
CHART = parts_sphere.CUBE
LATTICE = parts_sphere.SPHERE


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


def on_cube(N, P):
    """A point off a face's edge by less than a face, turned round the edge onto the cube"""
    P = [Fraction(c) for c in P]
    face = max(range(3), key=lambda i: abs(P[i]) == N)
    for j in range(3):
        if abs(P[j]) > N:
            past = abs(P[j]) - N
            P[face] -= past if P[face] > 0 else -past
            P[j] = N if P[j] > 0 else -N
            face = j
    return P


def camera_over(world, step, height):
    """A map point `height` units over the surface `step` units along the face from the anchor (the drone is within a
    few units of the anchor: it follows it; a step that is no fraction of a cell, so no lattice point is a tie)"""
    N, A = world.N, world.A
    face = max(range(3), key=lambda i: abs(A[i]) == N)
    u, v = [i for i in range(3) if i != face]
    P = list(A)
    P[u] += Fraction(step[0])
    P[v] += Fraction(step[1])
    deltas = np.array([[float(p - a) for p, a in zip(on_cube(N, P), A)]])
    points, normals = sphere.placed(world, deltas, max(1.0, float(np.abs(deltas).max()) * 2.0))
    return points[0] + world.rho * height * normals[0]


def anchors(n):
    """Anchors on a world's cube: inside a face, by an edge, at a corner and by one"""
    N = 1 << n
    if n == 0:
        return {"face": (1, 0, 0), "edge": (1, 1, 0), "corner": (1, 1, 1), "by corner": (-1, 1, 1)}
    if n == 3:
        return {"face": (8, 3, -2), "edge": (-8, 7, 1), "corner": (8, 8, -8), "by corner": (6, 8, 8)}
    return {"face": (N, N // 3 + 1, -(N // 5) - 2), "edge": (-N, N - 1, N // 3),
            "corner": (N, -N, N), "by corner": (N - 3, N - 4, -N)}


# What each world is recorded at: its anchors by kind, and rho
WORLDS = [(0, ("face", "corner"), 1.0), (3, ("face", "edge", "corner"), 0.37),
          (10, ("face", "edge", "by corner"), 1.0), (30, ("face", "edge", "corner"), 1.0),
          (60, ("face", "by corner", "corner"), 2.5), (200, ("face", "edge", "by corner"), 1.0),
          (1100, ("face", "edge", "by corner"), 0.37)]

# The map's pieces (the add-on's defaults, as the mesh vectors have them)
mesh_vectors = json.load(open(os.path.join(HERE, "..", "vectors", "engine", "mesh_giants.json")))
PIECES = mesh_vectors["maps"][0]["pieces"]
SETTINGS = {"pieces": PIECES}
SHAPE = parts.Shape(PIECES)
BUILD = float(parts.setting(SETTINGS, "build"))
FIRST = int(parts.setting(SETTINGS, "first_level"))


def sample_rows(count):
    """Rows spread over the pieces, the first and the last among them"""
    if count <= SAMPLE_COUNT:
        return list(range(count))
    return sorted({round(i * (count - 1) / (SAMPLE_COUNT - 1)) for i in range(SAMPLE_COUNT)})


def key_of(key):
    return [str(int(c)) for c in key]


def told_pieces(pieces, placer, camera):
    """What a level's pieces are, as recorded"""
    count = len(pieces.kinds)
    rows = sample_rows(count)
    point, up, cell = pieces.center_frame
    origin = pieces.origin(placer)
    if isinstance(origin, np.ndarray):
        origin_told = {"near": B(origin)}
    else:
        origin_told = {"exact": [told(c) for c in origin]}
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
                        # The last two sampled pieces' lattice rows: their keys, and the points' places and normals on the sphere
                        "stand_rows": rows[-2:],
                        "stands": [[key_of(pieces.keys[r]) for r in pieces.piece_rows(row)] for row in rows[-2:]],
                        "points": [B(pieces.points[pieces.piece_rows(row)]) for row in rows[-2:]],
                        "normals": [B(pieces.normals[pieces.piece_rows(row)]) for row in rows[-2:]],
                        "scales": [B(pieces.edge_scales[row - pieces.vertex_count]) if row >= pieces.vertex_count
                                   else None for row in rows]},
             "sums": {"places": B(np.sum(pieces.places, axis=0)), "sizes": bits(np.sum(pieces.sizes)),
                      "frames": B(np.sum(pieces.frames, axis=0)), "points": B(np.sum(pieces.points, axis=0))}}
    # A level placed with digits: one of its edge pieces' lattice points placed exactly (the giant levels' pieces)
    if not isinstance(origin, np.ndarray) and pieces.vertex_count < count and pieces.world.n <= 200:
        row = rows[-1] if rows[-1] >= pieces.vertex_count else count - 1
        stand = pieces.piece_rows(row)
        exact = placer()
        points, normals = pieces.exact_placed(stand, exact)
        with exact.context():
            entry["exact_stand"] = {"row": int(row), "digits": int(exact.digits),
                                    "points": [[told(c) for c in p] for p in points],
                                    "normals": [[told(c) for c in p] for p in normals]}
    return entry


def told_chart(world, q, h):
    """The chart's measures at a world, the camera q (map units) over it"""
    N = world.N
    below = LATTICE.below(None, world, q)
    entry = {"camera": B(q), "below": {"base": [str(int(below.base[0])), str(int(below.base[1]))], "d": cbits(below.D)},
             "to_corner": bits(CHART.to_corner(world, below)), "levels": []}
    unit = LATTICE.unit_level(world)
    # (Level 0's lattice is the cube's corners alone, which the domain's walls don't make points of: none is built there)
    levels = sorted({3, 6, unit - 2, unit + 2} & set(range(1, unit + 8))) if unit > 8 else list(range(1, unit + 3))
    for level in levels:
        C = CHART.cell(world, level)
        M = 1 << level
        point = CHART.center_point(below, C)
        key = LATTICE.center(world, below, level)
        corners, side = CHART.cell_place(world, below, C, level)
        entry["levels"].append({
            "level": level, "cell": fraction(C), "point": [fraction(c) for c in point], "key": key_of(key),
            "world_point": [fraction(c) for c in CHART.scaled(CHART.key_point(key, M), C)],
            "on_level": bool(CHART.on_level(world, point, C)), "near": bool(CHART.near(world, point)),
            "corners": B(corners), "side": bits(side),
            "distortion": bits(CHART.distortion(world.n, level, CHART.to_corner(world, below))),
            "first_radius": "inf" if math.isinf(LATTICE.first_radius(world, level, BUILD, 0.0)) else bits(BUILD)})
    # Cells' sizes at the anchor: measured together, as parts.wanted_levels() asks for a batch
    # (a cell past a float's range is no one's size to measure: Python's float() of its distance raises)
    batch = [k for k in levels if CHART.cell(world, k) < 2 ** 1000]
    sizes = CHART.cell_sizes(world, batch)
    CHART.forget()
    entry["sizes"] = {"levels": batch, "sizes": [bits(sizes[k]) for k in batch]}
    # Placed points of the cube (floats), and with digits
    points = [CHART.scaled(CHART.key_point(LATTICE.center(world, below, k), 1 << k), CHART.cell(world, k))
              for k in batch[-2:]]
    p, nrm = CHART.placed(world, points)
    entry["placed"] = {"points": [[fraction(c) for c in pt] for pt in points], "places": B(p), "normals": B(nrm)}
    return entry


worlds = []
sizes_seen = {}
for n, kinds, rho in WORLDS:
    for kind in kinds:
        A = anchors(n)[kind]
        world = sphere.World(n, A, rho)
        entry = {"n": n, "A": [str(c) for c in A], "rho": bits(rho), "kind": kind, "text": world.text(), "cases": []}
        # A drone at its height (3 units) and far below it, 1e-5 of a unit
        for number, (height, step) in enumerate(((3.0, (0.3137, -0.2171)), (1e-5, (1.7371, 0.4129)))):
            q = camera_over(world, step, height)
            h = max(abs(float(sphere.height(world, q))), 1e-300)
            below = LATTICE.below(None, world, q)
            placer = LATTICE.placer(world, h)
            view = float(parts.setting(SETTINGS, "window")) * 300.0 * h
            exact_from = parts.exact_ratio(SETTINGS, SHAPE, view / h)
            wanted = parts.wanted_levels(LATTICE, world, SETTINGS, h, 2.0 * exact_from * h, below)
            picks = [wanted[len(wanted) // 2], wanted[-1]] if wanted else []
            # Plus the coarsest level kept whole (every point) and a coarse one that isn't, at a small radius
            plan = [(level, BUILD) for level in picks]
            if number == 0:
                plan += [(FIRST, LATTICE.first_radius(world, FIRST, BUILD, 0.0)), (5, math.inf), (6, 3.0)]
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
        print(f"SPHERE PIECES n={n} {kind}: {len(entry['cases'])} cases, origins {[list(c['origin'])[0] for c in entry['cases']]}")

# A level built for another world: where it is in this one's map (the climb and dive loops, a recentered anchor)
transforms = []
for n, A, then in ((10, (1 << 10, 5, -3), (11, (1 << 11, 10, -6))), (10, (1 << 10, 5, -3), (10, (1 << 10, 5, -3))),
                   (10, (1 << 10, 5, -3), (9, (1 << 9, 2, -1))), (60, (-(1 << 60), 77, 1 << 59), (60, (-(1 << 60), 80, 1 << 59))),
                   (200, (1 << 200, 1 << 199, 7), (203, (1 << 203, 1 << 202, 56)))):
    world = sphere.World(n, A, 1.0)
    built = sphere.World(then[0], then[1], 1.0)
    built.transform = None
    offset, scale = LATTICE.transform(world, world.text(), types.SimpleNamespace(
        transform=None, world_text=built.text()))
    transforms.append({"n": n, "A": [str(c) for c in A], "then": built.text(), "offset": B(offset), "scale": bits(scale)})

shape = {"vertex_top": bits(SHAPE.heights[0]), "vertex_low": bits(SHAPE.floor[0]), "vertex_plan": bits(SHAPE.plan[0]),
         "edge_top": bits(SHAPE.heights[1]), "meet": bits(SHAPE.meet)}
constants = {"REDUCED": parts_sphere.REDUCED, "NEAR_SHIFT": parts_sphere.NEAR_SHIFT, "NEAR_N": parts_sphere.NEAR_N,
             "DISTORTION_LIMIT": bits(parts_sphere.DISTORTION_LIMIT), "SAG": bits(parts_sphere.SAG),
             "GLOBAL_POINTS": surface.GLOBAL_POINTS}
cube = {"corners": [list(map(int, loop)) for loop in CHART.topology().corners],
        "positions": B(CHART.topology().positions), "sigma_lo": B(CHART.topology().sigma_lo),
        "sigma_hi": B(CHART.topology().sigma_hi), "bend": B(CHART.topology().chart.bend_norms())}
with open(out, "w") as f:
    json.dump({"about": __doc__.strip().splitlines()[0], "constants": constants, "cube": cube, "pieces": PIECES,
               "shape": shape, "worlds": worlds, "transforms": transforms}, f, separators=(",", ":"))
print(f"{len(worlds)} worlds, {sum(len(w['cases']) for w in worlds)} cases")
print(f"{out}: {os.path.getsize(out)} bytes")
