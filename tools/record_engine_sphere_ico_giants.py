"""Golden vectors for the engine's sphere_ico_giants module (the icosahedron sphere map's giant frames levels, each the
faces of its pieces that reach a window round the camera, worked out in floats or exactly and cut to it), from the
add-on's Python (parts_sphere.add_levels() on parts_ico's chart, parts.exact_piece() and parts.exact_build(), the core's
own split_shells splitting the windows' faces) on worlds from the globe down past 2^1024, anchored inside a face, by an
edge, at and by an icosahedron corner, with the drone at its height and far below it: for each, the giant levels next to
the boundary and a few coarse ones, with each level's window, the pieces the Python worked out for it (each one's kind,
the keys it stands on and whether it was worked out exactly, in order, as a hash) and the faces it cut (counted,
summed, a sample).

    <Blender's python> -I tools/record_engine_sphere_ico_giants.py vectors/engine/sphere_ico_giants.json <a built core's folder>

Floats are kept as their 64 bits, whole numbers as decimal strings. The pieces' solids come along (parts.Shape's
measures), so the vectors stand alone.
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
tiling = importlib.import_module("eternal_return.tiling")
import numpy as np
np.seterr(all="ignore")
assert getattr(tiling._native, "split_shells", None) is not None, "the core (its folder) splits the windows' faces"

bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
B = lambda a: [bits(x) for x in np.asarray(a, dtype=float).ravel()]
CHART = parts_ico.ICO
LATTICE = parts_ico.LATTICE
FACES = sphere_chart.ICO_FACES
# Every so many faces sampled whole; every face is in the sums
SAMPLE_FACES = 3

mesh_vectors = json.load(open(os.path.join(HERE, "..", "vectors", "engine", "mesh_giants.json")))
PIECES = mesh_vectors["maps"][0]["pieces"]
SETTINGS = {"pieces": PIECES}
SHAPE = parts.Shape(PIECES)
FIRST = int(parts.setting(SETTINGS, "first_level"))

# What the Python picked, in order: each level's pieces (kind, the keys it stands on, exact), by spying on
# exact_piece(); and a face's piece index in place of its color, so the faces carry which piece of the shape they are of
picked = []
original = parts.exact_piece


def spy(pieces, row, level, camera, local, window, shape, settings, phases, placer):
    picked.append((int(level), int(pieces.kinds[row]),
                   [tuple(int(c) for c in pieces.keys[r]) for r in pieces.piece_rows(row)], placer is not None))
    return original(pieces, row, level, camera, local, window, shape, settings, phases, placer)


parts.exact_piece = spy
parts.face_colors = lambda settings, faces, phase: [[float(index)] for _, index in faces]


def fnv(text):
    """FNV-1a, 64 bits, of text's UTF-8 bytes"""
    h = 0xcbf29ce484222325
    for byte in text.encode():
        h = ((h ^ byte) * 0x100000001b3) & 0xffffffffffffffff
    return h


def pick_text(kind, keys):
    return f"{kind}:" + ",".join("/".join(str(c) for c in key) for key in keys) + ";"


