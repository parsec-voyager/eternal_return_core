"""Golden vectors for the engine's mesh_giants module (a flat-faced surface map's giant frames levels, each the faces of
its pieces that reach a window round the camera, worked out exactly and cut to it), from the add-on's Python
(surface.add_levels() and parts.exact_build(), the core's own giant_level turned off so the Python works each level out
itself) on a map file: at a few points over the map and two view windows, the giant levels next to the boundary and
a few coarse ones, with each level's window, the pieces the Python picked for it (each one's kind and keys) and the faces
it cut (counted, summed, a sample).

    Blender -b <map.blend> --factory-startup --python tools/record_engine_mesh_giants.py -- <out.json> [<name>]

Floats as their 64 bits, whole numbers of any size in decimal. The mesh comes along, so the vectors stand alone.
"""
import importlib
import json
import math
import os
import struct
import sys
import types

import bpy
import numpy as np

arguments = sys.argv[sys.argv.index("--") + 1:]
out = arguments[0]
# The installed core (the add-on's wheel: its split_shells splits the windows' faces, as in flight)
sys.path.insert(0, os.environ.get("ER_CORE_PATH", os.path.expanduser(
    "~/Library/Application Support/Blender/5.2/extensions/.local/lib/python3.13/site-packages")))
package = types.ModuleType("eternal_return")
package.__path__ = [os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender/eternal_return"))]
sys.modules["eternal_return"] = package
surface = importlib.import_module("eternal_return.surface")
parts = importlib.import_module("eternal_return.parts")
tiling = importlib.import_module("eternal_return.tiling")
bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
B = lambda a: [bits(x) for x in np.asarray(a, dtype=float).ravel()]
K = lambda key: [str(int(c)) for c in key]
# Every so many faces sampled whole; every face is in the sums
SAMPLE_EVERY = 31

# The Python's own giant level (piece_stand(), giant_faces()), with the pieces it was asked for recorded
picked = {}


def core_giant_level(world, level, pieces, camera, window, shape, settings, phases):
    picked[level] = [(int(kind), [K(key) for key in keys]) for kind, keys in pieces]
    return None


surface.core_giant_level = core_giant_level
assert getattr(tiling._native, "split_shells", None) is not None, "the core (ER_CORE_PATH) splits the windows' faces"

name = arguments[1] if len(arguments) > 1 else next(
    o.name for o in bpy.data.objects if o.get(surface.PROPERTY) is not None and o.get(parts.PROPERTY) is not None
    and not surface.is_substitution(o))
obj = bpy.data.objects[name]
world = surface.world_of(obj)
top = world.topology
assert top.chart.flat_cells, "a flat-faced map only"
settings = json.loads(json.dumps(obj[parts.PROPERTY].to_dict(), default=parts._plain))
shape = parts.Shape(settings["pieces"])
phases = max([len(p.get("colors", [])) for p in settings["pieces"]] + [1])
lattice = surface.lattice_of(obj)
first = int(parts.setting(settings, "first_level"))
camera_obj = bpy.context.scene.camera or bpy.data.objects.get("Drone_Camera")
start = np.array(surface.map_point(obj, camera_obj.matrix_world.translation), dtype=float)
foot0 = world.rho * surface.below_of(obj, world, start).foot
# (A shallow map's coarse levels go giant only with the drone within a few thousandths of a cell of its surface)
points = [start, foot0 + (start - foot0) * 0.05, foot0 + (start - foot0) * 1e-5,
          foot0 + (start - foot0) * 1e-6 + np.array([0.37, 0.21, 0.0]) * np.linalg.norm(start - foot0) * 2e-6]
cases = []
for camera in points:
    below = surface.below_of(obj, world, camera)
    h = max(abs(below.height) * world.rho, 1e-300)
    for views in (300.0, 3000.0):
        view = float(parts.setting(settings, "window")) * views * h
        exact_from = parts.exact_ratio(settings, shape, view / h)
        wanted = parts.wanted_levels(lattice, world, settings, h, 2.0 * exact_from * h, below)
        sizes = lattice.cell_sizes(world, wanted, below)
        boundary = next((k for k in wanted if sizes[k] < exact_from * h), wanted[-1] + 1)
        levels = sorted(set(range(max(first, boundary - 5), boundary)) | {first, first + 1})
        levels = [k for k in levels if first <= k < boundary]
        windows, cell = parts.level_windows(lattice, world, levels, view, 0.0, below)
        picked.clear()
        found = surface.add_levels(world, camera, camera, h, windows, levels, settings, shape, phases)
        built = parts.exact_build(world, camera, windows, cell, view, found)
        out_levels = []
        for level in levels:
            reach, faces, size = built.levels[level]
            entry = {"level": int(level), "window": bits(reach), "size": bits(size),
                     "pieces": picked.get(level, [])}
            if faces is not None:
                rows = list(range(0, len(faces.sizes), SAMPLE_EVERY))
                starts = np.concatenate([[0], np.cumsum(faces.sizes)])
                entry["faces"] = {"count": int(len(faces.sizes)), "corners": int(np.sum(faces.sizes)),
                                  "sum": B(np.sum(faces.corners, axis=0)),
                                  "sample": [B(faces.corners[starts[r]:starts[r + 1]]) for r in rows],
                                  "rows": rows}
            out_levels.append(entry)
        cases.append({"below": {"face": int(below.face), "base": [str(int(below.base[0])), str(int(below.base[1]))],
                                "d": B(below.d)},
                      "camera": B(camera), "h": bits(h), "view": bits(view), "levels": out_levels})
        print(f"MESH GIANTS {name}: levels {levels}, faces {[len(e.get('faces', {}).get('sample', [])) for e in out_levels]}")
c = shape.core[0]
giant = {"plan": B(shape.plan), "floor": B(shape.floor), "past": bits(shape.past),
         "core": None if c is None else B(c), "heights": B(shape.heights), "meet": bits(shape.meet)}
vector = {"name": f"{os.path.basename(bpy.data.filepath)} {name}",
          "source": "Eternal Return add-on's surface.add_levels(), recorded by tools/record_engine_mesh_giants.py",
          "mesh": {"corners": [[int(c) for c in f] for f in top.corners], "positions": B(top.positions),
                   "sigma_lo": B(top.sigma_lo), "sigma_hi": B(top.sigma_hi), "bend": B(top.chart.bend_norms())},
          "world": {"text": world.text(), "rho": bits(world.rho), "k": int(world.k)},
          "pieces": settings["pieces"], "shape": giant, "cases": cases}
existing = json.load(open(out)) if os.path.exists(out) else {"maps": []}
existing["maps"] = [m for m in existing["maps"] if m["name"] != vector["name"]] + [vector]
with open(out, "w") as f:
    json.dump(existing, f)
print(f"MESH GIANTS {name}: {len(cases)} cases written to {out}")
