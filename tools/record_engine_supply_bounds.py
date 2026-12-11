"""Golden vectors for the engine's supply_bounds module (a smooth chart's faces' bounds and search patches, made from
the mesh alone), from the add-on's Python (subdivision.SubdivisionChart, as tools/export_map.py writes them into a map's
file) on the small meshes of record_engine_smooth.py: a cube (Catmull-Clark, every corner of three quads), a torus of
quads (all regular), a tetrahedron (Loop's, corners of three) and a capped cylinder (quads and triangles: Stam and
Loop's borders, where no piece is regular); and the torus's quads each cut in two (Loop's, all regular: the one kind
of face the four haven't).

    <Blender's python> -I tools/record_engine_supply_bounds.py vectors/engine/supply_bounds.json <a built core's folder>

Each case: the chart's order, whether it has borders, which faces are regular, and what the export takes from the
chart: "search" (_search_patches(): order x order x 3 a face), "sigma_lo" and "sigma_hi" (how far a step of 1 in u or
v moves the point, at least and at most), "bend" (bend_norms()), "middle" and "radius" (each face's ball). The chart's
float points are the core's own chart's (the add-on has no other), its trees given what they ask for by the Python:
what's recorded is the Python's grids, bounds and fit over them. Floats as their 64 bits.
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


def triangle_torus():
    """The torus's quads each cut in two along the same diagonal: every vertex of six triangles"""
    positions, faces = check.torus()
    return positions, [triangle for a, b, c, d in faces for triangle in ((a, b, c), (a, c, d))]


MESHES = (("cube", check.cube, "catmull_clark"), ("torus of quads", check.torus, "catmull_clark"),
          ("tetrahedron", check.tetrahedron, "loop"), ("capped cylinder", check.cylinder, "stam_loop"),
          ("torus of triangles", triangle_torus, "loop"))

cases = []
for name, make, kind in MESHES:
    positions, faces = make()
    data = (np.array(positions, dtype=np.float32).astype(np.float64), faces, kind, None)
    top = surface.Topology.from_shared(data)
    chart = top.chart
    cases.append({"name": name, "order": int(chart.order), "border": bool(chart.border), "regular": [bool(r) for r in chart.regular],
                  "search": B(chart._search_patches()), "sigma_lo": B(top.sigma_lo), "sigma_hi": B(top.sigma_hi),
                  "bend": B(chart.bend_norms()), "middle": B(top.middle), "radius": B(top.radius)})
    print(name, kind, len(chart.sides), "faces,", int((~chart.regular).sum()), "irregular,", "borders," if chart.border else "",
          "sigma", float(top.sigma_lo.min()), "to", float(top.sigma_hi.max()), "bend to", float(chart.bend_norms().max()))
json.dump({"about": "supply_bounds (Supplier::search_patches(), sigma_bounds(), bend_norms(), balls()) against Eternal Return's "
                    "Python (subdivision.SubdivisionChart: _search_patches(), sigma_lo, sigma_hi, bend_norms(), middle, radius) on "
                    "small meshes of every kind, as an export writes them. Floats as their 64 bits.",
           "cases": cases}, open(out, "w"), separators=(",", ":"))
print(len(cases), "cases,", os.path.getsize(out) // 1024, "KB")
