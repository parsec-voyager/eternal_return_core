"""Golden vectors for the engine's mandelbrot module (a Mandelbrot floor's exact numbers), worked out apart from it:
decimals and the mapping's points with Python's fractions, C's frexp, reference orbits with the add-on's OrbitJob at
600 bits (far more than the engine is asked for, so the values hold however its fixed point rounds), and the
skip-ahead tables with the add-on's bla_tables() (mandelbrot.py, its functions taken from its source: the module
itself needs Blender).

    <Blender's python> -I tools/record_engine_mandelbrot.py vectors/engine/mandelbrot.json

(Blender's Python for its numpy, which bla_tables() works in.) Floats as their 64 bits, whole numbers of any size in hex.
"""
import ast, json, math, os, struct, sys
from decimal import Decimal
from fractions import Fraction
import numpy as np

out = sys.argv[1]
REPO = os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender"))
with open(os.path.join(REPO, "eternal_return", "mandelbrot.py")) as file:
    tree = ast.parse(file.read())
WANTED = {"to_float", "with_bits", "bla_tables", "OrbitJob", "BLA_EPSILON", "BLA_WIDTH"}
names = lambda node: {node.name} if hasattr(node, "name") else {t.id for t in getattr(node, "targets", []) if isinstance(t, ast.Name)}
addon = {"math": math, "np": np, "Fraction": Fraction}
exec(compile(ast.Module([node for node in tree.body if names(node) & WANTED], []), "mandelbrot.py", "exec"), addon)

bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
nearest = lambda x: math.floor(x + Fraction(1, 2))
fixed = lambda text, b: nearest(Fraction(Decimal(text)) * 2 ** b)

decimals = [[text, b, hex(fixed(text, b))] for text, b in [
    ("-0.7436438870371587", 120), ("0.25", 8), ("-0.5", 90), ("2.5e-3", 200), ("-1.25E2", 64), ("+3", 0),
    ("0.1", 300), ("-0.000000000000000000000000000000000000000123456789", 400), ("1e3", 10), ("7.", 5)]]

frexps = [[bits(x), bits(math.frexp(x)[0]), math.frexp(x)[1]] for x in [
    0.001, 1.0, 0.5, 2.0, -3.75, 1e-300, 1e300, 0.512 / 1024.0, 8.0 - 2.0 ** -49, 4.0 + 2.0 ** -50, -2.0 ** -1060]]

mappings = []
for center, b, anchor, units, p in [
        (("-0.5", "0"), 90, (0.0, 0.0), 0.001, (123.456, -78.9)),
        (("-0.7436438870371587", "0.13182590420533"), 400, (0.125, -3.5), 1.7e-97, (-2.2, 0.3333333333333333)),
        (("0", "1"), 80, (1e6, -1e6), 3.0, (1e6 + 0.5, -1e6 - 1e-9))]:
    mantissa, exponent = math.frexp(units)
    c = [fixed(center[0], b), fixed(center[1], b)]
    scale = Fraction(mantissa) * Fraction(2) ** (exponent + b)
    at = [c[i] + nearest(scale * Fraction(p[i] - anchor[i])) for i in (0, 1)]
    mappings.append({"center": [hex(x) for x in c], "bits": b, "anchor": [bits(x) for x in anchor],
                     "mantissa": bits(mantissa), "exponent": exponent, "p": [bits(x) for x in p],
                     "c": [hex(x) for x in at]})

orbits = []
for c, precision, limit in [(("0.26", "0"), 100, 200), (("-0.75", "0.05"), 120, 300), (("-1.75", "0"), 150, 120),
                            (("0.3", "0.6"), 80, 50), (("-0.12", "0.74"), 160, 400)]:
    job = addon["OrbitJob"]((fixed(c[0], 700), fixed(c[1], 700), 700), 600, limit)
    job.step(10 ** 6)
    # (a chaotic orbit forgets its start: its later values are only compared while 600 bits and the engine's agree,
    # so a case's values stop where a rounding of 2^-precision could have grown past 1e-14)
    growth, kept = 2.0 ** -precision, []
    for index, z in enumerate(job.values):
        growth = max(growth * max(2.0 * abs(z), 1.0) + 2.0 ** -precision, 2.0 ** -precision) if index else growth
        if growth < 1e-14:
            kept.append([index, bits(z.real), bits(z.imag)])
    orbits.append({"c": list(c), "precision": precision, "limit": limit, "escaped": job.escaped,
                   "length": len(job.values), "values": kept})

tables = []
for c, limit, c_max in [(("-0.12", "0.74"), 300, 1e-9), (("-1.0", "0.2"), 1500, 3e-40), (("0", "1"), 70, 1e-200)]:
    job = addon["OrbitJob"]((fixed(c[0], 200), fixed(c[1], 200), 200), 200, limit)
    job.step(10 ** 6)
    made = addon["bla_tables"](job.values, c_max)
    filled = [i for i in range(len(made["log_r"])) if made["log_r"][i] > -1.0e29 or made["ab"][i].any()]
    step = max(1, len(filled) // 400)
    tables.append({"c": list(c), "limit": limit, "c_max": bits(c_max), "count": made["count"], "span": made["span"],
                   "levels": made["levels"], "rows": made["rows"], "max_log_r": bits(made["max_log_r"]),
                   "filled": len(filled),
                   "entries": [[i] + [bits(x) for x in made["ab"][i]] + [bits(made["log_r"][i])] for i in filled[::step]]})

with open(out, "w") as file:
    json.dump({"decimals": decimals, "frexps": frexps, "mappings": mappings, "orbits": orbits, "tables": tables}, file)
print(out, {"orbits": [(o["length"], o["escaped"], len(o["values"])) for o in orbits],
            "tables": [(t["levels"], t["filled"], len(t["entries"])) for t in tables]})
