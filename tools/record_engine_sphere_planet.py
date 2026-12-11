"""Golden vectors for the engine's planet under the sphere maps' motifs (engine planet.rs, and the plans' planet handoff
in sphere_plan's Plan and sphere_ico's IcoPlan), from the add-on's Python (planet.py's handoff_level(), view_tiles() and
Planet.uniforms(); sphere.py's Plan given a planet and a handoff): for worlds of each layout from the globe down past
2^1000, under each motif (the Sierpinski motifs and the stars), with pyramids of two geometries (the Blue Marble's,
tools/make_planet.py's 225-texel tiles 6 x 3 at level 0 in 7 levels, and one of 256-texel tiles 2 x 1 in 12 levels,
whose handoffs come out at whole powers of 2 where only the arithmetic's order decides the level) and a few handoffs,
the plan of a few cameras over each (where the motif starts, the levels drawn, the finest, the base color and the count
of cut-outs above the levels drawn, whether the planet is under them, the level buffer's rows) and the planet's rows of
the sphere buffer; and the tiles a few views need (view_tiles(): the globe whole, over a place at a few heights, a
pole, longitude 180, deep down).

    <Blender's python> -I tools/record_engine_sphere_planet.py vectors/engine/sphere_planet.json [<a built core's folder>]

Floats are kept as their 64 bits (float32 rows as their 32, 8 hex digits each), whole numbers as decimal strings. A
level's rows (level_buffer()'s, LEVEL_ROWS of 4) are kept as tools/record_engine_sphere_sierpinski_plan.py keeps them:
the first row of each level drawn by the plan, the rest by the world and motif (the same for every plan of the world),
each checked here to be what the add-on's rows hold. The pyramids are their geometry alone: none of their files is
read.
"""
import importlib, json, math, os, random, struct, sys, types
from types import SimpleNamespace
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
planets = importlib.import_module("eternal_return.planet")
import numpy as np
np.seterr(all="ignore")

bits = lambda x: struct.unpack("<Q", struct.pack("<d", float(x)))[0]
bits32 = lambda x: struct.unpack("<I", struct.pack("<f", float(x)))[0]
hex32 = lambda xs: "".join("%08x" % bits32(x) for x in xs)
vbits = lambda v: [bits(x) for x in np.asarray(v, dtype=float).reshape(-1)]
rng = random.Random(20261204)


def pyramid(tile, columns, rows, levels):
    """A pyramid's geometry as planet.Pyramid works it out from its planet.json (no files)"""
    p = SimpleNamespace(T=tile, columns=columns, rows=rows, levels=levels, size=tile + 2, finest=levels - 1)
    p.tau = p.columns * p.T / (2.0 * math.pi)
    p.finest_texel = 1.0 / (p.tau * 2.0 ** p.finest)
    return p


PYRAMIDS = {"bmng": pyramid(225, 6, 3, 7), "pow2": pyramid(256, 2, 1, 12)}
# The add-on's atlas's slots each way (planet.Planet.across for the Blue Marble's tiles)
ACROSS = planets.ATLAS_SIZE // PYRAMIDS["bmng"].size
MOTIFS = {"cube": {"sierpinski": motifs.CARPET, "stars": sphere.CUBE_STARS},
          "ico": {"sierpinski": motifs.GASKET, "stars": ico.STARS}}


def planet_rows(plan, p, bias):
    """Planet.uniforms() for the plan, a Planet of pyramid p (its atlas ACROSS slots each way), as float32 bits"""
    fake = SimpleNamespace(pyramid=p, across=ACROSS)
    rows = planets.Planet.uniforms(fake, plan.on_planet, plan.world.n, bias)
    return hex32([sphere.clamp32(v) for row in rows for v in row])


def level_heads_of(plan, level_rows):
    """level_buffer()'s rows of each level drawn, as the add-on fills them: the first row of each (float32 bits, hex),
    returned; the rest kept by the level in level_rows, checked to be the same as before where it was kept already"""
    anchor, corner = plan.charts.anchor, plan.charts.corner
    sign = plan.world.chart_sign
    data = np.zeros((len(plan.levels), sphere.LEVEL_ROWS, 4), np.float32)
    for i, (level, d) in enumerate(zip(plan.levels, plan.data)):
        kappas = (sign * math.ldexp(1.0, anchor.e_delta + level), sign * math.ldexp(1.0, corner.e_delta + level))
        rows = plan.motif.level_rows(plan.world, level, d, *kappas, level >= plan.fine_from)
        for k, row in enumerate(rows):
            data[i, k] = [sphere.clamp32(v) for v in row]
        rest = hex32(data[i, 1:].reshape(-1))
        # (the stars' rows 1 on depend on whether the level is fine: kept by both)
        key = "%d %d" % (level, level >= plan.fine_from)
        assert level_rows.setdefault(key, rest) == rest, (level, "the level's rows")
    return hex32(data[:, 0].reshape(-1))


