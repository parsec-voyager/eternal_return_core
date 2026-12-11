"""Golden vectors for the engine's sphere_plan module (what a cube sphere map's floor shader is given, for the stars
motif, the CPU side), from the add-on's Python (sphere.py): for worlds from the globe down past 2^1000, the stars'
level data and uniform answers, the point below and its lattice points, newton_steps, and for a few cameras over each
the Plan (the levels drawn, the finest, the base color, the Newton steps, the extent, the walls) and the rows of the
two uniform buffers the shader reads.

    <Blender's python> -I tools/record_engine_sphere_plan.py vectors/engine/sphere_plan.json <a built core's folder>

Floats are kept as their 64 bits (float32 rows as their 32), complex numbers as [real, imaginary], whole numbers as
decimal strings, fractions as "numerator/denominator". values_buffer() and level_buffer() want a GPU: their rows are
filled here by the same code, as tools/sphere_shader_fixture.py does.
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
sphere = importlib.import_module("eternal_return.sphere")
chart = importlib.import_module("eternal_return.sphere_chart")
import numpy as np
np.seterr(all="ignore")

bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
bits32 = lambda x: struct.unpack("<I", struct.pack("<f", float(x)))[0]
hex32 = lambda xs: "".join("%08x" % bits32(x) for x in xs)
cbits = lambda z: [bits(complex(z).real), bits(complex(z).imag)]
vbits = lambda v: [bits(x) for x in np.asarray(v, dtype=float).reshape(-1)]
frac = lambda x: f"{Fraction(x).numerator}/{Fraction(x).denominator}"
rng = random.Random(20261204)
STARS = sphere.CUBE_STARS


def unit():
    v = np.array([rng.gauss(0, 1) for _ in range(3)])
    return v / np.linalg.norm(v)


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
    return P


def deltas_for(world, off):
    """Offsets (floats) to points of the cube near the anchor, each moved by off along the face (so that none is halfway
    between two points of any lattice, where a rounding would pick the nearest)"""
    N, A = world.N, world.A
    face = max(range(3), key=lambda i: abs(A[i]) == N)
    u, v = [i for i in range(3) if i != face]
    reach = min(N, 64)
    result = []
    for du, dv in ((0, 0), (1, 0), (-2, 3), (0.5, -0.75), (2.25, 0.125), (-reach, reach // 4), (reach / 2, -reach)):
        P = list(A)
        P[u] += Fraction(du) + Fraction(off[0])
        P[v] += Fraction(dv) + Fraction(off[1])
        result.append([float(p - a) for p, a in zip(on_cube(N, P), A)])
    return result


def unfrac(x):
    return frac(x)


def color(value):
    if value is None:
        return "mixed"
    if value is False:
        return "uncut"
    return vbits(value)


def level_json(world, level):
    """A level's data: its words as float32 bits (hex), parities, and the corner's offset in cells"""
    d = sphere.level_data_exact(world, level)
    return {"words": hex32(d["words"]), "parity": list(d["parity"]), "corner": vbits(d["corner"])}


def rows_of(plan, camera, pixel_size, fog, sun, tiles, behind):
    """values_buffer()'s rows, as it fills them (without its GPU buffer), as float32 bits"""
    world = plan.world
    rows = {
        "uCamera": (*camera, world.kappa),
        "uNormal": (*plan.normal, world.rho),
        "uWalls": (*[sphere.clamp32(s) for s in plan.walls], 0.0),
        "uCornerOffset": (*[sphere.clamp32(s) for s in plan.charts.m_corner], 0.0),
        "uBase": (*sphere.srgb_to_linear(plan.base), float(len(plan.levels))),
        "uFog": fog[0], "uAir": fog[1], "uUp": fog[2], "uHaze": fog[3], "uClearAir": fog[4],
        "uSun": (*sun, 0.0),
        "uPixelSize": (*pixel_size, 0.0, 0.0),
        "uTiles": tuple(float(v) for v in tiles),
        "uMotif": (float(plan.base_cuts), 1.0, 1.0 if behind else 0.0, 0.0),
        "uPlanet": (0.0, 0.0, 0.0, 0.0),
        "uPlanetGrid": (1.0, 1.0, 1.0, 1.0),
    }
    for i, row in enumerate(sphere.reference_rows(plan.charts.anchor, plan.newton[0])):
        rows[f"uRefA{i}"] = row
    for i, row in enumerate(sphere.reference_rows(plan.charts.corner, plan.newton[1])):
        rows[f"uRefC{i}"] = row
    data = np.zeros((len(sphere.SPHERE_ROWS), 4), np.float32)
    for i, name in enumerate(sphere.SPHERE_ROWS):
        data[i] = [sphere.clamp32(v) for v in rows[name]]
    return hex32(data.reshape(-1))


