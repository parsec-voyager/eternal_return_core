"""Golden vectors for the engine's faces and centers modules, from the add-on's Python on the worlds of calls recorded
in flight (the add-on's tools/probes/record_calls.py: each keep_near call carries its world, the map's faces, the
window and the point below):

- "near": surface_substitution.near_faces() of shallow worlds (the faces a level 0 takes), on a thinning of the map's
  faces (every one the Python takes, a share of the others: each face is asked on its own), with the anchor's face
  for the world's exact anchor (keep::World::of());
- "centers": surface_substitution.Centers of deep worlds, made anew from surface.Below(world, center) at windows that
  reach across the face's sides: the part of the mesh walked (the faces placed and every face across their sides,
  renumbered in order), the point below, and each face's (u, v), what the step left over and its ideal point, in the
  order they were placed.

    <Blender's python> -I tools/record_engine_centers.py vectors/engine/centers.json <a built core's folder> <folders of recorded calls>

With --smooth first, the cases of a smooth map instead (the monkey's: vectors/engine/centers_smooth.json, its recorded calls
in keep_tile_monkey_penrose): the map's surface is not written into each case (a smooth chart is made from the whole mesh:
vectors/engine/map_monkey_penrose.json, tools/engine_maps.py), so the cases' faces are the map's own numbers.

Floats as their 64 bits, whole numbers of any size in decimal, fractions as [numerator, denominator].
"""
import importlib, json, os, pickle, struct, sys, types
from fractions import Fraction
import numpy as np
SMOOTH = sys.argv[1] == "--smooth"
if SMOOTH:
    del sys.argv[1]
