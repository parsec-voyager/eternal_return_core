"""Golden vectors for the engine's rule_giants (a substitution map's giant levels' answers: which bar of a level too big to
draw the point below is in), with the engine's giants::Giants walk on them (answer, edge, tint), from the add-on's Python
(surface_substitution.inside_bar(), giant_answer(), the edge loop of FloorTick._take() and giant_tint()) on the worlds
of calls recorded in flight (the add-on's tools/probes/record_calls.py), as record_engine_levels.py has them.

    <Blender's python> -I tools/record_engine_giants.py [--smooth] vectors/engine/giants.json <a built core's folder> [<the recorded calls' folder>]

With --smooth, the runs of the smooth monkey (vectors/engine/giants_smooth.json, on the map map_monkey_penrose.json), the same
script in three pairs of its deep worlds.

No Blender. The maps are the whole surfaces tools/record_engine_levels.py wrote beside levels.json (map_<name>.json).
Runs, each a fresh store walked through ticks in two worlds of a map (a loop or a recenter apart): kept levels
(kept_levels() down from the tick's top: every level, so the walk finds bars), ticks (the edge loop of _take(): the
giant levels near the drawable ones asked, a level not kept kept first, then giant_tint() from the top), and single
giant_answer() asks. Each records the answers worked out (every inside_bar() call, in order: the level, whether it found
a bar (0 none, 1 an outline strip, 2 another) and the clearance), and what each returns (the edge: the coarsest level
drawn after; the tint: the level its bar is from and whether it's a strip; an answer: found and how far it holds past
the sight). The add-on's colors are stood in for by their kind (outline_color(): "O", level_color(): ("L", d)) and its
motif by a Hankin motif of its default settings. Floats as their 64 bits, whole numbers of any size in decimal.
"""
import json, os, sys, types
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

# (map, the folder of its recorded calls, the worlds' levels: the first and the second: deep ones, giant levels need n >= 24)
RUNS = [("plane_penrose", "plane_penrose_frames", [(694, 706), (706, 715)]),
        ("sphere_penrose", "sphere_penrose_frames", [(18, 24), (24, 33)]),
        ("darb_torus", "darb_torus_frames_deep", [(30, 66)])]
if SMOOTH:
    RUNS = [("monkey_penrose", "keep_tile_monkey_penrose", [(27, 42), (60, 75), (87, 93)])]
if DARB:
    RUNS = [("darb_torus_smooth", "darb_torus_smooth_frames", [(30, 42), (66, 78), (105, 117), (192, 204)])]
# How far the sight round the drone reaches, as a share of the recorded call's window: a giant level's bars are huge, and
# an answer holds until the drone is that far from where it was worked out
SIGHTS = {"plane_penrose": 0.02, "sphere_penrose": 0.02, "darb_torus": 0.02, "monkey_penrose": 0.02, "darb_torus_smooth": 0.02}

# tiles() reads the clock for the builds' needs; the script's own
CLOCK = [0.0]
real_time = SS.time
SS.time = types.SimpleNamespace(perf_counter=lambda: CLOCK[0], **{name: getattr(real_time, name) for name in ("sleep", "monotonic", "time")})

# The colors and the motif are the map object's: stood in for
OBJ = types.SimpleNamespace(name="giants")
MOTIF = {}
SS.motif_of = lambda obj, outline=None, half_width=None: MOTIF["motif"]
SS.outline_color = lambda obj: "O"
SS.level_color = lambda obj, d, shown: ("L", d)
LOG = []
real_inside_bar, real_bar_at = SS.inside_bar, SS.bar_at
# The point the last bar_at() was asked about (level units from its face's root) and the map units a level unit: a
# clearance is good to the rounding of the places that make that point, which are as big as it
ASKED = {}


def logged_bar_at(level, rule, motif, f, here, per, clearance):
    ASKED["here"], ASKED["per"] = here, per
    return real_bar_at(level, rule, motif, f, here, per, clearance)