def level_heads_of(plan, level_data):
    """level_buffer()'s first row of each level drawn (float32 bits, hex): the rest of a level's rows are made of its
    level data (checked here against the buffer the add-on fills, so that the vectors keep only the data once)"""
    anchor, corner = plan.charts.anchor, plan.charts.corner
    sign = plan.world.chart_sign
    data = np.zeros((len(plan.levels), sphere.LEVEL_ROWS, 4), np.float32)
    for i, (level, d) in enumerate(zip(plan.levels, plan.data)):
        kappas = (sign * math.ldexp(1.0, anchor.e_delta + level), sign * math.ldexp(1.0, corner.e_delta + level))
        rows = plan.motif.level_rows(plan.world, level, d, *kappas, level >= plan.fine_from)
        for k, row in enumerate(rows):
            data[i, k] = [sphere.clamp32(v) for v in row]
        mine = level_data.setdefault(str(level), level_json(plan.world, level))
        assert hex32(data[i, 1:4].reshape(-1)) == mine["words"], (level, "words")
        assert [int(x) for x in data[i, 4, :2]] == mine["parity"][:2], (level, "parity")
        assert hex32(data[i, 4, 2:]) == hex32(np.array([struct.unpack("<d", struct.pack("<Q", b))[0] for b in mine["corner"]])), (level, "corner")
        assert data[i, 0, 2] == mine["parity"][2] and not data[i, 5].any(), (level, "row 0")
    return hex32(data[:, 0].reshape(-1))


def plan_json(world, camera, pixel_angle, clip_end, frames, level_data, brief=False):
    case = {"camera": vbits(camera), "pixel_angle": bits(pixel_angle), "clip_end": bits(clip_end)}
    try:
        plan = sphere.Plan(world, camera, pixel_angle, clip_end, STARS)
        anchor, corner = plan.charts.anchor, plan.charts.corner
        heads = level_heads_of(plan, level_data)
    except Exception as error:
        case["none"] = type(error).__name__
        return case
    case.update({
        "height": bits(plan.height), "extent": bits(plan.extent), "finest": plan.finest, "fine_from": plan.fine_from,
        "first": plan.first, "levels": plan.levels, "base": vbits(plan.base), "base_cuts": plan.base_cuts,
        "on_planet": bool(plan.on_planet), "newton": list(plan.newton), "walls": vbits(plan.walls),
        "m_corner": vbits(plan.charts.m_corner), "e_delta": [anchor.e_delta, corner.e_delta],
    })
    if not brief:
        case.update({
            "reference_anchor": vbits(sphere.reference_rows(anchor, plan.newton[0])),
            "reference_corner": vbits(sphere.reference_rows(corner, plan.newton[1])),
            "level_heads": heads,
        })
    # The sphere's rows for a few frames' other inputs: a calm one (fog zeros, as the fixture) and one with big fog
    # numbers (clamped), infinities and NaN (1e30 in the add-on's clamp32)
    sun = unit()
    calm = [(0.0,) * 4] * 5
    wild = [(rng.uniform(-1, 1), 1e31, -2e32, float("inf")), (float("nan"), 0.5, 1e-3, 7.0), (1.0, 2.0, 3.0, 4.0),
            (-1e30, 1e30, 5e29, -5e29), (0.1, 0.2, 0.3, float("-inf"))]
    case["frames"] = []
    for fog, behind, tiles in ((calm, False, (960.0, 540.0, 0.0, 0.0)), (wild, True, (1920.0, 1080.0, 8.0, 3.0)))[:frames]:
        size = (2.0 / tiles[0], 2.0 / tiles[1])
        case["frames"].append({"pixel_size": vbits(size), "fog": vbits(np.array(fog, dtype=float)), "sun": vbits(sun),
                               "tiles": vbits(tiles), "behind": behind,
                               "rows": rows_of(plan, camera, size, fog, sun, tiles, behind)})
    return case


