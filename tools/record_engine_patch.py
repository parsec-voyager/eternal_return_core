"""Golden vectors for the engine's patch module, from the add-on's Python (subdivision.py's own numpy versions:
poly_sum() of powers(), taylor_steps_here(), derivatives_here(), evaluate_here(), newton_here(), side_newton_here()),
on random patches of both orders (4: bicubic; 5: quartic). Floats are written as their 64 bits.

    <Blender's python> -I tools/record_engine_patch.py vectors/engine/patch.json

numpy runs these as matrix products, whose sums round in another order than a plain loop's: the engine is held to
them to a share of the result's size (1e-12; the nearest points to 1e-9), not to the bit.
"""
import importlib, json, os, random, struct, sys, types
import numpy as np
out = sys.argv[1]
package = types.ModuleType("eternal_return")
package.__path__ = [os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender/eternal_return"))]
sys.modules["eternal_return"] = package
SD = importlib.import_module("eternal_return.subdivision")
SD._native = None
rng = random.Random(20261127)
bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
B = lambda a: [bits(x) for x in np.asarray(a, dtype=float).ravel()]


def patch(n, size=1.0):
    """A patch like a face's: a point, two sides, and smaller and smaller higher terms"""
    C = np.array([[[rng.uniform(-1, 1) * size * 0.4 ** (a + b) for _ in range(3)] for b in range(n)] for a in range(n)])
    C[0, 0] = [rng.uniform(-50, 50) for _ in range(3)]
    C[1, 0] += [size, 0.1 * size, 0.0]
    C[0, 1] += [0.0, size, 0.2 * size]
    return C


cases = {"values": [], "taylor_steps": [], "derivatives": [], "evaluate": [], "newton": [], "side_newton": []}
for n in (4, 5):
    for own in (False, True):
        for a, b in ((0, 0), (1, 0), (0, 1), (1, 1), (2, 0), (0, 2)):
            points = 6
            u = np.array([rng.uniform(-0.2, 1.2) for _ in range(points)])
            v = np.array([rng.uniform(-0.2, 1.2) for _ in range(points)])
            C = np.array([patch(n) for _ in range(points)]) if own else patch(n)
            want = SD.poly_sum(SD.powers(u, a, n), SD.powers(v, b, n), C)
            cases["values"].append({"n": n, "c": B(C), "u": B(u), "v": B(v), "a": a, "b": b, "out": B(want)})
    for small in (1.0, 0.5, 1.0 / 3.0, 2.0 ** -20, 3.0 ** -30, 2.0 ** -600, 2.0 ** -1070, 0.0):
        m, per = 3, 4
        C = np.array([patch(n) for _ in range(m)])
        ur, vr = np.array([rng.random() for _ in range(m)]), np.array([rng.random() for _ in range(m)])
        du = np.array([[rng.uniform(-12, 12) for _ in range(per)] for _ in range(m)])
        dv = np.array([[rng.uniform(-12, 12) for _ in range(per)] for _ in range(m)])
        want = SD.taylor_steps_here(C, ur, vr, du, dv, small)
        cases["taylor_steps"].append({"n": n, "c": B(C), "ur": B(ur), "vr": B(vr), "du": B(du), "dv": B(dv), "per": per,
                                      "small": bits(small), "out": B(want)})
    for _ in range(12):
        E = patch(n)
        d = np.array([rng.uniform(-0.8, 0.8), rng.uniform(-0.8, 0.8)])
        cases["derivatives"].append({"n": n, "e": B(E), "d": B(d), "out": B(SD.derivatives_here(E, d))})
        du_, dv_ = rng.randrange(3), rng.randrange(3)
        cases["evaluate"].append({"n": n, "e": B(E), "d": B(d), "du": du_, "dv": dv_, "out": B(SD.evaluate_here(E, d, du_, dv_))})
        # The nearest point to a place on the patch, near it, and well off it
        for lift in (0.0, 0.02, 0.6):
            r = SD.evaluate_here(E, d) + np.array([rng.uniform(-1, 1) for _ in range(3)]) * lift
            cases["newton"].append({"n": n, "e": B(E), "r": B(r), "d": B(np.zeros(2)), "out": B(SD.newton_here(E, r, np.zeros(2)))})
            origin = np.array([rng.uniform(-0.5, 0.5), rng.uniform(-0.5, 0.5)])
            direction = np.array([rng.uniform(-1, 1), rng.uniform(-1, 1)])
            low, high = rng.choice([(-2.0, 2.0), (-0.1, 0.3), (-np.inf, np.inf)])
            t = SD.side_newton_here(E, r, origin, direction, low, high, 0.1)
            cases["side_newton"].append({"n": n, "e": B(E), "r": B(r), "origin": B(origin), "direction": B(direction),
                                         "low": bits(low), "high": bits(high), "t": bits(0.1), "out": bits(t)})
json.dump({"about": "The engine's patch module against Eternal Return's Python (subdivision.py's numpy versions) on "
                    "random patches of orders 4 and 5. Floats as their 64 bits. To a share of the result's size "
                    "(1e-12; the nearest points to 1e-9), not to the bit: numpy's matrix products round in another "
                    "order.", "cases": cases}, open(out, "w"), separators=(",", ":"))
print({k: len(v) for k, v in cases.items()}, os.path.getsize(out) // 1024, "KB")
