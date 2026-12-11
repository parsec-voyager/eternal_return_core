"""Golden vectors for the engine's sphere_sierpinski module (the sphere maps' Sierpinski motifs: the cube's binary
carpet and the icosahedron's Sierpinski globe), from the add-on's Python (sphere_sierpinski.py, and what it takes of
sphere.py and sphere_ico.py: hsv(), srgb_to_linear(), words(), the worlds' cells): its constants and defines, reach(),
the colors, the words, carpet_zone() on every side of each of its tests, and both motifs on real worlds (the add-on's
World and IcoWorld) from the globe down past 2^1024: every anchor of small lattices, and face middles, edges, corners,
next to them and anywhere on big ones, each at levels from the first to far below the lattice, with its level's data and
rows, whether views of many sizes are one color there, and the carpet's count of cut-outs.

    <Blender's python> -I tools/record_engine_sphere_sierpinski.py vectors/engine/sphere_sierpinski.json <a built core's folder>

Floats are kept as their 64 bits and float32 words as their 32, whole numbers and fractions' parts as decimal strings
(small ones as numbers). A view's extent is kept as (m, k), m 2^k units: the add-on takes a float or a Fraction, the
same once it has made a Fraction of it, and a Fraction reaches past a float's range. A level's cut-outs' colors are
kept once, by the pattern's index (hole_srgb(), hole_colors()), and a level's data and a view's color are checked here
to be those: a uniform view's answer is kept as 0 (an edge may cross it, None), 1 (no cut-out, False), 2 (a cut-out, its
dim color) or 3 (its bright one). A world's views are one flat list, five numbers a view of the carpet (level, m, k, the
cut-outs not counted, the answer) and four of the gasket (no count), and the carpet's counts another, (level, count).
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
# (sphere.py imports bpy and gpu only inside the functions that draw, so nothing needs a stand-in)
motifs = importlib.import_module("eternal_return.sphere_sierpinski")
sphere = motifs.sphere_module()
sphere_ico = importlib.import_module("eternal_return.sphere_ico")
chart = importlib.import_module("eternal_return.sphere_chart")
assert "bpy" not in sys.modules and "gpu" not in sys.modules
CARPET, GASKET = motifs.CARPET, motifs.GASKET

bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
bits32 = lambda x: struct.unpack("<I", struct.pack("<f", x))[0]
vbits = lambda v: [bits(x) for x in v]
rng = random.Random(20261203)
tally = {}


def count(kind, what):
    tally.setdefault(kind, {}).setdefault(str(what), 0)
    tally[kind][str(what)] += 1


def whole(value):
    """A whole number that's one in a float too (a count of cells from reach())"""
    assert float(value) == int(value), value
    return int(value)


def word_bits(values):
    for w in values:
        assert struct.unpack("<f", struct.pack("<f", w))[0] == w, w      # a float32, as said
    return [bits32(w) for w in values]


# ----- the constants and the defines -----
constants = {
    "MOTIF": motifs.MOTIF, "SHOW_FROM": bits(motifs.SHOW_FROM), "SHOW_FULL": bits(motifs.SHOW_FULL),
    "OUTLINE": bits(motifs.OUTLINE), "OUTLINE_MIN": bits(motifs.OUTLINE_MIN), "OUTLINE_MAX": bits(motifs.OUTLINE_MAX),
    "HUE0": bits(motifs.HUE0), "HUE_STEP": bits(motifs.HUE_STEP), "SATURATION": bits(motifs.SATURATION),
    "DIM": bits(motifs.DIM), "INK": vbits(motifs.INK), "UNCUT": vbits(motifs.UNCUT),
    "OUT_OF_REACH": motifs.OUT_OF_REACH, "LEVEL_ROWS": sphere.LEVEL_ROWS,
    "carpet": {"name": CARPET.name, "layout": CARPET.layout, "first_level": CARPET.first_level,
               "base": vbits(CARPET.base), "finest_footprint": bits(CARPET.finest_footprint)},
    "gasket": {"name": GASKET.name, "layout": GASKET.layout, "first_level": GASKET.first_level,
               "base": vbits(GASKET.base), "finest_footprint": bits(GASKET.finest_footprint)},
}


