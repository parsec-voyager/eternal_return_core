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
import threading

ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "python"))

from eternal_return_core import _native  # noqa: E402


def floats(bits):
    """Numbers written as their 64 bits, as an array of doubles"""
    return array.array("d", struct.unpack(f"<{len(bits)}d", struct.pack(f"<{len(bits)}Q", *bits)))


def same(a, b):
    """The same numbers: the same bits, or equal (a zero of either sign)"""
    return len(a) == len(b) and all(x == y or struct.pack("<d", x) == struct.pack("<d", y) for x, y in zip(a, b))


def test_clip_half_planes():
    cases = json.loads((ROOT / "vectors/engine/clip.json").read_text())["cases"]
    assert len(cases) >= 40
    for number, case in enumerate(cases):
        points, width, counts = _native.clip_half_planes(
            floats(case["points"]), array.array("q", case["counts"]), case["width"], case["d"],
            floats(case["normals"]), floats(case["offsets"]))
        assert width == case["out_width"], f"case {number}: width {width}"
        assert list(array.array("q", bytes(counts))) == case["out_counts"], f"case {number}: counts"
        assert same(array.array("d", bytes(points)), floats(case["out_points"])), f"case {number}: points"
    for bad in (lambda: _native.clip_half_planes(array.array("d", [0.0] * 7), array.array("q", [4]), 4, 2, array.array("d", [1.0, 0.0]), array.array("d", [0.0])),
                lambda: _native.clip_half_planes(array.array("d", [0.0] * 8), array.array("q", [4]), 4, 2, array.array("d", [1.0]), array.array("d", [0.0]))):
        try:
            bad()
        except ValueError:
            continue
        raise AssertionError("a bad shape was taken")


def test_level_bars():
    """level_bars through the binding, on the vectors' calls: the same polygons as sets (each of the Python's
    is one of the core's, its corners within a billionth of their size), whether a bar was cut, the lift"""
    from fractions import Fraction
    cases = json.loads((ROOT / "vectors/engine/bars.json").read_text())["cases"]
    assert len(cases) >= 10
    pair = lambda q: (Fraction(int(q[0][0]), int(q[0][1])), Fraction(int(q[1][0]), int(q[1][1])))
    number_of = lambda b: floats([b])[0]
    whole = lambda values: array.array("q", values)

    def motif(bars):
        return [(b["kind"], b["mirror"], floats(b["polygons"]), whole(b["counts"]), array.array("b", b["codes"]),
                 b["width"], number_of(b["span"]), whole(b["probe"])) for b in bars]

    def polygons(corners, sizes, codes):
        found, at = [], 0
        for size, code in zip(sizes, codes):
            found.append((size, code, list(corners[at:at + 3 * size])))
            at += 3 * size
        return found

    for number, case in enumerate(cases):
        surface, tiles, view = case["surface"], case["tiles"], case["view"]
        faces = surface["faces"]
        clipped = ()
        if surface["clip"]:
            clipped = ([[[int(c) for c in corner] for corner in face] for face in surface["polygon"]],
                       floats(surface["side_normals"]), floats(surface["side_lengths"]))
        handle = _native.Surface(case["rule"], floats(surface["positions"]), whole([len(f) for f in faces]),
                                 whole([v for f in faces for v in f]), floats(surface["ev_x"]), floats(surface["ev_y"]),
                                 floats(surface["sigma"]), floats(surface["sigma_hi"]), [pair(q) for q in surface["q_ev_x"]],
                                 [pair(q) for q in surface["q_ev_y"]], *clipped)
        sides = None if tiles["sides"] is None else (floats(tiles["sides"][0]), floats(tiles["sides"][1]))
        corners, sizes, codes, lift, split, cover, left = _native.level_bars(
            handle, whole(tiles["face"]), whole(tiles["kind"]), whole(tiles["rot"]), bytes(tiles["mirror"]),
            floats(tiles["rel"]), floats(tiles["place"]), floats(tiles["ur"]), floats(tiles["vr"]), floats(tiles["ev_x"]),
            floats(tiles["ev_y"]), floats(tiles["sigma"]), floats(tiles["sigma_hi"]), floats(tiles["twist"]), sides,
            case["tables"]["kinds"], floats(case["tables"]["orient"]), floats(case["tables"]["middles"]),
            floats(case["tables"]["radii"]), number_of(case["level"]["scale"]), number_of(case["level"]["small"]),
            number_of(case["level"]["unit"]), motif(case["outlined"]),
            None if case["cores"] is None else motif(case["cores"]), tuple(floats(view["center"])),
            number_of(view["window"]), None if view["camera"] is None else tuple(floats(view["camera"])),
            number_of(view["outline_within"]), number_of(view["height"]), tuple(floats(case["measures"])),
            view["boxed"], None if view["cover_reach"] is None else number_of(view["cover_reach"]))
        where, out = f"case {number} ({case['from']})", case["out"]
        assert not len(left) and cover == out["cover"], f"{where}: tiles left, or cover {cover}"
        assert split == out["split"], f"{where}: whether a bar was cut"
        wanted_lift = number_of(out["lift"])
        assert lift == wanted_lift or abs(lift - wanted_lift) <= 1e-9 * abs(wanted_lift), f"{where}: lift {lift}"
        got = polygons(array.array("d", bytes(corners)), array.array("q", bytes(sizes)), array.array("b", bytes(codes)))
        wanted = polygons(floats(out["corners"]), out["sizes"], out["codes"])
        assert len(got) == len(wanted), f"{where}: {len(got)} polygons against {len(wanted)}"
        taken = [False] * len(got)
        for size, code, own in wanted:
            scale = max([1.0] + [abs(x) for x in own])
            for i, (other_size, other_code, other) in enumerate(got):
                if (not taken[i] and other_size == size and other_code == code
                        and all(abs(a - b) <= 1e-9 * scale for a, b in zip(other, own))):
                    taken[i] = True
                    break
            else:
                raise AssertionError(f"{where}: a polygon of {size} corners, code {code}, isn't among those drawn")
    # A chart that's neither kind is refused
    try:
        _native.level_bars(None, *[None] * 28)
    except (TypeError, ValueError):
        pass
    else:
        raise AssertionError("a chart that isn't one was taken")


