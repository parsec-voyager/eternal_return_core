"""Golden vectors for the engine's chart::Bilinear, from the add-on's Python (surface.BilinearChart): small meshes
made here (flat and twisted quads, triangles, both in one mesh) and faces cut from maps' own meshes (the shared
topologies of builds recorded in flight). Floats are written as their 64 bits, whole numbers in decimal, fractions as
[numerator, denominator].

    <Blender's python> -I tools/record_engine_chart.py vectors/engine/chart_bilinear.json [recorded builds' folders]
"""
import importlib, json, os, pickle, random, struct, sys, types
from fractions import Fraction
import numpy as np
out, folders = sys.argv[1], sys.argv[2:]
package = types.ModuleType("eternal_return")
package.__path__ = [os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender/eternal_return"))]
sys.modules["eternal_return"] = package
SF = importlib.import_module("eternal_return.surface")
bg = importlib.import_module("eternal_return.background")
rng = random.Random(20261127)
bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
B = lambda a: [bits(x) for x in np.asarray(a, dtype=float).ravel()]
I = str
F = lambda f: [str(Fraction(f).numerator), str(Fraction(f).denominator)]
f32 = lambda rows: np.array(rows, dtype=np.float32).astype(float)        # a mesh's coordinates are float32


def big(size):
    return rng.getrandbits(size) | 1 << (size - 1)


def record(name, positions, faces):
    sides = np.array([len(c) for c in faces])
    chart = SF.BilinearChart(positions, faces, sides)
    n = len(faces)
    case = {"name": name, "positions": B(positions), "faces": [list(map(int, c)) for c in faces],
            "p0": B(chart.P0), "eu": B(chart.eu), "ev": B(chart.ev), "w": B(chart.w), "middle": B(chart.middle),
            "radius": B(chart.radius), "sigma_lo": B(chart.sigma_lo), "sigma_hi": B(chart.sigma_hi), "e": chart.E,
            "corners": B(chart.corners()), "edge_sizes": B(chart.edge_sizes()), "twist_norms": B(chart.twist_norms()),
            "points": [], "frames": [], "steps": [], "exact_points": [], "q5_points": [], "nearest": []}
    for _ in range(4 * n):
        f = rng.randrange(n)
        u, v = rng.choice([0.0, 1.0, rng.random(), rng.uniform(-0.3, 1.3)]), rng.choice([0.0, rng.random(), 0.5])
        ju, jv = chart.jacobians(np.array([f]), np.array([u]), np.array([v]))
        normal = chart.normals(np.array([f]), np.array([u]), np.array([v]))[0]
        assert np.array_equal(normal, np.array(chart.normal(f, u, v)))
        case["points"].append({"f": f, "u": bits(u), "v": bits(v), "point": B(chart.points(np.array([f]), np.array([u]), np.array([v]))[0]),
                               "ju": B(ju[0]), "jv": B(jv[0]), "normal": B(normal)})
    for _ in range(3 * n):
        f = rng.randrange(n)
        size = rng.choice([3, 20, 60, 300, 1100, 3000])
        M = rng.choice([1 << size, 3 ** max(size // 2, 1), big(size)])
        Iv, Jv = rng.randrange(M + 1), rng.randrange(M + 1)
        a, b, w = chart.frame(f, Iv, Jv, M)
        gi, gj = rng.uniform(-40, 40), rng.uniform(-40, 40)
        offset = chart.grid_offsets(f, Iv, Jv, M, np.array([gi]), np.array([gj]))[0]
        case["frames"].append({"f": f, "i": I(Iv), "j": I(Jv), "m": I(M), "a": B(a), "b": B(b), "w": B(w),
                               "gi": bits(gi), "gj": bits(gj), "offset": B(offset)})
        point, d = chart.point(f, Iv, Jv, M)
        case["exact_points"].append({"f": f, "i": I(Iv), "j": I(Jv), "m": I(M), "x": [I(x) for x in point], "d": I(d)})
        # The nearest point: from a place near the face, at a level where a float still tells its cells apart, and
        # from far off (past a side, or two)
        if size <= 60:
            base = np.array(chart.points(np.array([f]), np.array([Iv / M]), np.array([Jv / M]))[0])
            for reach in (0.02, 0.4, 3.0):
                r = (np.array([rng.uniform(-1, 1) for _ in range(3)]) * reach * float(chart.edge_sizes()[f])) * M
                d_, free, past, X = chart.nearest(f, Iv, Jv, M, r)
                case["nearest"].append({"f": f, "i": I(Iv), "j": I(Jv), "n": I(M), "r": B(r), "d": B(d_), "free": B(free),
                                        "past": [int(s) for s in past], "place": B(X)})
    for _ in range(2 * n):
        f = [rng.randrange(n)]
        ur, vr, du, dv, small = rng.random(), rng.random(), rng.uniform(-9, 9), rng.uniform(-9, 9), rng.choice([2.0 ** -rng.randrange(1, 40), 3.0 ** -rng.randrange(1, 25), rng.random()])
        step = chart.step(np.array(f), np.array([ur]), np.array([vr]), np.array([du]), np.array([dv]), small)[0]
        case["steps"].append({"f": f[0], "ur": bits(ur), "vr": bits(vr), "du": bits(du), "dv": bits(dv), "small": bits(small), "step": B(step)})
    for _ in range(n):
        f = rng.randrange(n)
        q = lambda: (Fraction(rng.randrange(-50, 50), rng.randrange(1, 30)), Fraction(rng.randrange(-50, 50), rng.randrange(1, 30)))
        u, v = q(), q()
        case["q5_points"].append({"f": f, "u": [F(u[0]), F(u[1])], "v": [F(v[0]), F(v[1])],
                                  "point": [[F(c[0]), F(c[1])] for c in chart.point_q5(f, u, v)]})
    return case


cases = []
cases.append(record("a unit square", f32([[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0]]), [[0, 1, 2, 3]]))
cases.append(record("a twisted quad", f32([[0.1, 0.2, 0.3], [2.3, 0.1, -0.4], [2.9, 1.7, 0.9], [-0.2, 1.4, 0.1]]), [[0, 1, 2, 3]]))
cases.append(record("a triangle", f32([[0.1, 0.2, 0.3], [2.3, 0.1, -0.4], [0.9, 1.7, 0.9]]), [[0, 1, 2]]))
points = f32([[rng.uniform(-5, 5) for _ in range(3)] for _ in range(12)])
cases.append(record("quads and triangles", points, [[0, 1, 2, 3], [3, 2, 4], [4, 2, 5, 6], [6, 5, 7], [7, 8, 9, 10], [10, 9, 11]]))
cases.append(record("far from the origin", f32(points * 1000.0 + 123456.0), [[0, 1, 2, 3], [3, 2, 4], [8, 9, 10, 11]]))
for folder in folders:
    for name in sorted(os.listdir(folder)):
        if not name.startswith("shared_"):
            continue
        key, module, cls, data = pickle.load(open(f"{folder}/{name}", "rb"))
        if cls != "Topology" or data[2] != "bilinear":
            continue
        positions, corners = np.asarray(data[0], dtype=float), data[1]
        picked = rng.sample(range(len(corners)), min(6, len(corners)))
        used = sorted({v for f in picked for v in corners[f]})
        index = {v: k for k, v in enumerate(used)}
        cases.append(record(f"faces of {os.path.basename(folder)}", positions[used], [[index[v] for v in corners[f]] for f in picked]))
        break
json.dump({"about": "chart::Bilinear against Eternal Return's Python (surface.BilinearChart): a mesh (positions, "
                    "faces), what the chart makes of it, and calls of its methods. Floats as their 64 bits, whole "
                    "numbers in decimal, fractions as [numerator, denominator]. Everything is to the bit except "
                    "'nearest' (the Python solves its least squares with LAPACK): d, free and place to within 1e-9 "
                    "of the face's size in level steps, past exactly.", "cases": cases}, open(out, "w"), separators=(",", ":"))
print([(c["name"], len(c["faces"]), len(c["points"]), len(c["frames"]), len(c["nearest"])) for c in cases], os.path.getsize(out) // 1024, "KB")
