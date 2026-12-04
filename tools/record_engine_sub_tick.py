"""Golden vectors for the engine's sub_tick (a substitution map's floor tick: SubFloor) from the add-on's Python
(surface_substitution.FloorTick: _take(), given(), carry_out() and the tint of finish()) on the worlds of calls recorded
in flight (the add-on's tools/probes/record_calls.py), as record_engine_giants.py has them.

    <Blender's python> -I tools/record_engine_sub_tick.py [--smooth] vectors/engine/sub_tick.json <a built core's folder> [<the recorded calls' folder>]

With --smooth, the runs of the smooth monkey (vectors/engine/sub_tick_smooth.json, on the map map_monkey_penrose.json): four
runs of the same script, in a shallow world and in deep ones. The kept levels' windows are listed beside their hash (the hash
leaves them out): a smooth chart's are the add-on's to a last bit or two, not to the bit.

No Blender, and no flight: FloorTick._take() runs on a stand-in map object (the settings, the faces and the state
are handed to it, the worker threads and the level objects are stood in for), with the drone moved tick by tick
through a map's recorded worlds by a script: a dive over the surface with a drift along it, a climb back, then the
same flight in the next world (a loop or a recenter on). Each run is one fresh floor. What each tick records: its
inputs (the point below, the camera, the sight, the clock, the builds finished since the last tick), the tick as
measured (r, tile0, px0, height, foot, speed, foot_soon, camera_soon, the sight ahead, finest, plain and the coarsest
drawable before and after the giant levels' edge), the kept levels after it (how many, the finest and coarsest, and
one hash of every level's d, tiles, roots, window, scale and tiles' hash whatever their order), the decisions of
floor_decide(given()) (the actions in order, the levels wanted, whether a coarse level's bar holds the view), what a
build asked would be needing of its level's tiles (wanted_window() of each level asked), and what finish() hands the
host: each level wanted placed, the tint's level and whether it is a strip, the levels with objects.

The builds are stood in for: a build asked is under way (a job, as build_level() makes it, re-rated while it waits if
its middle hasn't moved FRESH of its reach, else asked again in its place) and lands LAG ticks later as the record of
a build of what was asked, with what a real one varies in (whether it came out empty, a bar holding the window, the
heights it's due again below, how many faces) made up from its level, so the decisions have every record to work from.
Their bars aren't built: the engine's builds are held by built.json. The first tick of a run is a start (the host
builds everything: only its measures and the kept levels are held). Floats as their 64 bits, whole numbers in
decimal.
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
schedule = sys.modules["eternal_return.schedule"]

# (map, the folder of its recorded calls, the worlds' levels: the first and the second)
RUNS = [("plane_penrose", "plane_penrose_frames", [(694, 706)]),
        ("sphere_penrose", "sphere_penrose_frames", [(51, 63)]),
        ("darb_torus", "darb_torus_frames_deep", [(66, 93)])]
if SMOOTH:
    RUNS = [("monkey_penrose", "keep_tile_monkey_penrose", [(0, 9), (27, 42), (60, 75), (87, 93)])]
if DARB:
    RUNS = [("darb_torus_smooth", "darb_torus_smooth_frames", [(0, 6), (30, 42), (66, 78), (105, 117)])]
# The map's settings (the add-on's defaults, but a map's own would do the same), and the sight a tick has round the drone
# as a multiple of its height
SETTINGS = {"window": 1.0, "focal": 1000.0, "half_width": 0.007, "radius": 12.0, "min_bar_px": 0.3, "fade": [0.3, 1.5], "outline": 0.25}
SIGHT = 1e4
# A bar of a level's bars is looked for at this many times the height over the finest level's tile
SCALES = 47.0
# How a tick moves the drone: each is this much lower (higher, climbing) than the last, and along the surface this
# share of the first height; ticks apart (s)
SINK, DRIFT, DT = 0.6, 0.3, 1.0 / 60.0
# From this tick on a coarse level's build may hold the view with a bar (the flight till then has the giant levels' tint)
COVER_FROM = 11
# Ticks a build takes to land
LAG = 2
# Most builds landing in a tick
LANDING = 12

CLOCK = [0.0]
real_time = SS.time
SS.time = types.SimpleNamespace(perf_counter=lambda: CLOCK[0], **{name: getattr(real_time, name) for name in ("sleep", "monotonic", "time")})
bg.enabled = True
SS.setting = surface.setting = lambda obj, name: SETTINGS[name]
OBJ = types.SimpleNamespace(name="sub tick")
MOTIF = {}
SS.motif_of = lambda obj, outline=None, half_width=None: MOTIF["motif"]
SS.outline_color = lambda obj: "O"
SS.level_color = lambda obj, d, shown: ("L", d)
SS.motifs_of = lambda obj: None
LEVEL_OBJECT = object()
SOURCES = {}
CANCELLED = []
bg.cancel = lambda key: CANCELLED.append(key)


def below_of(below):
    return {"face": int(below.face), "base": [str(int(below.base[0])), str(int(below.base[1]))], "d": B(below.d), "height": bits(below.height),
            "foot": B(below.foot), "base_offset": B(below.base_offset)}


def write_level(obj, st, d, shown, built):
    """A finished build written: drawn from now on, with an object unless it came out empty"""
    record = built[1]
    record.shown = shown
    st.drawn[d] = (None if record.empty else LEVEL_OBJECT, record)


def recolor(obj, d, level_obj, record, shown):
    record.shown = shown
    return 0 if record.sizes is None else len(record.sizes)


def build_level(obj, world, faces, st, motifs, d, shown, coarse, foot, center, reach, text, camera, outline_within, height, below,
                wait=True, priority=0.0, urgent=True):
    """A build asked of a worker thread: under way (build_level()'s bookkeeping; its result is made when it lands)"""
    now = CLOCK[0]
    job = st.jobs.get(d)
    if job is not None and np.linalg.norm(np.asarray(center) - job[2]) < SS.FRESH * reach:
        st.jobs[d] = job[:1] + (priority,) + job[2:5] + (urgent or job[5],)
        return
    st.jobs[d] = (now, priority, np.array(center, dtype=float), text, coarse, urgent)
    SOURCES[d] = dict(asked=TICK[0], world=world, text=text, shown=shown, coarse=coarse, center=np.array(center, dtype=float), reach=float(reach),
                      camera=np.array(camera, dtype=float), outline_within=float(outline_within), height=float(height))


SS.write_level, SS.recolor, SS.build_level = write_level, recolor, build_level
TICK = [0]
LANDED = []


def made(d, source):
    """What a build of level d asked for would come out as: the record of a build of that (varying in what a real one
    varies in, by its level)"""
    coarse = source["coarse"]
    empty = coarse and d % 5 == 0
    near = source["height"] < source["outline_within"]
    faces = 0 if empty else 4 + d % 5
    world = source["world"]
    return SS.Drawn(source["text"], world.n, source["center"], source["reach"] if d % 2 == 0 else 0.8 * source["reach"], 1.0,
                    cover=0 if coarse and not empty and d % 3 == 0 and source["asked"] >= COVER_FROM else None, coarse=coarse, camera=source["camera"] if near else None,
                    split_height=2.0 * source["height"] if not coarse and d % 4 == 0 else None, empty=empty,
                    sizes=np.zeros(faces, dtype=np.int64), holds=1.2 * source["height"] if d % 3 == 0 else None,
                    urgent=source["height"] / 64.0 if d % 6 == 0 else None)


def collect(obj, st):
    """The builds that landed since the last tick (collect() as the add-on has it, from the script's list)"""
    now = CLOCK[0]
    for d, record, ran in LANDED:
        job = st.jobs.pop(d, None)
        if job is not None:
            st.ready[d] = (None, record, None)
            st.motion.costs.took("floor coarse" if job[4] else "floor plain", ran)
            if job[5]:
                st.motion.took("floor", now - job[0])


SS.collect = collect


def built_of(record, text_index):
    """A record as the engine's Built has it (its world by the run's text index)"""
    return [text_index, B(record.center), None if record.camera is None else B(record.camera), bits(record.window), record.coarse,
            record.cover is not None, bool(record.empty), None if record.split_height is None else bits(record.split_height),
            None if record.holds is None else bits(record.holds), None if record.urgent is None else bits(record.urgent), len(record.sizes)]


class Run:
    def __init__(self, name, faces, world):
        self.faces, self.texts, self.ticks = faces, [], []
        TICK[0] = 0
        self.st = SS.State(0, f"record sub tick {name}" + (f" {world.n}" if SMOOTH else ""))  # (a map's motion is its State's label's: one a run)
        self.world, self.world_index = world, None
        SS.faces_of = lambda obj, top: faces
        SS.state_of = lambda obj, top: self.st
        SOURCES.clear()
        LANDED.clear()
        CANCELLED.clear()

    def text(self, text):
        if text not in self.texts:
            self.texts.append(text)
        return self.texts.index(text)

    def kept(self):
        """The kept levels after a tick: how many, the finest and coarsest, and one hash of them all"""
        levels = self.st.levels
        words = []
        for d in sorted(levels):
            level = levels[d]
            words += [int(d), len(level.face), len(level.roots)] + ([] if SMOOTH else [bits(level.window)]) + [bits(level.scale), engine_maps.level_hash(level, False)]
        found = {"count": len(levels), "lo": min(levels, default=0), "hi": max(levels, default=0), "hash": engine_maps.hash_words(words) if words else 0}
        if SMOOTH:
            found["windows"] = [bits(levels[d].window) for d in sorted(levels)]
        return found

    def tick(self, world, camera, sight, start):
        """One tick of the floor: the inputs, what FloorTick makes of them and the decisions, as the module's doc says"""
        st = self.st
        TICK[0] += 1
        CLOCK[0] += DT
        now = CLOCK[0]
        below = surface.Below(world, np.asarray(camera, dtype=float))
        # The builds that land this tick: those asked LAG ticks ago, the first LANDING of them
        landing = [d for d in st.jobs if d in SOURCES and TICK[0] - SOURCES[d]["asked"] >= LAG][:LANDING]
        LANDED.clear()
        finished = []
        for d in landing:
            record, ran = made(d, SOURCES[d]), 0.002 + 0.0005 * (d % 5)
            LANDED.append((d, record, ran))
            finished.append({"d": d, "ran": bits(ran), "built": built_of(record, self.text(SOURCES[d]["text"]))})
        tick = SS.FloorTick()
        tick._take(OBJ, world, np.asarray(camera, dtype=float), below, sight, start)
        entry = {"world": self.text(world.text()), "levels": int(world.n), "below": below_of(below), "camera": B(camera), "sight": bits(sight),
                 "start": start, "now": bits(now), "finished": finished,
                 "measured": {"r": int(tick.r), "tile0": bits(tick.tile0), "px0": bits(tick.px0), "height": bits(tick.height), "foot": B(tick.foot),
                              "speed": bits(tick.speed), "foot_soon": B(tick.foot_soon), "camera_soon": B(tick.camera_soon),
                              "sight_ahead": bits(tick.sight_ahead), "finest": int(tick.finest), "plain": int(tick.plain),
                              "drawable": int(tick.drawable)},
                 "kept": self.kept(), "first": bool(tick.first)}
        if not tick.first:
            decided = SS._native.floor_decide(*tick.given())
            actions, wanted, covered = decided
            entry["actions"] = [[a[0], a[1]] + [(bits(x) if isinstance(x, float) else B(x) if isinstance(x, (tuple, list, np.ndarray)) else x) for x in a[2:]]
                                for a in actions]
            # (the Asks first: carry_out() registers each with the kept levels, asked of them after)
            tick.carry_out(actions, wanted, covered)
            entry["wanted"] = [[int(d), bits(shown), bool(coarse)] for d, shown, coarse in wanted]
            entry["covered"] = bool(covered)
            entry["asked"] = [[a[1], bits(SS.wanted_window(st, world, world.text(), a[1], np.asarray(a[6], dtype=float), 0.25 * a[7], now))]
                              for a in actions if a[0] == "ask"]
            # finish(): each level wanted placed, the tint from the coarsest drawn, the levels with objects
            places = []
            for d, _shown, _coarse in wanted:
                level_obj, record = st.drawn.get(d, (None, None))
                if level_obj is not None:
                    offset, scale = surface.transform(world, world.text(), record)
                    places.append([int(d), B(offset + scale * record.center), bits(scale)])
            top = max(tick.drawable, min(st.drawn, default=tick.drawable))
            color = None if covered else SS.giant_tint(OBJ, world, tick.faces, below, st, top, tick.foot, tick.sight)
            source = st.giant_walk[2] if st.giant_walk is not None and color is not None else None
            entry["finish"] = {"places": places, "tint": None if source is None else [int(source), color == "O"],
                               "pushed": [int(d) for d in sorted(st.drawn, reverse=True) if st.drawn[d][0] is not None]}
            entry["drawable_after"] = int(tick.drawable)
        else:
            entry["drawable_after"] = int(tick.drawable)
        self.ticks.append(entry)
        return tick, below


def script(run, first, second):
    world, faces, center, window, d = first
    center = np.asarray(center, dtype=float)
    below0 = surface.Below(world, center)
    surface_point = world.rho * below0.foot
    normal = np.asarray(below0.normal, dtype=float)
    aside = np.cross(normal, [0.3, 0.5, 0.8])
    aside /= np.linalg.norm(aside)
    # The height the finest level drawn is level d at: its bars min_bar_px wide
    tile = SS.surface_tile(world, faces, below0, d)
    height0 = tile * SCALES
    steps = [height0 * SINK ** k for k in range(6)] + [height0 * SINK ** (4 - k) for k in range(4)]
    for k, h in enumerate(steps):
        camera = surface_point + h * normal + DRIFT * height0 * k * aside
        run.tick(world, camera, SIGHT * h, k == 0)
    # The same point in the second world, the flight on: its levels made that world's, the records placed
    then = second[0]
    offset, scale = surface.transform(then, then.text(), types.SimpleNamespace(world_text=world.text(), transform=None))
    for k in range(4):
        h = steps[-1] * SINK ** (k + 1)
        camera = surface_point + h * normal + DRIFT * height0 * (len(steps) + k) * aside
        run.tick(then, offset + scale * camera, SIGHT * h * scale, False)


runs = []
for name, folder, pairs in RUNS:
    worlds = {}
    for _file, call in engine_maps.calls(bg, os.path.join(recorded, folder), "surface_substitution.Level.keep_near_"):
        level, (world, faces, _centers, window, center), _kwargs = bg.loads(call["before"])
        worlds.setdefault(world.n, (world, faces, center, window, int(level.d)))
    for n, then in pairs:
        MOTIF["motif"] = SS.Hankin(worlds[n][1].rule, "hankin54", 0.007, 0.25)
        run = Run(name, worlds[n][1], worlds[n][0])
        script(run, worlds[n], worlds[then])
        runs.append({"map": name, "from": folder, "n": n, "worlds": run.texts, "ticks": run.ticks})
        flight = [t for t in run.ticks if not t["start"]]
        print(name, "n", n, "then", then, "d", worlds[n][4], len(run.ticks), "ticks;",
              "finest", [t["measured"]["finest"] for t in run.ticks], "plain", [t["measured"]["plain"] for t in run.ticks],
              "drawable", [(t["measured"]["drawable"], t["drawable_after"]) for t in run.ticks], flush=True)
        print("   actions", [{k: sum(1 for a in t["actions"] if a[0] == k) for k in ("write", "drop", "recolor", "ask", "free", "cancel")} for t in flight],
              "kept", [t["kept"]["count"] for t in run.ticks], "tints", [t["finish"]["tint"] for t in flight], flush=True)
json.dump({"about": "sub_tick (SubFloor) against Eternal Return's Python (surface_substitution's FloorTick._take(), given(), carry_out() and "
                    "finish()'s tint) on the worlds of calls recorded in flight: tools/record_engine_sub_tick.py. Floats as their 64 bits, whole "
                    "numbers in decimal.",
           "hankin": {"style": "hankin54", "half_width": bits(0.007), "outline": bits(0.25)},
           "settings": {k: (B(v) if isinstance(v, list) else bits(v)) for k, v in SETTINGS.items()},
           "constants": {"fresh": bits(SS.FRESH), "box_corner": bits(SS.BOX_CORNER), "fade_steps": SS.FADE_STEPS, "fade_grain": SS.substitution.FADE_STEPS,
                         "fade_hold": bits(SS.FADE_HOLD), "ink": bits(SS.INK), "urgent_share": bits(SS.URGENT_SHARE), "build_slack": bits(SS.BUILD_SLACK),
                         "split_follow": bits(SS.SPLIT_FOLLOW), "write_faces": SS.WRITE_FACES, "refresh": bits(schedule.REFRESH),
                         "view_reach": bits(schedule.VIEW_REACH), "urgency_time": bits(schedule.URGENCY_TIME), "overbuilt": bits(schedule.OVERBUILT)},
           "runs": runs}, open(out, "w"), separators=(",", ":"))
print(len(runs), "runs,", sum(len(run["ticks"]) for run in runs), "ticks,", os.path.getsize(out) // 1024, "KB")
