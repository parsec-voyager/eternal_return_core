"""Golden vectors for the engine's near module (lattice_near), from the add-on's Python
(parts_substitution.lattice_near(), with the core's own version of it turned off) on calls recorded in flight (the
add-on's tools/probes/record_calls.py): each call's level cut down to the tiles round the point it was for, on the
part of the map's mesh they're on (its faces, edges and vertices renumbered in order), and the corners, edges and
neighbors the Python finds: every tile it's given, and those within a smaller reach.

    <Blender's python> -I tools/record_engine_near.py vectors/engine/near.json <folders of recorded calls>

Floats as their 64 bits, whole numbers of any size in decimal, fractions as [numerator, denominator]. The whole
numbers to the last one; the floats to a few last bits (the Python's are sums of products by numpy's library for
them, which adds them in an order of its own).

Rhomb meshes' cases are worked out twice, the second time with every corner on a face's side taken one at a time in
whole numbers of any size (the deep levels' way, which no recording here goes: it numbers those corners as it meets
them, not in their keys' order): "slow" in each answer.
"""
import copy, importlib, json, math, os, pickle, struct, sys, types
from fractions import Fraction
import numpy as np
out, folders = sys.argv[1], sys.argv[2:]
package = types.ModuleType("eternal_return")
package.__path__ = [os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender/eternal_return"))]
sys.modules["eternal_return"] = package
bg = importlib.import_module("eternal_return.background")
SS = importlib.import_module("eternal_return.surface_substitution")
PS = importlib.import_module("eternal_return.parts_substitution")
SS._native = None
bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
B = lambda a: [bits(x) for x in np.asarray(a, dtype=float).ravel()]
I = lambda x: str(int(x))
F = lambda f: [str(Fraction(f).numerator), str(Fraction(f).denominator)]
Q = lambda pair: [F(pair[0]), F(pair[1])]
W = lambda a: [int(x) for x in np.asarray(a).ravel()]
# The tiles kept of a recorded level: those within this many of its cells of the point it was for
KEEP_CELLS = 3.5
INNER_CELLS = 1.5


def found_as(near, face_at):
    return {"places": B(near.places), "normals": B(near.normals), "slopes": B(near.slopes),
            "copy_face": [face_at[int(f)] for f in near.copy_face], "copy_rel": W(near.copy_rel),
            "home": [face_at[int(f)] for f in near.home], "edges": W(near.edges), "neighbors": W(near.neighbors),
            "width": int(near.neighbors.shape[1])}


def record(path, source):
    call = pickle.load(open(path, "rb"))
    _own, (world, faces, level, center, reach), _kwargs = bg.loads(call["before"])
    top = world.topology
    if not len(level.face) or top.chart_name != "bilinear":
        return None
    if not all(type(c) is int for root in level.roots.values() for c in root[0]):
        return None
    # The level cut down to the tiles round the point: lattice_near()'s own test, with a small reach
    rule = level.rule
    turn = rule.orient[level.rot, level.mirror.astype(np.int64)]
    cents = level.rel + np.einsum("tij,tj->ti", turn, rule.middles[level.kind])
    with np.errstate(over="ignore", invalid="ignore"):
        places = level.map_points(world, faces, np.arange(len(level.face)), cents)
        away = np.linalg.norm(places - center, axis=1)
        stretch = level.scale * float(faces.sigma_hi[level.face[int(np.argmin(away))]])
        level.take(np.flatnonzero(away - rule.radii[level.kind] * level.scale * faces.sigma_hi[level.face] <= KEEP_CELLS * stretch))
    if not 20 <= len(level.face) <= 700:
        return None
    with_tiles = set(level.face.tolist())
    level.roots = {f: [r[0], None, 0.0, 0.0] for f, r in level.roots.items() if f in with_tiles}
    for cache in ("_face_sides", "_sides", "source", "origin"):
        level.__dict__.pop(cache, None)
    tile_faces = sorted(with_tiles)
    # The part of the mesh the tiles are on, renumbered in order
    if faces.clip:
        atlas, tiles = PS.atlas_of(top, faces), PS.prototiles_of(faces.rule)
        crossing = {(f, s): found for (f, s), found in atlas.crossing.items() if f in with_tiles}
        used = sorted(with_tiles | {g for g, _k, _c in crossing.values()})
        face_at = {f: i for i, f in enumerate(used)}
        mesh = {"kind": "girih", "width": int(tiles.corners.shape[3]), "corners": W(tiles.corners), "directions": W(tiles.directions),
                "count": W(tiles.count), "group": W(atlas.group[used]), "turn": W(faces.turn[used]),
                "labels": [[I(c) for c in faces.labels[f][0]] for f in used],
                "crossing": [[face_at[f], s, face_at[g], int(k), [I(x) for x in c]] for (f, s), (g, k, c) in sorted(crossing.items())],
                "glued": [bool(atlas.glued[f]) for f in used], "sides": W(top.sides[used])}
    else:
        side_edge, side_forward, edges, edge_home, vertex_home = PS.topology_arrays(top)
        mesh_edges = sorted({int(e) for f in tile_faces for e in side_edge[f]})
        mesh_vertices = sorted({int(v) for e in mesh_edges for v in edges[e]})
        used = sorted(with_tiles | {int(edge_home[e]) for e in mesh_edges} | {int(vertex_home[v]) for v in mesh_vertices})
        face_at = {f: i for i, f in enumerate(used)}
        edge_at, vertex_at = {e: i for i, e in enumerate(mesh_edges)}, {v: i for i, v in enumerate(mesh_vertices)}
        # (a face that's here only as a home has no tiles: its sides aren't looked at)
        mesh = {"kind": "rhombs", "corners": W(PS.CORNERS), "legs": W(PS.LEGS),
                "side_edge": [edge_at.get(int(e), 0) for f in used for e in side_edge[f]],
                "side_forward": [bool(x) for f in used for x in side_forward[f]],
                "edges": [vertex_at[int(v)] for e in mesh_edges for v in edges[e]],
                "edge_home": [face_at[int(edge_home[e])] for e in mesh_edges],
                "vertex_home": [face_at[int(vertex_home[v])] for v in mesh_vertices],
                "k2": [PS.E2[int(faces.kind[f])] for f in used]}
    vertices = sorted({v for f in used for v in top.corners[f]})
    place_at = {v: i for i, v in enumerate(vertices)}
    surface = {"positions": B(top.positions[vertices]), "faces": [[place_at[v] for v in top.corners[f]] for f in used],
               "ev_x": B(faces.ev_x[used]), "ev_y": B(faces.ev_y[used]), "sigma": B(faces.sigma[used]), "sigma_hi": B(faces.sigma_hi[used]),
               "q_ev_x": [Q(faces.q_ev_x[f]) for f in used], "q_ev_y": [Q(faces.q_ev_y[f]) for f in used], "clip": bool(faces.clip)}
    if faces.clip:
        surface.update(polygon=[[[I(c) for c in corner] for corner in faces.polygon[f]] for f in used],
                       side_normals=B(faces.side_normals[used]), side_lengths=B(faces.side_lengths[used]))
    tiles_in = {"d": level.d, "scale": bits(level.scale), "face": [face_at[f] for f in level.face.tolist()], "kind": level.kind.tolist(),
                "rot": level.rot.tolist(), "mirror": [bool(m) for m in level.mirror], "coef": level.coef.ravel().tolist(), "rel": B(level.rel)}
    roots = [[face_at[f], [I(c) for c in r[0]]] for f, r in level.roots.items()]
    anchor = world.anchor_point()
    answers = []
    for reach_cells in (math.inf, INNER_CELLS):
        fresh = level.copy()
        fresh.__dict__.pop("source", None)
        near = PS.lattice_near(world, faces, fresh, center, reach_cells)
        if not len(near.places):
            return None
        slow = None
        if not faces.clip:
            # Again with every corner on a side taken one at a time
            real, again = PS.fits, level.copy()
            PS.fits = lambda *values: len(values) == 2 and real(*values)
            try:
                slow = found_as(PS.lattice_near(world, faces, again, center, reach_cells), face_at)
            finally:
                PS.fits = real
        answers.append({"reach": None if math.isinf(reach_cells) else reach_cells, **found_as(near, face_at), "slow": slow,
                        "placed": [[face_at[f], B([*r[1], r[2], r[3]])] for f, r in fresh.roots.items() if r[1] is not None]})
    return {"from": source, "rule": faces.rule.name, "surface": surface, "mesh": mesh, "level": tiles_in, "roots": roots,
            "world": {"n": world.n, "rho": bits(world.rho), "anchor": [[I(c) for c in anchor[0]], I(anchor[1])]},
            "center": B(center), "answers": answers}


cases = []
for folder in folders:
    for name in sorted(os.listdir(folder)):
        if name.startswith("shared_"):
            key, module, cls, data = pickle.load(open(f"{folder}/{name}", "rb"))
            bg.share(getattr(importlib.import_module(f"eternal_return.{module}"), cls).from_shared(data), key)
    kept = 0
    for name in sorted(os.listdir(folder)):
        if name.startswith("parts_substitution.lattice_near_") and kept < 3:
            case = record(os.path.join(folder, name), os.path.basename(folder))
            if case is not None:
                cases.append(case)
                kept += 1
                print(case["from"], case["rule"], case["mesh"]["kind"], "n", case["world"]["n"], "d", case["level"]["d"], "tiles", len(case["level"]["face"]),
                      "faces", len(case["surface"]["faces"]), "of them with tiles", len(case["roots"]),
                      "corners", [len(a["home"]) for a in case["answers"]], "edges", [len(a["edges"]) // 2 for a in case["answers"]],
                      "widths", [a["width"] for a in case["answers"]],
                      "slow the same:", [None if a["slow"] is None else a["slow"] == {k: a[k] for k in a["slow"]} for a in case["answers"]])
json.dump({"about": "near::lattice_near against Eternal Return's Python (parts_substitution.lattice_near()) on calls recorded "
                    "in flight, each level cut down to the tiles round its point, on the part of the mesh they're on (faces, "
                    "edges and vertices renumbered in order): the corners, edges and neighbors of every tile given (reach "
                    "null) and of those within a smaller reach. Floats as their 64 bits, whole numbers in decimal, fractions "
                    "as [numerator, denominator]. Whole numbers to the last; floats to a few last bits.", "cases": cases},
          open(out, "w"), separators=(",", ":"))
print(len(cases), "cases,", os.path.getsize(out) // 1024, "KB")