def test_giant_pieces():
    """giant_pieces through the binding, on the vectors' calls: the same faces as sets (each of the Python's is one
    of the core's, from the same piece of the shape, its corners within a billionth of the window); and split_shells
    of what it cut loses none of any face"""
    from fractions import Fraction
    cases = json.loads((ROOT / "vectors/engine/pieces.json").read_text())["cases"]
    assert len(cases) >= 10
    whole = lambda values: array.array("q", values)
    number_of = lambda b: floats([b])[0]
    fraction = lambda f: Fraction(int(f[0]), int(f[1]))
    split = 0
    for number, case in enumerate(cases):
        sh = case["shape"]
        shape = _native.PiecesShape([(kind, index, floats(corners)) for kind, index, corners in sh["faces"]],
                                    [(kind, a, b, floats(polygon), number_of(low), number_of(high))
                                     for kind, a, b, polygon, low, high in sh["prisms"]],
                                    number_of(sh["meet"]), number_of(sh["top"]))
        p, c = case["pieces"], case["camera"]
        if "exact" in c:
            camera = dict(exact=[tuple(fraction(x) for x in r) for r in c["exact"]], unit=fraction(c["unit"]),
                          rho=number_of(c["rho"]), n=int(c["n"]))
        else:
            camera = dict(relative=floats(c["relative"]), scale=number_of(c["scale"]))
        window = number_of(case["window"])
        corners, sizes, index, rows = _native.giant_pieces(
            shape, whole(p["kind"]), whole(p["counts"]), floats(p["points"]), floats(p["normals"]),
            floats(p["stretch"]), floats(p["scales"]), window, **camera)
        corners, sizes, index = array.array("d", bytes(corners)), array.array("q", bytes(sizes)), array.array("q", bytes(index))
        assert len(array.array("q", bytes(rows))) == len(sizes), f"case {number}: rows"

        def faces(corners, sizes, index):
            out, at = [], 0
            for size, of in zip(sizes, index):
                out.append((size, of, corners[at:at + 3 * size]))
                at += 3 * size
            return out

        out = case["out"]
        wanted = faces(floats(out["corners"]), out["sizes"], out["index"])
        got = faces(corners, sizes, index)
        assert len(got) == len(wanted), f"case {number}: {len(got)} faces against {len(wanted)}"
        taken = [False] * len(got)
        for size, of, own in wanted:
            i = next((i for i, (s, o, c) in enumerate(got) if not taken[i] and s == size and o == of
                      and all(abs(a - b) <= 1e-9 * window for a, b in zip(c, own))), None)
            assert i is not None, f"case {number}: a face of {size} corners, of piece {of}, isn't among those cut"
            taken[i] = True
        # Split at cubes from a hundredth of the window up: every face's parts, its area
        parts, part_sizes, part_of = _native.split_shells(corners, sizes, window / 100.0, window)
        parts, part_sizes, part_of = (array.array("d", bytes(parts)), array.array("q", bytes(part_sizes)),
                                      array.array("q", bytes(part_of)))
        split += len(part_sizes) > len(sizes)

        def area(c):
            points = [c[3 * k:3 * k + 3] for k in range(len(c) // 3)]
            total = [0.0, 0.0, 0.0]
            for k in range(1, len(points) - 1):
                u = [points[k][j] - points[0][j] for j in range(3)]
                v = [points[k + 1][j] - points[0][j] for j in range(3)]
                total = [total[0] + u[1] * v[2] - u[2] * v[1], total[1] + u[2] * v[0] - u[0] * v[2],
                         total[2] + u[0] * v[1] - u[1] * v[0]]
            return 0.5 * sum(x * x for x in total) ** 0.5

        areas = [0.0] * len(sizes)
        for size, of, own in faces(parts, part_sizes, part_of):
            areas[of] += area(own)
        for face, (size, of, own) in enumerate(got):
            assert abs(areas[face] - area(own)) <= 1e-9 * max(area(own), window * window * 1e-12), \
                f"case {number}: face {face} split into parts of another area"
    assert split >= 1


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
    # The same cases flat (split_near_flat: each polygon's own corners in a row, no padding either way)
    unpad = lambda points, counts, width, d: [x for i, c in enumerate(counts) for x in points[i * width * d:(i * width + c) * d]]
    for number, case in enumerate(cases):
        if case["d"] < 3:
            continue
        corners = floats(unpad(case["points"], case["counts"], case["width"], case["d"]))
        pieces, sizes, rows = _native.split_near_flat(corners, array.array("q", case["counts"]), case["d"],
                                                      tuple(floats(case["middle"])), floats([case["tile"]])[0],
                                                      floats([case["ratio"]])[0])
        where = f"flat case {number} ({case['from']})"
        assert list(array.array("q", bytes(sizes))) == case["out_counts"], f"{where}: sizes"
        assert list(array.array("q", bytes(rows))) == case["out_rows"], f"{where}: rows"
        wanted = unpad(case["out_points"], case["out_counts"], case["out_width"], case["d"])
        assert same(array.array("d", bytes(pieces)), floats(wanted)), f"{where}: corners"
    try:
        _native.split_near_flat(array.array("d", [0.0] * 11), array.array("q", [4]), 3, (0, 0, 0), 1.0, 4.0)
    except ValueError:
        pass
    else:
        raise AssertionError("a bad shape was taken")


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
        # The level's exact steps on their own
        exact, taus = case["exact"], {f: tau for f, tau, _at in roots}
        anchor = ([int(c) for c in world["anchor"][0]], int(world["anchor"][1]))
        got = array.array("d", bytes(_native.level_place_roots(
            handle, level["d"], [(f, taus[f]) for f, _at in exact["places"]], world["n"], floats([world["rho"]])[0], anchor)))
        assert same(list(got), [x for _f, at in exact["places"] for x in floats(at)]), f"{where}: the roots placed anew"
        if surface["clip"]:
            got = array.array("d", bytes(_native.level_side_offsets(handle, level["d"], [(f, taus[f]) for f, _at in exact["sides"]])))
            wanted_sides = [x for _f, at in exact["sides"] for x in floats(at)]
            # (to a few last bits: shallow, numpy's library adds the four products in an order of its own)
            assert all(a == b or abs(a - b) <= 4 * 2.0 ** -52 * max(abs(b), 1.0) for a, b in zip(got, wanted_sides)) \
                and len(got) == len(wanted_sides), f"{where}: the faces' sides"
        camera = [Fraction(int(c[0]), int(c[1])) for c in exact["camera"]]
        for f, z, at in exact["from"]:
            got = _native.level_from_point(handle, level["d"], f, [int(c) for c in z], camera)
            assert same(list(got), floats(at)), f"{where}: the camera from face {f}"
    try:
        _native.Surface("no such rule", floats([]), array.array("q", []), array.array("q", []), floats([]), floats([]), floats([]),
                        floats([]), [], [])
    except ValueError:
        pass
    else:
        raise AssertionError("a surface with a rule that doesn't exist was made")


def surface_handle(case):
    """A vector case's surface as the binding's handle"""
    from fractions import Fraction
    pair = lambda q: (Fraction(int(q[0][0]), int(q[0][1])), Fraction(int(q[1][0]), int(q[1][1])))
    surface, faces = case["surface"], case["surface"]["faces"]
    clipped = ()
    if surface["clip"]:
        clipped = ([[[int(c) for c in corner] for corner in face] for face in surface["polygon"]],
                   floats(surface["side_normals"]), floats(surface["side_lengths"]))
    return _native.Surface(case["rule"], floats(surface["positions"]), array.array("q", [len(f) for f in faces]),
                           array.array("q", [v for f in faces for v in f]), floats(surface["ev_x"]), floats(surface["ev_y"]),
                           floats(surface["sigma"]), floats(surface["sigma_hi"]), [pair(q) for q in surface["q_ev_x"]],
                           [pair(q) for q in surface["q_ev_y"]], *clipped)


def test_near():
    """Lattice and level_lattice_near through the binding, on the vectors' calls: the same corners, edges and
    neighbors to the last whole number, their places, normals and slopes to a few last bits"""
    cases = json.loads((ROOT / "vectors/engine/near.json").read_text())["cases"]
    whole = lambda values: array.array("q", values)
    near = lambda got, wanted: len(got) == len(wanted) and all(a == b or abs(a - b) <= 1e-11 * max(abs(b), 1.0) for a, b in zip(got, wanted))
    for number, case in enumerate(cases):
        mesh, level, world = case["mesh"], case["level"], case["world"]
        handle = surface_handle(case)

        def lattice(quick):
            if mesh["kind"] == "rhombs":
                return _native.Lattice.rhombs(whole(mesh["corners"]), whole(mesh["legs"]), whole(mesh["side_edge"]), bytes(mesh["side_forward"]),
                                              whole(mesh["edges"]), whole(mesh["edge_home"]), whole(mesh["vertex_home"]), whole(mesh["k2"]), quick)
            return _native.Lattice.girih(mesh["width"], whole(mesh["corners"]), whole(mesh["directions"]), whole(mesh["count"]), whole(mesh["group"]),
                                         whole(mesh["turn"]), [[int(c) for c in label] for label in mesh["labels"]],
                                         [(f, s, g, k, [int(x) for x in c]) for f, s, g, k, c in mesh["crossing"]], bytes(mesh["glued"]),
                                         whole(mesh["sides"]))
        roots = [(f, [int(c) for c in tau], None) for f, tau in case["roots"]]
        for answer in case["answers"]:
            for wanted, quick in ((answer, True), (answer["slow"], False)):
                if wanted is None:
                    continue
                arrays, width, placed = _native.level_lattice_near(
                    handle, lattice(quick), level["d"], floats([level["scale"]])[0], whole(level["face"]), array.array("b", level["kind"]),
                    array.array("b", level["rot"]), bytes(level["mirror"]), whole(level["coef"]), floats(level["rel"]), roots, world["n"],
                    floats([world["rho"]])[0], ([int(c) for c in world["anchor"][0]], int(world["anchor"][1])), tuple(floats(case["center"])),
                    float("inf") if answer["reach"] is None else answer["reach"])
                where = f"near case {number} ({case['from']}, n {world['n']}, reach {answer['reach']}, quick {quick})"
                reals = [list(array.array("d", bytes(a))) for a in arrays[:3]]
                wholes = [list(array.array("q", bytes(a))) for a in arrays[3:]]
                for got, name in zip(wholes, ("copy_face", "copy_rel", "home", "edges", "neighbors")):
                    assert got == wanted[name], f"{where}: {name}"
                for got, name in zip(reals, ("places", "normals", "slopes")):
                    assert near(got, floats(wanted[name])), f"{where}: {name}"
                assert width == wanted["width"], f"{where}: the most neighbors"
                assert len(placed) == len(answer["placed"]), f"{where}: the roots placed"
    # A surface whose chart isn't flat: a handle for the calls that work no point out, which refuses the others
    case = cases[0]
    surface, faces = case["surface"], case["surface"]["faces"]
    from fractions import Fraction
    pair = lambda q: (Fraction(int(q[0][0]), int(q[0][1])), Fraction(int(q[1][0]), int(q[1][1])))
    other = _native.Surface(case["rule"], floats(surface["positions"]), whole([len(f) for f in faces]), whole([v for f in faces for v in f]),
                            floats(surface["ev_x"]), floats(surface["ev_y"]), floats(surface["sigma"]), floats(surface["sigma_hi"]),
                            [pair(q) for q in surface["q_ev_x"]], [pair(q) for q in surface["q_ev_y"]], flat=False)
    assert surface_handle(case).flat and not other.flat
    roots = [(f, [int(c) for c in tau]) for f, tau in case["roots"]]
    world, level = case["world"], case["level"]
    for refused in (lambda: _native.level_place_roots(other, level["d"], roots, world["n"], floats([world["rho"]])[0],
                                                      ([int(c) for c in world["anchor"][0]], int(world["anchor"][1]))),
                    # (and places that aren't one a copy)
                    lambda: _native.level_lattice_given(other, lattice(True), level["d"], whole(level["face"]), array.array("b", level["kind"]),
                                                        array.array("b", level["rot"]), bytes(level["mirror"]), whole(level["coef"]), roots,
                                                        whole(range(len(level["face"]))), floats([0] * 3), floats([0] * 3))):
        try:
            refused()
        except ValueError:
            pass
        else:
            raise AssertionError("a surface that isn't flat placed points, or took places that don't fit")
    try:
        _native.Lattice.rhombs(whole([0] * 12), whole([0, 0]), whole([0, 0, 0, 9]), bytes(4), whole([0, 1]), whole([0]), whole([0, 0]), whole([2]))
    except ValueError:
        pass
    else:
        raise AssertionError("a rhomb mesh naming an edge it hasn't was made")


def test_smooth():
    """SmoothChart through the binding, on the vectors' charts and asks: what its trees lack asked for by name and
    given, then the Python's points and derivatives, each within 1e-9 of its size or its slack"""
    from fractions import Fraction
    cases = json.loads((ROOT / "vectors/engine/smooth.json").read_text())["cases"]
    whole = lambda values: array.array("q", values)
    for case in cases:
        scheme = lambda found: None if found is None else (floats(found[0]), floats([found[1]])[0])
        chart = _native.SmoothChart(case["order"], case["border"], whole(case["sides"]), bytes(case["regular"]), floats(case["patches"]),
                                    floats(case["side_normal"]), floats(case["side_point"]), whole(case["beyond"]), floats(case["beyond_map"]),
                                    whole(case["beyond_side"]), scheme(case["quad"]), scheme(case["triangle"]),
                                    vertex_fix=False)  # (the reference's own searches, which the vectors recorded)
        for shape in case["shapes"]:
            chart.add_shape(shape["n"], shape["control"])
        weights = floats(case["weights"])
        roots = {root[0]: root for root in case["roots"]}
        exact = case["exact"]
        fraction = lambda x: Fraction(int(x[0]), int(x[1]))

        def answered(ask):
            while True:
                found = ask()
                if not (type(found) is tuple and found and type(found[0]) is str):
                    return found
                give(found)

        def give(need):
            if need[0] == "patch":
                _face, d, c = next(p for p in exact["patches"] if p[0] == need[1])
                chart.set_patch(need[1], int(d), [int(x) for x in c])
            elif need[0] == "node":
                _face, _path, d, c, corner, point = next(n for n in exact["nodes"] if n[0] == need[1] and bytes(n[1]) == need[2])
                chart.set_node(need[1], need[2], None if d is None else int(d), None if c is None else [int(x) for x in c], corner,
                               None if point is None else [fraction(x) for x in point])
            elif need[0] == "corner":
                point = next(c[3] for c in exact["corners"] if c[0] == need[1] and bytes(c[1]) == need[2] and c[2] == need[3])
                chart.set_corner(need[1], need[2], need[3], [fraction(x) for x in point])
            elif need[0] == "root":
                _face, shape, points, regular = roots[need[1]]
                chart.set_root(need[1], shape, floats(points), regular)
            elif need[0] == "child":
                found = case["children"][f"{need[1]},{need[2]}"]
                if found is None:
                    chart.set_child(need[1], need[2])
                else:
                    to, entries = found
                    rows, columns = case["shapes"][to]["n"], case["shapes"][need[1]]["n"]
                    matrix = array.array("d", [0.0]) * (rows * columns)
                    for q in range(0, len(entries), 3):
                        matrix[entries[q] * columns + entries[q + 1]] = weights[entries[q + 2]]
                    chart.set_child(need[1], need[2], to, matrix)
            else:
                chart.set_limits(need[1], floats(case["limits"][str(need[1])]))
        for ask in case["asks"]:
            faces, u, v = whole(ask["faces"]), floats(ask["u"]), floats(ask["v"])
            wanted = [tuple(order) for order in ask["wanted"]]
            while True:
                found = chart.evaluate(faces, u, v, wanted, ask["depth"])
                if type(found) is not tuple:
                    break
                give(found)
            for out, want, slack in zip(found, ask["out"], ask["slack"]):
                got, want, slack = array.array("d", bytes(out)), floats(want), floats(slack)
                assert len(got) == len(want)
                assert all(a == b or abs(a - b) <= 1e-9 * abs(b) + slack[i // 3] for i, (a, b) in enumerate(zip(got, want))), \
                    f"smooth {case['name']}, {ask['points']}, depth {ask['depth']}"
        # The exact questions: fractions the same to the last digit, lattices' steps to 1e-9 of a call's biggest
        for ask in exact["asks"]:
            if ask["kind"] == "step":
                found = answered(lambda: chart.step(whole(ask["faces"]), floats(ask["ur"]), floats(ask["vr"]), floats(ask["du"]), floats(ask["dv"]),
                                                    ask["per"], floats([ask["small"]])[0]))
                got, want, within = array.array("d", bytes(found)), floats(ask["out"]), floats([ask["within"]])[0]
                most = max(abs(x) for x in want)
                assert len(got) == len(want) and all(abs(a - b) <= within * most for a, b in zip(got, want)), f"smooth {case['name']}: tiles' steps"
                continue
            if ask["kind"] == "nearest":
                found = answered(lambda: chart.nearest(ask["face"], int(ask["I"]), int(ask["J"]), int(ask["N"]), tuple(floats(ask["r"]))))
                d, free, order, place = found
                within, out = floats([ask["within"]])[0], ask["out"]
                near = lambda got, want: all(abs(a - b) <= within * max(1.0, max(abs(x) for x in want)) for a, b in zip(got, want))
                assert list(order) == out["order"] and near(d, floats(out["d"])) and near(free, floats(out["free"])) and near(place, floats(out["place"])), \
                    f"smooth {case['name']}: a face's nearest point"
                continue
            face, u, v = ask["face"], ask["u"], ask["v"]
            if ask["kind"] == "point":
                found = answered(lambda: chart.exact_point(face, fraction(u), fraction(v)))
                assert [Fraction(a, b) for a, b in found] == [fraction(x) for x in ask["out"]], f"smooth {case['name']}: a point exactly"
            elif ask["kind"] == "q5":
                pair = lambda x: (fraction(x[0]), fraction(x[1]))
                found = answered(lambda: chart.point_q5(face, pair(u), pair(v)))
                assert [(Fraction(*a), Fraction(*b)) for a, b in found] == [pair(x) for x in ask["out"]], f"smooth {case['name']}: a point in Q(sqrt 5)"
            else:
                found = answered(lambda: chart.offsets(face, fraction(u), fraction(v), fraction(ask["h"]), floats(ask["gi"]), floats(ask["gj"])))
                got, want = array.array("d", bytes(found)), floats(ask["out"])
                most = max(abs(x) for x in want)
                assert len(got) == len(want) and all(abs(a - b) <= 1e-9 * most for a, b in zip(got, want)), f"smooth {case['name']}: a lattice's steps"
        try:
            chart.evaluate(whole([len(case["sides"])]), floats([0]), floats([0]), [(0, 0)])
        except ValueError:
            pass
        else:
            raise AssertionError("a point of a face the chart hasn't was worked out")


def test_smooth_levels():
    """The level calls on a smooth chart: the module says it has them, and a SmoothChart takes where normals are
    taken by its extraordinary corners (the level calls themselves are held against the add-on's own on recorded
    levels: its tools/checks/keep_near.py and lattice_near.py)"""
    assert getattr(_native, "LEVEL_SMOOTH", False) is True
    case = json.loads((ROOT / "vectors/engine/smooth.json").read_text())["cases"][0]
    whole = lambda values: array.array("q", values)
    scheme = lambda found: None if found is None else (floats(found[0]), floats([found[1]])[0])
    faces = len(case["sides"])
    plain = lambda values: array.array("d", values)
    off = (plain([0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0] * faces), plain([0.5, 0.5] * faces), plain([0.0] * (4 * faces)))
    _native.SmoothChart(case["order"], case["border"], whole(case["sides"]), bytes(case["regular"]), floats(case["patches"]),
                        floats(case["side_normal"]), floats(case["side_point"]), whole(case["beyond"]), floats(case["beyond_map"]),
                        whole(case["beyond_side"]), scheme(case["quad"]), scheme(case["triangle"]), off_corners=off)
    try:
        _native.SmoothChart(case["order"], case["border"], whole(case["sides"]), bytes(case["regular"]), floats(case["patches"]),
                            floats(case["side_normal"]), floats(case["side_point"]), whole(case["beyond"]), floats(case["beyond_map"]),
                            whole(case["beyond_side"]), scheme(case["quad"]), scheme(case["triangle"]), off_corners=(off[0], off[1], plain([0.0])))
    except ValueError:
        pass
    else:
        raise AssertionError("off_corners that don't fit the chart's faces were taken")



def test_mesh_lattice():
    """A mesh's lattice near a point (mesh_lattice_near) on a smooth chart: a MeshTopology from a mesh of quads (one
    with a face of five corners refused), and the walk on a cube's chart whose trees nothing has given yet asks for
    what it needs first, as the chart's own calls do (the walk itself is held against the add-on's own on recorded
    maps: its tools/checks/mesh_lattice.py; and on flat meshes by the engine's tests)"""
    faces = [(0, 2, 3, 1), (4, 5, 7, 6), (0, 1, 5, 4), (2, 6, 7, 3), (0, 4, 6, 2), (1, 3, 7, 5)]
    ones = array.array("d", [1.0] * 6)
    mesh = _native.MeshTopology([list(f) for f in faces], ones, ones, array.array("d", [0.0] * 6))
    assert len(mesh) == 6
    try:
        _native.MeshTopology([[0, 1, 2, 3, 4]], array.array("d", [1.0]), array.array("d", [1.0]), array.array("d", [0.0]))
    except ValueError:
        pass
    else:
        raise AssertionError("a face of five corners was taken")
    case = next(c for c in json.loads((ROOT / "vectors/engine/smooth.json").read_text())["cases"] if c["name"] == "cube")
    whole = lambda values: array.array("q", values)
    scheme = lambda found: None if found is None else (floats(found[0]), floats([found[1]])[0])
    chart = _native.SmoothChart(case["order"], case["border"], whole(case["sides"]), bytes(case["regular"]), floats(case["patches"]),
                                floats(case["side_normal"]), floats(case["side_point"]), whole(case["beyond"]), floats(case["beyond_map"]),
                                whole(case["beyond_side"]), scheme(case["quad"]), scheme(case["triangle"]))
    found = _native.mesh_lattice_near(mesh, chart, 1 << 30, (2, 0, 1 << 29, 1 << 29), 4.0)
    assert type(found) is tuple and found and type(found[0]) is str, found



def test_lay_out():
    """The frames' pieces laid out (lay_out_pieces) on a flat 3 x 3 grid a unit apart: the middle post's size 1, its frame
    the identity, its four beams along their edges (the layout itself is held against the add-on's numpy on recorded
    maps: its tools/checks/lay_out.py; and by the engine's tests)"""
    points = array.array("d", [c for r in range(9) for c in (float(r // 3), float(r % 3), 0.0)])
    normals = array.array("d", [0.0, 0.0, 1.0] * 9)
    neighbors = []
    for r in range(9):
        i, j = divmod(r, 3)
        for di, dj in ((1, 0), (0, 1), (-1, 0), (0, -1)):
            a, b = i + di, j + dj
            neighbors.append(a * 3 + b if 0 <= a < 3 and 0 <= b < 3 else -1)
    found = _native.lay_out_pieces(points, normals, array.array("q", [4]), array.array("q", neighbors), 4,
                                   array.array("q", [4, 7, 4, 5]), 4, None, 2.0, -0.25, 0.5, 1.5, 0.75)
    sizes, frames, places, middle, scales, edge_frames, edge_places, lengths, ups, tops, bends = found
    unpacked = lambda b: list(memoryview(b).cast("d"))
    # (a flat grid's beams don't bend)
    assert unpacked(bends) == [0.0, 0.0]
    assert unpacked(sizes) == [1.0] and middle == 0
    assert unpacked(frames) == [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]
    assert unpacked(places) == [1.0, 1.0, 0.0]
    assert unpacked(lengths) == [1.0, 1.0] and unpacked(scales) == [1.0, 0.0, 1.0, 0.0]
    try:
        _native.lay_out_pieces(points, normals, array.array("q", [4]), array.array("q", neighbors), 4,
                               array.array("q", [4, 5]), 5, None, 2.0, -0.25, 0.5, 1.5, 0.75)
    except ValueError:
        pass
    else:
        raise AssertionError("a middle that isn't an inner point was taken")



def test_surface_below():
    """The point below (surface_below) on a flat unit cube a world of 1024 cells across its faces, anchored at the
    bottom face's middle: a point under it has its foot straight up and its height the distance (the walk itself is
    held against the add-on's own on recorded worlds: its tools/checks/below.py; and by the engine's tests)"""
    faces = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]]
    positions = array.array("d", [c for v in range(8) for c in (float(v & 1), float((v >> 1) & 1), float((v >> 2) & 1))])
    ones = array.array("d", [1.0] * 6)
    middle = array.array("d", [0.5, 0.5, 0.0, 0.5, 0.5, 1.0, 0.5, 0.0, 0.5, 0.5, 1.0, 0.5, 0.0, 0.5, 0.5, 1.0, 0.5, 0.5])
    mesh = _native.MeshTopology(faces, ones, ones, array.array("d", [0.0] * 6), positions=positions, middle=middle,
                                radius=array.array("d", [0.7071] * 6))
    world = _native.SurfaceWorld(1024, 1.0, 0, 512, 512)
    face, i, j, d, base_offset, foot, normal, height = _native.surface_below(mesh, world, None, (10.0, 20.0, -5.0))
    assert face == 0 and abs(height - 5.0) < 1e-9, (face, height)
    assert all(abs(a - b) < 1e-9 for a, b in zip(foot, (10.0, 20.0, 0.0))), foot
    assert normal == (0.0, 0.0, -1.0) or all(abs(a - b) < 1e-12 for a, b in zip(normal, (0.0, 0.0, -1.0)))
    try:
        _native.surface_below(_native.MeshTopology(faces, ones, ones, ones), world, None, (0.0, 0.0, 1.0))
    except ValueError:
        pass
    else:
        raise AssertionError("a mesh made without its search was taken")


def test_surface_cells():
    """A cells map's cells (surface_cells) on a flat unit cube, a world of 1024 cells across its faces anchored at the
    bottom face's middle, its level of 8 cells a face (128 map units a cell): round the anchor, 300 map units out, the
    32 cells of the bottom face whose middles are within their radius of it, and that face's root (the walk itself is
    held against brute force by the engine's tests, and against the add-on's own on recorded builds: its
    tools/checks/cells.py)"""
    faces = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]]
    positions = array.array("d", [c for v in range(8) for c in (float(v & 1), float((v >> 1) & 1), float((v >> 2) & 1))])
    ones = array.array("d", [1.0] * 6)
    mesh = _native.MeshTopology(faces, ones, ones, array.array("d", [0.0] * 6), positions=positions)
    world = _native.SurfaceWorld(1024, 1.0, 0, 512, 512)
    found_faces, kinds, coefs, roots = _native.surface_cells(mesh, world, None, 8, 128.0, (0.0, 0.0, 0.0), 300.0, 1024,
                                                             (0, 4, 4))
    faces_of = array.array("q", bytes(found_faces))
    assert len(faces_of) == 32 and set(faces_of) == {0}, faces_of
    assert set(bytes(kinds)) == {0}
    offsets = array.array("q", bytes(coefs))
    assert len(offsets) == 64 and max(offsets) == 2 and min(offsets) == -3, offsets
    assert roots == [(0, 4, 4, (0.0, 0.0, 0.0))], roots


def test_giant_level():
    """A giant level's pieces (giant_level) on a flat unit cube, a level of one cell a face: a vertex piece on a corner
    and an edge piece along a side, in the window round a camera near the cube, come out as faces; a piece's count that
    doesn't fit its keys is refused (what they stand on is held to hand-worked stands by the engine's tests, and to the
    add-on's own on recorded builds)"""
    faces = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]]
    positions = array.array("d", [c for v in range(8) for c in (float(v & 1), float((v >> 1) & 1), float((v >> 2) & 1))])
    ones = array.array("d", [1.0] * 6)
    mesh = _native.MeshTopology(faces, ones, ones, array.array("d", [0.0] * 6), positions=positions)
    world = _native.SurfaceWorld(1024, 1.0, 0, 512, 512)
    sh = json.loads((ROOT / "vectors/engine/pieces.json").read_text())["cases"][0]["shape"]
    shape = _native.PiecesShape([(kind, index, floats(corners)) for kind, index, corners in sh["faces"]],
                                [(kind, a, b, floats(polygon), floats([low])[0], floats([high])[0])
                                 for kind, a, b, polygon, low, high in sh["prisms"]],
                                floats([sh["meet"]])[0], floats([sh["top"]])[0])
    vertex = (0, 0, 0, 0)
    keys = [vertex, (0, 1, 0, 0), (0, 2, 0, 0), (0, 4, 0, 0), vertex, (0, 1, 0, 0)]
    corners, sizes, index, row = _native.giant_level(mesh, world, None, shape, 1, array.array("q", [0, 1]), keys,
                                                     array.array("q", [4, 2]), (100.0, -300.0, -200.0), (1.0, -0.5, 0.5),
                                                     2000.0)
    assert len(array.array("q", bytes(sizes))) > 0
    assert set(array.array("q", bytes(row))) <= {0, 1}
    try:
        _native.giant_level(mesh, world, None, shape, 1, array.array("q", [0, 1]), keys, array.array("q", [4, 3]),
                            (100.0, -300.0, -200.0), (1.0, -0.5, 0.5), 2000.0)
    except ValueError:
        pass
    else:
        raise AssertionError("counts that don't fit the keys were taken")


def test_surface_floor():
    """A plain floor (surface_floor) on a flat unit cube, a world of 1024 cells across its faces anchored at the bottom
    face's middle, its level of 8 cells a face: with the camera 64 map units under the anchor, 300 out, the bottom
    face's 32 quads within their radius of it, none split (the walk itself is held against brute force by the
    engine's tests, and against the add-on's own on recorded builds)"""
    faces = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]]
    positions = array.array("d", [c for v in range(8) for c in (float(v & 1), float((v >> 1) & 1), float((v >> 2) & 1))])
    ones = array.array("d", [1.0] * 6)
    mesh = _native.MeshTopology(faces, ones, ones, array.array("d", [0.0] * 6), positions=positions)
    world = _native.SurfaceWorld(1024, 1.0, 0, 512, 512)
    corners, sizes, found_faces, split = _native.surface_floor(mesh, world, None, 8, 128.0, (0.0, 0.0, -64.0), 300.0,
                                                               64, (0, 4, 4), 64.0, 20000, 1e-3, 24)
    assert list(array.array("q", bytes(sizes))) == [4] * 32 and set(array.array("q", bytes(found_faces))) == {0}
    assert not split and len(array.array("d", bytes(corners))) == 32 * 4 * 3


