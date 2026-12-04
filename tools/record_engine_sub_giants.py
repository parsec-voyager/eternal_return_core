"""Golden vectors for the engine's sub_giants module (a substitution map's giant frames levels: each the faces of its pieces
that reach a window round the camera, worked out for it and cut to it: sub_giants::build), from the add-on's Python
(parts_substitution's SubstitutionLattice.add_levels_job() and levels_pieces(), then parts.exact_build()) on the arguments
of window builds recorded in flight (the add-on's tools/probes/record_builds.py: each levels_pieces call carries its
world, the map's faces, the camera, the windows, the drone's height, the settings and the shape).

    <Blender's python> -I tools/record_engine_sub_giants.py [--smooth] vectors/engine/sub_giants.json <a built core's folder> [<the recorded builds' folder>]

With --smooth, the cases of the smooth monkey (vectors/engine/sub_giants_smooth.json, on the map map_monkey_penrose.json): the 10
window builds recorded in flight (tile_monkey_penrose) and three of them with the drone smaller over the surface, no plane worlds.

No Blender, and no level stored: each build's kept levels are cut anew from the faces down by the Python's own store (State,
kept_levels(): the engine's Levels::kept_levels is held to it by levels.json), as add_levels_job() does in the tick, then
each level's tiles are trimmed to its window as the worker thread does (trimmed()), and levels_pieces() is run in this
process (the add-on runs it in a build process of its own). Recorded builds are all of deep worlds on the plane and mostly
deep on the sphere and the torus; the plane's shallow worlds are made here (a world's text, the camera over its anchor's face).

Each level's answer: how many pieces reach its window and how many of those float64 is enough for (the rest are worked out
exactly), its faces as ExactFaces.split() gives them (how many faces and corners, their sizes hashed, the sum and sum of
absolute values of every corner, a sample of faces with all their corners). Floats as their 64 bits, whole numbers of any size
in decimal. The view's window (where the faces are split at cubes round the camera) is taken here, a share of the least window
(or past the biggest, for no split): the recorded calls don't have it.
"""
import importlib, json, math, os, struct, sys, types
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import engine_maps
from engine_maps import B, bits

SMOOTH = sys.argv[1] in ("--smooth", "--smooth-darb")
DARB = sys.argv[1] == "--smooth-darb"   # the smooth Darb torus (Loop's chart on triangles) in place of the monkey
if SMOOTH:
    del sys.argv[1]
out, core_folder = sys.argv[1], sys.argv[2]
recorded = sys.argv[3] if len(sys.argv) > 3 else os.path.expanduser("~/blender_tests/recorded_builds")
bg, SS, surface = engine_maps.load(core_folder)
PS = importlib.import_module("eternal_return.parts_substitution")
parts = importlib.import_module("eternal_return.parts")
schedule = sys.modules["eternal_return.schedule"]

# (map, the folder of its recorded builds, the call's number, the view's window as a share of the least window; None: past the biggest)
CASES = [("plane_penrose", "plane_penrose_frames", "0001", 0.02), ("plane_penrose", "plane_penrose_frames", "0044", None),
         ("plane_penrose", "plane_penrose_frames", "0041", 0.05), ("plane_penrose", "plane_penrose_frames_deep", "0053", 0.01),
         ("plane_penrose", "plane_penrose_frames_deep", "0100", 0.3),
         ("sphere_penrose", "sphere_penrose_frames", "0001", 0.02), ("sphere_penrose", "sphere_penrose_frames", "0023", None),
         ("sphere_penrose", "sphere_penrose_frames", "0041", 0.1), ("sphere_penrose", "sphere_penrose_frames", "0044", 0.01),
         ("sphere_penrose", "sphere_penrose_frames_deep", "0065", 0.02), ("sphere_penrose", "sphere_penrose_frames_deep", "0100", 0.05),
         ("sphere_penrose", "sphere_penrose_frames_deep", "0106", None),
         ("darb_torus", "darb_torus_frames", "0001", 0.02), ("darb_torus", "darb_torus_frames", "0002", 0.1),
         ("darb_torus", "darb_torus_frames_deep", "0017", 0.02), ("darb_torus", "darb_torus_frames_deep", "0037", None),
         ("darb_torus", "darb_torus_frames_deep", "0059", 0.05)]
