"""Golden vectors for the engine's smooth module (a smooth chart's points in floats), from the add-on's Python
(subdivision.SubdivisionChart._evaluate() with the core's own chart turned off) on small meshes of every kind: a cube
(Catmull-Clark, every corner of three quads), a torus of quads (all regular), a tetrahedron (Loop's, corners of three)
and a capped cylinder (quads and triangles: Stam and Loop's borders, where no piece is regular).

    <Blender's python> -I tools/record_engine_smooth.py vectors/engine/smooth.json <a built core's folder>

Each case is the chart as the core is given it (its faces' kinds, regular patches, sides' table, the schemes' patches),
then what its trees were given as the asks went (the shapes, the children and limit masks asked for, the roots: the
splits of meshes that make them are the add-on's, not the core's), and the asks: faces and (u, v) inside faces, at
their corners, on and past their sides and nearer and nearer their corners, with the derivatives wanted and the depth,
and the Python's answers.

Floats as their 64 bits; a child's matrix as its entries that aren't 0, (row, column, which of the case's "weights").
The two differ in the last bits, and a derivative multiplies that by its piece's size's inverse for each order: an
answer's "slack" is what that allows a point (see the add-on's tools/checks/chart_points.py), beside 1e-9 of the
value's own size.
"""
import importlib, importlib.util, json, os, struct, sys, types
import numpy as np
out, core_folder = sys.argv[1], sys.argv[2]
REPO = os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_return"))
sys.path.insert(1, core_folder)
package = types.ModuleType("eternal_return")
package.__path__ = [os.path.join(REPO, "eternal_return")]
sys.modules["eternal_return"] = package
surface = importlib.import_module("eternal_return.surface")
subdivision = importlib.import_module("eternal_return.subdivision")
spec = importlib.util.spec_from_file_location("chart_points", os.path.join(REPO, "tools/checks/chart_points.py"))
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)
native = subdivision._native
bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
B = lambda a: [bits(x) for x in np.asarray(a, dtype=float).ravel()]
W = lambda a: [int(x) for x in np.asarray(a).ravel()]
MESHES = (("cube", check.cube, "catmull_clark"), ("torus of quads", check.torus, "catmull_clark"),
          ("tetrahedron", check.tetrahedron, "loop"), ("capped cylinder", check.cylinder, "stam_loop"))


class Given:
    """The core's chart, noting what its trees are given"""

    def __init__(self, real):
        self.real, self.shapes, self.children, self.limits, self.roots = real, [], {}, {}, []
        self.weights = {}

    def evaluate(self, *args):
        return self.real.evaluate(*args)

    def add_shape(self, n, control):
        self.shapes.append({"n": int(n), "control": None if control is None else [int(x) for x in control]})
        return self.real.add_shape(n, control)

    def set_child(self, shape, child, to=None, matrix=None):
        if to is None:
            self.children[f"{shape},{child}"] = None
            return self.real.set_child(shape, child)
        entries = []
        for row, col in zip(*np.nonzero(matrix)):
            entries += [int(row), int(col), self.weights.setdefault(bits(matrix[row, col]), len(self.weights))]
        self.children[f"{shape},{child}"] = [int(to), entries]
        return self.real.set_child(shape, child, to, matrix)

    def set_limits(self, shape, limits):
        self.limits[str(shape)] = B(limits)
        return self.real.set_limits(shape, limits)

    def set_root(self, face, shape, points, regular):
        self.roots.append([int(face), int(shape), B(points), [bool(r) for r in regular]])
        return self.real.set_root(face, shape, points, regular)


def asks_of(chart, rng):
    """Fewer than chart_points.py asks: a few faces' points of each kind"""
    F = len(chart.sides)
    faces = rng.permutation(F)[:min(F, 5)]
    out = []
    f = rng.choice(faces, 30)
    u, v = rng.random(30), rng.random(30)
    flip = (chart.sides[f] == 3) & (u + v > 1.0)
    out.append(("inside", f, np.where(flip, 1.0 - u, u), np.where(flip, 1.0 - v, v)))
    corners = [(g, float(a), float(b)) for g in faces.tolist() for a, b in chart.schemes[g].corners]
    out.append(("at corners", *(np.array(column) for column in zip(*corners))))
    f, t, side = rng.choice(faces, 24), rng.random(24), rng.integers(0, 3, 24)
    u = np.where(side == 0, t, np.where(side == 1, 0.0, np.where(chart.sides[f] == 3, t, 1.0)))
    v = np.where(side == 0, 0.0, np.where(side == 1, t, np.where(chart.sides[f] == 3, 1.0 - t, t)))
    out.append(("on sides", f, u, v))
    f = rng.choice(faces, 40)
    out.append(("past sides", f, rng.uniform(-0.4, 1.4, 40), rng.uniform(-0.4, 1.4, 40)))
    near = []
    for g in faces[:2].tolist():
        mu, mv = chart.schemes[g].middle
        for a, b in chart.schemes[g].corners:
            for k in range(1, 50, 6):
                reach = 2.0 ** -k * rng.uniform(0.3, 1.0)
                near.append((g, a + reach * (mu - a) * rng.uniform(0.2, 1.8), b + reach * (mv - b) * rng.uniform(0.2, 1.8)))
    out.append(("by corners", *(np.array(column) for column in zip(*near))))
    return [(kind, np.asarray(f, dtype=np.int64), np.asarray(u, dtype=float), np.asarray(v, dtype=float)) for kind, f, u, v in out]