def test_ring_giant_level():
    """A substitution map's giant level (ring_giant_level) on the near vectors' first surface: a vertex piece on three
    of its corners, the camera by its first, comes out as faces cut to the window; a count that doesn't fit the
    corners is refused (what the pieces stand on is held to the add-on's own on recorded builds:
    tools/checks/replay_builds.py, parts_substitution.levels_pieces)"""
    from fractions import Fraction
    case = json.loads((ROOT / "vectors/engine/near.json").read_text())["cases"][0]
    handle = surface_handle(case)
    sh = json.loads((ROOT / "vectors/engine/pieces.json").read_text())["cases"][0]["shape"]
    shape = _native.PiecesShape([(kind, index, floats(corners)) for kind, index, corners in sh["faces"]],
                                [(kind, a, b, floats(polygon), floats([low])[0], floats([high])[0])
                                 for kind, a, b, polygon, low, high in sh["prisms"]],
                                floats([sh["meet"]])[0], floats([sh["top"]])[0])
    answer = case["answers"][0]
    faces, rels = answer["copy_face"][:3], answer["copy_rel"][:12]
    roots = [(f, [int(c) for c in tau]) for f, tau in case["roots"]]
    up = array.array("d", [0.0, 0.0, 1.0] * 3)
    asked = lambda counts: _native.ring_giant_level(
        handle, None, shape, case["level"]["d"], roots, array.array("q", [0]), array.array("q", counts),
        array.array("q", faces), array.array("q", rels), up, array.array("d", [1.0]), array.array("d", [0.0, 0.0]),
        (Fraction(1, 3), Fraction(1, 5), Fraction(1, 7)), 200, 1e6, 1.0, 1024)
    corners, sizes, index, row = asked([3])
    assert len(array.array("d", bytes(corners))) == 3 * sum(array.array("q", bytes(sizes)))
    assert set(array.array("q", bytes(row))) <= {0}
    try:
        asked([4])
    except ValueError:
        pass
    else:
        raise AssertionError("a count that doesn't fit the corners was taken")