# The same builds with the drone smaller over the surface than they were recorded at (h times the share): float64 is enough for fewer
# of the pieces (27 of 184 here), then for none (what the camera sees from a drone a billionth of a cell high is worked out exactly)
SMALLER = [("plane_penrose", "plane_penrose_frames", "0044", 0.02, 1e-3), ("plane_penrose", "plane_penrose_frames", "0044", 0.02, 1e-9), ("plane_penrose", "plane_penrose_frames", "0041", 0.05, 1e-7),
           ("plane_penrose", "plane_penrose_frames_deep", "0100", 0.3, 1e-10),
           ("sphere_penrose", "sphere_penrose_frames", "0044", 0.01, 1e-6), ("sphere_penrose", "sphere_penrose_frames", "0001", 0.02, 1e-9),
           ("sphere_penrose", "sphere_penrose_frames_deep", "0065", 0.02, 1e-9),
           ("darb_torus", "darb_torus_frames_deep", "0037", None, 1e-9), ("darb_torus", "darb_torus_frames", "0002", 0.1, 1e-8)]
# Worlds of the plane made here: (a world's text, its levels, each one's window in its cells, the camera over its anchor's face in
# the first level's cells (x, y, height), the view's share of the least window)
SYNTH = [("plane_penrose", "plane_penrose_frames", "0001", "6 2 0 d 5", (2, 3, 5), (4.0, 7.0, 40.0), (2.3, 1.1, 0.05), 0.02),
         ("plane_penrose", "plane_penrose_frames", "0001", "11 2 0 3c1 17b", (6, 9), (3.0, 5.0), (0.4, 3.1, 0.002), 0.1)]
if SMOOTH:
    CASES = [("monkey_penrose", "tile_monkey_penrose", n, share) for n, share in
             (("0001", 0.02), ("0023", None), ("0030", 0.05), ("0034", 0.01), ("0037", 0.3), ("0039", 0.02), ("0041", 0.1), ("0043", None), ("0044", 0.02), ("0045", 0.05))]
    SMALLER = [("monkey_penrose", "tile_monkey_penrose", "0001", 0.02, 1e-3), ("monkey_penrose", "tile_monkey_penrose", "0037", 0.3, 1e-9),
               ("monkey_penrose", "tile_monkey_penrose", "0044", 0.02, 1e-7)]
    SYNTH = []
if DARB:
    # (the smooth Darb torus, from a flight with the build processes on: n 24 to 246 and three of them with the drone smaller)
    CASES = [("darb_torus_smooth", "darb_torus_smooth_frames", n, share) for n, share in
             (("0001", 0.02), ("0009", None), ("0017", 0.05), ("0025", 0.01), ("0033", 0.3), ("0045", 0.02), ("0053", 0.1), ("0063", None), ("0071", 0.02), ("0081", 0.05),
              ("0017", None), ("0025", None), ("0033", None), ("0049", 0.3), ("0057", None), ("0061", None), ("0065", 0.3), ("0073", None), ("0077", None))]
    SMALLER = [("darb_torus_smooth", "darb_torus_smooth_frames", "0001", 0.02, 1e-3), ("darb_torus_smooth", "darb_torus_smooth_frames", "0033", 0.3, 1e-9),
               ("darb_torus_smooth", "darb_torus_smooth_frames", "0071", 0.02, 1e-7)]
SAMPLE = 12
EXACT_SHARE = parts.EXACT_SHARE

here = os.path.dirname(os.path.abspath(out))
texts, maps, cases = [], {}, []
counts = []


