"""A flight harness probe (the add-on's tools/flight_sim.py --probe) recording the add-on's flight features as a golden
vector for the core's (spec/features.md, vectors/features/): the scene's settings, then after every tick of the
add-on's ER_OT_Fly the controls as it converted them (its dict_controls: the flight's commands, the factor controls'
factors a second, the orbit switch), the drone camera's place and turn, the drone's scale and the clip planes.

It reads the add-on from outside, the way any user's script can, and contains none of its code. The vector goes to
the path in FEATURES_VECTOR, with FEATURES_NAME and FEATURES_DESCRIPTION (tools/record_reference_features.py sets
them)."""
import json
import os

START = {}
STEPS = []


def state(m):
    """The drone as the core's Pose and clip planes describe it: the camera's world place and turn (w, x, y, z), the
    drone's scale (world units a drone meter), the clip planes (world units)"""
    camera = m.get_camera_matrix()
    q = camera.to_3x3().normalized().to_quaternion()
    return {"position": list(camera.translation), "orientation": [q.w, q.x, q.y, q.z],
            "scale": m.drone_obj.matrix_world.to_scale().x,
            "clip": [m.drone_camera.data.clip_start, m.drone_camera.data.clip_end]}


def settings(scene, m):
    """The scene's settings the features read (control_settings, the camera's tilt, gravity)"""
    c = scene.control_settings
    keys = ("auto_scale", "auto_scale_mesh", "bounded", "default_clip_start", "scale_lens_clip", "scale_lens_clip_zoom",
            "scale_camera", "scale_camera_zoom", "auto_brake", "brake_factor", "min_scale", "max_scale", "loop",
            "loop_factor", "orbit_axes", "tidal_lock", "wrap", "keep_drone_at_origin", "auto_scale_max_distance",
            "auto_scale_max_at_start", "tidal_lock_mesh", "gravity_mesh")
    out = {k: getattr(c, k) for k in keys}
    out["camera_tilt"] = scene.drone_physics.camera_tilt
    out["gravity"] = scene.drone_physics.gravity
    return out


def setup(m):
    """Wraps the add-on's controls.convert(), which every tick calls first (the harness copies the operator's methods
    before probes are set up, but the tick looks convert() up through its module each time): each call records the
    state the last tick left, with that tick's controls"""
    import importlib
    import bpy
    FLIGHT[:] = [m]
    controls = importlib.import_module(m.__package__ + ".controls")
    real = controls.convert

    def convert(raw, scene):
        if not START:
            START.update(state(m), settings=settings(bpy.context.scene, m))
            # The camera's turn on the drone (the physics thrusts along the drone's own up, not the camera's)
            turn = m.drone_obj.matrix_world.to_3x3().normalized().inverted() @ m.drone_camera.matrix_world.to_3x3().normalized()
            q = turn.to_quaternion()
            START["camera_on_drone"] = [q.w, q.x, q.y, q.z]
        elif PENDING:
            record(m)
        PENDING[:] = [real(raw, scene)]
        return PENDING[0]

    controls.convert = convert


PENDING = []
FLIGHT = []


def record(m):
    """The last tick's controls and the state it left"""
    selected = m.selected_obj if m.selected_obj_bool else None
    step = {"controls": {k: float(v) for k, v in PENDING[0].items()}, **state(m),
            "selected": None if selected is None else list(selected.matrix_world.translation)}
    # A selected box (the scenes' target: an unrotated cube), its half sizes: the replay measures the nearest point of
    # its surface from wherever the core asks, as the add-on's Mesh settings do (flight.get_closest_point_on_mesh())
    if selected is not None and getattr(selected, "type", None) == "MESH" and selected.rotation_euler.to_quaternion().angle < 1e-9:
        step["box"] = [d / 2.0 for d in selected.dimensions]
    STEPS.append(step)


def report(out):
    if PENDING and FLIGHT:
        record(FLIGHT[0])
    vector = {"name": os.environ.get("FEATURES_NAME", "features"), "description": os.environ.get("FEATURES_DESCRIPTION", ""),
              "source": "Eternal Return add-on's flight.py through tools/flight_sim.py, recorded by tools/features_probe.py",
              "dt": 0.01, "settings": START.pop("settings", {}), "initial": START, "steps": STEPS}
    path = os.environ.get("FEATURES_VECTOR", os.path.join(out, "features_vector.json"))
    with open(path, "w") as f:
        json.dump(vector, f, indent=1)
    print(f"FEATURES {vector['name']}: {len(STEPS)} ticks written to {path}")
