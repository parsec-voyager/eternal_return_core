"""Golden vectors for the engine's keep module (keep_near), from the add-on's Python
(surface_substitution.Level.keep_near()) on calls recorded in flight (the add-on's tools/probes/record_calls.py):
for each, the part of the map's surface its tiles are on, the level, its roots, the world and the point below as
they went in, and which tiles the Python kept, how far they cover, and the roots it placed; and under "exact", the
level's exact steps on their own: every root placed (place_roots), its faces' sides from their roots (side_offsets)
and a camera from a few of its tiles (from_point).

    <Blender's python> -I tools/record_engine_keep.py vectors/engine/keep.json <folders of recorded calls>

Floats as their 64 bits, whole numbers of any size in decimal, fractions as [numerator, denominator]. To the bit:
on a flat chart every float here is a sum of two or three products.
"""
import importlib, json, os, pickle, struct, sys, types
from fractions import Fraction
import numpy as np
out, folders = sys.argv[1], sys.argv[2:]
package = types.ModuleType("eternal_return")
package.__path__ = [os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender/eternal_return"))]
sys.modules["eternal_return"] = package
bg = importlib.import_module("eternal_return.background")
SS = importlib.import_module("eternal_return.surface_substitution")
SS._native = None
C = importlib.import_module("eternal_return.cyclotomic")
bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
B = lambda a: [bits(x) for x in np.asarray(a, dtype=float).ravel()]
I = lambda x: str(int(x))
F = lambda f: [str(Fraction(f).numerator), str(Fraction(f).denominator)]
Q = lambda pair: [F(pair[0]), F(pair[1])]
MOST_TILES = 240


def top_point(world, faces, f, z, d):
    """A ring point of level d on face f in the mesh's units, exactly (as parts_substitution.exact_point() has it)"""
    u, v = faces.uv_exact(f, z, d)
    return world.topology.chart.point_q5(f, u, v)


def record(path, source):
    call = pickle.load(open(path, "rb"))
    level, (world, faces, centers, window, center), _kwargs = bg.loads(call["before"])
    if not len(level.face) or world.topology.chart_name != "bilinear":
        return None
    if len(level.face) > MOST_TILES:
        # A level of thousands of tiles, thinned (what the Python keeps of the rest is worked out below)
        level.take(np.arange(len(level.face))[::-(-len(level.face) // MOST_TILES)])
    # Only the roots of faces that have tiles: the others' don't come into it (a level 0 has every face's)
    with_tiles = set(level.face.tolist())
    level.roots = {f: r for f, r in level.roots.items() if f in with_tiles}
    if not all(type(c) is int for root in level.roots.values() for c in root[0]):
        return None
    top = world.topology
    before = {(int(f), int(k), int(r), bool(m), tuple(int(c) for c in coef)): row
              for row, (f, k, r, m, coef) in enumerate(zip(level.face, level.kind, level.rot, level.mirror, level.coef))}
    placed_before = {f: r[1] is not None for f, r in level.roots.items()}
    roots_before = [[int(f), [I(c) for c in r[0]], None if r[1] is None else B([*r[1], r[2], r[3]])] for f, r in level.roots.items()]
    tiles_before = {"d": level.d, "scale": bits(level.scale), "face": level.face.tolist(), "kind": level.kind.tolist(),
                    "rot": level.rot.tolist(), "mirror": [bool(m) for m in level.mirror], "coef": level.coef.ravel().tolist(),
                    "rel": B(level.rel)}
    # The level's exact steps on their own, as the Python has them: every root placed anew (place_roots), its
    # faces' sides from their roots (side_offsets) and a camera from a few of its tiles (from_point)
    scratch = level.copy()
    scratch.roots = {f: [r[0], None, 0.0, 0.0] for f, r in level.roots.items()}
    scratch.__dict__.pop("_face_sides", None)
    places = [[f, B([*root[1], root[2], root[3]])] for f in scratch.roots for root in [scratch.place_root(world, faces, f)]]
    sides = []
    if faces.clip:
        scratch.face_sides(faces, np.arange(len(scratch.face)))
        sides = [[f, B(offsets)] for (f, _root), offsets in scratch._face_sides.items()]
    anchor_x, anchor_d = world.anchor_point()
    camera = [Fraction(x, anchor_d) + Fraction(k + 1, 7 << world.n) for k, x in enumerate(anchor_x)]
    grow = faces.rule.q_grow(level.d)
    seen_from = []
    for row in np.unique(level.face, return_index=True)[1][:6].tolist():
        f = int(level.face[row])
        z = tuple(int(a) + int(b) for a, b in zip(level.roots[f][0], level.coef[row]))
        point = top_point(world, faces, f, z, level.d)
        seen_from.append([f, [I(c) for c in z], B([C.q_float(C.q_mul(C.q_sub((c, Fraction(0)), p), grow)) for c, p in zip(camera, point)])])
    # What the Python keeps: its tiles as they are before any re-rooting moves their coefficients
    placed = {}
    real_place = SS.Level.place_root

    def place_root(self, world_, faces_, f):
        root = real_place(self, world_, faces_, f)
        if not placed_before.get(f, True):
            placed[int(f)] = B([*root[1], root[2], root[3]])
        return root
    SS.Level.place_root, real_reroot, SS.Level.reroot = place_root, SS.Level.reroot, lambda self, limit=None: None
    had = len(level.face)
    try:
        level.keep_near(world, faces, centers, window, center)
    finally:
        SS.Level.place_root, SS.Level.reroot = real_place, real_reroot
    rows = [before[(int(f), int(k), int(r), bool(m), tuple(int(c) for c in coef))]
            for f, k, r, m, coef in zip(level.face, level.kind, level.rot, level.mirror, level.coef)]
    none = had > 0 and len(level.face) == 0 and level.window == 0.0 and not np.array_equal(level.center, np.asarray(center, dtype=float))
    # The part of the surface the level is on: its faces and their vertices, renumbered
    used = sorted({f for f, *_ in roots_before} | set(tiles_before["face"]) | (set(centers.ideal) if centers is not None and world.n >= SS.FLOAT_N else set()))
    face_at = {f: i for i, f in enumerate(used)}
    vertices = sorted({v for f in used for v in top.corners[f]})
    vertex_at = {v: i for i, v in enumerate(vertices)}
    surface = {"positions": B(top.positions[vertices]), "faces": [[vertex_at[v] for v in top.corners[f]] for f in used],
               "ev_x": B(faces.ev_x[used]), "ev_y": B(faces.ev_y[used]), "sigma": B(faces.sigma[used]), "sigma_hi": B(faces.sigma_hi[used]),
               "q_ev_x": [Q(faces.q_ev_x[f]) for f in used], "q_ev_y": [Q(faces.q_ev_y[f]) for f in used], "clip": bool(faces.clip)}
    if faces.clip:
        surface.update(polygon=[[[I(c) for c in corner] for corner in faces.polygon[f]] for f in used],
                       side_normals=B(faces.side_normals[used]), side_lengths=B(faces.side_lengths[used]))
    tiles_before["face"] = [face_at[f] for f in tiles_before["face"]]
    seen = [] if centers is None or world.n < SS.FLOAT_N else [[face_at[f], Q(ideal[0]), Q(ideal[1]), bits(centers.extra[f])] for f, ideal in centers.ideal.items()]
    anchor = world.anchor_point()
    return {"from": source, "rule": faces.rule.name, "surface": surface, "level": tiles_before,
            "roots": [[face_at[f], tau, at] for f, tau, at in roots_before],
            "world": {"n": world.n, "rho": bits(world.rho), "anchor": [[I(c) for c in anchor[0]], I(anchor[1])]},
            "centers": seen, "window": bits(window), "center": B(center),
            "exact": {"places": [[face_at[f], at] for f, at in places], "sides": [[face_at[f], at] for f, at in sides],
                      "camera": [F(c) for c in camera], "from": [[face_at[f], z, at] for f, z, at in seen_from]},
            "out": {"rows": rows, "window": bits(level.window), "placed": [[face_at[f], at] for f, at in sorted(placed.items())], "none": bool(none)}}


cases = []
for folder in folders:
    for name in sorted(os.listdir(folder)):
        if name.startswith("shared_"):
            key, module, cls, data = pickle.load(open(f"{folder}/{name}", "rb"))
            bg.share(getattr(importlib.import_module(f"eternal_return.{module}"), cls).from_shared(data), key)
    # Two shallow (placed and tested in floats) and two deep (exactly, a face at a time) of each, where it has them
    kept = {True: 0, False: 0}
    for name in sorted(os.listdir(folder)):
        if name.startswith("surface_substitution.Level.keep_near_"):
            case = record(os.path.join(folder, name), os.path.basename(folder))
            if case is not None and kept[case["world"]["n"] < SS.FLOAT_N] < 2:
                cases.append(case)
                kept[case["world"]["n"] < SS.FLOAT_N] += 1
                print(case["from"], case["rule"], "n", case["world"]["n"], "tiles", len(case["level"]["face"]), "->", len(case["out"]["rows"]),
                      "faces", len(case["surface"]["faces"]), "placed", len(case["out"]["placed"]), "centers", len(case["centers"]), "none", case["out"]["none"])
json.dump({"about": "keep::keep_near against Eternal Return's Python (surface_substitution.Level.keep_near()) on calls "
                    "recorded in flight: the surface the level is on (its faces renumbered), the level, its roots, "
                    "the world, the point below, and what the Python kept. Floats as their 64 bits, whole numbers in "
                    "decimal, fractions as [numerator, denominator]. To the bit.", "cases": cases}, open(out, "w"), separators=(",", ":"))
print(len(cases), "cases,", os.path.getsize(out) // 1024, "KB")
