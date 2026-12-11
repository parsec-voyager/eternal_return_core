"""Golden vectors for the engine's plans of the sphere maps' Sierpinski motifs (sphere_plan's Plan of the cube's binary
carpet, sphere_ico's IcoPlan of the icosahedron's Sierpinski globe), from the add-on's Python (sphere.py's Plan with
sphere_sierpinski's CARPET and GASKET, the motifs the add-on draws by default): for worlds of each layout from the globe
down past 2^1000, with anchors at face middles, edges, corners and anywhere, inside many levels' cut-outs and none, the
plan of a few cameras over each (the levels drawn, the finest, the base color and the count of cut-outs above the
levels drawn, the Newton steps, the extent, the walls) and the rows of the two uniform buffers the shader reads.

    <Blender's python> -I tools/record_engine_sphere_sierpinski_plan.py vectors/engine/sphere_sierpinski_plan.json <a built core's folder>

Floats are kept as their 64 bits (float32 rows as their 32, 8 hex digits each), whole numbers as decimal strings. A
level's rows (level_buffer()'s, LEVEL_ROWS of 4) are kept in three parts, each once: the first row of each level drawn
by the plan (the chart's steps to the level's cells: the plan's own), the next three by the world (the anchor's place
in the level's cells: the same for every plan of the world) and the last two, the level's colors, by the pattern's
index for the whole file (the same for every world); each part is checked here to be what the add-on's rows hold.
values_buffer() and level_buffer() want a GPU: their rows are filled here by the same code, as
record_engine_sphere_plan.py does.
"""
import importlib, json, math, os, random, struct, sys, types
out = sys.argv[1]
REPO = os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender"))
if len(sys.argv) > 2:
    sys.path.insert(1, sys.argv[2])
package = types.ModuleType("eternal_return")
package.__path__ = [os.path.join(REPO, "eternal_return")]
sys.modules["eternal_return"] = package
sphere = importlib.import_module("eternal_return.sphere")
ico = importlib.import_module("eternal_return.sphere_ico")
motifs = importlib.import_module("eternal_return.sphere_sierpinski")
chart = importlib.import_module("eternal_return.sphere_chart")
import numpy as np
np.seterr(all="ignore")

bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
bits32 = lambda x: struct.unpack("<I", struct.pack("<f", float(x)))[0]
hex32 = lambda xs: "".join("%08x" % bits32(x) for x in xs)
vbits = lambda v: [bits(x) for x in np.asarray(v, dtype=float).reshape(-1)]
rng = random.Random(20261206)
CARPET, GASKET = motifs.CARPET, motifs.GASKET
# The pattern's index of a level's colors: the carpet's level - 1, the gasket's level
INDEX = {"cube": lambda level: level - 1, "ico": lambda level: level}
colors = {}


def unit():
    v = np.array([rng.gauss(0, 1) for _ in range(3)])
    return v / np.linalg.norm(v)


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


def level_heads_of(plan, layout, level_rows):
    """level_buffer()'s rows of each level drawn, as the add-on fills them: the first row of each (float32 bits, hex),
    returned; the next three kept by the world in level_rows and the last two by the pattern's index in colors, each
    checked to be the same as before where it was kept already"""
    anchor, corner = plan.charts.anchor, plan.charts.corner
    sign = plan.world.chart_sign
    data = np.zeros((len(plan.levels), sphere.LEVEL_ROWS, 4), np.float32)
    for i, (level, d) in enumerate(zip(plan.levels, plan.data)):
        kappas = (sign * math.ldexp(1.0, anchor.e_delta + level), sign * math.ldexp(1.0, corner.e_delta + level))
        rows = plan.motif.level_rows(plan.world, level, d, *kappas, level >= plan.fine_from)
        assert len(rows) == sphere.LEVEL_ROWS
        for k, row in enumerate(rows):
            data[i, k] = [sphere.clamp32(v) for v in row]
        middle = hex32(data[i, 1:4].reshape(-1))
        assert level_rows.setdefault(str(level), middle) == middle, (level, "the anchor's place")
        last = hex32(data[i, 4:6].reshape(-1))
        index = str(INDEX[layout](level))
        assert colors.setdefault(index, last) == last, (level, "the colors")
        # The corner's data: what the shader reads of it, the same for every world
        corner_data = plan.motif.corner_level_data(plan.world, level)
        assert plan.corner_data[i] == corner_data, (level, "the corner's data")
    return hex32(data[:, 0].reshape(-1))


