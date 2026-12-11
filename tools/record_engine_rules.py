"""The substitution rules as data, and golden vectors for the engine's rule module, from the add-on's Python
(substitution.Rule over penrose.py and darb_imam.py).

    <Blender's python> -I tools/record_engine_rules.py

writes crates/engine/rules/<name>.json (a rule: what the engine is built with) and vectors/engine/rules.json (what a
Rule makes of it, and calls of its functions). Whole numbers in decimal or as small ints, floats as their 64 bits,
fractions as [numerator, denominator].

A rule is data: each kind's corners (ring points), and for each kind, slot, turn and mirror of a parent, its child
there (kind, turn, mirror, place). What the Python works out with the platform's sin and cos (a turn's matrix, Darb's
corners turned) goes into the data as it came out, so the engine gives the same numbers everywhere.
"""
import importlib, json, math, os, random, struct, sys, types
from fractions import Fraction
import numpy as np
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
package = types.ModuleType("eternal_return")
package.__path__ = [os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender/eternal_return"))]
sys.modules["eternal_return"] = package
SUB = importlib.import_module("eternal_return.substitution")
rng = random.Random(20261127)
bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
B = lambda a: [bits(x) for x in np.asarray(a, dtype=float).ravel()]
E = lambda z: [str(int(c)) for c in z]
F = lambda f: [str(Fraction(f).numerator), str(Fraction(f).denominator)]


def scaled(z):
    """A ring element with halves in it as whole numbers over a power of 2: (coefficients, the power)"""
    common = math.lcm(*(Fraction(c).denominator for c in z))
    assert common & (common - 1) == 0
    return {"c": [str(int(Fraction(c) * common)) for c in z], "shift": common.bit_length() - 1}


def tile_json(tile):
    return {"kind": int(tile[0]), "rot": int(tile[1]), "mirror": bool(tile[2]), "tau": E(tile[3])}


vectors = {}
for name in SUB.RULES:
    rule = SUB.RULES[name]
    m, R, N = rule.module, rule.ring, rule.n
    mirrors = [False, True] if True in m.MIRRORS else [False]
    data = {
        "name": name, "n": N, "kinds": len(rule.kinds), "mirrors": len(mirrors) == 2,
        "loop": bits(m.LOOP), "log_loop": bits(rule.log_loop), "lambda": E(m.LAMBDA), "lambda_inv": scaled(m.LAMBDA_INV),
        "two_power": rule.two_power, "phi_power": rule.phi_power,
        "extra": m.EXTRA, "pad": bits(m.PAD), "reach": bits(m.REACH), "child_reach": bits(m.CHILD_REACH),
        "straddle": bool(m.STRADDLE), "classes": m.CLASSES,
        "prototile": [[E(v) for v in m.PROTOTILE[kind]] for kind in rule.kinds],
        # Each kind's children: the child's kind a slot, and for each slot, the parent's turn and mirror: the child's
        # turn, mirror and place
        "children": [{"kind": [int(c[0]) for c in m.RULE[kind]],
                      "poses": [[[[int(rule.poses[kind][r][mi][s][1]), bool(rule.poses[kind][r][mi][s][2]),
                                   [int(c) for c in rule.poses[kind][r][mi][s][3]]] for mi in range(len(mirrors))]
                                 for r in range(N)] for s in range(len(m.RULE[kind]))]} for kind in rule.kinds],
        "color_class": [[[int(rule.color_class[kind][r][mi]) for mi in (0, 1)] for r in range(N)] for kind in rule.kinds],
        # A turn (and mirror) as a matrix, and how a tile's corners are found as floats: exactly (its corners' ring
        # points), or its place and the kind's float corners turned (turn, corners)
        "orient": B(rule.orient),
        "exact_corners": not hasattr(m, "TURN"),
        "turn": B(getattr(m, "TURN", [])),
        "corners": [B(m.CORNERS[kind]) if hasattr(m, "CORNERS") else [] for kind in rule.kinds],
    }
    with open(os.path.join(ROOT, "crates/engine/rules", f"{name}.json"), "w") as f:
        json.dump(data, f, separators=(",", ":"))
    # What a Rule makes of it
    made = {"basis_x": B(rule.basis_x), "basis_y": B(rule.basis_y), "lambda_matrix": [int(x) for x in rule.lambda_matrix.ravel()],
            "log_loop": bits(rule.log_loop), "most_children": rule.most_children,
            "middles": B(rule.middles), "radii": B(rule.radii),
            "padded_corners": [B(rule.corners[kind]) for kind in rule.kinds],
            # (The children's float tables are thousands of numbers a kind: their first 48, and all of them summed
            # as bits, which any one bit off changes. -0.0 counts as 0.0)
            "offset": [B(rule.child[kind].offset)[:48] for kind in rule.kinds],
            "offset_sum": [sum(B(rule.child[kind].offset + 0.0)) % 2 ** 64 for kind in rule.kinds],
            "box": [B(rule.child[kind].box)[:48] for kind in rule.kinds],
            "box_sum": [sum(B(rule.child[kind].box + 0.0)) % 2 ** 64 for kind in rule.kinds],
            "size": [], "shrink_float": [], "log_shrink": [], "q_grow": [], "power": [], "corners_float": [],
            "meets_square": [], "children_near": [], "cut": []}
    for k in (0, 1, -1, 5, -5, 40, -40, 300, -300, 2000, -2000):
        made["size"].append({"k": k, "out": bits(rule.size(k))})
    for d in (0, 1, 2, 7, 30, 200, 1500):
        for shift in (0, 5, -5, 300, 1500, 4000, -300):
            made["shrink_float"].append({"d": d, "shift": shift, "out": bits(rule.shrink_float(d, shift))})
            made["log_shrink"].append({"d": d, "shift": shift, "out": bits(rule.log_shrink(d, shift))})
    for d in (0, 1, -1, 2, -2, 9, -9, 60, -60):
        q = rule.q_grow(d)
        made["q_grow"].append({"d": d, "out": [F(q[0]), F(q[1])]})
    for k in (0, 1, -1, 2, -2, 3, -3, 10, -10, 77, -77, 400, -400):
        made["power"].append({"k": k, "out": scaled(rule.power(k))})

    def random_tile(depth):
        """A tile some levels down a random line of children from a start tile (its place then has ~depth digits)"""
        tile = m.start_tile()
        for _ in range(depth):
            tile = rng.choice(m.children(tile))
        return tile
    for depth in (0, 1, 3, 12, 60, 400, 1500):
        for _ in range(3 if depth < 60 else 2):
            tile = random_tile(depth)
            made["corners_float"].append({"tile": tile_json(tile), "out": B(m.corners_float(tile))})
            # Squares about a point by the tile, of sizes that take few, some and all of its children (all of them
            # only where the places are short: a deep decagon's 211 children are 300 KB of digits)
            cx, cy = m.corners_float(tile)[0]
            for h in ((0.3, 2.0, 30.0) if depth <= 12 else (0.3, 1.0) if depth <= 60 else (0.3,)):
                center = (cx + rng.uniform(-1, 1) * h, cy + rng.uniform(-1, 1) * h)
                made["meets_square"].append({"tile": tile_json(tile), "h": bits(h), "center": B(center),
                                             "out": bool(SUB.meets_square(rule, tile, h, center))})
                # (children are in the children's units: the tile's place times the loop)
                gx, gy = R.xy_float(R.mul(tile[3], rule.lambda_))
                child_center = (gx + rng.uniform(-1, 1) * h, gy + rng.uniform(-1, 1) * h)
                near = SUB.children_near(rule, tile, h, child_center)
                made["children_near"].append({"tile": tile_json(tile), "h": bits(h), "center": B(child_center),
                                              "out": [[int(s), tile_json(c)] for s, c in near]})
                found = SUB.cut(rule, [tile], h, child_center)
                made["cut"].append({"tiles": [tile_json(tile)], "h": bits(h), "center": B(child_center),
                                    "out": [tile_json(c) for c in found]})
    vectors[name] = made
    print(name, "rule:", os.path.getsize(os.path.join(ROOT, "crates/engine/rules", f"{name}.json")) // 1024, "KB;",
          {k: len(v) for k, v in made.items() if isinstance(v, list) and k in ("power", "corners_float", "children_near", "cut")})
with open(os.path.join(ROOT, "vectors/engine/rules.json"), "w") as f:
    json.dump({"about": "The engine's rule module (crates/engine/src/rule.rs, built from crates/engine/rules/*.json) "
                        "against Eternal Return's Python (substitution.Rule over penrose.py and darb_imam.py): the "
                        "tables a Rule makes of its data, and calls of its functions. Floats as their 64 bits, whole "
                        "numbers in decimal, fractions as [numerator, denominator]. To the bit.", "rules": vectors},
              f, separators=(",", ":"))
print("vectors:", os.path.getsize(os.path.join(ROOT, "vectors/engine/rules.json")) // 1024, "KB")