class Info:
    """A shader's info, as far as defines() uses it"""
    def __init__(self):
        self.defined = {}

    def define(self, name, value):
        self.defined[name] = value


defined = []
for motif in (CARPET, GASKET):
    info = Info()
    motif.defines(info)
    defined.append(info.defined)
assert defined[0] == defined[1]
defines = {"text": defined[0], "values": {}}
for name, text in defined[0].items():
    if text.startswith("vec3("):
        defines["values"][name] = [bits(float(x)) for x in text[5:-1].split(",")]
        assert [repr(float(x)) for x in text[5:-1].split(", ")] == text[5:-1].split(", ")
    else:
        defines["values"][name] = bits(float(text))
        assert repr(float(text)) == text

# ----- reach() -----
reach = []
edge = motifs.OUT_OF_REACH
for cells in (0, 1, -1, 7, -12345, edge - 1, edge, edge + 1, 1 - edge, -edge, -edge - 1, 1 << 53, -(1 << 53), 1 << 1100,
              -(1 << 1100), 10 ** 400 + 1, -(10 ** 400) - 1, (1 << 20) * 3, 999999, -999999, 1048575, -1048575):
    reach.append([str(cells), whole(motifs.reach(cells))])
    count("reach", "whole" if abs(cells) < edge else "far")

# ----- the colors -----
hsv = []
hues = [0.0, 1.0 / 6.0, 2.0 / 6.0, 0.5, 4.0 / 6.0, 5.0 / 6.0, 1.0, 0.999999999999, 1.0 - 2.0 ** -53, -1e-20, -0.25, -3.7, 7.42,
        0.58, 123456.789, -0.0, 1e-300, 0.16666666666666669, 0.3333333333333333, 0.8333333333333334]
hues += [rng.uniform(-2.0, 3.0) for _ in range(40)]
for k, h in enumerate(hues):
    s, v = ((0.72, 1.0), (0.72, 0.72), (0.9, 0.75), (0.0, 0.6), (1.0, 1.0), (rng.random(), rng.random()))[k % 6]
    hsv.append([bits(h), bits(s), bits(v), vbits(sphere.hsv(h, s, v))])
linear = []
colors = [(0.0, 5.0, 10.0), (10.31475, 10.314750000000001, 10.3147499999), (14.0, 11.5, 33.2), (33.2, 25.5, 71.4),
          (128.0, 200.0, 255.0), (255.0, 254.99999999999997, 1e-9), (300.0, 0.04045, 12.92)]
colors += [tuple(rng.uniform(0.0, 255.0) for _ in range(3)) for _ in range(30)]
for rgb in colors:
    linear.append([vbits(rgb), vbits(sphere.srgb_to_linear(rgb))])
# The cut-outs' colors by the pattern's index, from -1 (the carpet's level 0, which only uniform_exact() can be asked)
HOLE_FIRST, HOLE_COUNT = -1, 1420
hole = {"first": HOLE_FIRST, "srgb": [], "linear": []}
for index in range(HOLE_FIRST, HOLE_FIRST + HOLE_COUNT):
    srgb = (motifs.hole_srgb(index, True), motifs.hole_srgb(index, False))
    assert srgb[0] != srgb[1]
    # (all of them near the top, then the sRGB of one in 17 and the linear of one in 32: the file's size)
    if index < 40 or index % 17 == 0:
        hole["srgb"].append([index, vbits(srgb[0]), vbits(srgb[1])])
    if index < 40 or index % 32 == 0:
        bright, dim = motifs.hole_colors(index)
        hole["linear"].append([index, vbits(bright), vbits(dim)])


def color_code(color, index):
    """Which of a level's colors a uniform view's is: 2 its dim one, 3 its bright one"""
    code = {motifs.hole_srgb(index, False): 2, motifs.hole_srgb(index, True): 3}[tuple(color)]
    return code


