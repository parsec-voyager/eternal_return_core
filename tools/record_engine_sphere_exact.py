"""Golden vectors for the engine's sphere_exact module (points of the cube placed on the sphere with as many digits as
a depth needs), from the add-on's Python (sphere_exact.py) and Python's decimal module under it: the decimal
arithmetic itself (sums, products, quotients, square roots, powers of 2, floats in and out, at several precisions),
digits_for(), the roots, direction() from the globe down past 2^1024, and placers (their anchors' directions, walls,
offsets() and placed()) for points next to the anchor, across the cube's edges and anywhere on it.

    <Blender's python> -I tools/record_engine_sphere_exact.py vectors/engine/sphere_exact.json <a built core's folder>

A Decimal is kept as [its digits as a whole number (a decimal string, no zeros at its end), its power of 10]: its
value, not its trailing zeros. Floats are kept as their 64 bits, whole numbers and fractions' parts as decimal
strings.
"""
import decimal, importlib, json, math, os, random, struct, sys, types
from decimal import Decimal
from fractions import Fraction
out = sys.argv[1]
REPO = os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender"))
if len(sys.argv) > 2:
    sys.path.insert(1, sys.argv[2])
package = types.ModuleType("eternal_return")
package.__path__ = [os.path.join(REPO, "eternal_return")]
sys.modules["eternal_return"] = package
chart = importlib.import_module("eternal_return.sphere_chart")
exact = importlib.import_module("eternal_return.sphere_exact")

bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
rng = random.Random(20261203)


def told(d):
    """A Decimal as the vectors keep it"""
    sign, digits, exponent = d.as_tuple()
    s = int("".join(map(str, digits)) or "0")
    if s == 0:
        return ["0", 0]
    while s % 10 == 0:
        s //= 10
        exponent += 1
    return [str(-s if sign else s), exponent]


def told_c(z):
    return [told(z.re), told(z.im)]


def told_fraction(x):
    x = Fraction(x)
    return [str(x.numerator), str(x.denominator)]


# ----- the decimal arithmetic -----

