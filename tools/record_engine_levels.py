"""Golden vectors for the engine's levels module (a substitution map's kept levels: levels::Levels), from the add-on's
Python (surface_substitution.State with tiles(), kept(), kept_levels(), want_tiles(), keep_copy() and let_go()) on the
worlds of calls recorded in flight (the add-on's tools/probes/record_calls.py: each keep_near call carries its world,
the map's faces, a window and the point below). No Blender: the store touches none of it.

    <Blender's python> -I tools/record_engine_levels.py [--smooth] vectors/engine/levels.json <a built core's folder> [<the recorded calls' folder>]

With --smooth, the runs of the smooth monkey (levels_smooth.json; its map is vectors/engine/map_monkey_penrose.json, written by
engine_maps.py) and nothing else: the other files are the flat runs', which this doesn't write. With --smooth-darb, the
runs of the smooth Darb torus (levels_smooth_darb.json; its map is map_darb_torus_smooth.json) the same way.

Writes each map's whole surface beside it (map_<name>.json: tools/engine_maps.py) and levels.json: runs, each a fresh
store walked through a script of asks in two of a map's worlds (the first of them the recorded call's own level,
window and point): a first cut from the faces down, the level asked again, finer levels with another build's need
of one (and after it's lapsed), a build's copy re-rooted and kept and a trimmed one not, the tick's giant levels
(round another point than the one below, and round it; from a lowest level and by default), levels let go; then the
same point in the second world (a loop or a recenter on): the level made that world's, finer ones cut from it, the
giant levels asked there. After each ask: what it returned (a level's summary: engine_maps.summary()) and which of
the store's levels changed (each one's d, world, tiles, window, hash, and hash whatever its tiles' order) or went.
Floats as their 64 bits, whole numbers of any size in decimal.
"""
import os, sys, types
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import engine_maps
from engine_maps import B, bits

SMOOTH = sys.argv[1] in ("--smooth", "--smooth-darb")
DARB = sys.argv[1] == "--smooth-darb"   # the smooth Darb torus (Loop's chart on triangles) in place of the monkey
if SMOOTH:
    del sys.argv[1]
out, core_folder = sys.argv[1], sys.argv[2]
recorded = sys.argv[3] if len(sys.argv) > 3 else os.path.expanduser("~/blender_tests/recorded_calls")
bg, SS, surface = engine_maps.load(core_folder)

# (map, the folder of its recorded calls, pairs of its worlds by their levels: the script's first and second)
RUNS = [("plane_penrose", "plane_penrose_frames", [(694, 706), (706, 715)]),
        ("sphere_penrose", "sphere_penrose_frames", [(3, 9), (18, 24), (24, 33)]),
        ("darb_torus", "darb_torus_frames", [(6, 9)]),
        ("darb_torus", "darb_torus_frames_deep", [(30, 66)])]
if SMOOTH:
    RUNS = [("monkey_penrose", "keep_tile_monkey_penrose", [(0, 9), (9, 27), (42, 60), (75, 87), (87, 93)])]
if DARB:
    # (the smooth Darb torus: Loop's chart on triangles, a rule whose tiles are cut to the faces; worlds of one flight, n 0 to 408)
    RUNS = [("darb_torus_smooth", "darb_torus_smooth_frames", [(0, 6), (12, 30), (42, 66), (90, 117), (180, 204)])]
# The script's finer levels' windows, as a share of what it asks elsewhere: a shallow Darb-i Imam level two down is
# millions of tiles in a window that wide (72 times as many a level)
FINE = {"darb_torus_frames": 0.3}

# tiles() reads the clock for the builds' needs: the script's, here
CLOCK = [0.0]
real_time = SS.time
SS.time = types.SimpleNamespace(perf_counter=lambda: CLOCK[0], **{name: getattr(real_time, name) for name in ("sleep", "monotonic", "time")})