def uniform_code(answer, index):
    if answer is None:
        return 0
    if answer is False:
        return 1
    return color_code(answer, index)


# ----- words() -----
words = []
values = [Fraction(0), Fraction(1, 3), Fraction(1, 2), Fraction(2, 3), 1 - Fraction(1, 1 << 80), Fraction(1, 1 << 200),
          Fraction(1), Fraction(5, 3), 2 - Fraction(1, 1 << 100), Fraction(1, 3) + Fraction(1, 1 << 60),
          Fraction((1 << 24) + 1, 1 << 25), Fraction((1 << 25) + 1, 1 << 26), Fraction((1 << 25) + 3, 1 << 26),
          Fraction((1 << 53) + 1, 1 << 54), Fraction((1 << 54) + 1, 1 << 55) + Fraction(1, 1 << 80),
          Fraction(1, 1 << 149), Fraction(3, 1 << 150), Fraction(1, 1 << 150), Fraction(-1, 3), Fraction(-7, 5),
          Fraction(10 ** 30, 3), Fraction(1, 10 ** 30)]
values += [Fraction(rng.getrandbits(bits_), 1 << bits_) for bits_ in (10, 24, 25, 48, 49, 53, 72, 73, 100, 300, 1100) for _ in range(3)]
values += [Fraction(rng.getrandbits(200), rng.getrandbits(199) + 1) % 2 for _ in range(12)]
for value in values:
    words.append([str(value.numerator), str(value.denominator), word_bits(sphere.words(value))])

# ----- carpet_zone() -----
zones = []


def zone(c, extent, C, N, margin):
    answer = motifs.carpet_zone(c, extent, C, N, margin)
    # Which of its tests the case takes, by the function's own steps
    lo, hi = Fraction(c) - extent, Fraction(c) + extent
    taken = []
    if lo < 0:
        lo, hi = Fraction(0), max(-lo, hi)
        taken.append("folded at the middle")
    if hi > N:
        lo, hi = min(lo, 2 * N - hi), Fraction(N)
        taken.append("folded at the edge")
    M = int(N / C)
    K = min(math.floor(lo / C), M - 1)
    if math.floor(lo / C) > M - 1:
        taken.append("cell held to the last")
    if hi / C > K + 1:
        taken.append("past its cell")
    else:
        taken.append("first cell" if K == 0 else "inner cell")
        taken.append("last cell" if K == M - 1 else "not the last")
    for t in taken:
        count("carpet_zone's tests", t)
    count("carpet_zone", answer)
    zones.append([str(c), str(extent.numerator), str(extent.denominator), str(C.numerator), str(C.denominator), str(N),
                  str(margin.numerator), str(margin.denominator), {None: 0, motifs.CUT: 2, motifs.FAR: 1}[answer]])


for n in (0, 1, 3, 6):
    N = 1 << n
    for level in range(1, n + 3):
        C = Fraction(2 * N, 1 << level)
        # Every half cell's start, middle and the places next to them, with views that fit, touch and cross
        for c in range(0, N + 1):
            for extent in (Fraction(0), C / 64, C / 16, C / 4 - C / 32, C / 4, C / 2, C * 3):
                for margin in (Fraction(0), Fraction(1, 32), Fraction(1, 8)):
                    if (c + level + extent.denominator + margin.denominator) % (2 if n < 3 else 7 if n == 3 else 37) == 0:
                        zone(c, extent, C, N, margin)
