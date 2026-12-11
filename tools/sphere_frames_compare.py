"""A sphere map's 3D frames levels as the Godot host drew them, of either layout, built again by the add-on's Python
(parts_sphere's SphereLattice and Pieces on the cube's chart, or on parts_ico's for the icosahedron, as the world's text
says) from what the host built each from: its world (text), level, reach and the camera it was asked for
(godot/tests/sphere_frames_flight.gd writes them with each picture: <map>_<shot>_frames.json, ErSphere.frames_drawn()).
For each level: the lattice point it's round (the key of the point below the camera's nearest, exactly), its posts and
beams, its unit (map units to one of its own, exactly) and where the point is in the map (the host's place in floats
against the Python's, near the anchor to float64's rounding of it, past it the host's float of the decimals the
Python's are: on the icosahedron unfolded from the placer's frame by the fold's floats, both), as
tools/record_engine_sphere_pieces.py and record_engine_sphere_ico_pieces.py build them. The host walks an
icosahedron's level ICO_TIE further than the radius it reports (frames.rs's ICO_TIE), and so does this.

    <Blender's python> -I -B tools/sphere_frames_compare.py <a built core's folder> <the map's .sphere.json> <frames json>...

The map's file gives the frames' pieces and rho; no Blender (the core's folder only for the add-on's imports: an
installed one is Blender's extensions' .local/lib/python3.13/site-packages).
"""
import importlib, json, math, os, struct, sys, types
import numpy as np

core_folder, map_path, files = sys.argv[1], sys.argv[2], sys.argv[3:]
sys.path.insert(1, core_folder)
REPO = os.environ.get("ETERNAL_RETURN", os.path.expanduser("~/workspaces/eternal_tide_blender"))
package = types.ModuleType("eternal_return")
package.__path__ = [os.path.join(REPO, "eternal_return")]
sys.modules["eternal_return"] = package
sphere = importlib.import_module("eternal_return.sphere")
sphere_ico = importlib.import_module("eternal_return.sphere_ico")
parts = importlib.import_module("eternal_return.parts")
parts_sphere = importlib.import_module("eternal_return.parts_sphere")
parts_ico = importlib.import_module("eternal_return.parts_ico")
np.seterr(all="ignore")
f64 = lambda b: struct.unpack("<d", struct.pack("<Q", int(b)))[0]
# The host's place of a point near the anchor, against the Python's: both round the same arithmetic in another order
NEAR = 1e-12
# How much further than its radius the host walks an icosahedron's level (frames.rs's ICO_TIE: a lattice point a whole
# radius away is in or out by the rounding of the flat icosahedron's irrational places, the walks' sums made in another
# order; half a cell further none is at the radius)
ICO_TIE = 0.5

the_map = json.load(open(map_path))
rho = float(the_map["rho"])
SETTINGS = {"pieces": the_map["frames"]["pieces"]}
SHAPE = parts.Shape(SETTINGS["pieces"])
# Each layout's world, chart and lattice, by the world's text's first word (the icosahedron's is its name)
LAYOUTS = {
    "cube": (sphere.World, parts_sphere.CUBE, parts_sphere.SPHERE, 0.0),
    sphere_ico.LAYOUT: (sphere_ico.IcoWorld, parts_ico.ICO, parts_ico.LATTICE, ICO_TIE),
}
levels = same = 0
problems = []
for path in files:
    drawn = json.load(open(path))
    for shown in drawn["shown"]:
        level, text = int(shown["level"]), shown["world"]
        at = f"{os.path.basename(path)} level {level} in {text}"
        if shown.get("camera") is None or shown.get("key") is None:
            problems.append(f"{at}: no camera or key (not a sphere's level)")
            continue
        levels += 1
        World, CHART, LATTICE, tie = LAYOUTS[sphere_ico.LAYOUT if text.split()[0] == sphere_ico.LAYOUT else "cube"]
        radius = math.inf if shown["radius"] is None else float(shown["radius"]) + tie
        world = World.from_text(text, rho)
        q = np.array([f64(b) for b in shown["camera"]])
        h = max(abs(float(sphere.height(world, q))), 1e-300)
        below = LATTICE.below(None, world, q)
        center = LATTICE.center(world, below, level)
        key = [str(int(c)) for c in center]
        pieces = parts_sphere.Pieces(CHART, world, level, center, radius, SETTINGS, SHAPE)
        posts, beams = int(np.sum(pieces.kinds == 0)), int(np.sum(pieces.kinds == 1))
        origin = pieces.origin(LATTICE.placer(world, h))
        kind = "near" if isinstance(origin, np.ndarray) else "exact"
        python = np.array([float(c) for c in origin])
        host = np.array([f64(b) for b in shown["origin"]])
        size = max(float(np.max(np.abs(python))), 1e-300)
        off = float(np.max(np.abs(host - python))) / size if np.all(np.isfinite(python)) else (0.0 if np.array_equal(host, python) else math.inf)
        scale = pieces.scale(rho)
        found = []
        if key != shown["key"]:
            found.append(f"the lattice point {shown['key']} where the Python's is {key}")
        if (posts, beams) != (int(shown["posts"]), int(shown["beams"])):
            found.append(f"{shown['posts']} posts {shown['beams']} beams where the Python's has {posts} and {beams}")
        if f64(shown["scale"]) != scale:
            found.append(f"its unit {f64(shown['scale'])!r} where the Python's is {scale!r}")
        if not off <= NEAR:
            found.append(f"its point at {host.tolist()} where the Python's is at {python.tolist()} ({kind}, {off:.1e} of its size off)")
        print(f"{at}: radius {radius}, key {'/'.join(key)}, {posts} posts {beams} beams, point {kind} "
              f"({off:.1e} of its size off){': ' + '; '.join(found) if found else ''}")
        if found:
            problems.append(f"{at}: {'; '.join(found)}")
        else:
            same += 1
print(f"{same} of {levels} levels the same as the add-on's Python builds them")
for problem in problems:
    print("DIFFERS:", problem)
sys.exit(1 if problems or levels == 0 else 0)
