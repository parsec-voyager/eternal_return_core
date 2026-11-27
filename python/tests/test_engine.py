"""The engine's functions through the Python binding, against the golden vectors of vectors/engine/ (the same ones
crates/engine/tests/vectors.rs holds the Rust to, to the bit). Needs the compiled module: run after the wheel is
built and unpacked over python/ (see test_vectors.py), with nothing but the standard library:

    python -I python/tests/test_engine.py
"""

import array
import json
import pathlib
import struct
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "python"))

from eternal_return_core import _native  # noqa: E402


def floats(bits):
    """Numbers written as their 64 bits, as an array of doubles"""
    return array.array("d", struct.unpack(f"<{len(bits)}d", struct.pack(f"<{len(bits)}Q", *bits)))


def same(a, b):
    """The same numbers: the same bits, or equal (a zero of either sign)"""
    return len(a) == len(b) and all(x == y or struct.pack("<d", x) == struct.pack("<d", y) for x, y in zip(a, b))


def test_split_near():
    cases = json.loads((ROOT / "vectors/engine/split_near.json").read_text())["cases"]
    assert len(cases) >= 10
    for number, case in enumerate(cases):
        points, width, counts, rows = _native.split_near(
            floats(case["points"]), array.array("q", case["counts"]), case["width"], case["d"],
            tuple(floats(case["middle"])), floats([case["tile"]])[0], floats([case["ratio"]])[0])
        where = f"case {number} ({case['from']})"
        assert width == case["out_width"], f"{where}: width {width}"
        assert list(array.array("q", bytes(counts))) == case["out_counts"], f"{where}: counts"
        assert list(array.array("q", bytes(rows))) == case["out_rows"], f"{where}: rows"
        assert same(array.array("d", bytes(points)), floats(case["out_points"])), f"{where}: points"
    # What it's handed is checked, not trusted: a shape the arrays don't fill is refused
    for bad in (lambda: _native.split_near(array.array("d", [0.0] * 11), array.array("q", [4]), 4, 3, (0, 0, 0), 1.0, 4.0),
                lambda: _native.split_near(array.array("d", [0.0] * 12), array.array("q", [5]), 4, 3, (0, 0, 0), 1.0, 4.0),
                lambda: _native.split_near(array.array("d", [0.0] * 8), array.array("q", [4]), 4, 2, (0, 0, 0), 1.0, 4.0)):
        try:
            bad()
        except ValueError:
            continue
        raise AssertionError("a bad shape was taken")
    try:
        _native.split_near([0.0] * 12, array.array("q", [4]), 4, 3, (0, 0, 0), 1.0, 4.0)
    except TypeError:
        pass
    else:
        raise AssertionError("a list was taken for an array")


def close(got, wanted, share):
    """Points (three numbers each) the same to within share of each point's biggest coordinate"""
    if len(got) != len(wanted):
        return False
    for q in range(0, len(got), 3):
        size = max(abs(x) for x in list(got[q:q + 3]) + list(wanted[q:q + 3]))
        if any(not (g == w or g != g and w != w or abs(g - w) <= share * size) for g, w in zip(got[q:q + 3], wanted[q:q + 3])):
            return False
    return True


def test_patch():
    """The patch kernels through the binding, as crates/engine/tests/vectors.rs holds them: to a share of the result's
    size, numpy's matrix products rounding in another order"""
    cases = json.loads((ROOT / "vectors/engine/patch.json").read_text())["cases"]
    doubles = lambda raw: array.array("d", bytes(raw))
    for number, case in enumerate(cases["values"]):
        got = doubles(_native.patch_values(floats(case["c"]), case["n"], floats(case["u"]), floats(case["v"]), case["a"], case["b"]))
        assert close(got, floats(case["out"]), 1e-12), f"values case {number}"
    for number, case in enumerate(cases["taylor_steps"]):
        got = doubles(_native.patch_taylor_steps(floats(case["c"]), case["n"], floats(case["ur"]), floats(case["vr"]),
                                                 floats(case["du"]), floats(case["dv"]), case["per"], floats([case["small"]])[0]))
        assert close(got, floats(case["out"]), 1e-12), f"taylor_steps case {number}"
    for number, case in enumerate(cases["derivatives"]):
        d = floats(case["d"])
        got = doubles(_native.patch_derivatives(floats(case["e"]), case["n"], d[0], d[1]))
        assert close(got, floats(case["out"]), 1e-12), f"derivatives case {number}"
    for number, case in enumerate(cases["evaluate"]):
        d = floats(case["d"])
        got = _native.patch_evaluate(floats(case["e"]), case["n"], d[0], d[1], case["du"], case["dv"])
        assert close(list(got), floats(case["out"]), 1e-12), f"evaluate case {number}"
    for number, case in enumerate(cases["newton"]):
        d, wanted = floats(case["d"]), floats(case["out"])
        got = _native.patch_newton(floats(case["e"]), case["n"], tuple(floats(case["r"])), d[0], d[1])
        assert all(abs(g - w) <= 1e-9 for g, w in zip(got, wanted)), f"newton case {number}"
    for number, case in enumerate(cases["side_newton"]):
        one = lambda key: floats([case[key]])[0]
        got = _native.patch_side_newton(floats(case["e"]), case["n"], tuple(floats(case["r"])), tuple(floats(case["origin"])),
                                        tuple(floats(case["direction"])), one("low"), one("high"), one("t"))
        assert abs(got - one("out")) <= 1e-9, f"side_newton case {number}"
    # Shapes are checked
    try:
        _native.patch_values(array.array("d", [0.0] * 47), 4, array.array("d", [0.0]), array.array("d", [0.0]), 0, 0)
    except ValueError:
        pass
    else:
        raise AssertionError("a patch of 47 numbers was taken")


