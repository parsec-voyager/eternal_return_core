"""Golden vectors for the engine's Mandelbrot reference search (mandelbrot.rs: Fixed::plus(), Search, References), worked
out by the add-on's own code: mandelbrot.py's exact_plus(), OrbitJob, Search, Reference and Floor.update_reference(),
taken from its source (the module itself needs Blender).

    <Blender's python> -I tools/record_engine_mandelbrot_search.py vectors/engine/mandelbrot_search.json

(Blender's Python for its numpy, which the search works in.) Floats as their 64 bits, whole numbers of any size in hex.
An orbit is held by its first values and a sum of all its values' bits (mod 2^64), as rules.json holds its tables.

- plus: exact_plus() on random fixed point numbers and float offsets, ties among them (Python's round() takes a half
  to the even neighbor)
- searches: a Search on a reference orbit (the add-on's OrbitJob at the same bits as the engine's), stepped
  SEARCH_STEPS at a time as a frame does until it finds its candidate: its candidates, what each step gave, the
  candidates' state after the first, and the iteration each escaped at
- dive: Floor.update_reference() a frame at a time along a scripted flight (still, drifting across the floor, a dive
  to a zoom of 1e30, a jump too far for the reference, a climb), the frame's point below (the start's c plus a float
  offset, exactly) and units a height its input: what each frame did (dive["states"], see STATES) and each
  reference it took

numpy multiplies complex arrays with fused multiply-adds (re = fma(ar, br, -ai bi), im = fma(ar, bi, ai br), on every
element: checked here before recording), which the engine's search does too, so these are held to the bit.
"""
import ast, json, math, os, struct, sys
sys.dont_write_bytecode = True
from decimal import Decimal
from fractions import Fraction
import numpy as np

out = sys.argv[1]
REPO = os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender"))
with open(os.path.join(REPO, "eternal_return", "mandelbrot.py")) as file:
    tree = ast.parse(file.read())
WANTED = {"to_float", "with_bits", "exact_difference", "exact_plus", "needed_bits", "OrbitJob", "Search", "Reference",
          "Floor", "CENTER_MARGIN", "ORBIT_MARGIN", "ORBIT_MIN_MARGIN", "ORBIT_STEPS", "ORBIT_WIDTH", "SEARCH_CANDIDATES",
          "SEARCH_RADIUS", "SEARCH_STEPS", "SEARCH_MOVE", "SEARCH_ZOOM", "REFERENCE_REACH", "REFERENCE_LIMIT",
          "MAX_ITERATIONS", "SET_WIDTH", "DEFAULTS"}
names = lambda node: {node.name} if hasattr(node, "name") else {t.id for t in getattr(node, "targets", []) if isinstance(t, ast.Name)}
addon = {"math": math, "np": np, "Fraction": Fraction}
exec(compile(ast.Module([node for node in tree.body if names(node) & WANTED], []), "mandelbrot.py", "exec"), addon)
A = type("Addon", (), addon)

bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
pair = lambda z: [bits(z.real), bits(z.imag)]
nearest = lambda x: math.floor(x + Fraction(1, 2))
fixed = lambda text, b: nearest(Fraction(Decimal(text)) * 2 ** b)
exact = lambda c: [hex(c[0]), hex(c[1]), c[2]]


def checksum(values):
    """A sum of every value's bits, mod 2^64, as a decimal string"""
    return str(sum(bits(z.real) + bits(z.imag) for z in values) % 2 ** 64)


def held(job):
    """An orbit, as the vectors hold it"""
    return {"c": exact(job.c), "limit": job.limit, "escaped": job.escaped, "length": len(job.values),
            "first": [pair(z) for z in job.values[:40]], "checksum": checksum(job.values)}


# numpy's complex products are fused multiply-adds, element by element (what the engine's search assumes)
rng = np.random.default_rng(7)
a = rng.uniform(-2, 2, 4000) + 1j * rng.uniform(-2, 2, 4000)
b = rng.uniform(-2, 2, 4000) + 1j * rng.uniform(-2, 2, 4000)
product = a * b
assert all(p.real == math.fma(x.real, y.real, -(x.imag * y.imag)) and p.imag == math.fma(x.real, y.imag, x.imag * y.real)
           for p, x, y in zip(product, a, b)), "numpy's complex products aren't fused multiply-adds here"

# ----- exact_plus -----
plus = []
for i in range(60):
    b_ = int(rng.integers(8, 400))
    re, im = (int(rng.integers(-2 ** 62, 2 ** 62)) << int(rng.integers(0, b_)) for _ in range(2))
    if i < 20:
        # Halves of the last bit: the ties
        offset = complex((int(rng.integers(-40, 40)) + 0.5) * 2.0 ** -b_, (int(rng.integers(-40, 40)) - 0.5) * 2.0 ** -b_)
    elif i < 40:
        offset = complex(rng.normal() * 2.0 ** int(rng.integers(-b_ - 20, 10)), rng.normal() * 2.0 ** int(rng.integers(-b_ - 20, 10)))
    else:
        offset = complex(rng.normal() * 2.0 ** -b_ * 3.0, -rng.normal() * 1e-300)
    result = A.exact_plus((re, im, b_), offset)
    plus.append([hex(re), hex(im), b_, pair(offset), hex(result[0]), hex(result[1])])
plus.append([hex(5), hex(-5), 3, pair(complex(0.0, -0.0)), hex(5), hex(-5)])