# Views that just fit and just don't (the tests' equalities), in an inner cell, the first and the last
N = 1 << 6
C = Fraction(8)
for c, extent, margin in ((18, Fraction(2), Fraction(0)), (18, Fraction(2), Fraction(1, 1 << 40)), (18, Fraction(1), Fraction(1, 8)),
                          (18, Fraction(1), Fraction(1, 8) + Fraction(1, 1 << 40)), (22, Fraction(2), Fraction(0)),
                          (22, Fraction(1), Fraction(1, 8)), (22, Fraction(1), Fraction(1, 8) + Fraction(1, 10 ** 30)),
                          (22, Fraction(2) + Fraction(1, 1 << 90), Fraction(0)), (2, Fraction(2), Fraction(0)),
                          (1, Fraction(3), Fraction(0)), (1, Fraction(3), Fraction(1, 64)), (0, Fraction(4), Fraction(0)),
                          (0, Fraction(3), Fraction(1, 8)), (0, Fraction(3), Fraction(1, 8) + Fraction(1, 1 << 70)),
                          (62, Fraction(2), Fraction(0)), (63, Fraction(3), Fraction(0)), (64, Fraction(4), Fraction(0)),
                          (64, Fraction(3), Fraction(1, 8)), (64, Fraction(3), Fraction(1, 8) + Fraction(1, 1 << 70)),
                          (63, Fraction(2), Fraction(1, 4)), (64, Fraction(5), Fraction(0)), (64, Fraction(70), Fraction(0)),
                          (3, Fraction(70), Fraction(0)), (32, Fraction(33), Fraction(0)), (60, Fraction(0), Fraction(1, 2)),
                          (58, Fraction(0), Fraction(1, 4)), (56, Fraction(0), Fraction(0)), (4, Fraction(0), Fraction(0)),
                          (64, Fraction(0), Fraction(0)), (0, Fraction(0), Fraction(0))):
    zone(c, extent, C, N, margin)