def text_of(world):
    if world.text() not in texts:
        texts.append(world.text())
    return texts.index(world.text())


def W(a):
    return engine_maps.whole(np.asarray(a, dtype=np.int64))


def solids_of(shape):
    return {"vertex_top": bits(shape.heights[0]), "vertex_low": bits(shape.floor[0]), "vertex_plan": bits(shape.plan[0]),
            "edge_top": bits(shape.heights[1]), "meet": bits(shape.meet)}


# What levels_pieces() asks giant_faces(): how many pieces reach each window and how many float64 is enough for
real_giant_faces = PS.giant_faces


def counting_giant_faces(world, pieces, rows, floats, *rest):
    counts.append((int(pieces.d), len(rows), int(np.sum(floats))))
    return real_giant_faces(world, pieces, rows, floats, *rest)


PS.giant_faces = counting_giant_faces


def make(name, folder, number, view_share, synth=None, smaller=None):
    world = None
    path = os.path.join(recorded, folder)
    found = [(file, call) for file, call in engine_maps.calls(bg, path, f"parts_substitution.levels_pieces_{number}")]
    assert len(found) == 1, (folder, number)
    function, args = bg.loads(found[0][1]["call"])
    world, faces, level_tiles, foot, camera, camera_point, windows, settings, shape, phases, h = args
    camera = np.asarray(camera, dtype=float)
    lattice = PS.lattice_for(faces.rule)
    levels = sorted(int(d) for d in windows)
    windows = {d: float(windows[d]) for d in levels}
    if synth is not None:
        text, levels, in_cells, camera_cells = synth
        world = surface.World.from_text(text, world.rho, world.topology, world.k)
        sizes = lattice.cell_sizes(world, list(levels))
        windows = {d: float(c) * float(sizes[d]) for d, c in zip(levels, in_cells)}
        camera = np.asarray(camera_cells, dtype=float) * float(sizes[levels[0]])
        h = float(camera[2])
    if smaller is not None:
        h = h * smaller
    mapfile = os.path.join(here, f"map_{name}.json")
    if SMOOTH:
        # A smooth map's faces' sigma and sigma_hi come out some 5e-12 apart from one flight's recording to another: the map file has
        # one recording's, so these calls are made with those, as the engine is
        data = json.load(open(mapfile))
        faces.sigma[:], faces.sigma_hi[:] = engine_maps.read_floats(data["sigma"]), engine_maps.read_floats(data["sigma_hi"])
    if name not in maps:
        data = json.load(open(mapfile))
        assert np.array_equal(engine_maps.read_floats(data["sigma"]), faces.sigma) and len(data["faces"]) == len(world.topology.corners), f"map_{name}.json isn't this map"
        maps[name] = {"solids": solids_of(shape), "pieces": json.loads(json.dumps(settings["pieces"], default=parts._plain))}
    st = SS.State(0, f"record sub_giants {name}")
    world.substitution = (faces, st)
    below_at = camera
    # The tick's part: the kept levels, and each level's kept tiles (add_levels_job()), then the worker's: trimmed, and the pieces
    call, fargs = lattice.add_levels_job(world, camera, below_at, h, windows, levels, settings, shape, phases, None)
    own, faces_, st_, levels_kept, below, foot_, camera_, camera_point_, windows_, settings_, shape_, phases_, h_ = fargs
    text = own.text()
    here_ = lambda level: level if level.world_text == text else SS.rebased(own, faces_, level)
    level_tiles = [(d, SS.for_build(here_(f) if f is not None else PS.SubstitutionLattice.trimmed(own, faces_, st_, d, here_(k), below, foot_, windows_[d])), size)
                   for d, f, k, size in levels_kept]
    sizes = {d: size for d, _t, size in level_tiles}
    counts.clear()
    found_faces, _then = PS.levels_pieces(own, faces_, level_tiles, foot_, camera_, camera_point_, windows_, settings_, shape_, phases_, h_)
    view = max(windows.values()) * 2.0 if view_share is None else min(windows.values()) * view_share
    exact = parts.exact_build(own, camera, windows, sizes, view, found_faces)
    answers = []
    for d in levels:
        reach, faces_of, size = exact.levels[d]
        entry = {"level": int(d), "window": bits(reach), "size": bits(size)}
        mine = [c for c in counts if c[0] == d]
        entry["reaching"], entry["floats"] = (mine[0][1], mine[0][2]) if mine else (0, 0)
        if faces_of is not None:
            rows = np.unique(np.linspace(0, len(faces_of.sizes) - 1, min(SAMPLE, len(faces_of.sizes))).astype(np.int64))
            starts = np.concatenate([[0], np.cumsum(faces_of.sizes)])
            entry["faces"] = {"count": int(len(faces_of.sizes)), "corners": int(np.sum(faces_of.sizes)), "sizes_hash": engine_maps.hash_words(W(faces_of.sizes)),
                              "sum": B(np.sum(faces_of.corners, axis=0)), "sum_abs": B(np.sum(np.abs(faces_of.corners), axis=0)),
                              "rows": [int(r) for r in rows], "sample": [B(faces_of.corners[starts[r]:starts[r + 1]]) for r in rows]}
        answers.append(entry)
    below_ = {"face": int(below.face), "base": [str(int(below.base[0])), str(int(below.base[1]))], "d": B(below.d), "height": bits(below.height),
              "foot": B(below.foot), "base_offset": B(below.base_offset)}
    return {"map": name, "from": f"{folder} {number}" + ("" if synth is None else f" as world {world.text()}") + ("" if smaller is None else f" with h times {smaller:g}"), "world": text_of(world), "levels": int(world.n),
            "camera": B(camera), "h": bits(h), "view": bits(view), "windows": [[int(d), bits(windows[d]), bits(sizes[d])] for d in levels],
            "below": below_, "answers": answers}