def operand(prec):
    """A number of fewer, as many or more digits than the precision: any, a float's, one ending in a tie's 5, one
    with a lone digit far below its first"""
    kind = rng.randrange(6)
    digits = rng.choice([1, 2, prec // 2, prec - 1, prec, prec + 1, 2 * prec, 3 * prec + 5])
    s = rng.randrange(10 ** max(digits - 1, 0), 10 ** digits)
    if kind == 0:
        return Decimal(rng.uniform(-1, 1) * 10.0 ** rng.uniform(-30, 30))
    if kind == 1:
        s = s // 10 * 10 + 5
    if kind == 2 and digits > 1:
        s = 10 ** (digits + prec) + rng.choice([0, 1, 5])
    return Decimal(rng.choice([-1, 1]) * s).scaleb(rng.randrange(-60, 60))


arithmetic, powers = [], []
with decimal.localcontext() as context:
    for prec in (5, 16, 48, 64, 128):
        context.prec = prec
        for k in range(48):
            a, b = operand(prec), operand(prec)
            if k % 6 == 1:        # a tie in the sum: half a last digit of a
                b = Decimal(5).scaleb(a.adjusted() - prec) * rng.choice([-1, 1])
            if k % 6 == 2:        # nearly a (the difference cancels)
                b = a + Decimal(rng.choice([-1, 1])).scaleb(a.adjusted() - prec + rng.randrange(-2, 3))
            if k % 12 == 3:
                b = Decimal(0)
            arithmetic.append({"prec": prec, "a": told(a), "b": told(b), "add": told(a + b), "sub": told(a - b),
                               "mul": told(a * b), "div": told(a / b) if b != 0 else None,
                               "sqrt": told(a.copy_abs().sqrt())})
        for _ in range(8):        # square roots next to a rounding's edge
            r = rng.randrange(10 ** (prec - 1), 10 ** (prec + 1))
            for a in (Decimal(r * r), Decimal(r * r + 1), Decimal(r * r - 1), Decimal(r * r + r), Decimal(r * r).scaleb(-7)):
                arithmetic.append({"prec": prec, "a": told(a), "b": told(Decimal(3)), "add": told(a + 3),
                                   "sub": told(a - 3), "mul": told(a * 3), "div": told(a / 3), "sqrt": told(a.sqrt())})
    for prec in (16, 32, 48, 64, 96):
        context.prec = prec
        for k in (1, 100, 300, 500, 600, 900, 1500, 3000, 5000, -1, -100, -200, -300, -700, -1100, -2500):
            powers.append([prec, k, told(Decimal(2) ** k)])

floats = {"from": [], "to": []}
for x in (0.0, 1.0, -1.0, 0.1, 1.0 / 3.0, 5e-324, -2.2250738585072014e-308, 1.7976931348623157e308, 2.0 ** 70, 2.0 ** -70,
          chart.RA, chart.A_RANCIC[1], chart.A_RANCIC[30], -123456.789e-200):
    floats["from"].append([bits(x), told(Decimal(x))])
for text in ("0", "1", "-1", "0.1", "1e-400", "-1e-400", "4.9406564584124654e-324", "2.4703282292062327e-324",
             "2.4703282292062328e-324", "7.4109846876186981626485318930233205854758970392148714663837852375101326090531312779794975454245398856969484704316857659638998506553390969459816219401617281718945106978546710679176872575177347315553307795408549809608457500958111373034747658096871009590975442271004757307809711118935784838675653998783503015228055934046593739791790738723868299395818481660169122019456499931289798411362062484498678713572180352209017023903285791732520220528974020802906854021606612375549983402671300035812486479041385743401875520901590172592547146296175134159774938718574737870961645638908718119841271673056017045493004705269590165763776884908267986972573366521765567941072508764337560846003984904972149117463085539556354188641513168478436313080237596295773983001708984375e-324",
             "1.7976931348623157e308", "1.7976931348623159e308", "1e309", "-1e400", "0.30000000000000004", "0.3",
             "9007199254740993", "9007199254740992.5", "9007199254740993.0000000000000000000000000000000000001",
             "123456789012345678901234567890e-340", "2.2250738585072011e-308"):
    floats["to"].append([told(Decimal(text)), bits(float(Decimal(text)))])

fractions = []
with decimal.localcontext() as context:
    for prec in (16, 48, 96):
        context.prec = prec
        for x in (Fraction(1, 3), Fraction(-2, 7), Fraction(10 ** 60 + 1, 1), Fraction(1, 1 << 300), Fraction(3 ** 80, 1 << 200),
                  Fraction(5, 8), Fraction(0)):
            fractions.append([prec, told_fraction(x), told(exact.number(x))])

digits_for = [[n, bits(h), exact.digits_for(n, h)] for n in (0, 3, 10, 40, 64, 200, 1000, 1100, 3000)
              for h in (1.0, 37.5, 1e-3, 1e-12, 0.0, 5e-324, 1e300)]


# ----- the roots -----

def fifth_first(z):
    """parts_ico._fifth_root()'s start: the argument in (-90, 270] degrees"""
    angle = math.atan2(z.imag, z.real)
    if angle <= -math.pi / 2.0:
        angle += 2.0 * math.pi
    return abs(z) ** 0.2 * complex(math.cos(angle / 5.0), math.sin(angle / 5.0))


roots = []
with decimal.localcontext() as context:
    for prec in (16, 32, 64, 128):
        context.prec = prec
        xs = [exact.C(Decimal(0), Decimal(0)), exact.C(Decimal(1), Decimal(0)), exact.C(Decimal(-8), Decimal(0)),
              exact.C(Decimal(0), Decimal(27)), exact.C(Decimal("1e-400"), Decimal("-3e-401")),
              exact.C(Decimal("-2.5e-1300"), Decimal("1e-1310")), exact.C(Decimal("1e-330"), Decimal(0)),
              exact.C(Decimal("3e250"), Decimal("-7e249"))]
        for _ in range(8):
            size = Decimal(10) ** rng.randrange(-40, 40)
            xs.append(exact.C(Decimal(rng.uniform(-1, 1)) * size, Decimal(rng.uniform(-1, 1)) * size))
        for x in xs:
            roots.append({"prec": prec, "x": told_c(x), "cube": told_c(exact.cube_root(x)),
                          "fifth": told_c(exact.root(x, 5, fifth_first))})


# ----- directions -----

directions = []


def direction_told(prec, n, a, b):
    N = 1 << n
    with decimal.localcontext(prec=prec):
        directions.append({"prec": prec, "n": n, "a": told_fraction(a), "b": told_fraction(b),
                           "direction": [told(c) for c in exact.direction(N, a, b)]})


for n, precs in ((3, (16, 32)), (40, (48,)), (200, (32, 128)), (300, (48, 64, 160)), (1100, (64, 496))):
    N = 1 << n
    points = [(0, 0), (N, 0), (N, N), (N - 1, N - 1), (N - 1, N - 3), (N // 2, N // 2), (5 * N // 8, N // 4 + 1),
              (Fraction(N, 3), Fraction(N, 7)), (N - Fraction(1, 3), N - Fraction(5, 7)), (N, N - 1),
              (N - (1 << n // 2), N - (1 << n // 3))]
    for k, (a, b) in enumerate(points):
        for prec in precs:
            if prec > 200 and k % 3:
                continue
            direction_told(prec, n, a, b)


# ----- placers -----

class World:
    """What a Placer reads of a sphere.World: N, the anchor folded and its fold, rho, its text"""

    def __init__(self, n, A, rho):
        self.n, self.A, self.rho = n, list(A), rho
        self.N = 1 << n
        self.A_f, self.G = chart.fold_point(self.A)

    def text(self):
        return " ".join([str(self.n)] + [format(c, "x") for c in self.A])


def on_cube(N, P):
    """A point off a face's edge by less than a face, turned round the edge onto the cube"""
    P = [Fraction(c) for c in P]
    face = max(range(3), key=lambda i: abs(P[i]) == N)
    for j in range(3):
        if abs(P[j]) > N:
            past = abs(P[j]) - N
            P[face] -= past if P[face] > 0 else -past
            P[j] = N if P[j] > 0 else -N
            face = j
    assert max(abs(c) for c in P) == N, P
    return P


def deltas_for(world, count):
    """Offsets to points of the cube: next to the anchor, a few units and many off (across an edge where the anchor
    is by one), and anywhere on the cube"""
    N, A = world.N, world.A
    face = max(range(3), key=lambda i: abs(A[i]) == N)
    u, v = [i for i in range(3) if i != face]
    points = []
    for du, dv in ((0, 0), (1, 0), (-2, 3), (Fraction(1, 2), Fraction(-3, 4)), (Fraction(5, 3), Fraction(1, 1 << 20)),
                   (-min(N, 1 << 20), min(N, 12345)), (Fraction(N, 5), -Fraction(N, 3)))[:count]:
        P = list(A)
        P[u] += du
        P[v] += dv
        points.append(on_cube(N, P))
    for _ in range(max(0, count - len(points)) + 2):
        P = [Fraction(rng.randrange(-N, N + 1)) for _ in range(3)]
        P[rng.randrange(3)] = Fraction(rng.choice([-N, N]))
        points.append(P)
    return [[p - a for p, a in zip(P, A)] for P in points]


placers = []
# offsets() takes the walls' normals at the context it's called in, not the placer's (its constants() comes before
# its own context), and the add-on calls it in Python's default one: so here too
assert decimal.getcontext().prec == 28


def placer_told(n, A, rho, digits, count):
    world = World(n, A, rho)
    placer = exact.Placer(world, digits)
    deltas = deltas_for(world, count)
    points, normals = placer.placed(deltas)
    placers.append({"n": n, "A": [str(c) for c in A], "rho": bits(rho), "digits": digits,
                    "a": str(world.A_f[1]), "b": str(world.A_f[2]), "G": world.G.tolist(),
                    "n0": [told(c) for c in placer.n0], "nA": [told(c) for c in placer.nA],
                    "walls": [told(c) for c in placer.walls],
                    "deltas": [[told_fraction(c) for c in d] for d in deltas],
                    # (with rho = 1 the points are the offsets, digit for digit)
                    "offsets": [[told(c) for c in m] if rho != 1.0 else None for m in placer.offsets(deltas)],
                    "points": [[told(c) for c in p] for p in points],
                    "normals": [[told(c) for c in p] for p in normals]})


for n, rhos, heights in ((3, (1.0, 0.37), (1.0, 1e-9)), (40, (1.0,), (1.0, 1e-3)), (200, (2.5,), (1.0,)),
                         (1100, (1.0,), (1e-2,))):
    N = 1 << n
    anchors = [(N, 0, 0), (0, -N, 0), (N, N, 0), (-N, N, -N), (N - 1, -N, 1 - N), (N // 2, N // 4 + 1, -N),
               (-N, 5 * N // 8, 3), (3, N, N - 2), (N // 2, N // 2, N), (-N, 0, N)]
    for k, A in enumerate(anchors):
        if n > 100 and k % 3 != 1:
            continue
        placer_told(n, A, rhos[k % len(rhos)], exact.digits_for(n, heights[k // 2 % len(heights)]), 3 if n > 1000 else 7)

with open(out, "w") as f:
    json.dump({"about": __doc__.strip().splitlines()[0], "arithmetic": arithmetic, "powers": powers, "floats": floats,
               "fractions": fractions, "digits_for": digits_for, "roots": roots, "directions": directions,
               "placers": placers, "fold_steps": chart.FOLD_STEPS,
               "constants": [exact.DIGITS_BASE, bits(exact.DIGITS_PER_BIT), exact.DIGITS_STEP]}, f, separators=(",", ":"))
print(f"{len(arithmetic)} sums, {len(powers)} powers, {len(roots)} roots, {len(directions)} directions, "
      f"{len(placers)} placers with {sum(len(p['deltas']) for p in placers)} points")
print(f"{out}: {os.path.getsize(out)} bytes")