def test_bar_at():
    """Which of a level's bars a point is in (bar_at) on asks recorded in flight on the Penrose and Darb maps, with the
    add-on's own answers (vectors/engine/inside.json, recorded by its tools/probes/bar_at_check.py): the same bar, the
    same clearance to within 4 in the last place (hypot is the platform's, and a division and a multiplication follow
    it)"""
    cases = json.loads((ROOT / "vectors/engine/inside.json").read_text())["cases"]
    assert len(cases) >= 20
    whole = lambda values: array.array("q", values)
    place = lambda x: struct.unpack("<q", struct.pack("<d", x))[0]
    for number_, case in enumerate(cases):
        bars = [(k, floats(p), floats(r), w, whole(counts), whole(edges)) for k, p, r, w, counts, edges in case["bars"]]
        found, clearance = _native.bar_at(
            whole(case["face"]), floats(case["rel"]), whole(case["rot"]), whole(case["mirror"]), whole(case["kind"]),
            case["f"], tuple(floats(case["here"])), floats([case["per"]])[0], floats([case["clearance"]])[0],
            floats(case["orient"]), floats(case["middles"]), floats(case["radii"]), case["kinds"],
            floats([case["reach"]])[0], bars)
        assert found == case["found"], f"case {number_}: the bar"
        assert abs(place(clearance) - place(floats([case["out_clearance"]])[0])) <= 4, f"case {number_}: clearance"
        # The same from the level's tiles kept in the core (LevelTiles: its middles in a grid), to the bit
        tiles = _native.LevelTiles(whole(case["face"]), floats(case["rel"]), whole(case["rot"]), whole(case["mirror"]),
                                   whole(case["kind"]), floats(case["orient"]), floats(case["middles"]),
                                   floats(case["radii"]), floats([case["reach"]])[0])
        assert _native.bar_at_tiles(tiles, case["f"], tuple(floats(case["here"])), floats([case["per"]])[0],
                                    floats([case["clearance"]])[0], case["kinds"], bars) == (found, clearance), \
            f"case {number_}: from kept tiles"
        # And from another thread than the one that made the tiles: the same answers
        answers = []
        worker = threading.Thread(target=lambda: answers.append(_native.bar_at_tiles(
            tiles, case["f"], tuple(floats(case["here"])), floats([case["per"]])[0], floats([case["clearance"]])[0],
            case["kinds"], bars)))
        worker.start()
        worker.join()
        assert answers == [(found, clearance)], f"case {number_}: from another thread"


