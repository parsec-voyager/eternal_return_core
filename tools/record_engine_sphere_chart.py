"""Golden vectors for the engine's sphere_chart module (the sphere maps' conformal charts: Rančić's cube and the
conformal icosahedron), from the add-on's Python (sphere_chart.py): its constants, its exact helpers, its series, and
its references at anchors from the globe down past 2^1024 (face middles, edges, corners, next to them, anywhere),
each with offsets forward and back, its walls, its charts (the anchor's and the corner's) and folds.

    <Blender's python> -I tools/record_engine_sphere_chart.py vectors/engine/sphere_chart.json <a built core's folder>

Floats are kept as their 64 bits, complex numbers as [real, imaginary], whole numbers and fractions' parts as decimal
strings. Offsets are kept in the domain (or a thousandth of a view past its walls): the chart is only meant there, and
past it the roots' branches would turn on a rounding.
"""
import importlib, json, math, os, random, struct, sys, types
from fractions import Fraction
out = sys.argv[1]
REPO = os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender"))
if len(sys.argv) > 2:
    sys.path.insert(1, sys.argv[2])
package = types.ModuleType("eternal_return")
package.__path__ = [os.path.join(REPO, "eternal_return")]
sys.modules["eternal_return"] = package
chart = importlib.import_module("eternal_return.sphere_chart")
import numpy as np
np.seterr(all="ignore")          # the add-on's unused branches (np.where works out both) divide by 0

bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
cbits = lambda z: [bits(complex(z).real), bits(complex(z).imag)]
vbits = lambda v: [bits(x) for x in np.asarray(v, dtype=float).reshape(-1)]
rows_bits = lambda J: [cbits(z) for z in np.asarray(J).reshape(-1)]
rng = random.Random(20261203)

constants = {
    "A_RANCIC": vbits(chart.A_RANCIC), "RA": bits(chart.RA), "CB": cbits(chart.CB), "CC": cbits(chart.CC),
    "I13": cbits(chart.I13), "MOBIUS_DET": cbits(chart.MOBIUS_DET), "WALLS": vbits(chart.WALLS),
    "FAR_WALL": bits(chart.FAR_WALL), "FAR_WALL_DISTANCE": bits(chart.FAR_WALL_DISTANCE),
    "FOLD_STEPS": chart.FOLD_STEPS, "H_ICO": vbits(chart.H_ICO), "G_ICO": vbits(chart.G_ICO),
    "ICO_SIDE": bits(chart.ICO_SIDE), "ICO_ALTITUDE": bits(chart.ICO_ALTITUDE), "ROOT3_HALF": bits(chart.ROOT3_HALF),
    "ICO_WALLS": vbits(chart.ICO_WALLS), "ICO_FOLD_STEPS": chart.ICO_FOLD_STEPS,
    "ICO_VERTICES": vbits(chart.ICO_VERTICES), "ICO_FACES": [list(f) for f in chart.ICO_FACES],
}

# ----- the exact helpers -----
numbers = {"fraction_float": [], "log2_int": [], "is_far": [], "length": [], "fold_point": [], "fifth_power": []}
for num, den, exponent in ((1, 3, 0), (-1, 3, 5), (7, 1, -3), (0, 5, 40), (10 ** 400 + 1, 10 ** 399, 0), (1, 10 ** 400, 1300),
                           (3 ** 700, 1, 0), (-3 ** 700, 1, -200), (1, 3, -1070), (1, 3, -1080), (5, 7, 1020),
                           (5, 7, 1030), ((1 << 2000) - 1, 1 << 2001, -1), (1 << 53, (1 << 53) - 1, 0),
                           ((1 << 54) + 1, 1 << 54, 0), ((1 << 54) + 3, 1 << 54, -1074), (-123456789, 987654321, 17)):
    numbers["fraction_float"].append([str(num), str(den), exponent, bits(chart.fraction_float(num, den, exponent))])