def anchor(n, kind):
    """An anchor on a world's icosahedron: inside a face, by an edge, at a corner and by one (as the pieces' recorder's)"""
    N = 1 << n
    if n == 0:
        return {"corner": (0, (1, 0, 0)), "corner 2": (11, (0, 0, 1))}[kind]
    if n == 3:
        return {"face": (3, (3, 3, 2)), "edge": (5, (4, 0, 4)), "corner": (9, (8, 0, 0)), "by corner": (16, (6, 1, 1))}[kind]
    # (a unit is 2^(-n / 5) map units close to a corner: as far from it as a unit is still about 1e-7 of a map unit
    # in a world past 2^400, the point below can't be told from the anchor inside that, in any host)
    k = 0 if n < 400 else n - 120
    return {"face": (3, (N - N // 3 - 1 - N // 5 - 2, N // 3 + 1, N // 5 + 2)), "edge": (8, (N - N // 3, 0, N // 3)),
            "corner": (12, (0, N, 0)), "by corner": (16, (N - 3 * 2 ** k, 2 ** (k + 1), 2 ** k))}[kind]


def world_of(n, kind, rho):
    f, weights = anchor(n, kind)
    return sphere_ico.IcoWorld(n, (FACES[f], list(weights)), rho)


def told_world(world, kind):
    return {"n": world.n, "anchor": {"face": [int(v) for v in world.A[0]], "weights": [str(int(w)) for w in world.A[1]]},
            "rho": bits(world.rho), "kind": kind, "text": world.text(), "cases": []}


def camera_over(world, step, height):
    """A map point `height` units over the surface `step` units along the anchor's face from the anchor (a step that is no
    fraction of a cell, so no lattice point is a tie)"""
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


# What each world is recorded at: its anchors by kind, rho and the views (drone heights across the window) at the two
# drone heights
WORLDS = [(0, ("corner", "corner 2"), 1.0, 300.0), (3, ("face", "edge", "corner"), 0.37, 3000.0),
          (10, ("face", "edge", "by corner"), 1.0, 300.0), (30, ("face", "edge", "corner"), 1.0, 3000.0),
          (60, ("face", "by corner", "corner"), 2.5, 300.0), (200, ("face", "edge", "by corner"), 1.0, 3000.0),
          (1100, ("face", "edge", "by corner"), 0.37, 300.0)]


def told_faces(faces):
    rows = list(range(0, len(faces.sizes), max(1, len(faces.sizes) // SAMPLE_FACES)))[:SAMPLE_FACES]
    starts = np.concatenate([[0], np.cumsum(faces.sizes)])
    index = faces.colors[:, 0].astype(np.int64)
    return {"count": int(len(faces.sizes)), "corners": int(np.sum(faces.sizes)), "sum": B(np.sum(faces.corners, axis=0)),
            "rows": rows, "sample": [B(faces.corners[starts[r]:starts[r + 1]]) for r in rows],
            "index_sum": int(index.sum()), "index": [int(index[r]) for r in rows]}


def record_case(world, camera, view_share, coarse):
    """The giant levels next to the boundary, the coarse levels asked for and the first two, for a camera: the case as
    recorded, or None if there are no giant levels"""
    q = camera
    h = max(abs(float(sphere.height(world, q))), 1e-300)
    below = LATTICE.below(None, world, q)
    view = float(parts.setting(SETTINGS, "window")) * view_share * h
    exact_from = parts.exact_ratio(SETTINGS, SHAPE, view / h)
    wanted = parts.wanted_levels(LATTICE, world, SETTINGS, h, 2.0 * exact_from * h, below)
    sizes = LATTICE.cell_sizes(world, wanted, below)
    boundary = next((k for k in wanted if sizes[k] < exact_from * h), (wanted[-1] + 1) if wanted else FIRST)
    # (a level whose cells are past a float's range has no size: Python raises measuring it)
    least = max(FIRST, world.n + 2 - 1000)
    levels = sorted(set(range(max(FIRST, boundary - 4), boundary)) | {least, least + 1} | set(coarse))
    levels = [k for k in levels if least <= k < boundary]
    if not levels:
        return None
    windows, cell = parts.level_windows(LATTICE, world, levels, view, 0.0, below)
    placer = LATTICE.placer(world, h)
    picked.clear()
    found = LATTICE.add_levels(world, camera, q, h, windows, levels, SETTINGS, SHAPE, 1, placer)
    built = parts.exact_build(world, camera, windows, cell, view, found)
    out_levels = []
    for level in levels:
        reach, faces, size = built.levels[level]
        mine = [p for p in picked if p[0] == level]
        text = "".join(pick_text(kind_, keys) for _l, kind_, keys, _x in mine)
        entry_level = {"level": int(level), "window": bits(reach), "size": bits(size),
                       "picks": {"count": len(mine), "kinds": "".join(str(p[1]) for p in mine),
                                 "exact": "".join("1" if p[3] else "0" for p in mine), "hash": fnv(text)}}
        if faces is not None:
            entry_level["faces"] = told_faces(faces)
        out_levels.append(entry_level)
    exacts = sum(p[3] for p in picked)
    print(f"ICO GIANTS n={world.n} {world.text()[:24]}: levels {levels}, {len(picked)} pieces ({exacts} exact), "
          f"faces {[e['faces']['count'] if 'faces' in e else 0 for e in out_levels]}")
    return {"camera": B(camera), "h": bits(h), "view": bits(view), "levels": out_levels}


# The view's share of the drone's height the exact pieces' window is searched at (a window of that many drone heights,
# more or less)
VIEWS_FAR = 30000.0


def has_exact(world, camera, level):
    """Whether a camera has a piece of the level worked out exactly in its window"""
    h = max(abs(float(sphere.height(world, camera))), 1e-300)
    below = LATTICE.below(None, world, camera)
    view = float(parts.setting(SETTINGS, "window")) * VIEWS_FAR * h
    windows, _cell = parts.level_windows(LATTICE, world, [level], view, 0.0, below)
    picked.clear()
    try:
        LATTICE.add_levels(world, camera, camera, h, windows, [level], SETTINGS, SHAPE, 1, LATTICE.placer(world, h))
    except (MemoryError, ValueError):
        return False
    return any(p[3] for p in picked)


def forced(world, camera, level):
    """The pieces of a level near the camera (a post and a beam, the nearest of each) worked out by parts.exact_piece()
    both in floats and exactly, whichever the add-on would: for a window a share wider than the piece's distance"""
    h = max(abs(float(sphere.height(world, camera))), 1e-300)
    below = LATTICE.below(None, world, camera)
    placer = LATTICE.placer(world, h)
    radius = 3.5
    center = LATTICE.center(world, below, level)
    pieces = parts_sphere.Pieces(CHART, world, level, center, radius, SETTINGS, SHAPE)
    local, rounding = pieces.camera(camera, placer)
    scale = pieces.scale(world.rho)
    distances = parts.piece_distances(SHAPE, pieces.frames, pieces.places, pieces.sizes, pieces.kinds, local) * pieces.sizes
    told = []
    for kind in (0, 1):
        rows = np.flatnonzero(pieces.kinds == kind)
        row = int(rows[np.argmin(np.abs(distances[rows]))])
        window = float(1.5 * abs(distances[row]) * scale + 1e-3 * pieces.sizes[row] * scale)
        for exact in (False, True):
            faces = parts.exact_piece(pieces, row, level, camera, local, window, SHAPE, SETTINGS, 1, placer if exact else None)
            entry = {"kind": kind, "row": row, "exact": exact, "window": bits(window)}
            if faces is not None:
                entry["faces"] = told_faces(faces)
            told.append(entry)
    return {"level": int(level), "radius": bits(radius), "camera": B(camera), "h": bits(h), "pieces": told}


worlds = []
for n, kinds, rho, views in WORLDS:
    for kind in kinds:
        world = world_of(n, kind, rho)
        entry = told_world(world, kind)
        for height, step in ((3.0, (0.3137, 0.2171)), (1e-5, (1.7371, 0.4129))):
            case = record_case(world, camera_over(world, step, height), views, [])
            if case is not None:
                entry["cases"].append(case)
        if entry["cases"]:
            worlds.append(entry)

# A coarse level's pieces are far too big for floats to place from their vertex (their places' rounding is past 1e-7 of
# the drone's height), so the pieces in the window of a drone at its height are all worked out in floats unless a coarse
# level's post is by it: the drone on a face next to one of the level's lattice points (here one a quarter of the way
# along the face's first edge and an eighth along its second, a point of every level from the third, far from the
# corners where the chart is small), by the wall of its post. Found by bisecting how far from the point the
# anchor is (the drone follows it, as it does in flight) for where the camera is on the wall of the post (its distance
# from the post's solid changing sign), then trying the anchors a window from the wall, either side. The pieces there
# are worked out again in floats and exactly (forced()), a post and a beam, for the beam's too.
def post_distance(n, rho, height, level, along, mirrored=False):
    """The camera's distance from the post of the level at its lattice point (N / 4, N / 8; map units, negative inside
    it), for an anchor `along` units from that point along the face's first edge and 0.4 of that along its second"""
    N = 1 << n
    j = int(0.4 * along)
    weights = [5 * N // 8 - along - j, N // 4 + along, N // 8 + j]
    if mirrored:
        # (the same weights with the first two swapped: the anchor's fold is then a reflection, which mirrors the pieces'
        # frames, as the add-on's exact_piece() puts right)
        weights[0], weights[1] = weights[1], weights[0]
    world = sphere_ico.IcoWorld(n, (FACES[3], weights), rho)
    camera = camera_over(world, (0.3137, 0.2171), height)
    h = max(abs(float(sphere.height(world, camera))), 1e-300)
    below = LATTICE.below(None, world, camera)
    placer = LATTICE.placer(world, h)
    pieces = parts_sphere.Pieces(CHART, world, level, LATTICE.center(world, below, level), 3.5, SETTINGS, SHAPE)
    local, _ = pieces.camera(camera, placer)
    distances = parts.piece_distances(SHAPE, pieces.frames, pieces.places, pieces.sizes, pieces.kinds, local) * pieces.sizes
    return float(distances[pieces.middle_piece]) * pieces.scale(world.rho), world, camera


for n, rho in ((30, 1.0), (60, 2.5), (200, 1.0), (1100, 0.37)):
    N = 1 << n
    unit = LATTICE.unit_level(sphere_ico.IcoWorld(n, (FACES[3], [N, 0, 0]), rho))
    mirrored = n in (60, 1100)
    for height, level in ((3.0, max(FIRST + 2, unit - 30)), (1e-5, unit - 12)):
        C = int(Fraction(N, 1 << level))
        low, high = max(1, int(0.002 * C)), int(0.3 * C)
        if post_distance(n, rho, height, level, low, mirrored)[0] >= 0.0 or post_distance(n, rho, height, level, high, mirrored)[0] <= 0.0:
            print(f"ICO GIANTS n={n}: the post of level {level} has no wall between {low} and {high}")
            continue
        while high - low > 1:
            middle = (low + high) // 2
            if post_distance(n, rho, height, level, middle, mirrored)[0] < 0.0:
                low = middle
            else:
                high = middle
        # How far the wall is in map units per unit of the anchor's distance, and the window the add-on looks in
        slope = (post_distance(n, rho, height, level, high + max(1, C // 1000), mirrored)[0] - post_distance(n, rho, height, level, high, mirrored)[0]) / max(1, C // 1000)
        window = float(parts.setting(SETTINGS, "window")) * VIEWS_FAR * height
        found = False
        for share in (0.3, -0.3, 0.6, -0.6, 0.1, -0.1, 0.9, -0.9, 0.0):
            along = high + int(share * window / slope)
            if along < 1:
                continue
            _d, world, camera = post_distance(n, rho, height, level, along, mirrored)
            if has_exact(world, camera, level):
                case = record_case(world, camera, VIEWS_FAR, [level - 1, level, level + 1])
                entry = told_world(world, "by a post, mirrored" if mirrored else "by a post")
                entry["cases"] = [case]
                entry["forced"] = forced(world, camera, level)
                worlds.append(entry)
                found = True
                break
        if not found:
            print(f"ICO GIANTS n={n}: no exact piece near level {level} (the wall at {high}, slope {slope})")

c = SHAPE.core[0]
giant = {"plan": B(SHAPE.plan), "floor": B(SHAPE.floor), "past": bits(SHAPE.past),
         "core": None if c is None else B(c), "heights": B(SHAPE.heights), "meet": bits(SHAPE.meet)}
constants = {"EXACT_SHARE": bits(parts.EXACT_SHARE), "DISTORTION_LIMIT": bits(parts_sphere.DISTORTION_LIMIT),
             "SAG": bits(parts_sphere.SAG)}
with open(out, "w") as f:
    json.dump({"about": __doc__.strip().splitlines()[0], "constants": constants, "pieces": PIECES, "shape": giant,
               "worlds": worlds}, f, separators=(",", ":"))
print(f"{len(worlds)} worlds, {sum(len(w['cases']) for w in worlds)} cases")
print(f"{out}: {os.path.getsize(out)} bytes")