def test_motion():
    """The drone's motion (Motion) on calls recorded in flight (vectors/engine/motion.json, recorded by the add-on's
    tools/probes/motion_check.py): made in turn of one Motion, each answer the add-on's, to within 1e-12 (the
    platform's ln and expm1)"""
    cases = json.loads((ROOT / "vectors/engine/motion.json").read_text())["cases"]
    assert len(cases) >= 1000
    motion = _native.Motion()
    near = lambda a, b: a == b or abs(a - b) <= 1e-12 * max(abs(a), abs(b))
    for number_, case in enumerate(cases):
        args, want = case["args"], floats(case["answer"])
        call = case["call"]
        if call == "velocity":
            placed = None if args[5] is None else (tuple(floats(args[5])[:3]), floats(args[5])[3])
            got = list(motion.velocity(args[0], tuple(floats(args[1])), floats([args[2]])[0], floats([args[3]])[0],
                                       args[4], placed)) + [motion.descent]
        elif call == "wait":
            got = [motion.wait(args[0])]
        elif call == "travel":
            got = [motion.travel(floats([args[0]])[0])]
        elif call == "took":
            motion.took(args[0], floats([args[1]])[0])
            got = [motion.wait(args[0])]
        elif call == "costs_guess":
            got = [motion.costs_guess(args[0], floats([args[1]])[0], floats([args[2]])[0])]
        else:
            motion.costs_took(args[0], None if args[1] is None else floats([args[1]])[0], floats([args[2]])[0])
            got = [motion.costs_guess(args[0], 1.0)]
        assert all(near(a, b) for a, b in zip(got, want)) and len(got) == len(want), f"call {number_} ({call})"