for name, folder, number, share in CASES:
    case = make(name, folder, number, share)
    cases.append(case)
    print(f"{name:15s} {case['from']:45s} n {case['levels']:5d} levels {[a['level'] for a in case['answers']]} reaching {[a['reaching'] for a in case['answers']]} "
          f"floats {[a['floats'] for a in case['answers']]} faces {[a.get('faces', {}).get('count', 0) for a in case['answers']]}", flush=True)
for name, folder, number, share, smaller in SMALLER:
    case = make(name, folder, number, share, None, smaller)
    cases.append(case)
    print(f"{name:15s} {case['from']:45s} n {case['levels']:5d} levels {[a['level'] for a in case['answers']]} reaching {[a['reaching'] for a in case['answers']]} "
          f"floats {[a['floats'] for a in case['answers']]} faces {[a.get('faces', {}).get('count', 0) for a in case['answers']]}", flush=True)
for name, folder, number, text, levels, in_cells, camera_cells, share in SYNTH:
    case = make(name, folder, number, share, (text, levels, in_cells, camera_cells))
    cases.append(case)
    print(f"{name:15s} {case['from']:45s} n {case['levels']:5d} levels {[a['level'] for a in case['answers']]} reaching {[a['reaching'] for a in case['answers']]} "
          f"floats {[a['floats'] for a in case['answers']]} faces {[a.get('faces', {}).get('count', 0) for a in case['answers']]}", flush=True)

json.dump({"about": "sub_giants::build against Eternal Return's Python (parts_substitution's add_levels_job(), levels_pieces() and parts.exact_build()) "
                    "on the arguments of window builds recorded in flight: tools/record_engine_sub_giants.py. Floats as their 64 bits, whole "
                    "numbers in decimal.",
           "overbuilt": bits(schedule.OVERBUILT), "exact_share": bits(EXACT_SHARE), "worlds": texts, "maps": maps, "cases": cases}, open(out, "w"), separators=(",", ":"))
print(len(cases), "cases,", os.path.getsize(out) // 1024, "KB")