def plan_json(layout, motif, world, camera, pixel_angle, clip_end, p, handoff, level_rows):
    case = {"camera": vbits(camera), "pixel_angle": bits(pixel_angle), "clip_end": bits(clip_end), "motif": motif,
            "pyramid": p, "handoff": bits(handoff)}
    planet = SimpleNamespace(pyramid=PYRAMIDS[p])
    try:
        plan = sphere.Plan(world, camera, pixel_angle, clip_end, MOTIFS[layout][motif], planet, handoff)
        heads = level_heads_of(plan, level_rows)
    except Exception as error:
        case["none"] = type(error).__name__
        return case
    case.update({
        "finest": plan.finest, "fine_from": plan.fine_from, "first": plan.first, "levels": plan.levels,
        "base": vbits(plan.base), "base_cuts": plan.base_cuts, "on_planet": bool(plan.on_planet),
        "newton": list(plan.newton), "level_heads": heads,
        "handoff_level": planets.handoff_level(world, MOTIFS[layout][motif], PYRAMIDS[p], handoff),
        "planet_rows": planet_rows(plan, PYRAMIDS[p], 0.5),
    })
    return case


def told(layout, world, about, handoffs):
    """A world's plans over a planet: from a few heights over the anchor's point (one of them off to the side), for
    each motif, pyramid and handoff given"""
    rho = world.rho
    nA = world.normal()
    e1 = np.cross(nA, (1.0, 0.0, 0.0) if abs(nA[0]) < 0.9 else (0.0, 1.0, 0.0))
    e1 /= np.linalg.norm(e1)
    entry = dict(about, rho=bits(rho), text=world.text(), plans=[], level_rows={"sierpinski": {}, "stars": {}})
    for height, aside, rows in ((0.3, 0.0, 540), (3.0, 0.4, 1080), (40.0, 0.0, 2160), (2000.0, 0.0, 1080)):
        camera = height * rho * nA + aside * height * rho * e1
        pixel_angle = 2.0 * math.tan(math.radians(75.0) / 2.0) / rows
        for motif in ("sierpinski", "stars"):
            for p, handoff in handoffs:
                entry["plans"].append(plan_json(layout, motif, world, camera, pixel_angle, 1.0e4 * max(height * rho, 1.0),
                                                p, handoff, entry["level_rows"][motif]))
    return entry


# ----- the worlds: the cube's n and anchor, the icosahedron's n, face and weights (as the Sierpinski plans') -----