def test_floor_records():
    """A floor's records kept by the core (FloorRecords): sent once in their own world's units, placed in today's map
    as given_record() places them, after a loop too (held to the bit against the add-on's in flight by its
    tools/probes/records_check.py: placed and decided, every tick)"""
    faces = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]]
    positions = array.array("d", [c for v in range(8) for c in (float(v & 1), float((v >> 1) & 1), float((v >> 2) & 1))])
    ones = array.array("d", [1.0] * 6)
    mesh = _native.MeshTopology(faces, ones, ones, array.array("d", [0.0] * 6), positions=positions)
    a, b = "10 2 0 200 200", "11 2 0 406 3fc"
    records = _native.FloorRecords()
    records.set_drawn(3, True, b, ((2.0, 4.0, 0.0), (0.0, 0.0, 2.0), 7.0, 0.5, False, False, False, 3.0, None, None, 12))
    records.set_ready(4, a, ((1.0, 1.0, 1.0), None, 7.0, 0.5, True, False, False, None, None, None, 0))
    assert records.counts() == (1, 1)
    drawn, ready = records.placed(a, _native.SurfaceWorld(1024, 1.5, 0, 512, 512), mesh, None, 2)
    assert drawn == [(3, True, (((-2.0, 6.5, 0.0), (-3.0, 4.5, 1.0), 0.5, 7.0, 0.5, False),
                                (False, False, 3.0, None, None, 12)))], drawn
    assert ready == [(4, (((1.0, 1.0, 1.0), None, 1.0, 7.0, 0.5, True), (False, False, None, None, None, 0)))], ready
    drawn, ready = records.placed(b, _native.SurfaceWorld(2048, 1.5, 0, 1030, 1020), mesh, None, 2)
    assert drawn[0][2][0][:3] == ((2.0, 4.0, 0.0), (0.0, 0.0, 2.0), 1.0) and ready[0][1][0][0] == (8.0, -7.0, 2.0)
    records.forget_drawn(3)
    records.forget_ready(4)
    assert records.counts() == (0, 0)


def test_frames_due():
    """The 3D frames' builds due in a tick (frames_due) on asks recorded in flight on every kind of map with frames,
    with the add-on's own answers (vectors/engine/frames.json, recorded by the add-on's
    tools/probes/frames_due_check.py; numbers as their bits): the same builds in the same order, to the bit"""
    number = lambda bits: floats([bits])[0]
    one = {"F": number, "I": int, "B": bool, "V": lambda p: tuple(floats(p))}
    decoded = lambda kinds, values: tuple(one[kind](value) for kind, value in zip(kinds, values, strict=True))
    cases = json.loads((ROOT / "vectors/engine/frames.json").read_text())["cases"]
    assert len(cases) >= 40
    for number_, case in enumerate(cases):
        levels = [(level, number(size), None if early is None else number(early), number(reach),
                   None if built is None else decoded("IIFVVFVF", built))
                  for level, size, early, reach, built in case["levels"]]
        found = _native.frames_due(decoded("FVVVFFFIFFFIBFFF", case["tick"]), decoded("FFFFFI", case["tunables"]),
                                   levels)
        # Each number the same to the last place but one: recorded on macOS, whose expm1 and pow are a last bit off
        # other platforms' now and then
        place = lambda x: struct.unpack("<q", struct.pack("<d", x))[0]
        assert len(found) == len(case["due"]), f"case {number_}: how many"
        for (p, level, radius, led, at), (wp, wlevel, wradius, wled, wat) in zip(found, case["due"]):
            assert level == wlevel and (at is None) == (wat is None), f"case {number_}: level {level}"
            got, want = (p, radius, led, *(at or ())), (wp, wradius, wled, *(wat or ()))
            assert all(abs(place(a) - place(number(b))) <= 1 for a, b in zip(got, want)), f"case {number_}: {level}"


