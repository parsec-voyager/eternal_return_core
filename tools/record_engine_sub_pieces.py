"""Golden vectors for the engine's sub_pieces module (a substitution map's 3D frames level built round the lattice point
below the drone, in one call: sub_pieces::build), from the add-on's Python (parts_substitution: SubstitutionPieces on the
tiles surface_substitution.tiles() gives it, and what SubstitutionLattice says of the levels) on the arguments of builds
recorded in flight (the add-on's tools/probes/record_calls.py: each built_pieces call carries its world, the map's faces,
the build's center, radius, settings and shape).

    <Blender's python> -I tools/record_engine_sub_pieces.py [--smooth] vectors/engine/sub_pieces.json <a built core's folder> [<the recorded calls' folder>]

With --smooth, the cases of the smooth monkey (vectors/engine/sub_pieces_smooth.json, on the map map_monkey_penrose.json): the 8
builds recorded in flight (near_tile_monkey_penrose: worlds n 0 to 93) and two whole levels, the plane's synthetic worlds left out.

No Blender, and no level stored (they're tens of thousands of tiles): each build's level is cut anew from the faces down by
the Python's own store (State, tiles(): the engine's Levels::tiles is held to it by levels.json), as pieces_job() gives it
to the build, and the level as it went in is written (engine_maps.summary(), to check the engine cut the same one). Whole
levels (infinite radius: a shallow level's first build) are cut by level_zero() and level_below() as the add-on cuts them.
The core's kernels (lattice_near(), the lay-out) are the add-on's as flown: they are held to the Python's own by near.json
and layout.json; what is new here is what holds them together.

Each map's lattice tables (the girih mesh's frames and gluings, the rhomb mesh's sides) are written as a hash of every
number, for the engine to make its own from the map's file (the map files gain "turn" and "first" for a clipped map:
tools/engine_maps.py). Each build's answer: how many posts and beams, the lattice rows they stand on (a hash in order),
the corner built round (its row, face and ring offset, its place in the map), every piece's sums and a sample of
pieces with all their numbers. Floats as their 64 bits, whole numbers of any size in decimal.
"""
import importlib, json, math, os, struct, sys, types
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import engine_maps
from engine_maps import B, bits, I

SMOOTH = sys.argv[1] in ("--smooth", "--smooth-darb")
DARB = sys.argv[1] == "--smooth-darb"   # the smooth Darb torus (Loop's chart on triangles) in place of the monkey
if SMOOTH:
    del sys.argv[1]
out, core_folder = sys.argv[1], sys.argv[2]
recorded = sys.argv[3] if len(sys.argv) > 3 else os.path.expanduser("~/blender_tests/recorded_calls")
bg, SS, surface = engine_maps.load(core_folder)
PS = importlib.import_module("eternal_return.parts_substitution")
parts = importlib.import_module("eternal_return.parts")
schedule = sys.modules["eternal_return.schedule"]

# (map, the folder of its recorded builds, the numbers of the calls taken): shallow and deep worlds, radii 10, 14 and 32
CASES = [("plane_penrose", "near_plane_penrose_frames", n) for n in ("00002", "00018", "00088", "00160")]
CASES += [("sphere_penrose", "near_sphere_penrose_frames", n) for n in ("00001", "00032", "00128", "00224")]
CASES += [("sphere_penrose", "near_sphere_penrose_frames_deep", n) for n in ("00576", "01792")]
CASES += [("darb_torus", "near_darb_torus_frames", n) for n in ("00001", "00036", "00176")]
CASES += [("darb_torus", "near_darb_torus_frames_deep", n) for n in ("00144", "00448", "01152")]
# Whole levels (an infinite radius), built as the add-on's first build of a shallow level: (map, folder, call, level)
WHOLE = [("sphere_penrose", "near_sphere_penrose_frames", "00001", 0), ("sphere_penrose", "near_sphere_penrose_frames", "00001", 2),
         ("darb_torus", "near_darb_torus_frames", "00001", 0)]