N10, N20, N30, N60, N1100 = (1 << n for n in (10, 20, 30, 60, 1100))
BOTH = (("bmng", 2.0), ("pow2", 2.0))
MORE = (("bmng", 2.0), ("bmng", 0.5), ("bmng", 16.0), ("pow2", 2.0), ("pow2", 1.0), ("bmng", 0.0), ("bmng", -1.0))
cube_cases = [
    (0, (1, 0, 0), 1.0, MORE), (3, (8, 2, -1), 1.0, BOTH), (6, (64, 21, -10), 0.37, BOTH),
    # The face's middle (cut out at every level: the count above the handoff matters), anywhere, an edge
    (10, (N10, 0, 0), 1.0, MORE), (10, (N10, 341, -204), 1.0, BOTH), (14, (1 << 14, 5461, 3), 1.0, BOTH),
    (20, (N20, 3, 7), 1.0, MORE), (20, (N20, N20 - 1, 0), 1.0, BOTH), (20, (N20, N20 >> 1, -(N20 >> 2)), 1.0, BOTH),
    (30, (N30 - 2, N30, -(N30 - 3)), 1.0, BOTH), (30, (N30 // 3, -(N30 // 5), N30), 0.37, BOTH),
    (60, (N60, 5, (N60 >> 7) + 3), 1.0, BOTH), (1100, (N1100, 12345, 678), 1.0, BOTH),
]
cube = []
for n, A, rho, handoffs in cube_cases:
    world = sphere.World(n, list(A), rho)
    cube.append(told("cube", world, {"n": n, "A": [str(c) for c in A]}, handoffs))

FACES = chart.ICO_FACES
ico_cases = [
    (0, 7, (0, 0, 1), 1.0, MORE), (3, 5, (5, 3, 0), 0.37, BOTH), (6, 0, (22, 21, 21), 1.0, BOTH),
    (10, 3, (342, 341, 341), 1.0, MORE), (10, 2, (400, 300, 324), 1.0, BOTH),
    (20, 4, (N20 - 2 * (N20 // 3), N20 // 3, N20 // 3), 1.0, MORE), (20, 16, (N20 - 1, 0, 1), 1.0, BOTH),
    (30, 11, (N30 - 5, 3, 2), 0.37, BOTH), (60, 6, (N60 // 7, N60 // 5, N60 - N60 // 7 - N60 // 5), 1.0, BOTH),
    (1100, 0, (N1100 >> 1, N1100 >> 1, 0), 1.0, BOTH),
]
icos = []
for n, face, weights, rho, handoffs in ico_cases:
    world = ico.IcoWorld(n, (tuple(FACES[face]), list(weights)), rho)
    icos.append(told("ico", world, {"n": n, "face": list(FACES[face]), "weights": [str(w) for w in weights]}, handoffs))


# ----- the tiles views need: the sphere as numbers (normal, kappa, rho, n), a camera and its rays -----

def unit(v):
    v = np.asarray(v, dtype=float)
    return v / np.linalg.norm(v)


def latlon(lat, lon):
    lat, lon = math.radians(lat), math.radians(lon)
    return np.array([math.cos(lat) * math.cos(lon), math.cos(lat) * math.sin(lon), math.sin(lat)])


def view(name, p, n, rho, normal, height, looks, north, fov, size, bias=0.5):
    """A view from height map units over the anchor's point (its normal) looking along looks (then up toward north),
    fov degrees across, size pixels, on a sphere of radius rho 2^n: view_tiles()'s answer"""
    normal = unit(normal)
    kappa = 1.0 / math.ldexp(rho, n) if n < 1000 else 0.0
    camera = height * normal
    f = unit(looks)
    r = unit(np.cross(f, north))
    u = np.cross(r, f)
    across = math.tan(math.radians(fov) / 2.0)
    upward = across * size[1] / size[0]
    M = np.stack([r * across, u * upward, f], axis=1)
    pixel = (2.0 / size[0], 2.0 / size[1])
    tiles = planets.view_tiles(PYRAMIDS[p], camera, normal, kappa, rho, n, M, pixel, bias)
    return {"name": name, "pyramid": p, "n": n, "rho": bits(rho), "normal": vbits(normal), "kappa": bits(kappa),
            "camera": vbits(camera), "rays": vbits(M), "pixel_size": vbits(pixel), "bias": bits(bias),
            "tiles": [list(t) for t in tiles]}


EARTH_KM = 6371.0
views = []
# The whole globe from 3 radii out, looking at its center, over Africa and over the date line
for lat, lon in ((20.0, 0.0), (10.0, 180.0), (-60.0, 100.0)):
    nA = latlon(lat, lon)
    views.append(view(f"globe {lat:g} {lon:g}", "bmng", 0, 1.0, nA, 2.0, -nA, (0.0, 0.0, 1.0), 75.0, (1280, 720)))
# Over the Nile's delta at 300, 30 and 3 km (N = 2^10 units, rho so the radius is 1), looking 40 degrees down to the
# north, and straight down
nA = latlon(30.5, 31.2)
north = unit(np.array([0.0, 0.0, 1.0]) - nA * nA[2])
for km in (300.0, 30.0, 3.0):
    h = km / EARTH_KM
    for down, pitch in (("40", 40.0), ("down", 89.0)):
        looks = math.cos(math.radians(pitch)) * north - math.sin(math.radians(pitch)) * nA
        for p in ("bmng", "pow2"):
            views.append(view(f"nile {km:g} km {down} {p}", p, 10, 1.0 / 1024.0, nA, h, looks, nA, 75.0, (1280, 720)))
# Near the north pole (the pole guard), across longitude 180 low, a headset's eye's size and bias 0
for name, lat, lon, km in (("pole", 89.5, 30.0, 200.0), ("date line", -12.0, 179.9, 50.0)):
    nA = latlon(lat, lon)
    east = unit(np.cross((0.0, 0.0, 1.0), nA))
    looks = math.cos(math.radians(35.0)) * east - math.sin(math.radians(35.0)) * nA
    views.append(view(name, "bmng", 8, 1.0 / 256.0, nA, km / EARTH_KM, looks, nA, 90.0, (2064, 2208), 0.0))
# Deep: a world 2^40 units across, the drone a few units up (every level the finest)
nA = latlon(-33.9, 18.4)
views.append(view("deep", "bmng", 40, 1.0, nA, 6.0, -nA + 0.3 * unit(np.cross(nA, (0, 0, 1))), (0.0, 0.0, 1.0), 75.0, (1280, 720)))

constants = {"PAGE": planets.PAGE, "POLE_GUARD": bits(planets.POLE_GUARD), "GRID": list(planets.GRID),
             "ACROSS": ACROSS,
             "pyramids": {k: {"tile": p.T, "columns": p.columns, "rows": p.rows, "levels": p.levels,
                              "tau": bits(p.tau), "finest_texel": bits(p.finest_texel)} for k, p in PYRAMIDS.items()},
             "level_shift": {"cube": sphere.World.level_shift, "ico": ico.IcoWorld.level_shift},
             "unit_angle": {"cube": bits(sphere.World.unit_angle), "ico": bits(ico.IcoWorld.unit_angle)}}
with open(out, "w") as f:
    json.dump({"about": __doc__.strip().splitlines()[0], "constants": constants, "cube": cube, "ico": icos,
               "views": views}, f, separators=(",", ":"))
for layout, worlds in (("cube", cube), ("ico", icos)):
    tally = {}
    for w in worlds:
        for p in w["plans"]:
            key = "none" if "none" in p else "on the planet" if p["on_planet"] else "covered (cuts %d)" % p["base_cuts"]
            tally[key] = tally.get(key, 0) + 1
            if "none" not in p and p["levels"]:
                tally["with levels"] = tally.get("with levels", 0) + 1
    print(f"{layout}: {len(worlds)} worlds", tally)
print(f"{len(views)} views, {sum(len(v['tiles']) for v in views)} tiles")
print(f"{out}: {os.path.getsize(out)} bytes")
