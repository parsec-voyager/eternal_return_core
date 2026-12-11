"""Golden vectors for the engine's pieces module (giant_pieces), from the add-on's Python (surface.giant_faces()
without the core: surface.exact_piece_at() a piece at a time) on the 3D parts' giant-levels builds recorded in flight
(the add-on's tools/probes/record_builds.py: the square and triangle maps' and the Penrose and Darb-i Imam maps'
levels_pieces), each level's pieces cut down to the first few: the solids, the pieces with what they stand on, the
camera from each (floats, or exactly), the window, and the faces the Python cut.

    <Blender's python> -I tools/record_engine_pieces.py vectors/engine/pieces.json <folders of recorded builds>

Floats as their 64 bits, whole numbers of any size in decimal, fractions as [numerator, denominator]. The faces are
held as sets, to a share of the window (the Python's sums run in another order than the core's).
"""
import importlib, inspect, json, os, pickle, struct, sys, types
from fractions import Fraction
import numpy as np
out, folders = sys.argv[1], sys.argv[2:]
package = types.ModuleType("eternal_return")
package.__path__ = [os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender/eternal_return"))]
sys.modules["eternal_return"] = package
bg = importlib.import_module("eternal_return.background")
parts = importlib.import_module("eternal_return.parts")
surface = importlib.import_module("eternal_return.surface")
bg.enabled = False
parts.Shape.native = lambda self: None
bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
B = lambda a: [bits(x) for x in np.asarray(a, dtype=float).ravel()]
F = lambda f: [str(Fraction(f).numerator), str(Fraction(f).denominator)]
MOST_PIECES = 12
A_FOLDER = 3

calls = []
real = surface.giant_faces


def giant_faces(world, level, kinds, counts, points, normals, stretch, scales, relative, window, shape, settings,
                phase, unit=None, scale=None):
    calls.append((world, level, list(kinds), list(counts), np.array(points, dtype=float),
                  np.array(normals, dtype=float), list(stretch), [tuple(s) for s in scales], list(relative),
                  float(window), shape, settings, phase, unit, scale))
    return real(world, level, kinds, counts, points, normals, stretch, scales, relative, window, shape, settings,
                phase, unit=unit, scale=scale)


surface.giant_faces = giant_faces
indices = []
real_colors = parts.face_colors


def face_colors(settings, corners, phase):
    indices.extend(int(index) for _, index in corners)
    return real_colors(settings, corners, phase)


parts.face_colors = face_colors


def windowed(function, arguments):
    names = list(inspect.signature(function).parameters)
    arguments = list(arguments)
    at = names.index("windows")
    if not isinstance(arguments[at], dict):
        given = dict(zip(names, arguments))
        levels = given["levels"] if "levels" in given else [d for d, *_rest in given["level_tiles"]]
        arguments[at] = {level: float(arguments[at]) for level in levels}
    return function, arguments


def case_of(source, world, level, kinds, counts, points, normals, stretch, scales, relative, window, shape, settings,
            phase, unit, scale):
    take = min(MOST_PIECES, len(kinds))
    on = int(sum(counts[:take]))
    indices.clear()
    found = real(world, level, kinds[:take], counts[:take], points[:on], normals[:on], stretch[:take], scales[:take],
                 relative[:take], window, shape, settings, phase, unit=unit, scale=scale)
    if not found:
        return None
    corners = np.concatenate([f.corners for f in found])
    sizes = np.concatenate([f.sizes for f in found])
    shape_case = {"faces": [[kind, int(index), B(face)] for kind in (0, 1) for face, index in shape.faces[kind]],
                  "prisms": [[kind, prism.a, prism.b, B(prism.polygon), bits(prism.low), bits(prism.high)]
                             for kind in (0, 1) for prism in shape.prisms[kind]],
                  "meet": bits(shape.meet), "top": bits(shape.heights[0])}
    if unit is None:
        camera = {"relative": B(np.asarray(relative[:take], dtype=float)), "scale": bits(scale)}
    else:
        camera = {"exact": [[F(c) for c in r] for r in relative[:take]], "unit": F(unit), "rho": bits(world.rho),
                  "n": str(int(world.N))}
    return {"from": source, "level": int(level), "shape": shape_case,
            "pieces": {"kind": [int(k) for k in kinds[:take]], "counts": [int(c) for c in counts[:take]],
                       "points": B(points[:on]), "normals": B(normals[:on]),
                       "stretch": B([float(s) for s in stretch[:take]]), "scales": B(np.asarray(scales[:take], float))},
            "camera": camera, "window": bits(window),
            "out": {"corners": B(corners), "sizes": [int(s) for s in sizes], "index": list(indices)}}


cases = []
for folder in folders:
    calls.clear()
    bg._shared.clear()
    bg._shared_key.clear()
    for name in sorted(os.listdir(folder)):
        if name.startswith("shared_"):
            key, module, cls, data = pickle.load(open(f"{folder}/{name}", "rb"))
            bg.share(getattr(importlib.import_module(f"eternal_return.{module}"), cls).from_shared(data), key)
    for name in sorted(os.listdir(folder)):
        if "levels_pieces" in name:
            function, arguments = windowed(*bg.loads(pickle.load(open(f"{folder}/{name}", "rb"))["call"]))
            function(*arguments)
    # Spread over the flight, floats and exact apart
    made = []
    for exact in (False, True):
        some = [call for call in calls if (call[13] is not None) == exact]
        for call in some[::max(1, len(some) // (2 * A_FOLDER))]:
            case = case_of(os.path.basename(folder), *call)
            if case is not None:
                made.append(case)
    made.sort(key=lambda case: -len(case["out"]["sizes"]))
    kinds = {}
    for case in made:
        way = "exact" if "exact" in case["camera"] else "float"
        if kinds.get(way, 0) < A_FOLDER:
            kinds[way] = kinds.get(way, 0) + 1
            cases.append(case)
            print(case["from"], way, "level", case["level"], "pieces", len(case["pieces"]["kind"]), "faces",
                  len(case["out"]["sizes"]))
json.dump({"about": "pieces::giant_pieces: a giant level's 3D pieces worked out for the camera and cut to the "
                    "window (a cube of window map units' half side round the camera). Each case: the solids by kind "
                    "(shape: each face's kind, the piece of the shape it's of and its corners; each prism's kind, axes, "
                    "polygon, low and high; meet; top), the pieces (each one's kind, how many lattice points it stands "
                    "on, those points from its first and their normals in a row, a vertex piece's stretch or NaN, an "
                    "edge piece's two scales), the camera from each piece's first point (relative and scale, or exact, "
                    "unit, rho and n), the window, and out: the faces the Python cut (corners from the camera, map "
                    "units, in a row; sizes; the piece of the shape each is of). Floats as their 64 bits. From Eternal "
                    "Return's Python engine on builds recorded in flight (the map named in 'from'), each level's "
                    "pieces cut down to the first few.", "cases": cases}, open(out, "w"))
print(len(cases), "cases,", os.path.getsize(out) // 1024, "KB")
