"""Golden vectors for the engine's tiling::split_near, from the add-on's Python on recorded builds' own calls, cut
down to a few polygons each. Numbers are written as their 64 bits (exact)."""
import importlib, json, os, pickle, struct, sys, types
import numpy as np
out, folders = sys.argv[1], sys.argv[2:]
package = types.ModuleType("eternal_return"); package.__path__ = [os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender/eternal_return"))]
sys.modules["eternal_return"] = package
bg = importlib.import_module("eternal_return.background")
tiling = importlib.import_module("eternal_return.tiling")
real = tiling.split_near_here
calls = []
tiling.split_near = lambda p, c, m, t, r=tiling.SPLIT_RATIO: (calls.append((p.copy(), c.copy(), np.array(m, dtype=float), float(t), float(r))), real(p, c, m, t, r))[1]
bits = lambda a: [struct.unpack("<Q", struct.pack("<d", float(x)))[0] for x in np.asarray(a, dtype=float).ravel()]
cases = []
for folder in folders:
    calls.clear()
    for name in sorted(os.listdir(folder)):
        if name.startswith("shared_"):
            key, module, cls, data = pickle.load(open(f"{folder}/{name}", "rb"))
            bg.share(getattr(importlib.import_module(f"eternal_return.{module}"), cls).from_shared(data), key)
    for name in sorted(os.listdir(folder)):
        if not name.startswith("shared_") and name.endswith(".pickle") and "floor_job" in name or "built_" in name:
            function, args = bg.loads(pickle.load(open(f"{folder}/{name}", "rb"))["call"])
            function(*args)
    kept = 0
    for points, counts, middle, tile, ratio in calls:
        p, c, r = real(points, counts, middle, tile, ratio)
        cut = np.setdiff1d(np.arange(len(points)), r[np.bincount(r, minlength=len(points))[r] == 1])   # polygons in pieces
        if not len(cut) or kept >= 2:
            continue
        whole = np.setdiff1d(np.arange(len(points)), cut)
        pick = np.sort(np.concatenate([cut[:4], whole[:3]]))
        points, counts = points[pick], counts[pick]
        p, c, r = real(points, counts, middle, tile, ratio)
        if len(p) > 400:
            continue
        kept += 1
        cases.append({"from": os.path.basename(folder), "width": int(points.shape[1]), "d": int(points.shape[2]),
                      "points": bits(points), "counts": [int(x) for x in counts], "middle": bits(middle),
                      "tile": bits([tile])[0], "ratio": bits([ratio])[0],
                      "out_width": int(p.shape[1]), "out_points": bits(p), "out_counts": [int(x) for x in c],
                      "out_rows": [int(x) for x in r]})
        print(os.path.basename(folder), "polygons", len(points), "->", len(p), "pieces, width", points.shape[1], "->", p.shape[1], "d", points.shape[2])
json.dump({"about": "tiling::split_near: polygons (points, counts, width, d), middle, tile, ratio -> pieces (out_*). "
                    "Every float64 is written as its 64 bits, an integer. From Eternal Return's Python engine on "
                    "builds recorded in flight (the map named in 'from').", "cases": cases}, open(out, "w"))
print(len(cases), "cases,", os.path.getsize(out) // 1024, "KB")