def logged_inside_bar(obj, world, faces, below, level, centers, d):
    ASKED.clear()
    color, clearance = real_inside_bar(obj, world, faces, below, level, centers, d)
    here = ASKED.get("here", (0.0, 0.0))
    LOG.append([int(d), 0 if color is None else (1 if color == "O" else 2), bits(clearance), bits(here[0]), bits(here[1]), bits(ASKED.get("per", 0.0))])
    return color, clearance


SS.bar_at = logged_bar_at
SS.inside_bar = logged_inside_bar


def below_of(below):
    return {"face": int(below.face), "base": [str(int(below.base[0])), str(int(below.base[1]))], "d": B(below.d), "height": bits(below.height),
            "foot": B(below.foot), "base_offset": B(below.base_offset)}


def found_of(color):
    return 0 if color is None else (1 if color == "O" else 2)


class Run:
    def __init__(self, name, faces):
        self.faces, self.st, self.ops, self.texts = faces, SS.State(0, f"record giants {name}"), [], []
        self.drawn = set()

    def text(self, text):
        if text not in self.texts:
            self.texts.append(text)
        return self.texts.index(text)

    def where(self, world, point):
        """The point below a point (map units) and the foot as the tick has them"""
        below = surface.Below(world, np.asarray(point, dtype=float))
        return below, world.rho * below.foot

    def levels(self, world, below, finest, center, need, lowest):
        cap, share, d_ref = need
        rule = self.faces.rule
        SS.kept_levels(world, self.faces, below, self.st, finest, np.asarray(center, dtype=float),
                       lambda k: min(cap, share * rule.shrink_float(k - d_ref)), lowest)
        self.ops.append({"op": "levels", "world": self.text(world.text()), "levels": int(world.n), "below": below_of(below), "finest": finest,
                         "center": B(center), "need": [bits(cap), bits(share), d_ref], "lowest": lowest})

    def answer(self, world, below, foot, sight, d):
        LOG.clear()
        found, left = SS.giant_answer(OBJ, world, self.faces, below, self.st, d, foot, sight, [None])
        level = self.st.levels.get(d)
        # (the level it was asked of: its tiles and window, to tell a level off the Python's from an answer off)
        kept = None if level is None else [len(level.face), bits(level.window), engine_maps.level_hash(level, False)]
        self.ops.append({"op": "answer", "world": self.text(world.text()), "levels": int(world.n), "below": below_of(below), "foot": B(foot),
                         "sight": bits(sight), "d": d, "calls": list(LOG), "out": [found_of(found), bits(left)], "level": kept})

    def tick(self, world, below, foot, sight, foot_soon, need, drawable, top, drawn):
        """The edge loop of FloorTick._take(), then giant_tint() from top (as finish() asks it)"""
        cap, share, d_ref = need
        rule = self.faces.rule
        reach = lambda k: min(cap, share * rule.shrink_float(k - d_ref))
        st = self.st
        LOG.clear()
        centers = [None]
        start = drawable
        for _ in range(SS.EDGE_LEVELS if world.n >= SS.FLOAT_N else 0):
            d = drawable - 1
            if d < 0:
                break
            if d not in st.levels:
                SS.kept_levels(world, self.faces, below, st, d, np.asarray(foot_soon), reach, lowest=d)
            _found, left = SS.giant_answer(OBJ, world, self.faces, below, st, d, foot, sight, centers)
            if left > (SS.EDGE_KEEP if d in drawn else SS.EDGE_DRAW) * sight:
                break
            drawable = d
        edge = list(LOG)
        LOG.clear()
        color = SS.giant_tint(OBJ, world, self.faces, below, st, top, foot, sight)
        source = st.giant_walk[2] if st.giant_walk is not None and color is not None else None
        self.ops.append({"op": "tick", "world": self.text(world.text()), "levels": int(world.n), "below": below_of(below), "foot": B(foot),
                         "sight": bits(sight), "foot_soon": B(foot_soon), "need": [bits(cap), bits(share), d_ref], "drawable": int(start), "top": top,
                         "drawn": sorted(drawn), "edge_calls": edge, "edge_out": int(drawable), "tint_calls": list(LOG),
                         "tint_out": None if source is None else [int(source), color == "O"]})
        return drawable