def test_face_topology():
    """A mesh's faces as Blender takes them (face_topology): a pentagon fanned into a quadrilateral and a triangle
    sharing a diagonal, beside a quadrilateral; not fanned, each as it is; a face of two corners refused"""
    ints = lambda found: list(array.array("i", bytes(found)))
    corner_vert, face_starts, edges, corner_edge = _native.face_topology(array.array("q", [5, 4]), True)
    assert ints(corner_vert) == [0, 1, 2, 3, 0, 3, 4, 5, 6, 7, 8]
    assert ints(face_starts) == [0, 4, 7]
    assert ints(edges) == [0, 1, 1, 2, 2, 3, 3, 4, 4, 0, 5, 6, 6, 7, 7, 8, 8, 5, 0, 3]
    assert ints(corner_edge) == [0, 1, 2, 9, 9, 3, 4, 5, 6, 7, 8]
    corner_vert, face_starts, _edges, corner_edge = _native.face_topology(array.array("q", [5, 4]), False)
    assert ints(corner_vert) == list(range(9)) and ints(face_starts) == [0, 5] and ints(corner_edge) == list(range(9))
    try:
        _native.face_topology(array.array("q", [2]), True)
    except ValueError:
        pass
    else:
        raise AssertionError("a face of two corners was taken")


def test_floor_decide():
    """A floor's tick in flight (floor_decide) on ticks recorded in flight on every kind of map, with the add-on's own
    decisions (vectors/engine/settle.json, recorded by the add-on's tools/probes/floor_decide_check.py; numbers as their
    bits, each part of a tick as its kind letter says): the same writes, recolors and requests in the same order to the
    bit, the same finished builds dropped, levels let go and builds cancelled; a tick short of its levels' sizes is
    refused"""
    number = lambda bits: floats([bits])[0]
    one = {"F": number, "I": int, "B": bool, "V": lambda p: tuple(floats(p)), "L": lambda xs: list(floats(xs)),
           "O": lambda x: None if x is None else number(x), "P": lambda p: None if p is None else tuple(floats(p))}
    decoded = lambda kinds, values: tuple(one[kind](value) for kind, value in zip(kinds, values, strict=True))
    tick_kinds, tunables_kinds, record_kinds = "FVVVVFFFFFFFFFIIILLLFFF", "FFFFFFFFFFFI", "VPFFFBBBOOOI"
    action_kinds = {"write": "IF", "recolor": "IF", "ask": "IFBFBVF"}
    cases = json.loads((ROOT / "vectors/engine/settle.json").read_text())["cases"]
    assert len(cases) >= 40

    def decide(case, tick):
        return _native.floor_decide(tick, decoded(tunables_kinds, case["tunables"]),
                                    [(d, has_object, decoded(record_kinds, r)) for d, has_object, r in case["drawn"]],
                                    [(d, decoded(record_kinds, r)) for d, r in case["ready"]], case["jobs"])
    for number_, case in enumerate(cases):
        actions, _wanted, covered = decide(case, decoded(tick_kinds, case["tick"]))
        wanted = [(a[0],) + decoded(action_kinds[a[0]], a[1:]) for a in case["ordered"]]
        assert [a for a in actions if a[0] in action_kinds] == wanted, f"case {number_}: writes, recolors, requests"
        for kind in ("cancel", "drop", "free"):
            assert sorted(a[1] for a in actions if a[0] == kind) == case[kind], f"case {number_}: {kind}"
        assert covered == case["covered"], f"case {number_}: covered"
    short = list(decoded(tick_kinds, cases[0]["tick"]))
    short[17] = short[17][:-1]
    try:
        decide(cases[0], tuple(short))
    except ValueError:
        pass
    else:
        raise AssertionError("a tick short of its levels' sizes was taken")


def test_features_vectors():
    """The flight features (Features.frame()) on the golden vectors the core's own test replays
    (vectors/features: the add-on's flight.py recorded tick by tick, crates/core/tests/features_vectors.rs): the same
    controls and selection each tick, and the camera's place, turn, scale and clip planes within that test's
    tolerances of what the add-on left. Through the binding: the settings and controls as dicts, the selection from a
    Python object's measure()."""
    import math

    def multiply(a, b):
        return (a[0] * b[0] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3],
                a[0] * b[1] + a[1] * b[0] + a[2] * b[3] - a[3] * b[2],
                a[0] * b[2] - a[1] * b[3] + a[2] * b[0] + a[3] * b[1],
                a[0] * b[3] + a[1] * b[2] - a[2] * b[1] + a[3] * b[0])

    def angle(a, b):
        unit = lambda q: tuple(x / math.sqrt(sum(c * c for c in q)) for x in q)
        a, b = unit(a), unit(b)
        sign = -1.0 if sum(x * y for x, y in zip(a, b)) < 0.0 else 1.0
        minus = math.sqrt(sum((x - sign * y) ** 2 for x, y in zip(a, b)))
        plus = math.sqrt(sum((x + sign * y) ** 2 for x, y in zip(a, b)))
        return 4.0 * math.atan2(minus, plus)

    class Selected:
        """The add-on's selection: its origin, and a box's (the target cube's) nearest point to p for the Mesh settings"""
        def __init__(self):
            self.origin, self.half = None, None

        def measure(self, p):
            if self.origin is None:
                return None
            nearest = None if self.half is None else tuple(
                o + min(max(x - o, -h), h) for x, o, h in zip(p, self.origin, self.half))
            return (self.origin, nearest, False, (1.0, 0.0, 0.0, 0.0), 1)

    files = sorted((ROOT / "vectors/features").glob("*.json"))
    assert files, "no feature vectors"
    for path in files:
        v = json.loads(path.read_text())
        initial, s = v["initial"], v["settings"]
        on_drone = tuple(initial["camera_on_drone"]) if initial.get("camera_on_drone") else (1.0, 0.0, 0.0, 0.0)
        back = (on_drone[0], -on_drone[1], -on_drone[2], -on_drone[3])
        min_scale = max(s["min_scale"], 1e-6)
        settings = dict(
            auto_scale=s["auto_scale"], auto_scale_mesh=s["auto_scale_mesh"],
            auto_scale_max_distance=s.get("auto_scale_max_distance", 0.0),
            auto_scale_max_at_start=s.get("auto_scale_max_at_start", False), bounded=s["bounded"],
            default_clip_start=s["default_clip_start"], scale_lens_clip=s["scale_lens_clip"],
            scale_lens_clip_zoom=s["scale_lens_clip_zoom"], auto_brake=s["auto_brake"], brake_factor=s["brake_factor"],
            min_scale=min_scale, max_scale=s["max_scale"],
            loop_factor=min(s["loop_factor"], s["max_scale"] / min_scale) if s["loop"] else None,
            tidal_lock=s["tidal_lock"], tidal_lock_mesh=s.get("tidal_lock_mesh", False),
            gravity_mesh=s.get("gravity_mesh", False),
            orbit_axes={"selected_obj_axes": "selected", "world_axes": "world"}.get(s["orbit_axes"], "drone"),
            camera=on_drone, camera_tilt=s["camera_tilt"], physics=_native.DroneParams(gravity=(0.0, 0.0, 0.0)),
            gravity=s["gravity"])
        features = _native.Features(*initial["clip"])
        pose = (tuple(initial["position"]), multiply(initial["orientation"], back), (1.0, 0.0, 0.0, 0.0), initial["scale"])
        drone = _native.DroneState((0.0, 0.0, 0.0), (0.0, 0.0, 0.0), (1.0, 0.0, 0.0, 0.0))
        moved = v.get("moved", False)
        selected = Selected()
        worst = [0.0] * 4
        for i, step in enumerate(v["steps"]):
            c = step["controls"]
            controls = dict(commands=_native.Commands(0.0 if moved else c["throttle"], c["pitch"], c["roll"], c["yaw"]),
                            scale=c["scale"], zoom=c["zoom"], lens_clip=c["lens_clip"], brake=c["brake"], orbit=c["orbit"])
            selected.origin = tuple(step["selected"]) if step["selected"] is not None else None
            selected.half = tuple(step["box"]) if step.get("box") else None
            pose, drone, _, _ = features.frame(pose, drone, controls, settings, v["dt"], selected)
            if moved:
                pose = (tuple(step["position"]), pose[1], pose[2], pose[3])
            want = step["position"]
            length = lambda a: math.sqrt(sum(x * x for x in a))
            lever = 0.0 if selected.origin is None else length([w - o for w, o in zip(want, selected.origin)])
            place = length([p - w for p, w in zip(pose[0], want)]) / (1.0 + length(want) + lever)
            turn = angle(multiply(pose[1], on_drone), step["orientation"])
            scale = abs(pose[3] / step["scale"] - 1.0)
            clip = max(abs(features.clip_start / step["clip"][0] - 1.0), abs(features.clip_end / step["clip"][1] - 1.0))
            worst = [max(w, x) for w, x in zip(worst, (place, turn, scale, clip))]
            assert place <= 1e-4 and turn <= 5e-4 and scale <= 1e-4 and clip <= 1e-4, \
                f"{v['name']}, tick {i}: place {place:.2e}, turn {turn:.2e}, scale {scale:.2e}, clip {clip:.2e}"
    # A setting misspelled, and an exception in measure(), are raised, not flown past
    for bad, wanted in ((dict(settings, auto_scael=True), ValueError), (settings, ZeroDivisionError)):
        class Broken:
            def measure(self, p):
                return 1 / 0
        try:
            features.frame(pose, drone, controls, bad, 0.02, Broken())
        except wanted:
            pass
        else:
            raise AssertionError(f"{wanted.__name__} not raised")


