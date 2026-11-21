"""Record reference flights from the add-on's Geometry Nodes drone physics (DroneCam's rig, with the
fork's stable drag), as golden test vectors for the core's physics.

This only drives DroneCam's rig from the outside, the way any user can: it sets the rig's inputs (sticks, mass, drag,
gravity, ground height, flight mode switches), steps frames, and reads back where the drone went. It contains none of
DroneCam's code. The vectors it writes describe behavior, which is what the core's physics is checked against.

Run headlessly, from the repo root, with the fork's rig file (zero_gravity_drone/blend/DroneCam.blend). DroneCam's own
rig works too, but its drag is explicit (v - drag x dt) where the fork's is v^2 / (v + drag x dt):

    /Applications/Blender.app/Contents/MacOS/Blender -b --factory-startup <DroneCam.blend> \
        --python tools/record_reference_flights.py -- vectors/physics

Nothing is saved. The simulation runs in float32, so the vectors match a float64 core to about 1e-5 relative.

The rig's sticks are already commands here: thrust in newtons, and pitch, roll and yaw rates in radians per second
about the drone's local X, Y and Z. Turning raw stick positions into those is the rates module's job (record_rates.py).
"""
import bpy
import json
import math
import os
import sys

import numpy as np

FPS = 60
OUT_DIR = sys.argv[sys.argv.index("--") + 1] if "--" in sys.argv else "vectors/physics"

# The rig's modifier inputs, by identifier
CAMERA_TILT = "Socket_15"
MASS = "Socket_28"
GRAVITY = "Socket_3"
GROUND_HEIGHT = "Socket_9"
REFERENCE_AREA = "Socket_27"
DRAG_COEFFICIENT = "Socket_25"
AIR_DENSITY = "Socket_26"
UI_OVERLAY = "Socket_30"

DEFAULTS = dict(mass=0.5, gravity=-9.81, reference_area=0.04, drag_coefficient=0.8, air_density=1.225)
NO_GROUND = -1.0e6


def set_input(modifier, identifier, value):
    """Set a modifier input, if the rig has it (the fork's rig has no UI overlay)."""
    socket = getattr(modifier.properties.inputs, identifier, None)
    if socket is not None:
        socket.value = value


def rig():
    """The Drone object, its physics modifier and the node holding the flight mode switches, with every driver removed so
    the values set here are the ones used (the drivers read add-on properties that don't exist under factory startup)."""
    drone = bpy.data.objects["Drone"]
    modifier = next(m for m in drone.modifiers if m.type == 'NODES')
    for owner in list(bpy.data.node_groups) + list(bpy.data.objects):
        owner.animation_data_clear()
    rotation_node = next(n for n in modifier.node_group.nodes
                         if n.bl_idname == 'GeometryNodeGroup' and n.node_tree.name == "_DroneCam_Yaw_Roll_Pitch")
    unclamp_roll_limit(rotation_node.node_tree)
    sticks = next(n for n in bpy.data.node_groups["_DroneCam_Inputs"].nodes if n.bl_idname == 'NodeGroupOutput')
    return drone, modifier, rotation_node, sticks


def unclamp_roll_limit(group):
    """Turn off Clamp on every math node of the rotation group, in memory only. In the fork's rig (and the scenes made
    from it), the node working out how far roll overshoots the angle limit has Clamp on, which zeroes a negative
    overshoot: Angle mode then limits roll one way only. DroneCam's own rig has no clamp there, and the core implements
    the symmetric limit, so the vectors are recorded without it."""
    for node in group.nodes:
        if getattr(node, "use_clamp", False):
            node.use_clamp = False


def rotation_to_quaternion(matrix):
    """(w, x, y, z) of a fitted rotation matrix, after making it exactly orthonormal (the fit is float32-noisy).

    The rig's drone mesh is one flat triangle in its XY plane, so the fit finds the X and Y columns but leaves Z at
    zero, and orthonormalizing that alone could just as well return a mirror image: Z is X cross Y."""
    matrix = np.array(matrix)
    if np.linalg.norm(matrix[:, 2]) < 1e-3:
        matrix[:, 2] = np.cross(matrix[:, 0], matrix[:, 1])
    u, _, vt = np.linalg.svd(matrix)
    r = u @ vt
    from mathutils import Matrix
    q = Matrix(r.tolist()).to_quaternion()
    return [q.w, q.x, q.y, q.z]