# Shallow worlds the plane (one face: every recorded world of it is deep) never was recorded in: (a world's text, the level, its
# center in that level's cells from the anchor, the radius)
SYNTH = [("plane_penrose", "near_plane_penrose_frames", "00002", "6 2 0 d 5", 5, (2.3, 1.1, 0.0), 14.0),
         ("plane_penrose", "near_plane_penrose_frames", "00002", "11 2 0 3c1 17b", 14, (0.4, 3.1, 0.2), 32.0),
         ("plane_penrose", "near_plane_penrose_frames", "00002", "0 2 0 0 0", 0, (0.3, 0.2, 0.0), math.inf),
         ("plane_penrose", "near_plane_penrose_frames", "00002", "0 2 0 0 0", 3, (0.3, 0.2, 0.0), math.inf)]
if SMOOTH:
    CASES = [("monkey_penrose", "near_tile_monkey_penrose", n) for n in ("00001", "00005", "00009", "00014", "00018", "00024", "00028", "00032")]
    WHOLE = [("monkey_penrose", "near_tile_monkey_penrose", "00001", 0), ("monkey_penrose", "near_tile_monkey_penrose", "00001", 2)]
    SYNTH = []
if DARB:
    # (a flight on the smooth Darb torus: its six builds, n 0 to 18, six of a deep one's, n 39 to 147 (a flight with the build
    # processes on), and the whole first level)
    CASES = [("darb_torus_smooth", "near_darb_torus_smooth_frames", n) for n in ("00001", "00003", "00005", "00007", "00009", "00012")]
    CASES += [("darb_torus_smooth", "near_darb_torus_smooth_frames_deep", n) for n in ("00009", "00033", "00074", "00090", "00132", "00180")]
    WHOLE = [("darb_torus_smooth", "near_darb_torus_smooth_frames", "00001", 0)]
SAMPLE = 24

# tiles() reads the clock for the builds' needs: none here, so any
CLOCK = [0.0]
real_time = SS.time
SS.time = types.SimpleNamespace(perf_counter=lambda: CLOCK[0], **{name: getattr(real_time, name) for name in ("sleep", "monotonic", "time")})

here = os.path.dirname(os.path.abspath(out))
texts, maps, cases = [], {}, []


def text_of(world):
    if world.text() not in texts:
        texts.append(world.text())
    return texts.index(world.text())


def W(a):
    return engine_maps.whole(np.asarray(a, dtype=np.int64))


def lattice_hash(world, faces):
    """The map's lattice tables (parts_substitution.core_lattice()'s arguments) as a hash of every table's numbers, in the order
    the engine's tables are hashed in: (the kind of mesh, {table: hash})"""
    top = world.topology
    hashed = lambda *words: engine_maps.hash_words([w for part in words for w in part])
    if faces.clip:
        atlas, tiles = PS.atlas_of(top, faces), PS.prototiles_of(faces.rule)
        crossing = []
        for (f, s), (g, k, c) in sorted(atlas.crossing.items()):
            crossing += W([f, s, g, k, *c])
        return "girih", {"corners": hashed(W(tiles.corners)), "directions": hashed(W(tiles.directions)), "count": hashed(W(tiles.count)),
                         "group": hashed(W(atlas.group)), "turn": hashed(W(faces.turn)), "sides": hashed(W(top.sides)),
                         "labels": hashed(W(np.asarray([c for label in faces.labels for c in label[0]], dtype=np.int64))),
                         "glued": hashed(W(atlas.glued.astype(np.int64))), "crossing": hashed(crossing)}
    side_edge, side_forward, edges, edge_home, vertex_home = PS.topology_arrays(top)
    return "rhombs", {"corners": hashed(W(PS.CORNERS)), "legs": hashed(W(PS.LEGS)), "side_edge": hashed(W(side_edge)),
                      "side_forward": hashed(W(side_forward.astype(np.int64))), "edges": hashed(W(edges)), "edge_home": hashed(W(edge_home)),
                      "vertex_home": hashed(W(vertex_home)), "k2": hashed(W([PS.E2[int(kind)] for kind in faces.kind]))}


def solids_of(shape):
    c = shape.core[0]
    return {"vertex_top": bits(shape.heights[0]), "vertex_low": bits(shape.floor[0]), "vertex_plan": bits(shape.plan[0]),
            "edge_top": bits(shape.heights[1]), "meet": bits(shape.meet)}