for n in (1, 2, 3, 1000, (1 << 60) - 1, 1 << 60, (1 << 61) + 12345, 10 ** 400, (1 << 2000) + 1, 3 ** 1000):
    numbers["log2_int"].append([str(n), bits(chart.log2_int(n))])
for z in (0j, 1 + 1j, chart.FAR_WALL + 0j, complex(chart.FAR_WALL, 1.0), complex(1.2e7, 1.2e7), complex(-2e7, 0.0),
          complex(1e200, 1e200), complex(0.0, -1e300), complex(1.1e7, 1.1e7)):
    numbers["is_far"].append([cbits(z), bool(chart.is_far(z))])
for v in ((3.0, 4.0, 12.0), (1e200, 1e200, 1e200), (1e-200, 2e-200, -2e-200), (0.0, 0.0, 0.0), (-1.5, 2.5, 1e300)):
    numbers["length"].append([vbits(v), bits(chart.length(np.array(v)))])
for P in ((8, 3, 1), (1, 3, 8), (-8, 8, 0), (0, -8, -8), (5, 5, -8), (-(1 << 300), (1 << 300) - 1, 7), (8, 8, 8), (-2, 8, -2)):
    folded, G = chart.fold_point(list(P))
    numbers["fold_point"].append([[str(c) for c in P], [str(c) for c in folded], G.tolist()])
for h, terms in ((chart.H_ICO, 16), (chart.H_ICO, 6), ((1.0, 0.5, 0.25), 9), (chart.H_ICO, 30)):
    numbers["fifth_power"].append([vbits(h), terms, vbits(chart.series_fifth_power(h, terms))])

# ----- the series and the roots -----
series = []
for k in range(40):
    size = 10.0 ** rng.uniform(-12.0, -0.4) if k % 4 else rng.uniform(0.02, 0.24)
    Z0 = size * complex(math.cos(a := rng.uniform(-math.pi, math.pi)), math.sin(a))
    Z1 = Z0 * (1.0 + 10.0 ** rng.uniform(-14.0, 0.0) * complex(rng.uniform(-1, 1), rng.uniform(-1, 1))) if k % 5 else Z0
    terms = (31, 14, 16, 5)[k % 4]
    x0, x1 = Z0 * 3.0, Z1 * 3.0
    series.append({
        "Z0": cbits(Z0), "Z1": cbits(Z1), "terms": terms,
        "ratio": cbits(chart.series_ratio(Z0, terms)), "slope": cbits(chart.series_slope(Z0, terms)),
        "divided": cbits(chart.series_divided(Z0, Z1, terms)),
        "quartic": cbits(chart.quartic_divided(Z0, Z1)), "fourth_root": cbits(chart.fourth_root(Z0)),
        "ico_ratio": cbits(chart.ico_series_ratio(Z0, min(terms, 16))),
        "ico_slope": cbits(chart.ico_series_slope(Z0, min(terms, 16))),
        "ico_divided": cbits(chart.ico_series_divided(Z0, Z1, min(terms, 16))),
        "power_divided": [cbits(chart.power_divided(np.complex128(x0), np.complex128(x1), p)) for p in (5, 6)],
        "sector_root": [cbits(chart.sector_root(x0, p)) for p in (5, 6)],
    })


def unit_offsets(count):
    """Offsets of up to a view, as fractions of it: none, tiny ones, and anywhere"""
    fixed = [0j, 1e-9 + 0j, 1e-5 * (1 + 1j), 1 + 0j, -1 + 0j, 1j, -1j, -0.75 - 0.25j]
    return fixed + [complex(rng.uniform(-1, 1), rng.uniform(-1, 1)) * 10.0 ** rng.uniform(-3, 0) for _ in range(count)]


def fields(ref, names):
    told = {"e_delta": ref.e_delta, "e": ref.e}
    for name in names:
        value = getattr(ref, name)
        told[name] = cbits(value) if isinstance(value, complex) else vbits(value) if name == "n0" else bits(value)
    return told