def plan_json(layout, world, camera, pixel_angle, clip_end, frames, references, level_rows, brief=False):
    case = {"camera": vbits(camera), "pixel_angle": bits(pixel_angle), "clip_end": bits(clip_end)}
    try:
        plan = sphere.Plan(world, camera, pixel_angle, clip_end, CARPET if layout == "cube" else GASKET)
        anchor, corner = plan.charts.anchor, plan.charts.corner
        heads = level_heads_of(plan, layout, level_rows)
    except Exception as error:
        case["none"] = type(error).__name__
        return case
    case.update({
        "height": bits(plan.height), "extent": bits(plan.extent), "finest": plan.finest, "fine_from": plan.fine_from,
        "first": plan.first, "levels": plan.levels, "base": vbits(plan.base), "base_cuts": plan.base_cuts,
        "on_planet": bool(plan.on_planet), "newton": list(plan.newton), "walls": vbits(plan.walls),
        "m_corner": vbits(plan.charts.m_corner), "e_delta": [anchor.e_delta, corner.e_delta], "level_heads": heads,
    })
    if references and not brief:
        case.update({
            "reference_anchor": vbits(sphere.reference_rows(anchor, plan.newton[0])),
            "reference_corner": vbits(sphere.reference_rows(corner, plan.newton[1])),
        })
    # The sphere's rows for a frame (fog zeros, as the shader's fixture), and one with big fog numbers (clamped),
    # infinities and NaN (1e30 in the add-on's clamp32), under 3D tiles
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


def told(layout, world, about, degenerate):
    """A world's plans: from a few heights over the anchor's point (one of them off to the side), and with degenerate,
    from cameras and pictures that are no numbers or none the sphere has (where the add-on raises and where it goes
    on)"""
    rho = world.rho
    nA = world.normal()
    e1 = np.cross(nA, (1.0, 0.0, 0.0) if abs(nA[0]) < 0.9 else (0.0, 1.0, 0.0))
    e1 /= np.linalg.norm(e1)
    entry = dict(about, rho=bits(rho), text=world.text(), plans=[], level_rows={})
    for k, (height, aside, rows) in enumerate(((0.3, 0.0, 540), (6.0, 0.4, 540), (2000.0, 0.0, 2160), (1e7, 0.0, 1080))):
        camera = height * rho * nA + aside * height * rho * e1
        pixel_angle = 2.0 * math.tan(math.radians(75.0) / 2.0) / rows
        entry["plans"].append(plan_json(layout, world, camera, pixel_angle, 1.0e4 * max(height * rho, 1.0), (0, 2, 0, 0)[k],
                                        k == 1, entry["level_rows"]))
    angle = 2.0 * math.tan(math.radians(75.0) / 2.0) / 540
    for camera, pixel_angle, clip_end in () if not degenerate else (((math.nan, 0.0, 1.0), angle, 1e4), ((math.inf, 0.0, 0.0), angle, 1e4),
                                          (3.0 * rho * nA, math.nan, 1e4), (3.0 * rho * nA, 0.0, 1e4),
                                          (3.0 * rho * nA, angle, math.nan), (-0.5 * rho * nA + 0.3 * rho * e1, angle, 1e4)):
        entry["plans"].append(plan_json(layout, world, np.array(camera), pixel_angle, clip_end, 0, False, entry["level_rows"], True))
    return entry


# ----- the cube's worlds: n and the anchor, a point of the cube's surface (its largest number N) -----

