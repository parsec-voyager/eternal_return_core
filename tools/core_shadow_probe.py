"""A flight harness probe (the add-on's tools/flight_sim.py --probe) flying the core's flight beside the add-on's own:
TODO.md section 9's shadow run, the step before Blender's add-on flies by the core (the thin caller).

Each tick of the add-on's ER_OT_Fly, a Drone of the core's flight (eternal_return_flight, as Godot's host flies:
the binding's _native.Scene and _native.Drone) is set to the add-on's pose at the start of the tick (Drone.follow())
and flown one tick by the same raw axes the add-on read (its controls.read_axes()) and the scene's settings as the
exporter writes them (tools/export_common.py's scene_settings() and rig()), measuring the selection through Blender
(its origin, and the nearest point of its mesh, as flight.get_closest_point_on_mesh() measures). The flight sticks
are held at rest for the core: the add-on's physics moves the drone between its ticks, a frame at a time, and the
core's a tick at a time, so what's compared is what the tick's features do (the scale and zoom controls, auto scale,
lens clip, the brake, orbit, tidal lock, loop), as vectors/features compares them: at the end of the tick, the camera's
place, its turn, the drone's scale and the clip planes, to the features test's tolerances; and gravity's pull, the one
the core's physics took from its last step against the one the add-on's last tick set (core_tick()). The physics' frame
is the Drone object's turn, as the add-on's physics flies in its space (with nothing selected, gravity pulls down its
Z). A click's scaling config, or a let go's default_config, changes the settings the core's Scene is made from
(scene_now()), the scale's limits a tick later, as the add-on reads them; and each config the add-on applies is
applied by the core too (Scene.apply_config(), as the thin caller will), its settings then against the add-on's
(config_applied()).

It reads the add-on from outside and contains none of its code. The binding is the core repo's own build
(python/eternal_return_core/_native.abi3.so, or SHADOW_NATIVE), loaded beside the add-on's installed wheel. Writes
<out>/core_shadow.txt and prints SHADOW lines: each tick that parted, the worst of each measure (and its tick), and how
many times the settings changed in flight. SHADOW_DEBUG=1 prints each parted tick's details, SHADOW_TICKS=n,m,... those
ticks' (from where, the relabels, both ends, the core's distance, the pulls).
"""
import importlib.machinery
import importlib.util
import json
import math
import os
import sys
import types

CORE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ADDON = os.path.expanduser("~/workspaces/eternal_tide_blender")
PLACE, TURN, SCALE, CLIP, PULL = 1e-4, 5e-4, 1e-4, 1e-4, 1e-4
# The add-on's flight tick, and the core's step
STEP = 0.01

STATE = {"native": None, "drone": None, "scene": None, "axes": None, "start": None, "ticks": 0, "parted": [],
         "worst": [(0.0, 0)] * 5, "on_drone": None, "error": None, "settings_changed": 0, "configs": [],
         "config_parted": []}


def native():
    """The core repo's binding, as er_core_dev._native (its init is PyInit__native, so it keeps that last name)"""
    if STATE["native"] is None:
        path = os.environ.get("SHADOW_NATIVE", os.path.join(CORE, "python", "eternal_return_core", "_native.abi3.so"))
        sys.modules.setdefault("er_core_dev", types.ModuleType("er_core_dev"))
        loader = importlib.machinery.ExtensionFileLoader("er_core_dev._native", path)
        spec = importlib.util.spec_from_file_location("er_core_dev._native", path, loader=loader)
        module = importlib.util.module_from_spec(spec)
        loader.exec_module(module)
        STATE["native"] = module
    return STATE["native"]