cases = []
for name, make, kind in MESHES:
    positions, faces = make()
    data = (np.array(positions, dtype=np.float32).astype(np.float64), faces, kind, None)
    subdivision._native = None
    own = surface.Topology.from_shared(data).chart
    subdivision._native = native
    cored = surface.Topology.from_shared(data).chart
    # (a chart of its own for the asks, given nothing yet: the one above was asked for its faces' bounds as it was made)
    cored.__dict__.pop("_core", None)
    given = Given(cored.core())
    cored._core = given
    schemes = {scheme.sides: cored._patch_floats[scheme] for scheme in set(cored.schemes)}
    scale = float(np.abs(data[0]).max())
    rng = np.random.default_rng(11)
    asks = []
    for kind_of, f, u, v in asks_of(own, rng):
        for orders in check.ORDERS:
            for depth in ((10, 24) if own.border else (10,)):
                subdivision._native = None
                wanted = own._evaluate(f, u, v, orders=orders, depth=depth)
                subdivision._native = native
                found = cored._evaluate(f, u, v, orders=orders, depth=depth)
                corners = [np.array(own.schemes[g].corners, dtype=float) for g in f.tolist()]
                near = np.array([np.abs(c - (x, y)).max(axis=1).min() for c, x, y in zip(corners, u, v)])
                inverse = np.full(len(near), 2.0 ** (depth + 2)) if own.border else np.minimum(8.0 / np.maximum(near, 1e-300), 2.0 ** 42)
                slack = [check.NOISE * scale * inverse ** sum(order) for order in orders]
                for a, b, room in zip(wanted, found, slack):
                    assert np.all(np.abs(a - b) <= 1e-9 * np.abs(a) + room[:, None]), (name, kind_of, orders, depth)
                asks.append({"points": kind_of, "faces": W(f), "u": B(u), "v": B(v), "wanted": [list(o) for o in orders], "depth": depth,
                             "out": [B(a) for a in wanted], "slack": [B(room) for room in slack]})
    weights = [0] * len(given.weights)
    for value, index in given.weights.items():
        weights[index] = value
    cases.append({"name": name, "order": cored.order, "border": bool(cored.border), "sides": W(cored.sides), "regular": [bool(r) for r in cored.regular],
                  "patches": B(cored.C), "side_normal": B(cored._side_normal), "side_point": B(cored._side_point), "beyond": W(cored._beyond),
                  "beyond_map": B(cored._beyond_map),
                  "quad": None if 4 not in schemes else [B(schemes[4][0]), bits(schemes[4][1])],
                  "triangle": None if 3 not in schemes else [B(schemes[3][0]), bits(schemes[3][1])],
                  "shapes": given.shapes, "children": given.children, "limits": given.limits, "roots": given.roots, "weights": weights, "asks": asks})
    print(name, kind, len(cored.sides), "faces,", int((~cored.regular).sum()), "irregular,", "borders," if cored.border else "", len(given.shapes), "shapes,",
          len(given.children), "children,", len(given.limits), "limit masks,", len(given.roots), "roots,", len(weights), "weights,", len(asks), "asks of",
          sum(len(a["faces"]) for a in asks), "points")
json.dump({"about": "smooth::Smooth::evaluate against Eternal Return's Python (subdivision.SubdivisionChart._evaluate()) on "
                    "small meshes of every kind: the chart as it's given, what its trees were given as the asks went (shapes, "
                    "children as sparse matrices of the case's weights, limit masks, roots), and the asks with the Python's "
                    "answers and each point's slack. Floats as their 64 bits. Within 1e-9 of a value's size, or its slack.",
           "cases": cases}, open(out, "w"), separators=(",", ":"))
print(len(cases), "cases,", os.path.getsize(out) // 1024, "KB")