CUBE_FIELDS = ("z0", "t", "r", "rho1", "sigma", "scale", "unit_scale", "Z0", "W0", "v0", "u0", "w0", "s0", "n0")
ICO_FIELDS = ("xi0", "t", "r", "rho1", "sigma", "scale", "unit_scale", "T0", "G0", "w0t", "w0", "s0", "n0")


def cube_inside(N, a, b, D, slack):
    """Whether A + D is in the cube's domain, to slack units"""
    a1, b1 = Fraction(a) + Fraction(D.real), Fraction(b) + Fraction(D.imag)
    slack = Fraction(slack)
    return N - a1 >= -slack and a1 - b1 >= -slack and b1 >= -slack


def ico_inside(N, i, j, D, slack):
    """Whether the anchor (i, j) + D is in the icosahedron's domain, to slack units"""
    di, dj = chart.IcoReference.lattice_offset(D)
    i1, j1 = Fraction(i) + Fraction(float(di)), Fraction(j) + Fraction(float(dj))
    slack = Fraction(slack)
    return N - i1 - j1 - i1 >= -slack and i1 - j1 >= -slack and j1 >= -slack


def told(kind, n, a, b, view, corner_view=None):
    """A reference and its charts as the vectors keep them, with their answers"""
    N = 1 << n
    cube = kind == "cube"
    Charts = chart.Charts if cube else chart.IcoCharts
    inside = cube_inside if cube else ico_inside
    charts = Charts(n, a, b, view, corner_view)
    ref = charts.anchor
    walls = ref.wall_distances()
    normals = chart.WALLS if cube else chart.ICO_WALLS
    entry = {"kind": kind, "n": n, "a": str(a), "b": str(b), "view": bits(view),
             "corner_view": None if corner_view is None else bits(corner_view),
             "fields": fields(ref, CUBE_FIELDS if cube else ICO_FIELDS), "walls": vbits(walls),
             "corner": fields(charts.corner, CUBE_FIELDS if cube else ICO_FIELDS),
             "corner_walls": vbits(charts.corner.wall_distances()), "m_corner": vbits(charts.m_corner),
             "dz_of": [], "points": [], "charts": [], "folds": []}
    for da, db in ((Fraction(1), Fraction(0)), (Fraction(-3, 2), Fraction(5, 7)), (Fraction(N, 3), Fraction(-N, 5)),
                   (Fraction(1, 1 << 40), Fraction(-1, 3 ** 30))):
        entry["dz_of"].append([str(da.numerator), str(da.denominator), str(db.numerator), str(db.denominator),
                               cbits(ref.dz_of(da, db))])
    # Offsets forward, and back from where they land (in full, as an estimate, and with the Jacobian)
    offsets = [view * u for u in unit_offsets(1)]
    offsets = [D for D in offsets if inside(N, a, b, D, 1e-3 * view)]
    ms = []
    for D in offsets:
        m = ref.forward_difference(D)
        back, J = ref.inverse_difference(m, jacobian=True)
        estimate = ref.inverse_difference(m, newton=2, terms=14)
        if len(entry["points"]) % 2 == 0:
            ms.append(m)
        # (the Jacobian of two points in three, every other point through the charts too: the file's size)
        entry["points"].append({"D": cbits(D), "m": vbits(m), "back": cbits(back), "estimate": cbits(estimate),
                                "J": rows_bits(J) if len(entry["points"]) % 3 != 1 else None})
        if not cube:
            entry["points"][-1]["lattice"] = vbits(chart.IcoReference.lattice_offset(D))
    # The charts: the same points, and points next to the domain's corner (measured from it), through whichever
    # reference each uses
    if not np.any(charts.m_corner == chart.FAR_WALL_DISTANCE):
        corner_at = (N, N) if cube else (0, 0)
        corner_view_units = corner_view or view
        for u in unit_offsets(2):
            D = corner_view_units * u
            if u != 0 and inside(N, corner_at[0], corner_at[1], D, 0):
                ms.append(charts.corner.forward_difference(D) + charts.m_corner)
    for mf in ms:
        use = bool(charts.choose(mf))
        D, J, _ = charts.inverse(mf[None], jacobian=True)
        estimate, _ = charts.inverse(mf[None], estimate=True)
        entry["charts"].append({"m": vbits(mf), "corner": use, "D": cbits(D[0]), "J": rows_bits(J[0]),
                                "estimate": cbits(estimate[0])})
    # Folds: points all round the anchor, from next to it out to anywhere on the sphere (while N fits a float)
    reach = [4.0 * view * 10.0 ** rng.uniform(-2, 0) for _ in range(2)] + [None] * (2 if n < 900 else 0)
    for size in reach:
        direction = np.array([rng.gauss(0, 1) for _ in range(3)])
        direction /= np.linalg.norm(direction)
        m = float(N) * (direction - ref.n0) if size is None else size * direction
        folded, R = chart.fold_offsets(m, walls, steps=chart.FOLD_STEPS if cube else chart.ICO_FOLD_STEPS, normals=normals)
        entry["folds"].append([vbits(m), vbits(folded), vbits(R)])
    return entry