# Deep: big lattices, the anchor next to the cube's edge, the face's middle and anywhere, views far smaller than a cell
for n in (70, 300, 1100):
    N = 1 << n
    for k in range(10):
        level = rng.choice((1, 2, n // 2, n - 1, n, n + 1, n + 30))
        C = Fraction(2 * N, 1 << level)
        c = (0, 1, N, N - 1, N // 2, N // 2 + 1, rng.randrange(N), rng.randrange(N), N - (N >> 40) - 5, (N >> 30) + 1)[k]
        extent = C / (1 << rng.choice((4, 9, 40))) * rng.choice((1, 3, 5))
        zone(c, extent, C, N, 2 * extent / C)

# ----- the carpet on real worlds -----


def cube_extents(n, level, k):
    """A spread of views at a level: (m, s), m / 2^s of a cell (1/8 of one and more are never one color)"""
    spread = [(1, 3), (1, 4), (1, 6), (3, 6), (7, 6), (1, 12), (5, 9), (1, 40), (1, 1), (3, 5), (1, 5), (1, 8)]
    return [spread[(k + i * 5) % len(spread)] for i in range(3)] + ([(1, 3)] if k % 7 == 0 else [])


def carpet_world(n, a, b, levels, turn):
    N = 1 << n
    # The anchor anywhere on the cube: its folded place is (N, a, b) whichever face, side and order
    P = [N, a, b]
    P = [P[(i + turn) % 3] * (-1 if (turn >> i) & 1 else 1) for i in range(3)]
    world = sphere.World(n, P, 1.0)
    assert [int(c) for c in world.A_f] == [N, max(a, b), min(a, b)], (world.A_f, a, b)
    a, b = int(world.A_f[1]), int(world.A_f[2])
    entry = {"n": n, "a": str(a), "b": str(b), "levels": [], "rows": [], "uniform": [], "cuts": []}
    for index, level in enumerate(levels):
        if level >= CARPET.first_level:
            data = CARPET.level_data_exact(world, level)
            assert data["cell"] == Fraction(2 * N, 1 << level) and data["colors"] == motifs.hole_colors(level - 1)
            for value in data["low"] + data["high"] + [data["corner_low"]]:
                count("the carpet's cells", "in reach" if abs(value) < motifs.OUT_OF_REACH else "out of reach")
            entry["levels"].append([level, word_bits(data["words"]), [whole(x) for x in data["low"]],
                                    [whole(x) for x in data["high"]], whole(data["corner_low"])])
            if (index + turn) % 37 == 0:
                kappas = (-math.ldexp(1.0, min(level - n - 3, 1000)), math.ldexp(1.0, min(level - 5, 1000)))
                for which, d in enumerate((data, CARPET.corner_level_data(world, level))):
                    rows = CARPET.level_rows(world, level, d, *kappas, False)
                    assert len(rows) == sphere.LEVEL_ROWS and all(len(row) == 4 for row in rows)
                    entry["rows"].append([level, which, vbits(kappas), [bits(x) for row in rows for x in row]])
        entry["cuts"] += [level, CARPET.cuts(world, level)]
        count("the carpet's cuts", ("on the edge" if N in (a, b) else "below the lattice" if level > n else "above")
              + ", " + str(entry["cuts"][-1]))
        for m, s in cube_extents(n, level, index + turn):
            k = n + 1 - level - s
            extent = Fraction(m) * Fraction(2) ** k
            for offset in (0, 1) if (index + m) % 3 == 0 else (0,):
                answer = CARPET.uniform_exact(world, level, extent, offset)
                if -1000 < k < 1000:
                    # A float, as the plan gives it, says the same
                    assert CARPET.uniform_exact(world, level, math.ldexp(float(m), k), offset) == answer
                code = uniform_code(answer, level - 1)
                if code >= 2:
                    assert (code == 3) == bool((CARPET.cuts(world, level) - offset) % 2)
                entry["uniform"] += [level, m, k, offset, code]
                count("the carpet's views", ("mixed", "uncut", "dim", "bright")[code] + (", too big" if Fraction(m, 1 << s) >= Fraction(1, 8) else ""))
    return entry


carpet, carpet_corner = [], []
for level in list(range(1, 30)) + [60, 61, 200, 1100, 1101, 1400]:
    data = CARPET.corner_level_data(None, level)
    assert data["cell"] is None and data["colors"] == motifs.hole_colors(level - 1)
    carpet_corner.append([level, word_bits(data["words"]), [whole(x) for x in data["low"]], [whole(x) for x in data["high"]],
                          whole(data["corner_low"])])
turn = 0
for n in (0, 1, 2, 3):
    N = 1 << n
    for a in range(N + 1):
        for b in range(a + 1):
            turn += 1
            carpet.append(carpet_world(n, a, b, list(range(0, n + 4)) + ([n + 30] if turn % 4 == 0 else []), turn))
for n in (10, 60, 200, 1100):
    N = 1 << n
    anchors = [(0, 0), (N, 0), (N, N), (N - 1, N - 1), (N - 1, N - 3), (N // 2, N // 2), (5 * N // 8, N // 4 + 1),
               (3 * N // 4, 0), (N, N // 2 + 1), (N - 5, 2), (N // 3, N // 5), (1, 0), (N // 2 - 1, N // 4 - 1),
               (N // 2 + 1, 1), ((N >> 1) + (N >> 3) + 1, (N >> 2) + (N >> 4) + 1)]
    anchors += [tuple(sorted((rng.randrange(N + 1), rng.randrange(N + 1)), reverse=True)) for _ in range(4)]
    # Deep in a cut-out of every level: no bit of either coordinate set above the last few
    anchors += [(rng.randrange(1, 8), rng.randrange(1, 8)), (N // 2 - rng.randrange(1, 8), rng.randrange(1, 8))]
    for k, (a, b) in enumerate(anchors):
        if n in (200, 1100) and k % 3 == 2 or n == 1100 and k % 2:
            continue
        turn += 1
        a, b = max(a, b), min(a, b)
        near = [1, 2, 3, 4, 5, n // 2, n - 3, n - 2, n - 1, n, n + 1, n + 2, n + 3, n + 21, n + 22]
        levels = sorted(set([0] + [level for i, level in enumerate(near) if level >= 1 and (n < 60 or (i + k) % 2 == 0)]
                            + [rng.randrange(1, n + 1) for _ in range(3)] + ([n + 300] if k % 5 == 0 else [])))
        carpet.append(carpet_world(n, a, b, levels, turn))

# ----- the gasket on real worlds -----


def gasket_world(n, i, j, levels, turn):
    N = 1 << n
    face = chart.ICO_FACES[turn % len(chart.ICO_FACES)]
    weights = [N - i - j, i, j]
    weights = weights[turn % 3:] + weights[:turn % 3]
    if turn % 2:
        face, weights = (face[0], face[2], face[1]), [weights[0], weights[2], weights[1]]
    world = sphere_ico.IcoWorld(n, (tuple(face), weights), 1.0)
    assert tuple(world.A_f) == (N - i - j, i, j), (world.A_f, i, j)
    entry = {"n": n, "i": str(i), "j": str(j), "levels": [], "cells": [], "rows": [], "uniform": []}
    for index, level in enumerate(levels):
        data = GASKET.level_data_exact(world, level)
        C, ((kI, rI), (kJ, rJ)) = world.level_cell(level)
        assert data["cell"] == C == Fraction(N, 1 << level) and data["colors"] == motifs.hole_colors(level)
        assert GASKET.cuts(world, level) == 0
        count("the gasket's cells", "in reach" if abs(data["to_corner"]) < motifs.OUT_OF_REACH else "out of reach")
        entry["levels"].append([level, word_bits(data["words"]), whole(data["to_corner"])])
        if n <= 4 or (index + turn) % 6 == 0:
            entry["cells"].append([level, str(kI), str(kJ), str(rI.numerator), str(rI.denominator), str(rJ.numerator),
                                   str(rJ.denominator)])
        if (index + turn) % 37 == 0:
            kappas = (math.ldexp(1.0, min(level - n - 3, 1000)), math.ldexp(1.0, min(level - 5, 1000)))
            for which, d in enumerate((data, GASKET.corner_level_data(world, level))):
                rows = GASKET.level_rows(world, level, d, *kappas, False)
                assert len(rows) == sphere.LEVEL_ROWS and all(len(row) == 4 for row in rows)
                entry["rows"].append([level, which, vbits(kappas), [bits(x) for row in rows for x in row]])
        spread = [(1, 3), (1, 4), (1, 6), (3, 6), (7, 6), (1, 12), (5, 9), (1, 40), (1, 1), (3, 5), (1, 5), (1, 8), (1, 7), (3, 8)]
        for q in range(3):
            m, s = spread[(index + turn + q * 3) % len(spread)]
            k = n - level - s
            extent = Fraction(m) * Fraction(2) ** k
            answer = GASKET.uniform_exact(world, level, extent)
            if -1000 < k < 1000:
                assert GASKET.uniform_exact(world, level, math.ldexp(float(m), k)) == answer
            code = uniform_code(answer, level)
            up = rI + rJ < 1
            if code >= 2:
                assert (code == 3) == up
            entry["uniform"] += [level, m, k, code]
            e = Fraction(m, 1 << s)
            fS = rI + rJ - math.floor(rI + rJ)
            nearest = min(abs(rI - Fraction(1, 2)), abs(rJ - Fraction(1, 2)), abs(fS - Fraction(1, 2)))
            count("the gasket's views", ("mixed", "uncut", "dim", "bright")[code] + (", too big" if e >= Fraction(1, 8) else
                  ", a middle line just in reach" if nearest == 4 * e else ", up" if up else ", down"))
    return entry


gasket, gasket_corner = [], []
for level in list(range(0, 30)) + [60, 61, 200, 1100, 1101, 1400]:
    data = GASKET.corner_level_data(None, level)
    assert data["cell"] is None and data["colors"] == motifs.hole_colors(level)
    gasket_corner.append([level, word_bits(data["words"]), whole(data["to_corner"])])
turn = 0
for n in (0, 1, 2, 3, 4):
    N = 1 << n
    for i in range(N + 1):
        for j in range(i + 1):
            if N - i - j >= i:
                turn += 1
                gasket.append(gasket_world(n, i, j, list(range(0, n + 4)) + ([n + 30] if turn % 4 == 0 else []), turn))
for n in (10, 60, 200, 1100):
    N = 1 << n
    anchors = [(0, 0), (N // 2, 0), (N // 3, N // 3), (1, 0), (1, 1), (3, 2), (N // 4, N // 8 + 1), (N // 2 - 1, 1),
               (N // 3, 5), (N // 4, N // 4), (N // 4 + N // 16, N // 8 + N // 32), (N // 8 * 3 - 1, N // 4 - 1),
               (N // 4 + 1, N // 8)]
    for _ in range(6):
        j = rng.randrange(N // 3 + 1)
        anchors.append((rng.randrange(j, (N - j) // 2 + 1), j))
    for k, (i, j) in enumerate(anchors):
        if n in (200, 1100) and k % 3 == 2 or n == 1100 and k % 2:
            continue
        turn += 1
        near = [0, 1, 2, 3, 4, 5, n // 2, n - 4, n - 3, n - 2, n - 1, n, n + 1, n + 2, n + 21]
        levels = sorted(set([level for q, level in enumerate(near) if n < 60 or (q + k) % 2 == 0]
                            + [rng.randrange(0, n + 1) for _ in range(3)] + ([n + 300] if k % 5 == 0 else [])))
        gasket.append(gasket_world(n, i, j, levels, turn))

# ----- levels below what a function is made for: which it refuses (raises) -----
refused = []
cube_worlds = (sphere.World(3, [8, 5, 2], 1.0), sphere.World(3, [8, 8, 2], 1.0))
ico_world = sphere_ico.IcoWorld(3, (tuple(chart.ICO_FACES[0]), [5, 2, 1]), 1.0)
asks = {
    "carpet level_data": lambda level, world: CARPET.level_data_exact(cube_worlds[world], level),
    "carpet corner_level_data": lambda level, world: CARPET.corner_level_data(cube_worlds[world], level),
    "carpet uniform": lambda level, world: CARPET.uniform_exact(cube_worlds[world], level, Fraction(1, 1 << 20)),
    "carpet cuts": lambda level, world: CARPET.cuts(cube_worlds[world], level),
    "gasket level_data": lambda level, world: GASKET.level_data_exact(ico_world, level),
    "gasket corner_level_data": lambda level, world: GASKET.corner_level_data(ico_world, level),
    "gasket uniform": lambda level, world: GASKET.uniform_exact(ico_world, level, Fraction(1, 1 << 20)),
    "gasket cuts": lambda level, world: GASKET.cuts(ico_world, level),
}
for name, ask in asks.items():
    for level in (-3, -1, 0, 1):
        for world in (0, 1) if name.startswith("carpet") else (0,):
            try:
                ask(level, world)
                raised = False
            except (ValueError, ZeroDivisionError):
                raised = True
            refused.append([name, level, world, raised])
            count("refused", raised)

with open(out, "w") as f:
    json.dump({"about": __doc__.strip().splitlines()[0], "constants": constants, "defines": defines, "reach": reach,
               "hsv": hsv, "linear": linear, "hole": hole, "words": words, "zones": zones, "carpet": carpet,
               "carpet_corner": carpet_corner, "gasket": gasket, "gasket_corner": gasket_corner, "refused": refused}, f,
              separators=(",", ":"))
for kind, counts in tally.items():
    print(f"{kind}: " + ", ".join(f"{what} {n}" for what, n in sorted(counts.items())))
print(f"{len(zones)} zones, {len(carpet)} cube worlds ({sum(len(w['levels']) for w in carpet)} levels, "
      f"{sum(len(w['uniform']) for w in carpet) // 5} views, {sum(len(w['cuts']) for w in carpet) // 2} counts), "
      f"{len(gasket)} icosahedron worlds ({sum(len(w['levels']) for w in gasket)} levels, "
      f"{sum(len(w['uniform']) for w in gasket) // 4} views)")
print(f"{out}: {os.path.getsize(out)} bytes")
