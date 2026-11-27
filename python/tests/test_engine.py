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


if __name__ == "__main__":
    test_split_near()
    print("engine: split_near matches its vectors")