def test_level():
    """level_children through the binding, on the vectors' levels: whole numbers, the same and in the same order"""
    cases = json.loads((ROOT / "vectors/engine/level.json").read_text())["cases"]
    for number, case in enumerate(cases):
        parent, child = case["parent"], case["child"]
        got = _native.level_children(case["rule"], array.array("q", parent["face"]), array.array("b", parent["kind"]),
                                     array.array("b", parent["rot"]), bytes(parent["mirror"]), array.array("q", parent["coef"]))
        face, kind, rot, mirror, coef = (bytes(part) for part in got)
        assert list(array.array("q", face)) == child["face"], f"level case {number}: faces"
        assert list(array.array("b", kind)) == child["kind"] and list(array.array("b", rot)) == child["rot"], f"level case {number}"
        assert [bool(m) for m in mirror] == child["mirror"], f"level case {number}: mirrors"
        assert list(array.array("q", coef)) == child["coef"], f"level case {number}: places"
    try:
        _native.level_children("no such rule", array.array("q", [0]), array.array("b", [0]), array.array("b", [0]), bytes([0]),
                               array.array("q", [0, 0, 0, 0]))
    except ValueError:
        pass
    else:
        raise AssertionError("a rule that doesn't exist was taken")


def test_keep():
    """Surface and level_keep_near through the binding, on the vectors' calls: the same tiles kept, the same window,
    the same roots placed, to the bit"""
    from fractions import Fraction
    cases = json.loads((ROOT / "vectors/engine/keep.json").read_text())["cases"]
    pair = lambda q: (Fraction(int(q[0][0]), int(q[0][1])), Fraction(int(q[1][0]), int(q[1][1])))
    for number, case in enumerate(cases):
        surface, level, world = case["surface"], case["level"], case["world"]
        faces = surface["faces"]
        clipped = ()
        if surface["clip"]:
            clipped = ([[[int(c) for c in corner] for corner in face] for face in surface["polygon"]],
                       floats(surface["side_normals"]), floats(surface["side_lengths"]))
        handle = _native.Surface(case["rule"], floats(surface["positions"]), array.array("q", [len(f) for f in faces]),
                                 array.array("q", [v for f in faces for v in f]), floats(surface["ev_x"]), floats(surface["ev_y"]),
                                 floats(surface["sigma"]), floats(surface["sigma_hi"]), [pair(q) for q in surface["q_ev_x"]],
                                 [pair(q) for q in surface["q_ev_y"]], *clipped)
        assert len(handle) == len(faces)
        roots = [(f, [int(c) for c in tau], None if at is None else tuple(floats(at))) for f, tau, at in case["roots"]]
        centers = [(f, pair(x), pair(y), floats([extra])[0]) for f, x, y, extra in case["centers"]]
        rows, window, placed, none = _native.level_keep_near(
            handle, level["d"], floats([level["scale"]])[0], array.array("q", level["face"]), array.array("b", level["kind"]),
            array.array("b", level["rot"]), bytes(level["mirror"]), array.array("q", level["coef"]), floats(level["rel"]), roots,
            world["n"], floats([world["rho"]])[0], ([int(c) for c in world["anchor"][0]], int(world["anchor"][1])), centers,
            floats([case["window"]])[0], tuple(floats(case["center"])))
        wanted = case["out"]
        where = f"keep case {number} ({case['from']}, n {world['n']})"
        assert list(array.array("q", bytes(rows))) == wanted["rows"], f"{where}: the tiles kept"
        assert same([window], floats([wanted["window"]])), f"{where}: the window"
        assert none == wanted["none"], f"{where}: none its own"
        assert sorted(p[0] for p in placed) == [p[0] for p in wanted["placed"]], f"{where}: which roots were placed"
        at = {p[0]: p[1:] for p in placed}
        for f, numbers in wanted["placed"]:
            assert same(list(at[f]), floats(numbers)), f"{where}: root {f}'s place"
    try:
        _native.Surface("no such rule", floats([]), array.array("q", []), array.array("q", []), floats([]), floats([]), floats([]),
                        floats([]), [], [])
    except ValueError:
        pass
    else:
        raise AssertionError("a surface with a rule that doesn't exist was made")


if __name__ == "__main__":
    test_keep()
    print("engine: the tiles kept near the drone match their vectors")
    test_level()
    print("engine: a level's children match their vectors")
    test_split_near()
    print("engine: split_near matches its vectors")
    test_patch()
    print("engine: the patch kernels match their vectors")