N10, N20, N30, N60, N200, N1100 = (1 << n for n in (10, 20, 30, 60, 200, 1100))
cube_cases = [
    (0, (1, 0, 0), 1.0), (0, (1, 1, 1), 0.37), (0, (1, 1, 0), 1.0),
    (3, (8, 2, -1), 1.0), (3, (8, 8, 8), 2.5), (3, (-1, 8, 0), 1.0),
    # The face's middle (cut out at every level, down to the unit lattice and past it), an edge, anywhere
    (10, (N10, 0, 0), 1.0), (10, (1000, N10, 3), 0.37), (10, (N10, 341, -204), 1.0),
    # By the middle (cut out at every coarse level), by an edge, on a level's middle lines
    (20, (N20, 3, 7), 1.0), (20, (N20, N20 - 1, 0), 1.0), (20, (N20, N20 >> 1, -(N20 >> 2)), 1.0),
    # By a cube corner, anywhere
    (30, (N30 - 2, N30, -(N30 - 3)), 1.0), (30, (N30 // 3, -(N30 // 5), N30), 0.37),
    (60, (N60 // 3, -N60, N60 // 5), 1.0), (60, (N60, 5, (N60 >> 7) + 3), 1.0),
    (200, (N200 // 3 + 5, -N200, N200 // 5), 1.0), (200, (N200, N200 - 5, 3), 1.0),
    (1100, (N1100 // 3 + 5, -N1100, N1100 // 5), 1.0), (1100, (N1100 - 1, N1100, -(N1100 - 2)), 0.37),
    (1100, (N1100, 12345, 678), 1.0),
]
cube = []
for k, (n, A, rho) in enumerate(cube_cases):
    world = sphere.World(n, list(A), rho)
    cube.append(told("cube", world, {"n": n, "A": [str(c) for c in A]}, k in (1, 9)))


# ----- the icosahedron's: n, a face (its corners' numbers in sphere_chart.ICO_FACES) and the anchor's weights -----

FACES = chart.ICO_FACES
ico_cases = [
    (0, 7, (0, 0, 1), 0.37), (0, 0, (1, 0, 0), 1.0),
    (3, 0, (3, 3, 2), 1.0), (3, 5, (5, 3, 0), 0.37), (3, 19, (6, 1, 1), 1.0),
    # The face's middle (in the middle triangle of level 0), an edge, a corner, anywhere
    (10, 3, (342, 341, 341), 1.0), (10, 9, (524, 500, 0), 0.37), (10, 14, (0, N10, 0), 1.0), (10, 2, (400, 300, 324), 1.0),
    # In the middle triangles of every coarse level (a third along both: the gasket's own fixed point), by an edge
    (20, 4, (N20 - 2 * (N20 // 3), N20 // 3, N20 // 3), 1.0), (20, 16, (N20 - 1, 0, 1), 1.0),
    (30, 2, (N30 // 3 + 1, N30 // 3, N30 - 2 * (N30 // 3) - 1), 1.0), (30, 11, (N30 - 5, 3, 2), 0.37),
    (60, 6, (N60 // 7, N60 // 5, N60 - N60 // 7 - N60 // 5), 1.0), (60, 18, (1, N60 - 2, 1), 2.5),
    (200, 10, (N200 // 3 + 5, N200 // 5, N200 - N200 // 3 - 5 - N200 // 5), 1.0),
    (200, 13, (N200 - N200 // 5 - N200 // 9 - 4, N200 // 5 + 3, N200 // 9 + 1), 1.0),
    (1100, 15, (N1100 // 3 + 5, N1100 // 5, N1100 - N1100 // 3 - 5 - N1100 // 5), 1.0),
    (1100, 17, (1 << 1000, 0, N1100 - (1 << 1000)), 0.37),
    (1100, 0, (N1100 >> 1, N1100 >> 1, 0), 1.0),
]
icos = []
for k, (n, face, weights, rho) in enumerate(ico_cases):
    world = ico.IcoWorld(n, (tuple(FACES[face]), list(weights)), rho)
    icos.append(told("ico", world, {"n": n, "face": list(FACES[face]), "weights": [str(w) for w in weights]}, k in (0, 9)))

constants = {
    "LEVEL_ROWS": sphere.LEVEL_ROWS, "MAX_LEVELS": sphere.MAX_LEVELS,
    "carpet": {"name": CARPET.name, "layout": CARPET.layout, "first_level": CARPET.first_level,
               "finest_footprint": bits(CARPET.finest_footprint), "base": vbits(CARPET.base)},
    "gasket": {"name": GASKET.name, "layout": GASKET.layout, "first_level": GASKET.first_level,
               "finest_footprint": bits(GASKET.finest_footprint), "base": vbits(GASKET.base)},
    "default": sphere.DEFAULTS["motif"],
}
with open(out, "w") as f:
    json.dump({"about": __doc__.strip().splitlines()[0], "constants": constants, "colors": colors, "cube": cube,
               "ico": icos}, f, separators=(",", ":"))
for layout, worlds in (("cube", cube), ("ico", icos)):
    tally = {}
    for w in worlds:
        for p in w["plans"]:
            if "none" in p:
                key = "none"
            elif p["base"] != vbits(CARPET.base):
                key = "covered (cuts %d)" % p["base_cuts"]
            else:
                key = "uncut base"
            tally[key] = tally.get(key, 0) + 1
    print(f"{layout}: {len(worlds)} worlds", tally)
print(f"{out}: {os.path.getsize(out)} bytes")