def answer_of(pieces):
    near = pieces.near
    count = len(pieces.kinds)
    at = np.unique(np.linspace(0, count - 1, min(SAMPLE, count)).astype(np.int64))
    rows = [int(r) for r in pieces.inner_rows] + [int(v) for e in pieces.edge_rows for v in e]
    point, up, cell = pieces.center_frame
    middle = pieces.middle_row
    return {"posts": int(np.sum(pieces.kinds == 0)), "beams": int(np.sum(pieces.kinds == 1)), "corners": len(near.places),
            "edges": len(near.edges), "inner": len(pieces.inner_rows),
            "rows_hash": engine_maps.hash_words(W(pieces.inner_rows) + W(pieces.edge_rows)),
            "lattice_hash": engine_maps.hash_words(W(near.edges) + W(near.neighbors) + W(near.copy_face) + W(near.copy_rel) + W(near.home)),
            "middle": {"row": int(middle), "face": int(near.copy_face[middle]), "rel": [int(c) for c in near.copy_rel[middle]], "place": B(pieces.middle_place)},
            "origin": B(pieces.origin()), "scale": bits(pieces.scale()),
            "center": {"point": B(point), "up": B(up), "cell": bits(cell)},
            "sums": {"places": B(np.sum(pieces.places, axis=0)), "ups": B(np.sum(pieces.ups, axis=0)), "sizes": bits(np.sum(pieces.sizes)),
                     "frames": B(np.sum(pieces.frames, axis=0)), "tops": bits(np.sum(pieces.tops)),
                     "distance_points": B(np.sum(pieces.distance_points, axis=0)),
                     "abs": B([np.sum(np.abs(pieces.places)), np.sum(np.abs(pieces.ups)), np.sum(np.abs(pieces.sizes)),
                               np.sum(np.abs(pieces.frames)), np.sum(np.abs(pieces.tops)), np.sum(np.abs(pieces.distance_points))])},
            "sample": {"rows": [int(r) for r in at], "places": B(pieces.places[at]), "ups": B(pieces.ups[at]), "sizes": B(pieces.sizes[at]),
                       "frames": B(pieces.frames[at]), "tops": B(pieces.tops[at]), "distance_points": B(pieces.distance_points[at]),
                       "kinds": [int(k) for k in pieces.kinds[at]]}}


def make(name, folder, number, whole_level=None, synth=None):
    path = os.path.join(recorded, folder)
    found = [(file, call) for file, call in engine_maps.calls(bg, path, f"parts_substitution.built_pieces_0{number}")]
    assert len(found) == 1, (folder, number)
    _own, args, _kw = bg.loads(found[0][1]["before"])
    world, faces, tiles, center, radius, settings, shape = args
    center = np.asarray(center, dtype=float)
    lattice = PS.lattice_for(faces.rule)
    if synth is not None:
        text, level_d, cells, radius = synth
        world = surface.World.from_text(text, world.rho, world.topology, world.k)
        tiles = types.SimpleNamespace(d=level_d)
        center = lattice.cell_sizes(world, [level_d])[level_d] * np.asarray(cells, dtype=float)
    mapfile = os.path.join(here, f"map_{name}.json")
    if SMOOTH:
        # A smooth map's faces' sigma and sigma_hi are the add-on's own measures of its chart, and come out some 5e-12 apart from
        # one flight's recording to another (138 of the monkey's 872 faces between the two recordings of it): the map file has
        # one recording's, so these calls are made with those, as the engine is
        data = json.load(open(mapfile))
        faces.sigma[:], faces.sigma_hi[:] = engine_maps.read_floats(data["sigma"]), engine_maps.read_floats(data["sigma_hi"])
    if name not in maps:
        if faces.clip:
            engine_maps.ensure_labels(mapfile, faces)
        data = json.load(open(mapfile))
        assert np.array_equal(engine_maps.read_floats(data["sigma"]), faces.sigma) and len(data["faces"]) == len(world.topology.corners), f"map_{name}.json isn't this map"
        kind, digests = lattice_hash(world, faces)
        maps[name] = {"kind": kind, "hashes": digests, "step": int(lattice.level_step),
                      "solids": solids_of(shape), "pieces": json.loads(json.dumps(settings["pieces"], default=parts._plain))}
    d = int(tiles.d) if whole_level is None else whole_level
    if whole_level is not None:
        radius = math.inf
    st = SS.State(0, f"record sub_pieces {name}")
    world.substitution = (faces, st)
    CLOCK[0] = 0.0
    cell = float(lattice.cell_sizes(world, [d])[d])
    if math.isinf(radius):
        level = lattice.tiles_for(world, d, center, radius)
        window = math.inf
    else:
        window = float(lattice.tiles_window(world, d, radius))
        SS.want_tiles(st, "parts", d, world, center, window, 0.0)
        level = SS.tiles(st, world, faces, d, center, window)
    went_in = engine_maps.summary(level)
    pieces = PS.SubstitutionPieces(world, faces, level, center, radius, settings, shape)
    answer = answer_of(pieces)
    vertex, edge = parts._has(settings, "vertex"), parts._has(settings, "edge")
    return {"map": name, "from": f"{folder} {number}" + ("" if whole_level is None else f" whole level {d}") + ("" if synth is None else f" as world {world.text()}"), "world": text_of(world),
            "levels": int(world.n), "d": d, "center": B(center), "radius": "inf" if math.isinf(radius) else bits(radius),
            "posts": bool(vertex), "beams": bool(edge), "cell": bits(cell), "window": "inf" if math.isinf(window) else bits(window),
            "went_in": went_in[1:], "answer": answer}