def drone_state(drone, rest, depsgraph):
    """The simulated drone's position, orientation and velocity in the Drone object's space, read from the evaluated
    mesh: the rig realizes the drone's single instance, so its vertices are the rest mesh's under one rigid transform,
    found by least squares (see rotation_to_quaternion()). The velocity is the instance's "vel" attribute, carried onto the realized vertices."""
    evaluated = drone.evaluated_get(depsgraph)
    mesh = evaluated.data
    n = len(rest)
    moved = np.empty(len(mesh.vertices) * 3)
    mesh.vertices.foreach_get("co", moved)
    moved = moved.reshape(-1, 3)[:n].astype(np.float64)
    affine, *_ = np.linalg.lstsq(np.hstack([rest, np.ones((n, 1))]), moved, rcond=None)
    rotation = affine[:3].T
    position = affine[3]
    velocity = [0.0, 0.0, 0.0]
    attribute = mesh.attributes.get("vel")
    if attribute is not None:
        values = np.empty(len(attribute.data) * 3)
        attribute.data.foreach_get("vector", values)
        velocity = values[:3].tolist()
    return dict(position=position.tolist(), velocity=velocity, orientation=rotation_to_quaternion(rotation))


def fly(name, description, commands, params=None, flight_mode=None, drone_z=0.0, ground=NO_GROUND):
    """Fly one scripted flight from the start frame, commands[i] being (thrust, pitch, roll, yaw) for the step into
    frame start + 1 + i, and write it as vectors/physics/<name>.json."""
    params = dict(DEFAULTS, **(params or {}))
    flight_mode = flight_mode or {}
    scene = bpy.context.scene
    scene.render.fps = FPS
    scene.render.fps_base = 1.0
    drone, modifier, rotation_node, sticks = rig()

    drone.location = (0.0, 0.0, drone_z)
    drone.rotation_euler = (0.0, 0.0, 0.0)
    drone.scale = (1.0, 1.0, 1.0)
    set_input(modifier, MASS, params["mass"])
    set_input(modifier, GRAVITY, params["gravity"])
    set_input(modifier, REFERENCE_AREA, params["reference_area"])
    set_input(modifier, DRAG_COEFFICIENT, params["drag_coefficient"])
    set_input(modifier, AIR_DENSITY, params["air_density"])
    set_input(modifier, GROUND_HEIGHT, ground)
    set_input(modifier, UI_OVERLAY, False)
    rotation_node.inputs["Auto-Level"].default_value = flight_mode.get("auto_level", False)
    rotation_node.inputs["Auto-Level Strength"].default_value = flight_mode.get("auto_level_strength", 0.0)
    rotation_node.inputs["Angle Limit"].default_value = flight_mode.get("angle_limit", False)
    rotation_node.inputs["Angle Limit Value"].default_value = flight_mode.get("angle_limit_value", 0.0)

    rest = np.array([v.co[:] for v in drone.data.vertices], dtype=np.float64)

    def set_sticks(thrust, pitch, roll, yaw):
        sticks.inputs["throttle"].default_value = thrust
        sticks.inputs["pitch"].default_value = pitch
        sticks.inputs["roll"].default_value = roll
        sticks.inputs["yaw"].default_value = yaw

    # Back to the start frame resets the simulation to its initial state
    start = scene.frame_start
    set_sticks(0.0, 0.0, 0.0, 0.0)
    scene.frame_set(start + 1)
    scene.frame_set(start)
    depsgraph = bpy.context.evaluated_depsgraph_get()
    initial = drone_state(drone, rest, depsgraph)

    steps = []
    for i, command in enumerate(commands):
        set_sticks(*command)
        scene.frame_set(start + 1 + i)
        state = drone_state(drone, rest, bpy.context.evaluated_depsgraph_get())
        steps.append(dict(commands=dict(zip(("thrust", "pitch_rate", "roll_rate", "yaw_rate"), command)), **state))

    vector = dict(
        name=name,
        description=description,
        source="%s, Blender %s, float32" % (os.path.basename(os.path.dirname(os.path.dirname(bpy.data.filepath))) + "/blend/"
                                            + os.path.basename(bpy.data.filepath), bpy.app.version_string),
        dt=1.0 / FPS,
        params=dict(
            mass=params["mass"],
            gravity=[0.0, 0.0, params["gravity"]],
            drag_coefficient=params["drag_coefficient"],
            air_density=params["air_density"],
            reference_area=params["reference_area"],
            # The rig compares the drone's height plus the Drone object's height with its Ground Height, so in the
            # drone's own space the ground is at Ground Height minus the object's height
            ground_z=None if ground == NO_GROUND else ground - drone_z,
            auto_level_strength=flight_mode.get("auto_level_strength", 0.0) if flight_mode.get("auto_level") else 0.0,
            angle_limit=flight_mode.get("angle_limit_value") if flight_mode.get("angle_limit") else None,
        ),
        initial=initial,
        steps=steps,
    )
    os.makedirs(OUT_DIR, exist_ok=True)
    with open(os.path.join(OUT_DIR, name + ".json"), "w") as f:
        json.dump(vector, f, indent=1)
    final = steps[-1]
    print("RECORDED %-18s %4d steps  pos %s  vel %s" % (
        name, len(steps), np.round(final["position"], 3), np.round(final["velocity"], 3)))


