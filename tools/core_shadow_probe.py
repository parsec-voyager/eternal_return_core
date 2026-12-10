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
place, its turn, the drone's scale and the clip planes, to the features test's tolerances.

It reads the add-on from outside and contains none of its code. The binding is the core repo's own build
(python/eternal_return_core/_native.abi3.so, or SHADOW_NATIVE), loaded beside the add-on's installed wheel. Writes
<out>/core_shadow.txt and prints SHADOW lines: each tick that parted, and the worst of each measure.
"""
import importlib.machinery
import importlib.util
import json
import math
import os
import sys
import types

CORE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ADDON = os.path.expanduser("~/workspaces/eternal_return")
PLACE, TURN, SCALE, CLIP = 1e-4, 5e-4, 1e-4, 1e-4

STATE = {"native": None, "drone": None, "scene": None, "axes": None, "start": None, "ticks": 0, "parted": [],
         "worst": [0.0, 0.0, 0.0, 0.0], "on_drone": None, "error": None}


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
    """The scene's flight from its settings as they are now (a click's config changes them); on a sphere or surface
    map (selected), the scene's own loop off: the map's world loops (as Godot's host builds its maps' flight)"""
    import bpy
    export = STATE.setdefault("export", exporter())
    settings = json.dumps(export.scene_settings())
    import mathutils
    rig = export.rig(mathutils.Matrix.Identity(4))
    selected = m.selected_obj if m.selected_obj_bool else None
    surface = selected is not None and (m.anchored_map(selected) is not None or m.endless.is_endless(selected))
    if STATE.get("settings") != (settings, surface) or STATE["scene"] is None:
        STATE["settings"] = (settings, surface)
        STATE["scene"] = native().Scene(settings, json.dumps(rig), None, surface)
        STATE["on_drone"] = tuple(rig.get("camera", (1.0, 0.0, 0.0, 0.0)))
    return STATE["scene"]


def start_tick(m, orbiting):
    """The tick's start: the add-on's pose and the axes read, for the core's tick (flown at the tick's end, when the
    tick's own click has made its selection, as the add-on's moves see it)"""
    STATE["start"] = (pose(m), list(STATE["axes"] or []), orbiting)
    STATE["loops"] = []


def core_tick(m):
    """The core's drone set to the add-on's pose at the tick's start, then flown one tick by the axes read (the flight
    sticks at rest but while orbiting, when they turn the drone about the selection, not in place)"""
    import bpy
    scene = scene_now(m)
    if scene.error is not None:
        STATE["error"] = scene.error
        return False
    (position, turn, scale, clip), axes, orbiting = STATE["start"]
    on = STATE["on_drone"]
    back = (on[0], -on[1], -on[2], -on[3])
    if STATE["drone"] is None:
        STATE["drone"] = native().Drone(scene, position, scale)
    drone = STATE["drone"]
    # (each number as the state's own exact text: Python's repr of a float reads back to the same bits)
    exact = lambda x: [repr(float(v)) for v in x] if isinstance(x, (tuple, list)) else repr(float(x))
    drone.follow(json.dumps({k: exact(v) for k, v in {
        "position": position, "orientation": multiply(turn, back), "frame": (1.0, 0.0, 0.0, 0.0), "scale": scale,
        "clip": clip, "clip_rest": bpy.context.scene.control_settings.default_clip_start,
        "velocity": (0.0, 0.0, 0.0)}.items()}))
    rest = {"throttle": 0.0} if orbiting else {"throttle": 0.0, "yaw": 0.0, "pitch": 0.0, "roll": 0.0}
    # The map's loops this tick (a sphere's or a surface map's world relabeled: flight._loop_scale() moves the drone
    # back by the map's move, then scales it by the factor about the map's origin), the core's drone relabeled alike,
    # first: its step measures the map as it is now, after them (auto scale goes by ratios, so the order is the same)
    if STATE.get("loops") and os.environ.get("SHADOW_DEBUG"):
        print(f"SHADOWDEBUG tick {STATE['ticks'] + 1}: loops {STATE['loops']}")
    STATE["applied"] = STATE.pop("loops", [])
    for factor, offset in STATE["applied"]:
        drone.rescale(factor, offset)
    drone.frame(scene, axes, rest, 0.01, Surroundings(m))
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
    STATE["ticks"] += 1
    STATE["worst"] = [max(w, x) for w, x in zip(STATE["worst"], (place, turned, scaled, clipped))]
    if (place > PLACE or turned > TURN or scaled > SCALE or clipped > CLIP) and os.environ.get("SHADOW_DEBUG"):
        print(f"SHADOWDEBUG parted tick {STATE['ticks']}: relabels {STATE.get('applied')}, core {core_position} "
              f"scale {core_scale}, add-on {position} scale {scale}")
    if place > PLACE or turned > TURN or scaled > SCALE or clipped > CLIP:
        STATE["parted"].append(f"tick {STATE['ticks']}: place {place:.2e}, turn {turned:.2e}, scale {scaled:.2e} "
                               f"(core {core_scale:.6g}, add-on {scale:.6g}), clip {clipped:.2e}")


def setup(m):
    """Wraps the add-on's controls.read_axes() (the raw axes), controls.convert() (each tick's first call) and
    velocity.set_shown() (called by the tick once its moves are done)"""
    controls = importlib.import_module(m.__package__ + ".controls")
    velocity = importlib.import_module(m.__package__ + ".velocity")
    read_axes, convert, set_shown = controls.read_axes, controls.convert, velocity.set_shown

    def read(controller):
        axes = read_axes(controller)
        STATE["axes"] = [float(a) for a in axes]
        return axes

    def converted(raw, scene):
        out = convert(raw, scene)
        start_tick(m, out.get("orbit", 0.0) > 0.5)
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
    lines = [f"SHADOW {STATE['ticks']} ticks, {len(STATE['parted'])} parted; worst place {STATE['worst'][0]:.1e}, "
             f"turn {STATE['worst'][1]:.1e}, scale {STATE['worst'][2]:.1e}, clip {STATE['worst'][3]:.1e}"]
    if STATE["error"]:
        lines.append(f"SHADOW the scene's settings made no flight: {STATE['error']}")
    lines += [f"SHADOW {line}" for line in STATE["parted"][:20]]
    print("\n".join(lines))
    with open(os.path.join(out, "core_shadow.txt"), "w") as f:
        f.write("\n".join(lines) + "\n")