references = []
for n in (3, 10, 60, 200, 1100):
    N = 1 << n
    anchors = [(0, 0), (N, 0), (N, N), (N - 1, N - 1), (N - 1, N - 3), (N // 2, N // 2), (5 * N // 8, N // 4 + 1),
               (3 * N // 4, 0), (N, N // 2 + 1), (N - 5, 2)]
    for k, (a, b) in enumerate(anchors):
        if n in (10, 200) and k % 4 != 1 or n == 60 and k % 2:
            continue
        views = (1.0, 37.5) if n > 60 else (1.0, float(N) / 8.0)
        for view in views[:1 + (k % 4 == 0)]:
            references.append(told("cube", n, a, b, view))
    if n in (3, 1100):
        references.append(told("cube", n, N - 3, N - 4, 2.0, 2.0 ** -20))
        references.append(told("cube", n, N - 3, N - 4, 0.25, 64.0))
for n in (4, 10, 60, 200, 1100):
    N = 1 << n
    anchors = [(0, 0), (N // 2, 0), (N // 3, N // 3), (1, 0), (1, 1), (3, 2), (N // 4, N // 8 + 1), (N // 2 - 1, 1),
               (N // 3, 5)]
    for k, (i, j) in enumerate(anchors):
        if n in (10, 200) and k % 4 != 1 or n == 60 and k % 2:
            continue
        views = (1.0, 37.5) if n > 60 else (1.0, float(N) / 8.0)
        for view in views[:1 + (k % 4 == 0)]:
            references.append(told("ico", n, i, j, view))
    if n in (4, 1100):
        references.append(told("ico", n, 3, 1, 2.0, 2.0 ** -20))

# ----- the icosahedron's faces -----
ico = {"fold_point": [], "vertex": []}
for f, face in enumerate(chart.ICO_FACES):
    for weights in ((9, 5, 2), (2, 9, 5), (5, 2, 9), (8, 8, 0), (0, 8, 8), (16, 0, 0), (6, 5, 5), (1 << 300, 3, (1 << 300) - 1))[f % 3::3]:
        vertices = face[f % 3:] + face[:f % 3]
        sorted_weights, corners, G = chart.ico_fold_point(list(vertices), list(weights))
        ico["fold_point"].append([list(vertices), [str(w) for w in weights], [str(w) for w in sorted_weights],
                                  [int(c) for c in corners], vbits(G)])
for _ in range(24):
    direction = [rng.gauss(0, 1) for _ in range(3)]
    ico["vertex"].append([vbits(direction), chart.ico_vertex(direction)])

with open(out, "w") as f:
    json.dump({"about": __doc__.strip().splitlines()[0], "constants": constants, "numbers": numbers, "series": series,
               "references": references, "ico": ico}, f, separators=(",", ":"))
print(f"{len(references)} references, {sum(len(r['points']) for r in references)} points, "
      f"{sum(len(r['charts']) for r in references)} through the charts, {sum(len(r['folds']) for r in references)} folds")
print(f"{out}: {os.path.getsize(out)} bytes")