for name, folder, number in CASES:
    case = make(name, folder, number)
    cases.append(case)
    a = case["answer"]
    print(f"{name:15s} {case['from']:45s} n {case['levels']:5d} d {case['d']:5d} {a['posts']:6d} posts {a['beams']:6d} beams, {a['corners']} corners", flush=True)
for name, folder, number, text, level, cells, radius in SYNTH:
    case = make(name, folder, number, None, (text, level, cells, radius))
    cases.append(case)
    a = case["answer"]
    print(f"{name:15s} {case['from']:45s} n {case['levels']:5d} d {case['d']:5d} {a['posts']:6d} posts {a['beams']:6d} beams, {a['corners']} corners", flush=True)
for name, folder, number, level in WHOLE:
    case = make(name, folder, number, level)
    cases.append(case)
    a = case["answer"]
    print(f"{name:15s} {case['from']:45s} n {case['levels']:5d} d {case['d']:5d} {a['posts']:6d} posts {a['beams']:6d} beams, {a['corners']} corners", flush=True)

# What SubstitutionLattice says of the levels, for each rule: the step, and the first build's radius for some asks
radii = {}
for name, folder, number in ((("darb_torus_smooth", "near_darb_torus_smooth_frames", "00001"),) if DARB else
                             (("monkey_penrose", "near_tile_monkey_penrose", "00001"),) if SMOOTH else
                             (("plane_penrose", "near_plane_penrose_frames", "00002"), ("sphere_penrose", "near_sphere_penrose_frames", "00001"),
                              ("darb_torus", "near_darb_torus_frames", "00001"))):
    call = next(c for _f, c in engine_maps.calls(bg, os.path.join(recorded, folder), f"parts_substitution.built_pieces_0{number}"))
    _own, args, _kw = bg.loads(call["before"])
    world, faces = args[0], args[1]
    lattice = PS.lattice_for(faces.rule)
    world.substitution = (faces, None)
    asks = []
    for level in (0, 1, 2, 3, 5, 9, 40):
        for build, wanted in ((14.0, 6.0), (14.0, 100.0), (14.0, 3000.0), (14.0, 1e12)):
            found = lattice.first_radius(world, level, build, wanted)
            asks.append([level, bits(build), bits(wanted), "inf" if math.isinf(found) else bits(found)])
    radii[name] = {"faces": len(faces.kind), "edge": bits(float(world.topology.chart.edge_sizes()[world.face])), "rho": bits(world.rho),
                   "levels": int(world.n), "face": int(world.face), "first_reach": bits(surface.FIRST_REACH), "asks": asks}

json.dump({"about": "sub_pieces::build against Eternal Return's Python (parts_substitution's SubstitutionPieces on surface_substitution's "
                    "tiles()) on the arguments of builds recorded in flight: tools/record_engine_sub_pieces.py. Floats as their 64 bits, "
                    "whole numbers in decimal.",
           "reroot": PS.REROOT, "overbuilt": bits(schedule.OVERBUILT), "frame_spacing": bits(PS.FRAME_SPACING), "whole_points": PS.WHOLE_POINTS, "worlds": texts, "maps": maps,
           "first_radius": radii, "cases": cases}, open(out, "w"), separators=(",", ":"))
print(len(cases), "cases,", os.path.getsize(out) // 1024, "KB")