# ----- searches -----
searches = []
for c, scale, limit, center, iterations in [
        # Shallow: a reference that escapes soon, candidates outliving it rebase at its end
        (("-0.75", "0.1"), 1e-3, 600, (0.002, -0.001), 600),
        # A reference inside the set: some candidates never escape, the search ends at its iterations
        (("-0.1225", "0.7449"), 5e-3, 500, (0.004, 0.002), 500),
        # All of them escape early
        (("0.5", "0.5"), 1e-3, 300, (0.0, 0.0), 300),
        # Deep in the seahorse valley, at 1e-20 and at 1e-30
        (("-0.743643887037158704752191506114774", "0.131825904205311970493132056385139"), 1e-20, 5200, (3e-20, -2e-20), 5200),
        (("-0.743643887037158704752191506114774", "0.131825904205311970493132056385139"), 1e-30, 7700, (-2e-30, 1e-30), 7700)]:
    precision = A.needed_bits(scale) + A.ORBIT_MARGIN
    job = A.OrbitJob((fixed(c[0], precision), fixed(c[1], precision), precision), precision, limit)
    job.step(10 ** 6)
    reference = A.Reference(job, scale)
    search = A.Search(reference.orbit, complex(*center), A.SEARCH_RADIUS * scale, iterations)
    offsets = [pair(z) for z in search.offsets]
    steps, state = [], None
    while True:
        found = search.step(A.SEARCH_STEPS)
        if state is None:
            state = {"d": [pair(z) for z in search.d], "m": [int(m) for m in search.m], "alive": [bool(x) for x in search.alive]}
        steps.append(None if found is None else pair(found))
        if found is not None:
            break
    searches.append({"orbit": held(job), "center": pair(complex(*center)), "radius": bits(A.SEARCH_RADIUS * scale),
                     "iterations": iterations, "offsets": offsets, "steps": steps, "state": state,
                     "count": [int(n) for n in search.count]})

# ----- a flight's frames -----
# What a frame did (dive["states"]), the first that applies: R the reference replaced at once (Floor.replace_now()),
# H a finished orbit taken as the reference, D one finished and dropped (it lived no longer), F the search found its
# candidate (its orbit started), S the search under way, J the next orbit being iterated, . nothing (the drone hasn't
# moved or zoomed enough since the last search)
STATES = "RHDFSJ."


class Recording(addon["Floor"]):
    def replace_now(self, below, units_per_height):
        self.replaced = True
        super().replace_now(below, units_per_height)


floor = object.__new__(Recording)
floor.reference = floor.job = floor.search = floor.searched = None
floor.job_needed = False
floor.max_iterations = A.DEFAULTS["iterations"]
start = ("-0.743643887037158704752191506114774", "0.131825904205311970493132056385139")
START_BITS = 512
c0 = (fixed(start[0], START_BITS), fixed(start[1], START_BITS), START_BITS)


def flight(f):
    """The scripted flight at frame f: the units a height, and the drone's place from the start's c, in heights"""
    if f < 120:
        return 0.05, (2.0, 1.0)
    if f < 360:
        return 0.05, (2.0 + 0.05 * (f - 120), 1.0)
    if f < 1860:
        units = 0.05 * 10.0 ** (-(f - 360) / 50.0)
        if 1000 <= f < 1010:
            return units, (250.0, 0.0)
        return units, (3.0 * math.cos(f / 37.0), 3.0 * math.sin(f / 53.0))
    if f < 1960:
        return 0.05 * 10.0 ** -30 * 10.0 ** ((f - 1860) / 50.0), (3.0 * math.cos(1860 / 37.0), 3.0 * math.sin(1860 / 53.0))
    return 0.05 * 10.0 ** -28, (3.0 * math.cos(1860 / 37.0), 3.0 * math.sin(1860 / 53.0))


frames, states, references = [], [], []
for f in range(2000):
    units, (x, y) = flight(f)
    offset = complex(units * x, units * y)
    below = A.exact_plus(c0, offset)
    zoom = math.log10(A.SET_WIDTH / 2.0) - math.log10(units)
    floor.max_iterations = int(min(A.MAX_ITERATIONS, A.DEFAULTS["iterations"] + A.DEFAULTS["iterations_per_decade"] * max(zoom, 0.0)))
    frames.append([bits(offset.real), bits(offset.imag), bits(units), floor.max_iterations])
    reference, job, search = floor.reference, floor.job, floor.search
    floor.replaced = False
    floor.update_reference(below, units)
    if floor.replaced:
        state = "R"
    elif floor.reference is not reference:
        state = "H"
    elif job is not None and floor.job is None:
        state = "D"
    elif floor.job is not None and floor.job is not job:
        state = "F"
    elif floor.search is not None:
        state = "S"
    elif floor.job is not None:
        state = "J"
    else:
        state = "."
    states.append(state)
    if state in "RH":
        r = floor.reference
        references.append({"frame": f, "c": exact(r.c), "length": r.length, "escaped": r.escaped, "checksum": checksum(r.orbit)})
    elif state == "F":
        references.append({"frame": f, "job": exact(floor.job.c), "limit": floor.job.limit})

dive = {"start": exact(c0), "frames": frames, "states": "".join(states), "references": references}
with open(out, "w") as file:
    json.dump({"plus": plus, "searches": searches, "dive": dive}, file)
print(out, {"searches": [(s["orbit"]["length"], s["orbit"]["escaped"], len(s["steps"]), max(s["count"])) for s in searches],
            "states": {s: dive["states"].count(s) for s in STATES}})
