"""Golden vectors for the engine's Smooth::frame() (a smooth chart's face's Jacobian's columns and twist at a lattice
point: what a level's cells are sized by), from the add-on's Python (subdivision.SubdivisionChart.frame() with the
core's own chart turned off) on record_engine_smooth.py's meshes: a cube (every corner extraordinary), a torus of
quads (all regular), a tetrahedron and a capped cylinder (a border between quads and triangles).

    <Blender's python> -I tools/record_engine_smooth_frame.py vectors/engine/smooth_frame.json <a built core's folder>

Each case: its mesh's name and asks, each a face, its lattice point (I, J) of M cells across (in decimal: any size),
and the three vectors (floats as their 64 bits). The points: every corner of the face (the extraordinary ones among
them: there the leaf beside the corner stands in), points on its sides and inside it, at levels from the face itself
(M = 1) to 2^45 cells across.
"""
import importlib, importlib.util, json, os, struct, sys, types
import numpy as np
out, core_folder = sys.argv[1], sys.argv[2]
REPO = os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender"))
sys.path.insert(1, core_folder)
package = types.ModuleType("eternal_return")
package.__path__ = [os.path.join(REPO, "eternal_return")]
sys.modules["eternal_return"] = package
surface = importlib.import_module("eternal_return.surface")
subdivision = importlib.import_module("eternal_return.subdivision")
spec = importlib.util.spec_from_file_location("chart_points", os.path.join(REPO, "tools/checks/chart_points.py"))
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)
bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
B = lambda a: [bits(x) for x in np.asarray(a, dtype=float).ravel()]
MESHES = (("cube", check.cube, "catmull_clark"), ("torus of quads", check.torus, "catmull_clark"),
          ("tetrahedron", check.tetrahedron, "loop"), ("capped cylinder", check.cylinder, "stam_loop"))

cases = []
for name, make, kind in MESHES:
    positions, faces = make()
    data = (np.array(positions, dtype=np.float32).astype(np.float64), faces, kind, None)
    chart = surface.Topology.from_shared(data).chart
    chart._core = None                # (the Python's own answers from here on)
    rng = np.random.default_rng(5)
    asks = []
    for f in rng.permutation(len(chart.sides))[:4].tolist():
        triangle = chart.sides[f] == 3
        for M in (1, 2, 32, 1 << 20, 1 << 45):
            corners = [(0, 0), (M, 0), (0, M)] + ([] if triangle else [(M, M)])
            others = [(M // 2, 0), (0, M // 2), (M // 3, M // 5), (M // 2, M // 2 if not triangle else M // 4), (1 if M > 2 else 0, 0)]
            for I, J in corners + others:
                a, b, w = chart.frame(f, I, J, M)
                asks.append({"face": f, "I": str(I), "J": str(J), "M": str(M), "a": B(a), "b": B(b), "w": B(w)})
    cases.append({"name": name, "asks": asks})
    print(name, len(asks), "frames")
with open(out, "w") as file:
    json.dump({"cases": cases}, file, separators=(",", ":"))
print(os.path.getsize(out), "bytes")