def below_of(below):
    return {"face": int(below.face), "base": [str(int(below.base[0])), str(int(below.base[1]))], "d": B(below.d), "foot": B(below.foot),
            "height": bits(below.height)}


class Run:
    """A fresh store and the asks made of it, each with what it returned and what it changed"""

    def __init__(self, name, faces):
        self.st, self.faces, self.ops, self.before, self.slots, self.texts = SS.State(0, f"record {name}"), faces, [], {}, [], []

    def text(self, text):
        """A world's text as its place in the run's list of them (deep down a text is hundreds of digits)"""
        if text not in self.texts:
            self.texts.append(text)
        return self.texts.index(text)

    def summary(self, level):
        found = engine_maps.summary(level)
        return [self.text(found[0])] + found[1:]

    def store(self):
        now = {int(d): [self.text(level.world_text), len(level.face), bits(level.window), engine_maps.level_hash(level), engine_maps.level_hash(level, False)] for d, level in self.st.levels.items()}
        changed = [[d, *row] for d, row in sorted(now.items()) if self.before.get(d) != row]
        gone = sorted(d for d in self.before if d not in now)
        self.before = now
        return {"changed": changed, "gone": gone, "count": len(now)}

    def add(self, op, **more):
        self.ops.append({"op": op, **more, "store": self.store()})

    def world(self, world):
        return {"world": self.text(world.text()), "levels": int(world.n)}

    def tiles(self, world, d, center, window, now):
        CLOCK[0] = now
        level = SS.tiles(self.st, world, self.faces, d, np.asarray(center, dtype=float), window)
        self.slots.append(level)
        # (the point below the ask's middle as the Python finds it: a cut's own, which the engine finds itself)
        self.add("tiles", **self.world(world), d=d, center=B(center), window=bits(window), now=bits(now), out=self.summary(level),
                 below=below_of(surface.Below(world, np.asarray(center, dtype=float))))
        return len(self.slots) - 1

    def kept(self, world, d, center, window):
        level = SS.kept(self.st, world, self.faces, world.text(), d, np.asarray(center, dtype=float), window)
        self.add("kept", **self.world(world), d=d, center=B(center), window=bits(window), out=None if level is None else self.summary(level))

    def want(self, engine, d, world, center, window, now):
        SS.want_tiles(self.st, engine, d, world, center, window, now)
        self.add("want", engine=engine, **self.world(world), d=d, center=B(center), window=bits(window), now=bits(now))

    def reroot(self, slot, limit):
        self.slots[slot].reroot(limit)
        self.add("reroot", slot=slot, limit=limit, out=self.summary(self.slots[slot]))

    def thin(self, slot, every):
        level = self.slots[slot]
        # (by the tiles themselves, not their rows: a level that kept MAX_TILES has them in an order of its own)
        level.take(np.flatnonzero(level.coef[:, 0] % every == 0))
        self.add("thin", slot=slot, every=every, out=self.summary(level))

    def keep_copy(self, slot):
        SS.keep_copy(self.st, self.slots[slot])
        self.add("keep_copy", slot=slot)

    def kept_levels(self, world, below, finest, center, need, lowest):
        cap, share, d_ref = need
        rule = self.faces.rule
        SS.kept_levels(world, self.faces, below, self.st, finest, np.asarray(center, dtype=float),
                       lambda k: min(cap, share * rule.shrink_float(k - d_ref)), lowest)
        self.add("kept_levels", **self.world(world), finest=finest, center=B(center), need=[bits(cap), bits(share), d_ref], lowest=lowest,
                 below=below_of(below))

    def let_go(self, finest):
        SS.let_go(self.st, finest)
        self.add("let_go", finest=finest)