def script(run, first, second, share):
    world, _faces, center, window, d = first
    center = np.asarray(center, dtype=float)
    wide = 0.5 * window
    aside = np.array([0.6, -0.5, 0.3])
    need = (4.0 * wide, 0.6 * wide, d)
    sight = share * wide
    top = d
    # The tick's first: every level down from the top kept (the giant ones the tint reads)
    below, foot = run.where(world, center)
    run.levels(world, below, top - 1, foot, need, 0)
    for k in (top - 1, top - 2, top - 5, top // 2, top // 4, 1):
        run.answer(world, below, foot, sight, k)
    # Edge and tint: the drawable levels about the top, one of them drawn
    drawn = {top - 2}
    run.tick(world, below, foot, sight, foot + 0.2 * sight * aside, need, top, top, drawn)
    # The drone moves within what the answers hold (a nudge), then far
    for shift in (0.3 * sight, 0.9 * sight, 6.0 * sight):
        below, foot = run.where(world, center + shift * aside)
        run.tick(world, below, foot, sight, foot + 0.2 * sight * aside, need, top, top, drawn)
    # Deeper, with the levels the tint now reads kept
    below, foot = run.where(world, center + 6.0 * sight * aside)
    run.levels(world, below, top + 1, foot, need, top - 1)
    run.tick(world, below, foot, sight, foot, need, top + 1, top + 2, drawn)
    for k in (top, top + 1):
        run.answer(world, below, foot, sight, k)
    # The same point in the second world (a loop or a recenter on): its levels made that world's, the walk's answers placed
    then, _faces, _center, _window, _d = second
    offset, scale = surface.transform(then, then.text(), types.SimpleNamespace(world_text=world.text(), transform=None))
    point = offset + scale * center
    below, foot = run.where(then, point)
    sight_then = sight * scale
    need_then = (need[0] * scale, need[1] * scale, d)
    run.levels(then, below, top - 1, foot, need_then, top - 4)
    run.tick(then, below, foot, sight_then, foot, need_then, top, top, drawn)
    below, foot = run.where(then, point + 2.0 * sight_then * aside)
    run.tick(then, below, foot, sight_then, foot, need_then, top, top, drawn)
    below, foot = run.where(then, point + 20.0 * sight_then * aside)
    run.tick(then, below, foot, sight_then, foot, need_then, top, top + 1, drawn)


runs, written = [], set()
for name, folder, pairs in RUNS:
    worlds = {}
    for _file, call in engine_maps.calls(bg, os.path.join(recorded, folder), "surface_substitution.Level.keep_near_"):
        level, (world, faces, _centers, window, center), _kwargs = bg.loads(call["before"])
        worlds.setdefault(world.n, (world, faces, center, window, int(level.d)))
    for n, then in pairs:
        MOTIF["motif"] = SS.Hankin(worlds[n][1].rule, "hankin54", 0.007, 0.25)
        run = Run(name, worlds[n][1])
        script(run, worlds[n], worlds[then], SIGHTS[name])
        runs.append({"map": name, "from": folder, "n": n, "worlds": run.texts, "ops": run.ops})
        found = [call[1] for op in run.ops for call in op.get("calls", []) + op.get("edge_calls", []) + op.get("tint_calls", [])]
        print(name, "n", n, "then", then, "d", worlds[n][4], len(run.ops), "ops;", len(found), "answers worked out:", {k: found.count(k) for k in (0, 1, 2)},
              "tints", [op["tint_out"] for op in run.ops if op["op"] == "tick"], flush=True)
json.dump({"about": "rule_giants and giants::Giants' walk with it against Eternal Return's Python (surface_substitution's inside_bar(), giant_answer(), "
                    "the edge loop of FloorTick._take(), giant_tint()) on the worlds of calls recorded in flight: tools/record_engine_giants.py. "
                    "Floats as their 64 bits, whole numbers in decimal.", "hankin": {"style": "hankin54", "half_width": bits(0.007), "outline": bits(0.25)},
           "runs": runs}, open(out, "w"), separators=(",", ":"))
print(len(runs), "runs,", sum(len(run["ops"]) for run in runs), "ops,", os.path.getsize(out) // 1024, "KB")
