"""A substitution map's 3D frames levels as the Godot host drew them, built again by the add-on's Python
(parts_substitution's SubstitutionPieces on the tiles surface_substitution.tiles() cuts) from what the host built each from:
its world, level, reach and the drone's foot (godot/tests/sub_floor_flight.gd writes them with each picture:
<map>_<shot>_frames.json, ErSurfaceMap.frames_drawn()). For each level: the posts and beams of both, and the corner they're
built round (its face, and its place in the map to a millionth of the level's size: the host's level may be a kept one
rebased from an earlier world, a re-rooted copy, whose ring offsets from its faces' roots differ), and each corner's
distance from the foot (two corners as near are a tie either may take: a map's mirror plane), as
tools/record_engine_sub_pieces.py builds them.

    <Blender's python> -I -B tools/sub_frames_compare.py <a built core's folder> <the recorded calls' folder> <frames json>...

No Blender: the map's faces, settings and pieces come from a build recorded in flight on the same map (the add-on's
tools/probes/record_calls.py: ~/blender_tests/recorded_calls/near_<map>), each level is cut anew by the Python's own store
(the host's come from the kept levels its floor shares, cut for other builds round other middles: a level's corners within
its reach are the same as long as both cover its window).
"""
import importlib, json, math, os, struct, sys, types
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import engine_maps

core_folder, recorded, files = sys.argv[1], sys.argv[2], sys.argv[3:]
bg, SS, surface = engine_maps.load(core_folder)
PS = importlib.import_module("eternal_return.parts_substitution")
real_time = SS.time
SS.time = types.SimpleNamespace(perf_counter=lambda: 0.0, **{name: getattr(real_time, name) for name in ("sleep", "monotonic", "time")})
f64 = lambda b: struct.unpack("<d", struct.pack("<Q", int(b)))[0]

name, call = next(engine_maps.calls(bg, recorded, "parts_substitution.built_pieces_0"))
_own, args, _kw = bg.loads(call["before"])
world0, faces, _tiles, _center, _radius, settings, shape = args
lattice = PS.lattice_for(faces.rule)
same = worst = 0
total = 0
for path in files:
    drawn = json.load(open(path))
    for level in drawn["shown"]:
        d, text = int(level["level"]), level["world"]
        radius = math.inf if level["radius"] is None else float(level["radius"])
        foot = np.array([f64(b) for b in level["foot"]])
        world = surface.World.from_text(text, world0.rho, world0.topology, world0.k)
        st = SS.State(0, "sub_frames_compare")
        world.substitution = (faces, st)
        if math.isinf(radius):
            tiles = lattice.tiles_for(world, d, foot, radius)
        else:
            window = float(lattice.tiles_window(world, d, radius))
            SS.want_tiles(st, "parts", d, world, foot, window, 0.0)
            tiles = SS.tiles(st, world, faces, d, foot, window)
        try:
            pieces = PS.SubstitutionPieces(world, faces, tiles, foot, radius, settings, shape)
        except ValueError as error:
            print(f"{os.path.basename(path)} level {d}: the Python found no corner ({error})")
            continue
        posts, beams = int(np.sum(pieces.kinds == 0)), int(np.sum(pieces.kinds == 1))
        middle = pieces.middle_row
        face = int(pieces.near.copy_face[middle])
        origin = np.asarray(pieces.origin(), dtype=float)
        host = np.array([f64(b) for b in level["origin"]])
        off = float(np.linalg.norm(origin - host) / max(float(np.linalg.norm(origin)), f64(level["scale"])))
        agree = (posts, beams, face) == (level["posts"], level["beams"], level["corner"][0]) and off < 1e-6
        same += agree
        total += 1
        worst = max(worst, off)
        # (each corner's distance from the foot, in the level's units)
        scale = f64(level["scale"])
        away = lambda p: float(np.linalg.norm(p - foot)) / scale
        print(f"{os.path.basename(path)} n {level['levels']} level {d:5d} reach {level['radius']}: host {level['posts']} posts "
              f"{level['beams']} beams at face {level['corner'][0]} ({away(host):.3f} from the foot), Python {posts} posts {beams} "
              f"beams at face {face} ({away(origin):.3f}), the corner's place off by {off:.1e} of its size{'' if agree else '  DIFFERENT'}")
print(f"{same} of {total} levels the same (posts, beams, the corner's face, its place to a millionth of its size), the worst place off by {worst:.1e}")