def script(run, first, second, fine):
    world, _faces, center, window, d = first
    center = np.asarray(center, dtype=float)
    wide = 0.5 * window
    aside = np.array([0.6, -0.5, 0.3])
    below = surface.Below(world, center)
    need = (4.0 * wide, 0.6 * wide, d)
    # The tick first: the giant levels from the faces down, round the point below
    run.kept_levels(world, below, max(0, d - 3), world.rho * below.foot, need, max(0, d - 3))
    whole = run.tiles(world, d, center, wide, 0.0)
    run.tiles(world, d, center, 0.5 * wide, 0.1)
    run.want("parts", d + 1, world, center + 0.1 * wide * aside, 2.0 * fine * wide, 10.0)
    run.want("floor", d + 2, world, center, 0.3 * fine * wide, 10.0)
    finer = run.tiles(world, d + 2, center, 0.25 * fine * wide, 10.2)
    run.tiles(world, d + 2, center + 0.2 * wide * aside, 0.25 * fine * wide, 11.0)
    run.reroot(whole, SS.COARSE_COEF)
    run.keep_copy(whole)
    run.thin(finer, 2)
    run.keep_copy(finer)
    # Wider needs round another point: the levels short of them cut again; then levels let go and asked by default
    run.kept_levels(world, below, max(0, d - 2), center + 0.3 * wide * aside, (40.0 * wide, 2.0 * wide, d), max(0, d - 5))
    run.let_go(max(0, d - 8))
    run.kept_levels(world, below, max(0, d - 1), world.rho * below.foot, need, None)
    run.tiles(world, d + 1, center, 0.5 * fine * wide, 12.0)
    run.let_go(d)
    # The same point in the second world
    then, _faces, _center, _window, _d = second
    offset, scale = surface.transform(then, then.text(), types.SimpleNamespace(world_text=world.text(), transform=None))
    point = offset + scale * center
    run.kept(then, d, point, 0.2 * wide * scale)
    run.kept(then, d, point, 1e3 * wide * scale)
    run.tiles(then, d + 3, point, 0.1 * fine * wide * scale, 20.0)
    below = surface.Below(then, point)
    run.kept_levels(then, below, d, point + 0.02 * wide * scale * aside, (4.0 * wide * scale, 0.6 * wide * scale, d), max(0, d - 3))
    run.kept_levels(then, below, d, then.rho * below.foot, (40.0 * wide * scale, 3.0 * wide * scale, d), max(0, d - 6))
    run.let_go(d + 1)
    run.let_go(-1)


runs, written = [], set()
for name, folder, pairs in RUNS:
    worlds = {}
    for _file, call in engine_maps.calls(bg, os.path.join(recorded, folder), "surface_substitution.Level.keep_near_"):
        level, (world, faces, _centers, window, center), _kwargs = bg.loads(call["before"])
        worlds.setdefault(world.n, (world, faces, center, window, int(level.d)))
    for n, then in pairs:
        if name not in written and not SMOOTH:
            written.add(name)
            engine_maps.write_map(SS, os.path.join(os.path.dirname(os.path.abspath(out)), f"map_{name}.json"), worlds[n][0], worlds[n][1])
        run = Run(name, worlds[n][1])
        # (a shallow Darb level's windows are narrow, as the flat torus's: 0.3)
        script(run, worlds[n], worlds[then], 0.3 if DARB and n < 24 else FINE.get(folder, 1.0))
        runs.append({"map": name, "from": folder, "worlds": run.texts, "ops": run.ops})
        print(name, "n", n, "then", then, "d", worlds[n][4], [(op["op"], len(op["store"]["changed"]), len(op["store"]["gone"])) for op in run.ops], flush=True)
import json
json.dump({"about": "levels::Levels against Eternal Return's Python (surface_substitution's State, tiles(), kept(), kept_levels(), "
                    "want_tiles(), keep_copy(), let_go()) on the worlds of calls recorded in flight: tools/record_engine_levels.py. "
                    "Floats as their 64 bits, whole numbers in decimal.", "runs": runs}, open(out, "w"), separators=(",", ":"))
print(len(runs), "runs,", sum(len(run["ops"]) for run in runs), "asks,", os.path.getsize(out) // 1024, "KB")
