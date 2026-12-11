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

And the exact questions ("exact"): what the exact trees were given (regular faces' patches, nodes, corners' limit
points: whole numbers in decimal, fractions as [numerator, denominator]), and points asked in fractions ("point"),
in Q(sqrt 5) ("q5": pairs of fractions) and lattices' steps ("offsets": floats again, within 1e-9 of the biggest of a
call's): the fractions must be the same to the last digit; null where there's no answer. And tiles' steps ("step":
faces, ur, vr, per offsets a tile in du and dv, small; floats within "within" of the biggest of a call's), and the
point of a face nearest a point ("nearest": the face, its lattice point I, J of N cells across in decimal, the target
r; the sides past must be the same, the offsets, free offsets and place within "within" of a step).
"""
import importlib, importlib.util, json, os, struct, sys, types
from fractions import Fraction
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
native = subdivision._native
bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
B = lambda a: [bits(x) for x in np.asarray(a, dtype=float).ravel()]
W = lambda a: [int(x) for x in np.asarray(a).ravel()]
MESHES = (("cube", check.cube, "catmull_clark"), ("torus of quads", check.torus, "catmull_clark"),
          ("tetrahedron", check.tetrahedron, "loop"), ("capped cylinder", check.cylinder, "stam_loop"))


I = lambda x: str(int(x))
F = lambda x: [str(Fraction(x).numerator), str(Fraction(x).denominator)]


class Given:
    """The core's chart, noting what its trees are given"""

    def __init__(self, real):
        self.real, self.shapes, self.children, self.limits, self.roots = real, [], {}, {}, []
        self.weights = {}
        self.patches, self.nodes, self.corners = [], [], []

    def evaluate(self, *args):
        return self.real.evaluate(*args)

    def exact_point(self, *args):
        return self.real.exact_point(*args)

    def point_q5(self, *args):
        return self.real.point_q5(*args)

    def offsets(self, *args):
        return self.real.offsets(*args)

    def step(self, *args):
        return self.real.step(*args)

    def nearest(self, *args):
        return self.real.nearest(*args)

    def exact_offset(self, *args):
        return self.real.exact_offset(*args)

    def set_patch(self, face, d, c):
        self.patches.append([int(face), I(d), [I(x) for x in c]])
        return self.real.set_patch(face, d, c)

    def set_node(self, face, path, d=None, c=None, corner=None, point=None):
        self.nodes.append([int(face), list(path), None if d is None else I(d), None if c is None else [I(x) for x in c],
                           corner, None if point is None else [F(x) for x in point]])
        return self.real.set_node(face, path, d, c, corner, point)

    def set_corner(self, face, path, corner, point):
        self.corners.append([int(face), list(path), int(corner), [F(x) for x in point]])
        return self.real.set_corner(face, path, corner, point)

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


