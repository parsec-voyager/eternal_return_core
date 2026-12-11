"""Golden vectors for the engine's tiling::clip_half_planes, from the add-on's Python (numpy) on polygons made here:
two, three and five coordinates, padding that isn't a number, polygons with no corners, corners on the plane itself,
offsets at infinity (a cut that keeps or drops everything, as split_along()'s first and last pieces ask), normals
along an axis and any way. Numbers are written as their 64 bits (exact)."""
import importlib, json, os, struct, sys, types
import numpy as np
out = sys.argv[1]
package = types.ModuleType("eternal_return"); package.__path__ = [os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender/eternal_return"))]
sys.modules["eternal_return"] = package
tiling = importlib.import_module("eternal_return.tiling")
bits = lambda a: [struct.unpack("<Q", struct.pack("<d", float(x)))[0] for x in np.asarray(a, dtype=float).ravel()]
rng = np.random.default_rng(20261128)
cases = []
for number in range(48):
    d = (2, 3, 5)[number % 3]
    width = int(rng.integers(3, 9))
    n = int(rng.integers(1, 7))
    counts = rng.integers(3, width + 1, size=n)
    counts[rng.random(n) < 0.15] = 0
    # Convex polygons: points round a circle in the first two coordinates, the rest any (carried along)
    points = np.full((n, width, d), np.nan)
    for i, count in enumerate(counts):
        angles = np.sort(rng.random(count)) * 2.0 * np.pi
        points[i, :count, 0] = np.cos(angles) * rng.uniform(0.5, 3.0) + rng.normal()
        points[i, :count, 1] = np.sin(angles) * rng.uniform(0.5, 3.0) + rng.normal()
        points[i, :count, 2:] = rng.normal(size=(count, d - 2))
        if rng.random() < 0.3:
            points[i, count:] = np.inf
    normals = rng.normal(size=(n, d))
    axis = rng.random(n) < 0.4
    normals[axis] = 0.0
    normals[axis, rng.integers(0, d, size=int(axis.sum()))] = rng.choice([-1.0, 1.0], size=int(axis.sum()))
    offsets = rng.normal(size=n)
    for i in np.flatnonzero((rng.random(n) < 0.25) & (counts > 0)):
        # Through one of its corners, exactly
        offsets[i] = float((points[i, 0] * normals[i]).sum())
    offsets[rng.random(n) < 0.1] = np.inf
    offsets[rng.random(n) < 0.1] = -np.inf
    counts = counts.astype(np.int64)
    with np.errstate(all="ignore"):
        p, c = tiling.clip_half_planes_here(points, counts, normals, offsets)
    cases.append({"width": width, "d": d, "points": bits(points), "counts": [int(x) for x in counts],
                  "normals": bits(normals), "offsets": bits(offsets),
                  "out_width": int(p.shape[1]), "out_points": bits(p), "out_counts": [int(x) for x in c]})
json.dump({"about": "tiling::clip_half_planes: polygons (points, counts, width, d), each one's normal (d numbers) and "
                    "offset -> what's left of each (out_*). Every float64 is written as its 64 bits, an integer. "
                    "From Eternal Return's Python engine (numpy) on polygons made by tools/record_engine_clip.py.",
           "cases": cases}, open(out, "w"))
print(len(cases), "cases,", os.path.getsize(out) // 1024, "KB;", sum(len(c["counts"]) for c in cases), "polygons,",
      sum(sum(c["out_counts"]) for c in cases), "corners left")