def exporter():
    """The add-on repo's tools/export_common.py (scene_settings(), rig())"""
    spec = importlib.util.spec_from_file_location("er_export_common", os.path.join(ADDON, "tools", "export_common.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def quat(q):
    return (q.w, q.x, q.y, q.z)


def multiply(a, b):
    return (a[0] * b[0] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3],
            a[0] * b[1] + a[1] * b[0] + a[2] * b[3] - a[3] * b[2],
            a[0] * b[2] - a[1] * b[3] + a[2] * b[0] + a[3] * b[1],
            a[0] * b[3] + a[1] * b[2] - a[2] * b[1] + a[3] * b[0])


def angle(a, b):
    unit = lambda q: tuple(x / math.sqrt(sum(c * c for c in q)) for x in q)
    a, b = unit(a), unit(b)
    sign = -1.0 if sum(x * y for x, y in zip(a, b)) < 0.0 else 1.0
    minus = math.sqrt(sum((x - sign * y) ** 2 for x, y in zip(a, b)))
    plus = math.sqrt(sum((x + sign * y) ** 2 for x, y in zip(a, b)))
    return 4.0 * math.atan2(minus, plus)


def pose(m):
    """The add-on's drone as the core's pose and clip describe it: the camera's place, the camera's turn, the drone's
    scale, the clip planes"""
    camera = m.get_camera_matrix()
    return (tuple(camera.translation), quat(camera.to_3x3().normalized().to_quaternion()),
            m.drone_obj.matrix_world.to_scale().x, (m.drone_camera.data.clip_start, m.drone_camera.data.clip_end))


class Surroundings:
    """The selection as the add-on measures it: its origin, and the nearest point of its mesh; a sphere's or surface
    map's crossing of a move (stop at surface: the map's own crossing(), the signed heights of its ends)"""
    def __init__(self, m):
        self.m = m

    def crossing(self, a, b):
        import mathutils
        m = self.m
        selected = m.selected_obj if m.selected_obj_bool else None
        anchored = m.anchored_map(selected) if selected is not None else None
        if anchored is None:
            return None
        return anchored.crossing(selected, mathutils.Vector(a), mathutils.Vector(b))

    def measure(self, p):
        import bpy
        import mathutils
        m = self.m
        selected = m.selected_obj if m.selected_obj_bool else None
        if selected is None or not hasattr(selected, "matrix_world"):
            return None
        world = selected.matrix_world
        anchored = m.anchored_map(selected)
        if anchored is not None:
            # A sphere or surface map: its center (the pivot zoom and orbit go about) and the nearest point of its
            # surface, which it's always measured to (flight.get_selected_object_diff_vector())
            camera = mathutils.Vector(p)
            surface = camera + mathutils.Vector(anchored.surface_vector(selected, camera))
            center = camera + mathutils.Vector(anchored.center_vector(selected, camera))
            return (tuple(center), tuple(surface), True, quat(world.to_quaternion()), hash(selected.name) & 0xFFFFFFFF)
        nearest = None
        if m.fractal.is_fractal(selected):
            # An endless fractal has no mesh of its own: the nearest point of the shapes it draws round the drone
            nearest = tuple(m.fractal.closest_point(selected, mathutils.Vector(p)))
        elif selected.type == 'MESH':
            evaluated = selected.evaluated_get(bpy.context.view_layer.depsgraph)
            found, point, _normal, _index = evaluated.closest_point_on_mesh(world.inverted_safe() @ mathutils.Vector(p))
            if found:
                nearest = tuple(world @ point)
        return (tuple(world.translation), nearest, False, quat(world.to_quaternion()), hash(selected.name) & 0xFFFFFFFF)


def scene_now(m):
    """The scene's flight from its settings as they are now (a click's config changes them, and a let go's
    default_config), but for the scale's limits: as they were at the tick's start. The add-on reads min_scale and
    max_scale first thing in its tick (fly_tick()), before the tick's click, so a config that changes them takes hold
    a tick later (its fit_scale_range() then, by looping or in place), where the core's step, given the new limits,
    fits the drone into them at once: flown so, the core looped a tick early, and the add-on's pose it followed the
    next tick undid the loop but not what its features had carried through it (auto scale's reference, Max Distance
    From the Start's), a loop's factor off from then on: the two parted for the rest of the flight. On a sphere or
    surface map (selected), the scene's own loop off: the map's world loops (as Godot's host builds its maps'
    flight)"""
    import bpy
    export = STATE.setdefault("export", exporter())
    settings = export.scene_settings()
    settings["control_settings"]["min_scale"], settings["control_settings"]["max_scale"] = STATE["limits"]
    settings = json.dumps(settings)
    import mathutils
    rig = export.rig(mathutils.Matrix.Identity(4))
    selected = m.selected_obj if m.selected_obj_bool else None
    surface = selected is not None and (m.anchored_map(selected) is not None or m.endless.is_endless(selected))
    if STATE.get("settings") != (settings, surface) or STATE["scene"] is None:
        # (a click's config, or a deselect's default_config: counted, so a flight shows it flew through some)
        STATE["settings_changed"] += STATE["scene"] is not None and STATE["settings"][0] != settings
        STATE["settings"] = (settings, surface)
        STATE["scene"] = native().Scene(settings, json.dumps(rig), None, surface)
        STATE["on_drone"] = tuple(rig.get("camera", (1.0, 0.0, 0.0, 0.0)))
    return STATE["scene"]


def start_tick(m, orbiting):
    """The tick's start: the add-on's pose and the axes read, for the core's tick (flown at the tick's end, when the
    tick's own click has made its selection, as the add-on's moves see it); the physics' frame (the Drone object's
    turn); and gravity's pull as the add-on's physics has had it since its last tick (gravity.pull(), set at that tick's
    end in the Drone object's space: here in world axes); and the scale's limits as the add-on reads them, before the
    tick's click (scene_now())"""
    import bpy
    import mathutils
    frame = m.drone_obj.matrix_world.to_3x3().normalized()
    pull = frame @ mathutils.Vector(STATE["gravity"].pull())
    STATE["start"] = (pose(m), list(STATE["axes"] or []), orbiting, quat(frame.to_quaternion()), tuple(pull))
    STATE["loops"] = []
    settings = bpy.context.scene.control_settings
    STATE["limits"] = (float(settings.min_scale), float(settings.max_scale))


def core_tick(m):
    """The core's drone set to the add-on's pose at the tick's start, then flown one tick by the axes read (the flight
    sticks at rest but while orbiting, when they turn the drone about the selection, not in place).

    Gravity: the core's step starts with its physics, pulled by the pull its last step left (toward what it measured
    then, or with nothing selected down its frame's Z), where the add-on's physics pulls the drone between its ticks,
    a frame at a time, by the pull its last tick set (flight.gravity_pull()). So the core's drone starts the tick with
    the velocity that pull, as the add-on worked it out, takes away in a step: where the two pulls agree, its physics
    leaves it at rest, and what's left of its velocity after the step is how far apart they are (end_tick())."""
    import bpy
    scene = scene_now(m)
    if scene.error is not None:
        STATE["error"] = scene.error
        return False
    (position, turn, scale, clip), axes, orbiting, frame, pull = STATE["start"]
    STATE["pull"], STATE["from"] = pull, (position, scale)
    on = STATE["on_drone"]
    back = (on[0], -on[1], -on[2], -on[3])
    if STATE["drone"] is None:
        STATE["drone"] = native().Drone(scene, position, scale)
    drone = STATE["drone"]
    # (each number as the state's own exact text: Python's repr of a float reads back to the same bits)
    exact = lambda x: [repr(float(v)) for v in x] if isinstance(x, (tuple, list)) else repr(float(x))
    drone.follow(json.dumps({k: exact(v) for k, v in {
        "position": position, "orientation": multiply(turn, back), "frame": frame, "scale": scale,
        "clip": clip, "clip_rest": bpy.context.scene.control_settings.default_clip_start,
        "velocity": tuple(-STEP * g for g in pull)}.items()}))
    rest = {"throttle": 0.0} if orbiting else {"throttle": 0.0, "yaw": 0.0, "pitch": 0.0, "roll": 0.0}
    # The map's loops this tick (a sphere's or a surface map's world relabeled: flight._loop_scale() moves the drone
    # back by the map's move, then scales it by the factor about the map's origin), the core's drone relabeled alike,
    # first: its step measures the map as it is now, after them (auto scale goes by ratios, so the order is the same)
    if STATE.get("loops") and os.environ.get("SHADOW_DEBUG"):
        print(f"SHADOWDEBUG tick {STATE['ticks'] + 1}: loops {STATE['loops']}")
    STATE["applied"] = STATE.pop("loops", [])
    for factor, offset in STATE["applied"]:
        drone.rescale(factor, offset)
    STATE["flown"] = drone.frame(scene, axes, rest, STEP, Surroundings(m))
    return True


def end_tick(m):
    """The tick's end: the add-on's pose against the core's"""
    if STATE["start"] is None:
        return
    flown = core_tick(m)
    STATE["start"] = None
    if not flown:
        return
    position, turn, scale, clip = pose(m)
    core_position, core_turn, _frame, core_scale = STATE["drone"].pose
    core_clip = STATE["drone"].clip
    length = lambda a: math.sqrt(sum(x * x for x in a))
    # (to float32's rounding of the lengths the place was worked from: its distance from the origin, and how far this
    # tick's relabels moved it, a recenter's thousands of units on an endless map)
    moved = sum(length(offset) for _factor, offset in STATE.get("applied") or [])
    place = length([a - b for a, b in zip(core_position, position)]) / (1.0 + length(position) + moved)
    turned = angle(multiply(core_turn, STATE["on_drone"]), turn)
    scaled = abs(core_scale / scale - 1.0)
    clipped = max(abs(core_clip[0] / clip[0] - 1.0), abs(core_clip[1] / clip[1] - 1.0))
    # Gravity: the velocity the core's step left (core_tick(): none where its pull and the add-on's agree), as a share
    # of the pull's strength (the core's pull less the add-on's, in a step)
    import bpy
    strength = abs(bpy.context.scene.drone_physics.gravity)
    # (the state's numbers are exact text: exact())
    velocity = [float(v) for v in json.loads(STATE["drone"].state())["velocity"]]
    pulled = length(velocity) / STEP / (strength if strength > 0.0 else 1.0)
    STATE["ticks"] += 1
    # (each measure's worst, and the tick it was at)
    STATE["worst"] = [max(w, (x, STATE["ticks"]))
                      for w, x in zip(STATE["worst"], (place, turned, scaled, clipped, pulled))]
    parted = place > PLACE or turned > TURN or scaled > SCALE or clipped > CLIP or pulled > PULL
    # (SHADOW_DEBUG: each parted tick's details; SHADOW_TICKS, ticks by number, e.g. a worst one's: "1234,1240")
    asked = str(STATE["ticks"]) in os.environ.get("SHADOW_TICKS", "").split(",")
    if (parted and os.environ.get("SHADOW_DEBUG")) or asked:
        print(f"SHADOWDEBUG {'parted ' if parted else ''}tick {STATE['ticks']}: from {STATE['from']}, relabels "
              f"{STATE.get('applied')}, core {core_position} scale {core_scale} clip {core_clip}, distance "
              f"{STATE['flown'][1]}; add-on {position} scale {scale} clip {clip}; the core's pull less the add-on's "
              f"{[v / STEP for v in velocity]}, the add-on's {STATE['pull']}")
    if parted:
        STATE["parted"].append(f"tick {STATE['ticks']}: place {place:.2e}, turn {turned:.2e}, scale {scaled:.2e} "
                               f"(core {core_scale:.6g}, add-on {scale:.6g}), clip {clipped:.2e}, pull {pulled:.2e}")


def same(a, b):
    """Two settings' values alike, but for float32's rounding (Blender keeps a float setting in float32: a config's
    0.245 reads back 0.24500000476837158)"""
    if isinstance(a, list) and isinstance(b, list):
        return len(a) == len(b) and all(same(x, y) for x, y in zip(a, b))
    number = lambda x: isinstance(x, (int, float)) and not isinstance(x, bool)
    if not (number(a) and number(b)):
        return a == b
    return abs(a - b) <= 1e-6 * max(abs(a), abs(b))


def config_applied(before, config, after, source):
    """A scaling config the add-on applied (a click's, a let go's default_config, Select Nearest's), as the thin caller
    will apply it: the core's Scene of the settings before it, Scene.apply_config(); its settings then against the
    add-on's (set_scaling_config())"""
    import mathutils
    export = STATE["export"]
    scene = native().Scene(json.dumps(before), json.dumps(export.rig(mathutils.Matrix.Identity(4))), None, False)
    scene.apply_config(json.dumps(config))
    core = json.loads(scene.settings)["control_settings"]
    differ = [f"{prop} core {core.get(prop)!r}, add-on {value!r}"
              for prop, value in after["control_settings"].items() if not same(core.get(prop), value)]
    STATE["configs"].append(f"{source} (tick {STATE['ticks'] + 1})")
    if differ:
        STATE["config_parted"].append(f"tick {STATE['ticks'] + 1}: {source}'s config: " + "; ".join(differ))


def wrap_configs(fly):
    """Each scaling config the Fly operator (class fly) applies, applied by the core too (config_applied())"""
    real = fly.set_scaling_config

    def set_config(self, config, source_name):
        export = STATE.setdefault("export", exporter())
        before = export.scene_settings()
        real(self, config, source_name)
        found = export.config_json(config)
        if found is not None:
            config_applied(before, found, export.scene_settings(), source_name)
    fly.set_scaling_config = set_config


def setup(m):
    """Wraps the add-on's controls.read_axes() (the raw axes), controls.convert() (each tick's first call) and
    velocity.set_shown() (called by the tick once its moves are done)"""
    controls = importlib.import_module(m.__package__ + ".controls")
    velocity = importlib.import_module(m.__package__ + ".velocity")
    STATE["gravity"] = importlib.import_module(m.__package__ + ".gravity")
    read_axes, convert, set_shown = controls.read_axes, controls.convert, velocity.set_shown

    def read(controller):
        axes = read_axes(controller)
        STATE["axes"] = [float(a) for a in axes]
        return axes

    def converted(raw, scene):
        out = convert(raw, scene)
        start_tick(m, out.get("orbit", 0.0) > 0.5)
        if not STATE.get("configs_wrapped"):
            # The harness copies the operator's methods into a class of its own before the probes' setup: the wrap goes
            # on that class, the tick's own (fly_tick()'s self, which calls this)
            STATE["configs_wrapped"] = True
            wrap_configs(type(sys._getframe(1).f_locals["self"]))
        return out

    def shown(on):
        end_tick(m)
        return set_shown(on)

    controls.read_axes, controls.convert, velocity.set_shown = read, converted, shown

    # The maps' loops: each one's factor, the map origin's move, and the map's origin after it
    for name in ("surface", "sphere"):
        module = importlib.import_module(m.__package__ + "." + name)
        def wrapped(obj, factor, camera_world, real=module.loop):
            move = real(obj, factor, camera_world)
            # (moved back by the map origin's move, then scaled by the factor about its origin)
            f, origin, v = float(factor), tuple(obj.matrix_world.translation), tuple(move) if move is not None else (0.0,) * 3
            STATE.setdefault("loops", []).append((f, tuple(o * (1.0 - f) - f * x for o, x in zip(origin, v))))
            return move
        module.loop = wrapped

        # Its recenters: the anchor moved under the drone, and the drone back by the map origin's move (a relabel of
        # factor 1: flight.recenter_endless())
        def recentered(obj, camera_world, real=module.recenter_move):
            move = real(obj, camera_world)
            if move is not None:
                STATE.setdefault("loops", []).append((1.0, tuple(-x for x in move)))
            return move
        module.recenter_move = recentered

    # An endless map's loops (flight._loop_scale(): scaled by the factor about the map's origin, then moved by the
    # anchor's remainder, endless.scale_anchor()) and recenters (by whole steps, endless.recenter_steps())
    endless = importlib.import_module(m.__package__ + ".endless")
    def anchor_scaled(obj, factor, camera_location, real=endless.scale_anchor):
        remainder = real(obj, factor, camera_location)
        f, origin = float(factor), tuple(obj.matrix_world.translation)
        move = (obj.matrix_world.to_3x3() @ endless.along_axes(obj, remainder)) if remainder else (0.0, 0.0, 0.0)
        STATE.setdefault("loops", []).append((f, tuple(o * (1.0 - f) + x for o, x in zip(origin, move))))
        return remainder
    # (the recenters that happen: endless.shift_anchor(), which flight.recenter_endless() follows with the drone's move
    # back by the steps; endless.recenter_steps() is also only asked, by the harness among others)
    def anchor_shifted(obj, steps, real=endless.shift_anchor):
        step = float(obj[endless.PROPERTY]["step"])
        move = obj.matrix_world.to_3x3() @ endless.along_axes(obj, [-s * step for s in steps])
        real(obj, steps)
        STATE.setdefault("loops", []).append((1.0, tuple(move)))
    endless.scale_anchor, endless.shift_anchor = anchor_scaled, anchor_shifted

    # Keep Drone at Origin (flight.move_world_origin()): the world moved by minus the shift world_offset took (after its
    # float32 rounding), the drone with it: a relabel of factor 1
    def world_moved(scene, location, real=m.move_world_origin):
        before = tuple(scene.drone_rig.world_offset)
        real(scene, location)
        shift = tuple(n - o for n, o in zip(scene.drone_rig.world_offset, before))
        STATE.setdefault("loops", []).append((1.0, tuple(-x for x in shift)))
    m.move_world_origin = world_moved


def report(out):
    worst = ", ".join(f"{name} {value:.1e}" + (f" (tick {tick})" if value > 0.0 else "")
                      for name, (value, tick) in zip(("place", "turn", "scale", "clip", "pull"), STATE["worst"]))
    lines = [f"SHADOW {STATE['ticks']} ticks, {len(STATE['parted'])} parted; worst {worst}; the settings changed "
             f"{STATE['settings_changed']} times in flight; {len(STATE['configs'])} configs applied"
             + (f" ({', '.join(STATE['configs'])})" if STATE["configs"] else "")
             + f", {len(STATE['config_parted'])} by the core otherwise"]
    if STATE["error"]:
        lines.append(f"SHADOW the scene's settings made no flight: {STATE['error']}")
    lines += [f"SHADOW {line}" for line in (STATE["config_parted"] + STATE["parted"])[:20]]
    print("\n".join(lines))
    with open(os.path.join(out, "core_shadow.txt"), "w") as f:
        f.write("\n".join(lines) + "\n")
