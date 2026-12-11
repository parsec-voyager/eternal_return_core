"""Golden vectors for the engine's numbers module, from the add-on's Python (cyclotomic.py, surface.py's exact
points): random cases of every size the engine meets, the edges (sums that all but cancel, results past a float's
range and under it, ties), and calls sampled from recorded builds. Whole numbers are written in decimal, floats as
their 64 bits, fractions as [numerator, denominator]."""
import importlib, json, math, os, pickle, random, struct, sys, types
from fractions import Fraction
out, folders = sys.argv[1], sys.argv[2:]
package = types.ModuleType("eternal_return"); package.__path__ = [os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender/eternal_return"))]
sys.modules["eternal_return"] = package
C = importlib.import_module("eternal_return.cyclotomic")
SF = importlib.import_module("eternal_return.surface")
bg = importlib.import_module("eternal_return.background")
rng = random.Random(20261127)
bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
I = str
F = lambda f: [str(Fraction(f).numerator), str(Fraction(f).denominator)]
def big(size, signed=True):
    v = rng.getrandbits(size) | (1 << (size - 1)) if size else 0
    return -v if signed and rng.random() < 0.5 else v
SIZES = [3, 20, 62, 64, 130, 500, 1100, 3300]
cases = {}
def add(name, **case):
    cases.setdefault(name, []).append(case)

# --- quotient(a, b): a / b correctly rounded, inf past a float's range (float(a) is quotient(a, 1)) ---
def quotient_case(a, b):
    add("quotient", a=I(a), b=I(b), out=bits(SF.quotient(a, b)))
for size in SIZES:
    for other in SIZES:
        quotient_case(big(size), big(other) or 1)
for a, b in [(0, 5), (0, -5), (1, 3), (-1, 3), (1, 1 << 1074), (1, 1 << 1075), (3, 1 << 1075), (1, (1 << 1075) + 1),
             (1, 1 << 1076), ((1 << 53) + 1, 1), ((1 << 53) + 3, 1), ((1 << 54) + 2, 1), ((1 << 54) + 6, 1),
             ((1 << 1024) - 1, 1), (1 << 1024, 1), ((1 << 1024) - (1 << 970), 1), ((1 << 1024) - (1 << 971), 1),
             (-(1 << 2000), 3), (1 << 2000, 1 << 990), ((1 << 2000) + 1, 1 << 977), (5, 1 << 1073), (7, 1 << 1076),
             ((1 << 52) + 1, 1 << 1075), ((1 << 53) - 1, 1 << 1075), (2 * (1 << 60) + 1, 1 << 1100)]:
    quotient_case(a, b)
for _ in range(40):                     # ties and near ties at the 53rd bit
    top = rng.getrandbits(53) | 1 << 52
    low = rng.choice([1 << 10, (1 << 10) + 1, (1 << 10) - 1, 3 << 9])
    shift = rng.choice([0, 100, 1000, 1500])
    quotient_case((top << 11 | low) << rng.choice([0, 40, 900]), 1 << shift)

# --- sqrt_quotient(p, q, d, den): (p + q sqrt d) / den ---
def sq(p, q, d, den):
    add("sqrt_quotient", p=I(p), q=I(q), d=d, den=I(den), out=bits(C.float_sqrt_int(p, q, d, den)))
for size in SIZES:
    for d in (2, 5):
        sq(big(size), big(size), d, 4)
        sq(big(size), big(max(size // 3, 2)), d, rng.choice([1, 4, 4 << 7, 4 * 3 ** 5]))
fib, luc = [0, 1], [2, 1]
for _ in range(2400):
    fib.append(fib[-1] + fib[-2]); luc.append(luc[-1] + luc[-2])
for n in (1, 2, 7, 30, 75, 76, 300, 741, 1475, 1500, 2399):       # L - F sqrt 5 = 2 / phi^n: all but cancels
    sq(luc[n], -fib[n], 5, 4); sq(-luc[n], fib[n], 5, 4); sq(luc[n], fib[n], 5, 4)
pell = [(1, 0), (1, 1)]                                           # p^2 - 2 q^2 = +-1
for _ in range(1500):
    pell.append((2 * pell[-1][0] + pell[-2][0], 2 * pell[-1][1] + pell[-2][1]))
for n in (1, 5, 40, 400, 900, 1499):
    sq(pell[n][0], -pell[n][1], 2, 4); sq(-pell[n][0], pell[n][1], 2, 1)
for p, q in [(0, 0), (5, 0), (0, 3), (0, -3), (-7, 0)]:
    sq(p, q, 5, 4)

# --- float_sqrt(a, b, d): fractions ---
for size in (3, 62, 500, 1100):
    a, b = Fraction(big(size), big(size // 2 + 1, False) or 1), Fraction(big(size), big(size // 3 + 1, False) or 1)
    for d in (2, 5):
        add("float_sqrt", a=F(a), b=F(b), d=d, out=bits(C.float_sqrt(a, b, d)))

# --- the rings ---
ring_el = lambda size: tuple(big(size) for _ in range(4))
for n in (8, 10):
    R = C.Ring(n)
    for size in SIZES:
        a, b = ring_el(size), ring_el(rng.choice(SIZES[:6]))
        add("ring_mul", n=n, a=[I(c) for c in a], b=[I(c) for c in b], out=[I(c) for c in R.mul(a, b)])
        k = rng.randrange(-25, 25)
        add("ring_rot", n=n, a=[I(c) for c in a], k=k, out=[I(c) for c in R.rot(a, k)])
        add("ring_conj", n=n, a=[I(c) for c in a], out=[I(c) for c in R.conj(a)])
        add("xy_float", n=n, a=[I(c) for c in a], out=[bits(v) for v in R.xy_float(a)])
    for size in (3, 20, 48):
        a = ring_el(size)
        add("xy_small", n=n, a=[I(c) for c in a], out=[bits(v) for v in R.xy_small(a)])
    for k in range(n):
        add("unit_index", n=n, a=[I(c) for c in R.power(k)], out=R.unit_index(R.power(k)))
        off = R.add(R.power(k), R.power((k + 3) % n))
        add("unit_index", n=n, a=[I(c) for c in off], out=R.unit_index(off))
    # A deep tile's place: a small point times the loop factor's power, as deep dives have them
    unit = (1, 1, 0, 0) if n == 8 else (1, 0, 1, -1)              # 1 + zeta (1 + sqrt 2 = zeta + zeta^-1 + 1), phi
    x = (3, -1, 2, 5)
    for depth in (10, 200, 1500):
        for _ in range(depth):
            x = R.mul(x, unit) if rng.random() < 0.9 else R.add(R.mul(x, unit), (1, 0, -1, 0))
        add("xy_float", n=n, a=[I(c) for c in x], out=[bits(v) for v in R.xy_float(x)])
        near = R.sub(R.add(x, (2, -3, 1, 0)), x)
        add("xy_float", n=n, a=[I(c) for c in near], out=[bits(v) for v in R.xy_float(near)])

# --- Q(sqrt 5) ---
qf = lambda size: (Fraction(big(size), big(max(size // 4, 1), False) or 1), Fraction(big(size), big(max(size // 5, 1), False) or 1))
Q = lambda x: [F(x[0]), F(x[1])]
for size in (3, 62, 500, 1100):
    x, y = qf(size), qf(max(size // 2, 3))
    add("q_mul", x=Q(x), y=Q(y), out=Q(C.q_mul(x, y)))
    add("q_div", x=Q(x), y=Q(y), out=Q(C.q_div(x, y)))
    add("q_float", x=Q(x), out=bits(C.q_float(x)))
    add("q_fraction", x=Q(x), bits=rng.choice([64, 200]), out=None)
    cases["q_fraction"][-1]["out"] = F(C.q_fraction(x, cases["q_fraction"][-1]["bits"]))
for d in (0, 1, -1, 2, 5, -7, 16, 17, 100, -333, 1000, 3082):
    add("q_phi", d=d, out=Q(C.q_phi(d)))
for d in (0, 1, -1, 2, 30, -30, 75, 500, -500, 1474, 1475, 1476, -1476, 1500, -1500, 3082, -3082, 10000):
    for shift in (0, 1, -3, 700, -700, 1040, -1040, 2139, -2139, 6000):
        add("phi_power_float", d=d, shift=shift, out=bits(C.phi_power_float(d, shift)))

# --- exact points ---
def point(size, dsize):
    return tuple(big(size) for _ in range(3)), big(dsize, False) or 1
P = lambda a: [[I(v) for v in a[0]], I(a[1])]
for size in (3, 62, 500, 2000):
    a, b = point(size, size // 2 + 1), point(size, size // 3 + 1)
    same = (b[0], a[1])
    add("d_sub", a=P(a), b=P(b), out=P(SF.d_sub(a, b))); add("d_sub", a=P(a), b=P(same), out=P(SF.d_sub(a, same)))
    add("d_add", a=P(a), b=P(b), out=P(SF.d_add(a, b))); add("d_add", a=P(a), b=P(same), out=P(SF.d_add(a, same)))
    pow2 = (a[0], 1 << (size // 2))
    for scale in (1, 3, 1 << 40, big(size, False)):
        add("d_float", a=P(pow2), scale=I(scale), out=[bits(v) for v in SF.d_float(pow2, scale)])
        add("d_float", a=P(a), scale=I(scale), out=[bits(v) for v in SF.d_float(a, scale)])
for values in ([0.0, 1.0, -2.5], [0.1, 1e-300, 3e200], [5e-324, 1.0, 2.0 ** 60], [-0.0, 7.0, 1 / 3], [123456.789, -1e-7, 2.0 ** -1074]):
    for scale in (1, 1 << 40, 3 ** 7):
        add("d_of", values=[bits(v) for v in values], scale=I(scale), out=P(SF.d_of(values, scale)))

# --- power(k, e) and log_k(x, k): the platform's pow and log2 ---
for k in (2, 3, 4, 5, 9, 10):
    for e in (0, 1, -1, 2, 7, -7, 33, -33, 100, -100, 500, -500, 646, 647, -678, -679, 1023, 1024, -1074, -1075, 2000, -2000):
        add("power", k=k, e=e, out=bits(SF.power(k, e)))
for x in (1.0, 2.0, 3.0, 0.75, 1e-300, 1e300, 8.0, 9.0, 81.0, 6.02e23):
    for k in (2, 3, 9):
        add("log_k", x=bits(x), k=k, out=bits(SF.log_k(x, k)))

# --- calls the recorded builds make ---
seen = {}
def noting(owner, name, save):
    real = getattr(owner, name)
    def wrapped(*args):
        result = real(*args)
        rows = seen.setdefault(name, [])
        if len(rows) < 4000:
            rows.append((args, result))
        return result
    setattr(owner, name, wrapped)
    return save
picks = {"float_sqrt_int": lambda a, r: ("sqrt_quotient", dict(p=I(a[0]), q=I(a[1]), d=a[2], den=I(a[3]), out=bits(r)))}
real_fsi = C.float_sqrt_int
def fsi(p, q, d, den, bits_=64):
    r = real_fsi(p, q, d, den, bits_)
    seen.setdefault("float_sqrt_int", []).append(((p, q, d, den), r))
    return r
C.float_sqrt_int = fsi
real_mul = C.Ring.mul
def mul(self, a, b):
    r = real_mul(self, a, b)
    if all(type(c) is int for c in a) and all(type(c) is int for c in b):
        seen.setdefault("ring_mul", []).append(((self.n, a, b), r))
    return r
C.Ring.mul = mul
real_ppf = C.phi_power_float.__wrapped__
def ppf(d, shift=0):
    r = real_ppf(d, shift)
    seen.setdefault("phi_power_float", []).append(((d, shift), r))
    return r
C.phi_power_float = ppf
for folder in folders:
    for name in sorted(os.listdir(folder)):
        if name.startswith("shared_"):
            key, module, cls, data = pickle.load(open(f"{folder}/{name}", "rb"))
            bg.share(getattr(importlib.import_module(f"eternal_return.{module}"), cls).from_shared(data), key)
    for name in sorted(os.listdir(folder)):
        if not name.startswith("shared_") and name.endswith(".pickle"):
            function, args = bg.loads(pickle.load(open(f"{folder}/{name}", "rb"))["call"])
            function(*args)
def sample(rows, size_of, most=24):
    """The biggest, and a spread of the rest"""
    rows = sorted({repr(r): r for r in rows}.values(), key=size_of)
    step = max(len(rows) // (most - 6), 1)
    return rows[::step][:most - 6] + rows[-6:]
for (p, q, d, den), r in sample(seen.get("float_sqrt_int", []), lambda row: max(abs(row[0][0]), abs(row[0][1])).bit_length()):
    add("sqrt_quotient", p=I(p), q=I(q), d=d, den=I(den), out=bits(r), recorded=True)
for (n, a, b), r in sample(seen.get("ring_mul", []), lambda row: max(abs(c) for c in row[0][1] + row[0][2]).bit_length()):
    add("ring_mul", n=n, a=[I(c) for c in a], b=[I(c) for c in b], out=[I(c) for c in r], recorded=True)
for (d, shift), r in sample(seen.get("phi_power_float", []), lambda row: abs(row[0][0])):
    add("phi_power_float", d=d, shift=shift, out=bits(r), recorded=True)
print("recorded calls seen:", {k: len(v) for k, v in seen.items()},
      "biggest", {k: max((max(abs(x) for x in (row[0][:2] if k == "float_sqrt_int" else [0])).bit_length() for row in v), default=0) for k, v in seen.items()})
json.dump({"about": "The engine's numbers module (crates/engine/src/numbers.rs) against Eternal Return's Python "
                    "(cyclotomic.py and surface.py's exact points). Whole numbers in decimal, floats as their 64 "
                    "bits, fractions as [numerator, denominator]. 'recorded' cases are calls builds recorded in "
                    "flight made.", "cases": cases}, open(out, "w"), separators=(",", ":"))
print({k: len(v) for k, v in cases.items()}, os.path.getsize(out) // 1024, "KB")
