"""Golden vectors for the engine's bars module (level_bars), from the add-on's Python
(surface_substitution.level_bars(): plain levels, and coarse ones cut to their box) on floor builds recorded in
flight (the add-on's
tools/probes/record_builds.py), each cut down to the tiles nearest the camera: the part of the map's surface they're
on, the tiles with what their faces give them, the rule's tables, the motif's bars, the view and the host's
measures as the binding takes them, and the polygons the Python drew.

    <Blender's python> -I tools/record_engine_bars.py vectors/engine/bars.json <folders of recorded builds>

Maps with flat charts only (a mesh's flat and twisted faces): a smooth chart's trees aren't recorded here, and the
add-on's tools/checks/level_bars.py holds the two against each other on those. Floats as their 64 bits, whole
numbers of any size in decimal, fractions as [numerator, denominator]. The polygons are held as sets, to a share of
their size (the Python's numpy sums a tile's products in another order than a loop does).
"""
import importlib, json, math, os, pickle, struct, sys, types
from fractions import Fraction
import numpy as np
out, folders = sys.argv[1], sys.argv[2:]
package = types.ModuleType("eternal_return")
package.__path__ = [os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender/eternal_return"))]
sys.modules["eternal_return"] = package
bg = importlib.import_module("eternal_return.background")
SS = importlib.import_module("eternal_return.surface_substitution")
surface = importlib.import_module("eternal_return.surface")
# The Python's own bars, not the core's, which level_bars() asks first since the core drew them (the rest of the
# add-on may ask the core as it does in flight: a world's, a face's, a chart's)
SS.core_bars = lambda *args, **kwargs: None
bg.enabled = False
bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
B = lambda a: [bits(x) for x in np.asarray(a, dtype=float).ravel()]
I = lambda x: str(int(x))
F = lambda f: [str(Fraction(f).numerator), str(Fraction(f).denominator)]
Q = lambda pair: [F(pair[0]), F(pair[1])]
MOST_TILES = 24
A_FOLDER = 3

calls = []
real = SS.level_bars


def level_bars(world, faces, level, motifs, center, window, box=False, camera=None, outline_within=0.0, height=0.0,
               cover_reach=None):
    if len(level.face) and world.topology.chart.flat_cells and hasattr(faces, "q_ev_x"):
        calls.append((world, faces, level.copy(), motifs, np.array(center, dtype=float), float(window),
                      None if camera is None else np.array(camera, dtype=float), float(outline_within), float(height),
                      bool(box), None if cover_reach is None else float(cover_reach)))
    return real(world, faces, level, motifs, center, window, box=box, camera=camera, outline_within=outline_within,
                height=height, cover_reach=cover_reach)


SS.level_bars = level_bars


def case_of(source, world, faces, level, motifs, center, window, camera, outline_within, height, box, cover_reach):
    top, rule = world.topology, level.rule
    # The tiles nearest the camera (or the center): the ones a bar is cut on
    rows = np.arange(len(level.face))
    middles = level.map_points(world, faces, rows, level.rel + rule.middles[level.kind])
    near = np.argsort(np.linalg.norm(middles - (center if camera is None else camera), axis=1), kind="stable")[:MOST_TILES]
    level.take(np.sort(near))
    rows = np.arange(len(level.face))
    corners, sizes, codes, split, lift, cover = real(world, faces, level, motifs, center, window, box=box,
                                                       camera=camera, outline_within=outline_within, height=height,
                                                       cover_reach=cover_reach)
    face = level.face.astype(np.int64)
    place, ur, vr = level.face_params(world, faces, rows)
    sides = [B(a) for a in level.face_sides(faces, rows)] if faces.clip else None
    used = sorted(set(face.tolist()))
    face_at = {f: i for i, f in enumerate(used)}
    vertices = sorted({v for f in used for v in top.corners[f]})
    vertex_at = {v: i for i, v in enumerate(vertices)}
    part = {"positions": B(top.positions[vertices]), "faces": [[vertex_at[v] for v in top.corners[f]] for f in used],
            "ev_x": B(faces.ev_x[used]), "ev_y": B(faces.ev_y[used]), "sigma": B(faces.sigma[used]),
            "sigma_hi": B(faces.sigma_hi[used]), "q_ev_x": [Q(faces.q_ev_x[f]) for f in used],
            "q_ev_y": [Q(faces.q_ev_y[f]) for f in used], "clip": bool(faces.clip)}
    if faces.clip:
        part.update(polygon=[[[I(c) for c in corner] for corner in faces.polygon[f]] for f in used],
                    side_normals=B(faces.side_normals[used]), side_lengths=B(faces.side_lengths[used]))
    outlined, cores = motifs
    present = sorted({(int(k), bool(m)) for k, m in zip(level.kind.tolist(), level.mirror.tolist())})

    def bars(motif):
        found = []
        for kind, mirror in present:
            polygons, counts, bar_codes, flat, _middles, _by_size = SS.motif_bars(motif, kind, mirror)
            found.append({"kind": kind, "mirror": mirror, "polygons": B(np.nan_to_num(polygons)),
                          "counts": [int(c) for c in counts], "codes": [int(c) for c in bar_codes],
                          "width": int(polygons.shape[1]), "span": bits(SS.bar_span(motif, kind, mirror)),
                          "probe": [int(q) for q in SS.outermost(flat)]})
        return found

    return {"from": source, "rule": rule.name, "surface": part,
            "tiles": {"face": [face_at[f] for f in face.tolist()], "kind": [int(k) for k in level.kind],
                      "rot": [int(r) for r in level.rot], "mirror": [int(bool(m)) for m in level.mirror],
                      "rel": B(level.rel), "place": B(place), "ur": B(ur), "vr": B(vr), "ev_x": B(faces.ev_x[face]),
                      "ev_y": B(faces.ev_y[face]), "sigma": B(faces.sigma[face]), "sigma_hi": B(faces.sigma_hi[face]),
                      "twist": B(top.chart.bend_norms()[face]), "sides": sides},
            "tables": {"kinds": [int(k) for k in rule.kinds], "orient": B(rule.orient), "middles": B(rule.middles),
                       "radii": B(rule.radii)},
            "level": {"scale": bits(level.scale), "small": bits(rule.shrink_float(level.d)), "unit": bits(1 / world.N)},
            "outlined": bars(outlined), "cores": None if cores is outlined else bars(cores),
            "view": {"center": B(center), "window": bits(window), "boxed": box,
                     "cover_reach": None if cover_reach is None else bits(cover_reach),
                     "camera": None if camera is None else B(camera), "outline_within": bits(outline_within),
                     "height": bits(height)},
            "measures": B([SS.BAR_FLATNESS, surface.PUSH_SHARE, SS.PUSH_STEP, surface.PUSH_LEAST_HEIGHT,
                           math.sin(surface.PUSH_LEAST_ANGLE), SS.SPLIT_AHEAD]),
            "out": {"corners": B(corners), "sizes": [int(s) for s in sizes], "codes": [int(c) for c in codes],
                    "split": bool(split), "lift": bits(lift), "cover": None if cover is None else int(cover)}}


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
        if "built_level" in name:
            function, args = bg.loads(pickle.load(open(f"{folder}/{name}", "rb"))["call"])
            function(*args)
    # Spread over the flight, plain levels and coarse ones apart: the ones with a bar cut first, and of the coarse
    # ones, those with a bar that holds the view
    for boxed in (False, True):
        some = [call for call in calls if call[9] == boxed]
        made = [case_of(os.path.basename(folder), *call) for call in some[::max(1, len(some) // (3 * A_FOLDER))]]
        made = [case for case in made if case["out"]["sizes"]]
        made.sort(key=lambda case: (case["out"]["cover"] is None, not case["out"]["split"]))
        for case in made[:A_FOLDER if not boxed else 2]:
            cases.append(case)
            print(case["from"], "boxed" if boxed else "plain", "tiles", len(case["tiles"]["face"]), "faces",
                  len(case["surface"]["faces"]), "polygons", len(case["out"]["sizes"]), "split", case["out"]["split"],
                  "cover", case["out"]["cover"], "clip", case["surface"]["clip"])
json.dump({"about": "bars::level_bars: a floor level's bars (view.boxed: a coarse level's, cut to its box, with "
                    "the code of a bar that holds the disk of cover_reach, or null). Each case: the part of a map's surface (as "
                    "keep.json's), its tiles with what their faces give them, the rule's tables, the motif's bars "
                    "(outlined, and cores unless they're the same), the view, the host's measures (bar flatness, push "
                    "share, push step, push least height, the least angle's sine, split ahead), and out: the "
                    "polygons the Python drew (corners in a row, sizes, codes), whether a bar was cut, the lift. "
                    "Floats as their 64 bits. From Eternal Tide's Python engine on builds recorded in flight "
                    "(the map named in 'from'), cut down to the tiles nearest the camera.", "cases": cases},
          open(out, "w"))
print(len(cases), "cases,", os.path.getsize(out) // 1024, "KB")