out, core_folder, folders = sys.argv[1], sys.argv[2], sys.argv[3:]
sys.path.insert(1, core_folder)
package = types.ModuleType("eternal_return")
package.__path__ = [os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender/eternal_return"))]
sys.modules["eternal_return"] = package
bg = importlib.import_module("eternal_return.background")
SS = importlib.import_module("eternal_return.surface_substitution")
surface = importlib.import_module("eternal_return.surface")
bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
B = lambda a: [bits(x) for x in np.asarray(a, dtype=float).ravel()]
I = lambda x: str(int(x))
F = lambda f: [str(Fraction(f).numerator), str(Fraction(f).denominator)]
Q = lambda pair: [F(pair[0]), F(pair[1])]
NEAR_FACES = 160


def part(world, faces, used):
    """The faces used of the map's surface, renumbered in order, as record_engine_keep.py writes a surface"""
    top = world.topology
    vertices = sorted({v for f in used for v in top.corners[f]})
    vertex_at = {v: i for i, v in enumerate(vertices)}
    found = {"positions": B(top.positions[vertices]), "faces": [[vertex_at[v] for v in top.corners[f]] for f in used],
             "ev_x": B(faces.ev_x[used]), "ev_y": B(faces.ev_y[used]), "sigma": B(faces.sigma[used]), "sigma_hi": B(faces.sigma_hi[used]),
             "q_ev_x": [Q(faces.q_ev_x[f]) for f in used], "q_ev_y": [Q(faces.q_ev_y[f]) for f in used], "clip": bool(faces.clip)}
    if faces.clip:
        found.update(polygon=[[[I(c) for c in corner] for corner in faces.polygon[f]] for f in used],
                     side_normals=B(faces.side_normals[used]), side_lengths=B(faces.side_lengths[used]))
    return found


def world_of(world, face_at):
    anchor = world.anchor_point()
    return {"n": world.n, "rho": bits(world.rho), "face": face_at[world.face], "U": I(world.U), "V": I(world.V),
            "anchor": [[I(c) for c in anchor[0]], I(anchor[1])]}


def near(world, faces, center, window, source):
    """near_faces() at the call's window and at ones round it, on a thinning of the faces"""
    count = len(faces.radius)
    if SMOOTH:
        windows = [window * share for share in (0.0, 0.25, 1.0, 3.0)]
        taken = [SS.near_faces(world, faces, np.asarray(center, dtype=float), w) for w in windows]
        return {"from": source, "world": world_of(world, {world.face: world.face}), "center": B(center),
                "asks": [[bits(w), [int(f) for f in found]] for w, found in zip(windows, taken)]}
    windows = [window * share for share in (0.0, 0.25, 1.0, 3.0)]
    taken = [SS.near_faces(world, faces, np.asarray(center, dtype=float), w) for w in windows]
    # Every face the middle windows take (or the nearest of them), the anchor's, and a share of the rest
    some = sorted(set(taken[1]))[:NEAR_FACES] if len(taken[1]) <= NEAR_FACES else sorted(set(taken[1]))[::-(-len(taken[1]) // NEAR_FACES)]
    used = sorted(set(some) | set(taken[0]) | {world.face} | set(range(0, count, max(1, count // NEAR_FACES))))
    face_at = {f: i for i, f in enumerate(used)}
    return {"from": source, "surface": part(world, faces, [world.face]), "world": world_of(world, {world.face: 0}),
            "middle": B(faces.middle[used]), "radius": B(faces.radius[used]), "center": B(center),
            "asks": [[bits(w), [face_at[f] for f in found if f in face_at]] for w, found in zip(windows, taken)]}


def centers(world, faces, center, window, source):
    """Centers made anew of the point below center, out to window"""
    top = world.topology
    center = np.asarray(center, dtype=float)
    below = surface.Below(world, center)
    found = SS.Centers(world, faces, below, center, window)
    used = set(found.uv)
    for f in found.uv:
        used.update(g for s in range(int(top.sides[f])) for g in [top.across(f, s)] if g is not None)
    used = sorted(used | {world.face})
    face_at = {f: f for f in used} if SMOOTH else {f: i for i, f in enumerate(used)}
    return {"from": source, "rule": faces.rule.name, "surface": None if SMOOTH else part(world, faces, used), "world": world_of(world, face_at),
            "below": {"face": face_at[below.face], "base": [I(below.base[0]), I(below.base[1])], "d": B(below.d)},
            "foot": B(center), "window": bits(window),
            "out": [[face_at[f], F(u), F(v), bits(found.extra[f]), Q(found.ideal[f][0]), Q(found.ideal[f][1])] for f, (u, v) in found.uv.items()]}


near_cases, centers_cases = [], []
for folder in folders:
    for name in sorted(os.listdir(folder)):
        if name.startswith("shared_"):
            key, module, cls, data = pickle.load(open(f"{folder}/{name}", "rb"))
            bg.share(getattr(importlib.import_module(f"eternal_return.{module}"), cls).from_shared(data), key)
    source = os.path.basename(folder)
    shallow, deep = set(), set()
    for name in sorted(os.listdir(folder)):
        if not name.startswith("surface_substitution.Level.keep_near_"):
            continue
        call = pickle.load(open(os.path.join(folder, name), "rb"))
        _level, (world, faces, _centers, window, center), _kwargs = bg.loads(call["before"])
        top = world.topology
        if (top.chart_name != "bilinear") == SMOOTH:
            pass
        else:
            continue
        if world.n < SS.FLOAT_N:
            if world.n not in shallow and len(shallow) < 3:
                shallow.add(world.n)
                case = near(world, faces, center, window, source)
                near_cases.append(case)
                print("near", source, "n", world.n, "faces", len(case.get("radius", faces.radius)), "of", len(faces.radius), "taken", [len(a[1]) for a in case["asks"]])
        elif world.n not in deep and len(deep) < 3:
            deep.add(world.n)
            # The call's own window, and ones as wide as the anchor's face is across and wider (map units): the
            # walk across sides
            across = world.rho * float(top.sigma_hi[world.face]) * 2.0 ** min(world.n, 1000)
            for wide in (window, 0.5 * across, 1.5 * across):
                if not np.isfinite(wide):
                    continue
                case = centers(world, faces, center, wide, source)
                centers_cases.append(case)
                print("centers", source, "n", world.n, "window", wide, "faces", len(case["surface"]["faces"]) if case["surface"] else len(top.corners), "placed", len(case["out"]),
                      "extra", max(float(found) for found in [struct.unpack("<d", struct.pack("<Q", row[3]))[0] for row in case["out"]]))
                if len(case["out"]) == 1 and len(top.corners) == 1:
                    break
json.dump({"about": "faces::Faces::near and centers::centers against Eternal Return's Python (surface_substitution.near_faces() "
                    "and Centers) on the worlds of calls recorded in flight. Floats as their 64 bits, whole numbers in decimal, "
                    "fractions as [numerator, denominator].", "near": near_cases, "cases": centers_cases}, open(out, "w"), separators=(",", ":"))
print(len(near_cases), "near cases,", len(centers_cases), "centers cases,", os.path.getsize(out) // 1024, "KB")
