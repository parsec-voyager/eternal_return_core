"""Golden vectors for the engine's mesh_pieces module (a flat-faced surface map's 3D frames level, built round the
lattice point below the drone), from the add-on's Python (surface.MeshPieces: LocalLattice.by_faces() and
parts.LaidOut.lay_out()) on a map file: at a few points over the map, each level the frames want there, built as
parts.settle() builds it (the first level out to its first radius, the rest out to "build"), with the point below it was
built round (its face, base and offset), the lattice point, where it is in the map, and the pieces' counts, a sample of
them and their sums.

    Blender -b <map.blend> --factory-startup --python tools/record_engine_mesh_pieces.py -- <out.json> [<name>]

Floats as their 64 bits, whole numbers of any size in decimal. The mesh comes along (each face's corners, the
positions, stretch and bend), so the vectors stand alone.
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
package = types.ModuleType("eternal_return")
package.__path__ = [os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender/eternal_return"))]
sys.modules["eternal_return"] = package
surface = importlib.import_module("eternal_return.surface")
parts = importlib.import_module("eternal_return.parts")
bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
B = lambda a: [bits(x) for x in np.asarray(a, dtype=float).ravel()]
# Every so many pieces sampled whole (place, size, frame); every piece is in the sums
SAMPLE_EVERY = 97

name = arguments[1] if len(arguments) > 1 else next(
    o.name for o in bpy.data.objects if o.get(surface.PROPERTY) is not None and o.get(parts.PROPERTY) is not None
    and not surface.is_substitution(o))
obj = bpy.data.objects[name]
world = surface.world_of(obj)
top = world.topology
assert top.chart.flat_cells, "a flat-faced map only"
settings = json.loads(json.dumps(obj[parts.PROPERTY].to_dict(), default=parts._plain))
shape = parts.Shape(settings["pieces"])
lattice = surface.lattice_of(obj)
build = float(parts.setting(settings, "build"))
margin = float(parts.setting(settings, "margin"))
first = int(parts.setting(settings, "first_level"))
camera_obj = bpy.context.scene.camera or bpy.data.objects.get("Drone_Camera")
start = np.array(surface.map_point(obj, camera_obj.matrix_world.translation), dtype=float)
# The points: the file's camera, then nearer and nearer the surface below it, and off to one side
cases = []
foot0 = world.rho * surface.below_of(obj, world, start).foot
points = [start] + [foot0 + (start - foot0) * f for f in (0.1, 0.01)] + [foot0 + (start - foot0) * 0.03 + np.array([0.37, 0.21, 0.0]) * np.linalg.norm(start - foot0) * 0.05]
for camera in points:
    below = surface.below_of(obj, world, camera)
    h = max(abs(below.height) * world.rho, 1e-300)
    window = float(parts.setting(settings, "window")) * 1000.0 * h
    exact_from = parts.exact_ratio(settings, shape, window / h)
    wanted = parts.wanted_levels(lattice, world, settings, h, 2.0 * exact_from * h, below)
    sizes = lattice.cell_sizes(world, wanted, below)
    for level in wanted[:: max(1, len(wanted) // 4)][:4]:
        center = lattice.center(world, below, level)
        radius = float(lattice.first_radius(world, level, build, window / sizes[level] + margin)) if level == first \
            else build
        pieces = surface.MeshPieces(world, level, center, radius, settings, shape)
        rows = list(range(0, len(pieces.kinds), SAMPLE_EVERY))
        point, up, cell = pieces.center_frame
        cases.append({
            "below": {"face": int(below.face), "base": [str(int(below.base[0])), str(int(below.base[1]))],
                      "d": B(below.d)},
            "level": int(level), "radius": "inf" if math.isinf(radius) else bits(radius),
            "key": [str(int(c)) for c in center],
            "origin": B(pieces.origin()), "scale": bits(pieces.scale(world.rho)),
            "center": {"point": B(point), "up": B(up), "cell": bits(cell)},
            "posts": int(np.sum(pieces.kinds == 0)), "beams": int(np.sum(pieces.kinds == 1)),
            "sample": {"rows": rows, "places": B(pieces.places[rows]), "sizes": B(pieces.sizes[rows]),
                       "frames": B(pieces.frames[rows]), "ups": B(pieces.ups[rows]), "tops": B(pieces.tops[rows]),
                       "distance_points": B(pieces.distance_points[rows])},
            "sums": {"places": B(np.sum(pieces.places, axis=0)), "sizes": bits(np.sum(pieces.sizes)),
                     "frames": B(np.sum(pieces.frames, axis=0))},
        })
        print(f"MESH PIECES {name} level {level} radius {radius}: {len(pieces.kinds)} pieces")
solids = {"vertex_top": bits(shape.heights[0]), "vertex_low": bits(shape.floor[0]), "vertex_plan": bits(shape.plan[0]),
          "edge_top": bits(shape.heights[1]), "meet": bits(shape.meet)}
vector = {"name": f"{os.path.basename(bpy.data.filepath)} {name}",
          "source": "Eternal Return add-on's surface.MeshPieces, recorded by tools/record_engine_mesh_pieces.py",
          "mesh": {"corners": [[int(c) for c in f] for f in top.corners], "positions": B(top.positions),
                   "sigma_lo": B(top.sigma_lo), "sigma_hi": B(top.sigma_hi), "bend": B(top.chart.bend_norms())},
          "world": {"text": world.text(), "rho": bits(world.rho), "k": int(world.k)},
          "solids": solids, "posts": bool(parts._has(settings, "vertex")), "beams": bool(parts._has(settings, "edge")),
          "cases": cases}
existing = json.load(open(out)) if os.path.exists(out) else {"maps": []}
existing["maps"] = [m for m in existing["maps"] if m["name"] != vector["name"]] + [vector]
with open(out, "w") as f:
    json.dump(existing, f)
print(f"MESH PIECES {name}: {len(cases)} cases written to {out}")