def test_drone():
    """The flight as Godot's host flies it (Scene, Drone: eternal_return_flight), from a map's export: its scene's
    settings make a flight, the throttle stick (its axis as the scene maps it) flies the drone off from rest, a frame's
    readouts follow the scene's own, two drones given the same frames end the same, and bad input is refused"""
    data = json.loads((ROOT / "vectors/flight/scene_monkey_smooth.json").read_text())
    scene = _native.Scene(json.dumps(data["scene"]), json.dumps(data["rig"]), json.dumps(data["configs"]), True)
    assert scene.error is None, scene.error
    throttle = int(data["scene"]["control_axes"]["throttle"])
    axes = [0.0] * 8
    # (3D mode, the throttle inverted: the stick pushed down flies forward)
    axes[throttle] = -1.0
    drones = [_native.Drone(scene, (0.0, 0.0, 10.0), 1.0) for _ in range(2)]
    start = drones[0].pose
    for _ in range(60):
        flown = [d.frame(scene, axes, {}, 1.0 / 60.0) for d in drones]
    assert flown[0][0] >= 1, flown
    poses = [d.pose for d in drones]
    assert poses[0] == poses[1], "the same frames flew two drones apart"
    moved = sum((a - b) ** 2 for a, b in zip(poses[0][0], start[0])) ** 0.5
    assert moved > 0.01, f"the throttle didn't fly the drone ({moved})"
    readouts = drones[0].readouts(scene, "2026-12-10 Thu 07:00:00")
    assert isinstance(readouts, str)
    # A setting changed live makes the flight again; a bad one is refused, as is a frame of no time's worth
    scene.set("control_settings", "auto_scale", "false")
    assert scene.error is None and json.loads(scene.settings)["control_settings"]["auto_scale"] is False
    for bad in (lambda: _native.Scene("{", "{}"), lambda: drones[0].frame(scene, axes, {}, -1.0),
                lambda: _native.Drone(scene, (0.0, 0.0, 0.0), 0.0)):
        try:
            bad()
        except ValueError:
            pass
        else:
            raise AssertionError("bad input taken")


def test_drone_hold_limits():
    """A float32 host's hold on the scale's limits (Scene(..., hold_limits=True): Blender's): the scale control held
    down for a minute with the scene's loop off and nothing selected leaves the drone at min_scale; without the hold
    (Godot's, the default) it shrinks on far below it, and on a surface map (whose loops are the host's) it's never
    held"""
    data = json.loads((ROOT / "vectors/flight/scene_monkey_smooth.json").read_text())
    data["scene"]["control_settings"]["loop"] = False
    min_scale = data["scene"]["control_settings"]["min_scale"]
    settings, rig = json.dumps(data["scene"]), json.dumps(data["rig"])

    def scaled_down(scene):
        drone = _native.Drone(scene, (0.0, 0.0, 10.0), 1.0)
        for _ in range(3600):
            drone.frame(scene, [], {"scale": -1.0}, 1.0 / 60.0)
        return drone.pose[3]

    held = _native.Scene(settings, rig, None, False, hold_limits=True)
    assert held.error is None and held.hold_limits, held.error
    scale = scaled_down(held)
    assert abs(scale / min_scale - 1.0) < 1e-9, f"held at min_scale {min_scale}: {scale}"
    free = _native.Scene(settings, rig)
    assert not free.hold_limits
    scale = scaled_down(free)
    assert scale < min_scale * 1e-20, f"unheld, it shrinks on: {scale}"
    scale = scaled_down(_native.Scene(settings, rig, None, True, hold_limits=True))
    assert scale < min_scale * 1e-20, f"a surface map's limits are the host's loops: {scale}"


if __name__ == "__main__":
    test_bar_at()
    print("engine: which of a level's bars a point is in, as the add-on answered on recorded asks")
    test_frames_due()
    test_motion()
    test_floor_records()
    print("engine: the 3D frames' builds due come out as the add-on rated them on recorded asks")
    test_face_topology()
    print("engine: a mesh's faces as Blender takes them, fanned and not")
    test_floor_decide()
    print("engine: a floor's tick in flight decides as the add-on did on recorded ticks")
    test_ring_giant_level()
    print("engine: a substitution map's giant level on the near vectors' surface")
    test_surface_floor()
    print("engine: a plain floor near the camera on a cube")
    test_giant_level()
    print("engine: a giant level's pieces on a cube")
    test_surface_cells()
    print("engine: a cells map's cells near a point on a cube")
    test_surface_below()
    print("engine: the point below on a cube")
    test_lay_out()
    print("engine: the frames' pieces laid out on a flat grid")
    test_mesh_lattice()
    print("engine: a mesh's lattice asks its chart for what it needs")
    test_smooth_levels()
    print("engine: the level calls take a smooth chart")
    test_smooth()
    print("engine: a smooth chart's points match their vectors")
    test_near()
    print("engine: a level's corners and edges match their vectors")
    test_keep()
    print("engine: the tiles kept near the drone match their vectors")
    test_level()
    print("engine: a level's children match their vectors")
    test_split_near()
    print("engine: split_near matches its vectors")
    test_clip_half_planes()
    print("engine: clip_half_planes matches its vectors")
    test_level_bars()
    print("engine: a level's bars match their vectors")
    test_patch()
    print("engine: the patch kernels match their vectors")
    test_giant_pieces()
    print("engine: a level's giant pieces match their vectors, and split at the cubes lose nothing")
    test_features_vectors()
    print("engine: the flight features (Features.frame()) fly the golden vectors")
    test_drone()
    print("engine: the drone flies a map's scene as Godot's host flies it (Scene, Drone)")
    test_drone_hold_limits()
    print("engine: a float32 host's drone is held at the scale's limits without a loop (Scene(hold_limits=True))")