def hold(command, frames):
    return [command] * frames


def wave(frames, thrust, amplitudes, periods):
    """Sticks moving smoothly and independently on every axis, to cover arbitrary orientations and flips."""
    out = []
    for i in range(frames):
        t = i / FPS
        out.append((thrust * (0.6 + 0.4 * math.sin(2 * math.pi * t / periods[0])),) + tuple(
            a * math.sin(2 * math.pi * t / p + k) for k, (a, p) in enumerate(zip(amplitudes, periods[1:]), 1)))
    return out


HOVER = DEFAULTS["mass"] * 9.81

fly("free_fall", "No thrust or rotation: gravity and drag only.", hold((0, 0, 0, 0), 180))
fly("climb", "Thrust 1.5x hover straight up, then cut.", hold((1.5 * HOVER, 0, 0, 0), 90) + hold((0, 0, 0, 0), 90))
fly("pitch_forward", "Pitch 1.2 rad/s for half a second, then 2x hover thrust: tilted flight, drag-limited speed.",
    hold((0, 1.2, 0, 0), 30) + hold((2 * HOVER, 0, 0, 0), 240))
fly("full_power", "30 N (the default max thrust) after a roll: fast flight near terminal speed.",
    hold((0, 0, -1.0, 0), 40) + hold((30.0, 0, 0, 0), 240))
fly("yaw_spin", "Yaw at 9 rad/s with hover thrust after a small pitch, so yaw turns the tilted thrust.",
    hold((0, 0.8, 0, 0), 20) + hold((HOVER, 0, 0, 9.0), 120))
fly("acro_waves", "All axes moving independently, large rates (flips, rolls, arbitrary orientations).",
    wave(360, 1.6 * HOVER, (8.0, 6.0, 5.0), (1.7, 1.3, 0.9, 1.1)))
fly("negative_thrust", "3D-mode style reverse thrust after a half flip.",
    hold((0, math.pi, 0, 0), 60) + hold((-12.0, 0, 0, 0), 120))
fly("horizon_level", "Horizon mode (auto-level 0.2): roll and pitch held, then released to self-level.",
    hold((HOVER, 1.5, -2.0, 0), 45) + hold((HOVER, 0, 0, 0), 180),
    flight_mode=dict(auto_level=True, auto_level_strength=0.2))
fly("horizon_strong", "Auto-level 1.0 with yaw while pitched: leveling coupled with yaw.",
    hold((HOVER, 2.0, 0, 0), 30) + hold((HOVER, 0, 0, 3.0), 150),
    flight_mode=dict(auto_level=True, auto_level_strength=1.0))
fly("angle_limit", "Angle mode (auto-level 0.2, limit 60 deg): pitch and roll held hard against the limit.",
    hold((HOVER, 4.0, 0, 0), 60) + hold((HOVER, 4.0, -5.0, 1.0), 90) + hold((HOVER, 0, 0, 0), 90),
    flight_mode=dict(auto_level=True, auto_level_strength=0.2, angle_limit=True, angle_limit_value=math.radians(60)))
fly("angle_waves", "Angle mode with all axes waving.",
    wave(300, 1.3 * HOVER, (6.0, 6.0, 4.0), (1.5, 1.2, 0.8, 1.0)),
    flight_mode=dict(auto_level=True, auto_level_strength=0.3, angle_limit=True, angle_limit_value=math.radians(45)))
fly("ground_landing", "Drone object at height 2, ground at 0: falls, lands, slides with thrust tilted, hops.",
    hold((0, 0, 0, 0), 90) + hold((0, 0.6, 0, 0), 20) + hold((0.8 * HOVER, 0, 0, 0), 90) +
    hold((3 * HOVER, 0, 0, 0), 30) + hold((0, 0, 0, 0), 120),
    drone_z=2.0, ground=0.0)
fly("other_params", "Mass 1.2 kg, drag coefficient 1.1, air density 0.5, area 0.06, gravity -3.7 (a Mars-ish drone).",
    hold((0, 0.7, 0.4, 0), 30) + hold((25.0, 0, 0, 1.0), 200) + hold((0, 0, 0, 0), 60),
    params=dict(mass=1.2, drag_coefficient=1.1, air_density=0.5, reference_area=0.06, gravity=-3.7))
fly("no_drag", "Air density 0: no drag, so speed grows freely.",
    hold((0, 0.5, 0, 0), 20) + hold((20.0, 0, 0, 0), 120), params=dict(air_density=0.0))