def exact_asks(own, cored, rng):
    """The exact questions, a few of each kind, with the Python's answers (the core's the same, or the vectors
    aren't written)"""
    F_ = len(own.sides)
    faces = rng.permutation(F_)[:min(F_, 2)].tolist()
    asks = []

    def both(question):
        answers = []
        for chart, on in ((own, False), (cored, True)):
            subdivision._native = native if on else None
            try:
                answers.append(question(chart))
            except subdivision.ExtraordinaryError:
                answers.append(None)
        subdivision._native = native
        return answers
    for f in faces:
        triangle = own.sides[f] == 3
        mu, mv = (Fraction(1, 3), Fraction(1, 3)) if triangle else (Fraction(1, 2), Fraction(1, 2))
        spots = [(Fraction(1, 4), Fraction(1, 2)), (Fraction(3, 8), Fraction(5, 64)), (Fraction(-1, 8), Fraction(3, 8)),
                 (Fraction(5, 8), Fraction(5, 8) if triangle else Fraction(9, 8))]
        spots += [] if own.border else [(Fraction(1, 3), Fraction(2, 7))]
        for cu, cv in own.schemes[f].corners:
            spots += [(Fraction(cu), Fraction(cv)), (cu + (mu - cu) / 8, cv + (mv - cv) / 8)]
        for u, v in spots:
            a, b = both(lambda chart: chart._exact_point(f, u, v))
            assert a == b, (f, u, v)
            asks.append({"kind": "point", "face": f, "u": F(u), "v": F(v), "out": None if a is None else [F(x) for x in a]})
            q = lambda x, part: (x - part * 2, part * Fraction(8, 9))
            qu, qv = (u, Fraction(0)) if own.border else q(u, Fraction(1, 64)), (v, Fraction(0)) if own.border else q(v, Fraction(-1, 128))
            a, b = both(lambda chart: chart.point_q5(f, qu, qv))
            assert a == b, (f, qu, qv)
            asks.append({"kind": "q5", "face": f, "u": [F(qu[0]), F(qu[1])], "v": [F(qv[0]), F(qv[1])],
                         "out": None if a is None else [[F(x[0]), F(x[1])] for x in a]})
        if own.regular[f]:
            continue
        for M in (1 << 26,) + (() if own.border else (3 ** 16,)):
            for I_, J_ in ((M // 3, M // 5), (0, 0), (1, 0)):
                gi, gj = rng.uniform(-3.0, 3.0, 6), rng.uniform(-3.0, 3.0, 6)
                gi[:3], gj[:3] = (0.0, 1.0, 0.0), (0.0, 0.0, 1.0)
                gi, gj = np.clip(gi, -I_, M - I_), np.clip(gj, -J_, M - J_ - (I_ if triangle else 0))
                if triangle:
                    over = np.maximum(I_ + gi + J_ + gj - M, 0.0)
                    gi, gj = gi - over / 2.0, gj - over / 2.0
                a, b = both(lambda chart: chart._offsets(f, Fraction(I_, M), Fraction(J_, M), Fraction(1, M), gi, gj))
                assert a is not None and np.all(np.abs(a - b) <= 1e-9 * np.abs(a).max()), (f, I_, J_, M)
                asks.append({"kind": "offsets", "face": f, "u": F(Fraction(I_, M)), "v": F(Fraction(J_, M)), "h": F(Fraction(1, M)),
                             "gi": B(gi), "gj": B(gj), "out": B(a)})
    # Tiles' steps: inside faces, by their corners and right at them (stepping in), coarse and deep
    for small in (2.0 ** -3, 2.0 ** -24, 2.0 ** -30):
        f = np.repeat(np.array(faces, dtype=np.int64), 3)
        corner = np.array([own.schemes[g].corners[k % own.sides[g]] for k, g in enumerate(f.tolist())], dtype=float)
        middle = np.array([own.schemes[g].middle for g in f.tolist()])
        by, at = np.arange(len(f)) % 3 == 1, np.arange(len(f)) % 3 == 2
        ur = np.where(by, corner[:, 0] + (middle[:, 0] - corner[:, 0]) * 2.0 ** -9, np.where(at, corner[:, 0], rng.uniform(0.05, 0.45, len(f))))
        vr = np.where(by, corner[:, 1] + (middle[:, 1] - corner[:, 1]) * 2.0 ** -9, np.where(at, corner[:, 1], rng.uniform(0.05, 0.45, len(f))))
        du, dv = rng.uniform(-2.0, 2.0, (len(f), 4)), rng.uniform(-2.0, 2.0, (len(f), 4))
        inward = np.sign(middle - corner)
        du = np.where(at[:, None], np.abs(du) * inward[:, :1] * 0.25, du)
        dv = np.where(at[:, None], np.abs(dv) * inward[:, 1:] * 0.25, dv)
        a, b = both(lambda chart: chart.step(f, ur, vr, du, dv, small))
        within = max(1e-9, 64.0 * check.NOISE / small)
        assert a is not None and np.all(np.abs(a - b) <= within * np.abs(a).max()), ("step", small)
        asks.append({"kind": "step", "faces": W(f), "ur": B(ur), "vr": B(vr), "du": B(du), "dv": B(dv), "per": 4, "small": bits(small),
                     "within": bits(within), "out": B(a)})
    # The nearest point of a face: targets a few steps from lattice points, shallow and deep, over the face and off it
    for f in faces:
        triangle = own.sides[f] == 3
        for N in (1 << 5, 1 << 20, 1 << 45) + (() if own.border else (3 ** 30,)):
            for I_, J_ in ((N // 3, N // 5), (N // 2, 0), (N // 2 if triangle else N - 1, N // 2 - 1)) + (((0, 0),) if N <= 1 << 20 else ()):
                g, lift = rng.uniform(-2.5, 2.5, 2), rng.uniform(-0.5, 0.5, 3)

                def question(chart):
                    a, b, _w = chart.frame(f, I_, J_, N)
                    r = g[0] * np.asarray(a) + g[1] * np.asarray(b) + lift * (np.linalg.norm(a) + np.linalg.norm(b))
                    return (r,) + tuple(chart.nearest(f, I_, J_, N, r))
                a, b = both(question)
                within = max(1e-7, 8.0 * 2.0 ** -53 * N if N < 1 << 40 else 0.0)
                assert a is not None and a[3] == b[3] and all(np.all(np.abs(x - y) <= within * max(1.0, np.abs(x).max())) for x, y in zip(a, b) if isinstance(x, np.ndarray)), ("nearest", f, I_, J_, N)
                asks.append({"kind": "nearest", "face": f, "I": I(I_), "J": I(J_), "N": I(N), "r": B(a[0]), "within": bits(within),
                             "out": {"d": B(a[1]), "free": B(a[2]), "order": [int(s) for s in a[3]], "place": B(a[4])}})
    return asks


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
    exact = exact_asks(own, cored, rng)
    weights = [0] * len(given.weights)
    for value, index in given.weights.items():
        weights[index] = value
    cases.append({"name": name, "order": cored.order, "border": bool(cored.border), "sides": W(cored.sides), "regular": [bool(r) for r in cored.regular],
                  "patches": B(cored.C), "side_normal": B(cored._side_normal), "side_point": B(cored._side_point), "beyond": W(cored._beyond),
                  "beyond_map": B(cored._beyond_map), "beyond_side": W(cored._beyond_side),
                  "exact": {"patches": given.patches, "nodes": given.nodes, "corners": given.corners, "asks": exact},
                  "quad": None if 4 not in schemes else [B(schemes[4][0]), bits(schemes[4][1])],
                  "triangle": None if 3 not in schemes else [B(schemes[3][0]), bits(schemes[3][1])],
                  "shapes": given.shapes, "children": given.children, "limits": given.limits, "roots": given.roots, "weights": weights, "asks": asks})
    print(name, kind, len(cored.sides), "faces,", int((~cored.regular).sum()), "irregular,", "borders," if cored.border else "", len(given.shapes), "shapes,",
          len(given.children), "children,", len(given.limits), "limit masks,", len(given.roots), "roots,", len(weights), "weights,", len(asks), "asks of",
          sum(len(a["faces"]) for a in asks), "points; exactly:", len(given.patches), "patches,", len(given.nodes), "nodes,", len(given.corners),
          "corners,", len(exact), "asks,", sum(a["out"] is None for a in exact), "with no answer")
json.dump({"about": "smooth::Smooth::evaluate against Eternal Return's Python (subdivision.SubdivisionChart._evaluate()) on "
                    "small meshes of every kind: the chart as it's given, what its trees were given as the asks went (shapes, "
                    "children as sparse matrices of the case's weights, limit masks, roots), and the asks with the Python's "
                    "answers and each point's slack. Floats as their 64 bits. Within 1e-9 of a value's size, or its slack.",
           "cases": cases}, open(out, "w"), separators=(",", ":"))
print(len(cases), "cases,", os.path.getsize(out) // 1024, "KB")