def told(n, A, rho, degenerate):
    world = sphere.World(n, A, rho)
    N = world.N
    nA = world.normal()
    e1 = np.cross(nA, (1.0, 0.0, 0.0) if abs(nA[0]) < 0.9 else (0.0, 1.0, 0.0))
    e1 /= np.linalg.norm(e1)
    entry = {"n": n, "A": [str(c) for c in A], "rho": bits(rho), "text": world.text(), "plans": [], "level_data": {},
             "uniform": [], "below": [], "newton": []}
    # The stars' level data, at the levels around the cube's face and past it
    for level in sorted({0, 1, 2, 5, n, n + 1, n + 7, n + 40}):
        entry["level_data"][str(level)] = level_json(world, level)
    # Whether a level is one color over a view of some size, from the coarsest levels to where a view spans a cell
    for level in sorted({0, 1, 2, 4, n // 2, n, n + 3, n + 12, n + 30}):
        for extent in (1e-300, 1e-9 * rho, 2.0 ** -20, 0.3 * rho, 40.0, 3.0e5):
            u = sphere.uniform(world, STARS, level, extent)
            entry["uniform"].append([level, bits(extent), color(u)])
    # The fewest Newton steps: for views of a few sizes round the point below, as Plan finds them
    points = sphere.placed(world, deltas_for(world, (0.137, -0.091)), 1.0)[0]
    for size in (1e-6, 1.0, 40.0, 1e5):
        ps = [points[k] + rho * size * nA * h for k, h in ((0, 0.25), (1, 1.0), (2, 3.0))] + [rho * size * unit() for _ in range(3)]
        m = sphere.surface_offset(world, np.array(ps), nA)
        guess = max(1e-300, float(np.max(np.linalg.norm(m, axis=-1))))
        charts, mf, _R, (D, corner) = sphere.inverse_from_guess(world, m, guess)
        entry["newton"].append({"m": vbits(m), "guess": bits(guess),
                                "anchor": sphere.newton_steps(charts.anchor, mf[~corner]),
                                "corner": sphere.newton_steps(charts.corner, mf[corner] - charts.m_corner) if corner.any() else None})
    # The point below and its lattice points
    ps = [points[k] + rho * h * nA for k, h in ((1, 0.25), (2, 0.0), (3, 3.0), (4, -0.125), (6, 1e-6))]
    ps += [rho * size * unit() for size in (0.3, 5.0)]
    for p in ps:
        try:
            below = sphere.Below(world, p)
        except (OverflowError, ValueError, ZeroDivisionError):
            continue
        case = {"p": vbits(p), "D": cbits(below.D), "unfold": [[int(x) for x in row] for row in below.unfold], "points": []}
        for step in (Fraction(1), Fraction(8), Fraction(1, 4), Fraction(1 << min(n, 12)) if n else Fraction(1)):
            P = below.lattice_point(step)
            case["points"].append([frac(step), [frac(c - a) for c, a in zip(P, A)]])
        entry["below"].append(case)
    # The plan, from a few heights over the anchor's point, one of them off to the side, and a few pictures
    for k, (height, aside, rows) in enumerate(((0.3, 0.0, 540), (6.0, 0.4, 540), (2000.0, 0.0, 2160), (1e7, 0.0, 1080))):
        camera = height * rho * nA + aside * height * rho * e1
        pixel_angle = 2.0 * math.tan(math.radians(75.0) / 2.0) / rows
        entry["plans"].append(plan_json(world, camera, pixel_angle, 1.0e4 * max(height * rho, 1.0), (0, 2, 1, 0)[k], entry["level_data"]))
    # Cameras and pictures that are no numbers, or none the sphere has: where the add-on raises and where it goes on
    angle = 2.0 * math.tan(math.radians(75.0) / 2.0) / 540
    for camera, pixel_angle, clip_end in () if not degenerate else (((math.nan, 0.0, 1.0), angle, 1e4), ((math.inf, 0.0, 0.0), angle, 1e4),
                                          (3.0 * rho * nA, math.nan, 1e4), (3.0 * rho * nA, 0.0, 1e4),
                                          (3.0 * rho * nA, angle, math.nan), (-0.5 * rho * nA + 0.3 * rho * e1, angle, 1e4)):
        entry["plans"].append(plan_json(world, np.array(camera), pixel_angle, clip_end, 0, entry["level_data"], True))
    return entry


worlds = []
for n, anchors, rhos in (
        (3, ((8, 2, -1), (8, 7, -4), (8, 8, 8)), (1.0, 0.37, 2.5)),
        (10, ((1024, 341, -204), (1000, 1024, 3), (1023, 1024, -1024)), (1.0, 0.37)),
        (20, ((1 << 20, 3, 7), (1 << 20, (1 << 20) - 1, 0), (-(1 << 20), (1 << 20), 1 << 20)), (1.0,)),
        (30, (((1 << 30) - 2, 1 << 30, -((1 << 30) - 3)), (0, -(1 << 30), 5), (1 << 30, 1 << 30, 1)), (1.0, 0.37)),
        (60, (((1 << 60) // 3, -(1 << 60), (1 << 60) // 5), ((1 << 60) - 1, 1 << 60, 1 << 59), (-(1 << 60) // 7, 1 << 60 >> 2, 1 << 60)), (1.0,)),
        (200, (((1 << 200) // 3 + 5, -(1 << 200), (1 << 200) // 5), (1 << 200, 1 << 200, 1 << 200)), (1.0,)),
        (1100, (((1 << 1100) // 3 + 5, -(1 << 1100), (1 << 1100) // 5), ((1 << 1100) - 1, 1 << 1100, -((1 << 1100) - 2)),
                (1 << 1100, 1 << 1099, 12345)), (1.0, 0.37))):
    for k, A in enumerate(anchors):
        worlds.append(told(n, list(A), rhos[k % len(rhos)], k == 0))

constants = {"FINE_LEVELS": sphere.FINE_LEVELS, "MAX_LEVELS": sphere.MAX_LEVELS, "COARSE": bits(sphere.COARSE),
             "GPU_NEWTON": sphere.GPU_NEWTON, "GPU_TERMS": sphere.GPU_TERMS, "NEWTON_ERROR": bits(sphere.NEWTON_ERROR),
             "LEVEL_ROWS": sphere.LEVEL_ROWS, "FINEST_PIXELS": bits(sphere.FINEST_PIXELS),
             "finest_footprint": bits(STARS.finest_footprint), "first_level": STARS.first_level, "name": STARS.name,
             "layout": STARS.layout, "base": vbits(STARS.base), "sphere_rows": list(sphere.SPHERE_ROWS),
             "defines": {name: bits(getattr(sphere, name)) for name in ("STAR", "S_HALF", "LINE", "GAP", "RING", "RING_DIAGONAL", "SUN_OUTER", "SUN_INNER", "FINEST_PIXELS")},
             "half_ring": bits(sphere.RING / 2), "star_half_width": bits(max(sphere.RING / 2, sphere.RING_DIAGONAL * math.sqrt(0.5))),
             "sun_points": bits(float(sphere.SUN_POINTS)),
             "square": [vbits(sphere.srgb_to_linear(c)) for c in sphere.SQUARE], "tip": [vbits(sphere.srgb_to_linear(c)) for c in sphere.TIP],
             "gold": vbits(sphere.srgb_to_linear(sphere.GOLD)), "sun": vbits(sphere.srgb_to_linear(sphere.SUN)),
             "corner_level_data": [[level] + [bits32(w) for w in sphere.corner_level_data(level)["words"]] + list(sphere.corner_level_data(level)["parity"]) for level in (0, 1, 7)],
             "sides": [[frac(lo), frac(hi), sphere.interval_side(lo, hi)] for lo, hi in
                       ((Fraction(-2), Fraction(-1, 2)), (Fraction(-1), Fraction(0)), (Fraction(0), Fraction(1)),
                        (Fraction(-1, 3), Fraction(1, 3)), (Fraction(1, 7), Fraction(2, 7)), (Fraction(-1), Fraction(-1)))]}
with open(out, "w") as f:
    json.dump({"about": __doc__.strip().splitlines()[0], "constants": constants, "worlds": worlds}, f, separators=(",", ":"))
tally = {}
for w in worlds:
    for p in w["plans"]:
        key = "none" if "none" in p else "plan"
        tally[key] = tally.get(key, 0) + 1
    for u in w["uniform"]:
        key = "uniform " + (u[2] if isinstance(u[2], str) else "color")
        tally[key] = tally.get(key, 0) + 1
print(f"{len(worlds)} worlds", tally)
print(f"{out}: {os.path.getsize(out)} bytes")
