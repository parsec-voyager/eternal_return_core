"""Record reference flights of the add-on's flight features (flight.py's FlightFeatures) as golden test vectors for the
core's features (crates/core/src/features.rs, spec/features.md).

Each scenario is flown headlessly through the add-on's own flight code by its flight harness (the add-on repo's
tools/flight_sim.py: the real ER_OT_Fly tick every 0.01 s, a virtual controller), with tools/features_probe.py logging
every tick. It drives the add-on from outside and contains none of its code. The drone stays at rest (no thrust, no
gravity), so what moves it is the features alone: the scale and zoom controls, lens clip, the loop and orbit, which
the core replays exactly, tick for tick; but for auto scale's, which needs flight (the thrust): the add-on's physics steps a frame at a time,
the core's a tick at a time, so a flight moved by the thrust is replayed along the add-on's own path ("moved").

The scene: the add-on's template (eternal_return.blend) with a cube to aim at, Keep Drone at Origin off; built once into
~/blender_tests/features_vectors/features.blend. A controller has eight axes, all mapped by default, so a scenario
that moves an unmapped control (zoom) takes another's axis in a copy of the scene. Run with the system Python, from the repo root:

    python3 tools/record_reference_features.py [vectors/features [scenario ...]]

Nothing is saved to the template.
"""
import json
import os
import subprocess
import sys
import tempfile

BLENDER = "/Applications/Blender.app/Contents/MacOS/Blender"
ADDON = os.path.expanduser("~/workspaces/eternal_tide_blender")
TEMPLATE = os.path.expanduser("~/Library/CloudStorage/ProtonDrive-parsec_voyager@pm.me-folder/blender/eternal_return.blend")
SCENE = os.path.expanduser("~/blender_tests/features_vectors/features.blend")
HERE = os.path.dirname(os.path.abspath(__file__))

MAKE_SCENE = f"""
import bpy
bpy.ops.mesh.primitive_cube_add(size=10, location=(0, 60, 0))
target = bpy.context.object
target.name = "Target"
for o in bpy.context.scene.objects:
    o.select_set(o is target)
bpy.context.view_layer.objects.active = target
s = bpy.context.scene
s.control_settings.keep_drone_at_origin = False
s.control_settings.auto_scale = False
s.drone_physics.gravity = 0.0
bpy.ops.wm.save_as_mainfile(filepath={SCENE!r})
"""

START = {"location": [0.0, 0.0, 0.0], "look_at": [0.0, 60.0, 0.0], "scale": 1.0, "click_select": "Target"}
# A scenario's own start, where it isn't START
STARTS = {"tidal_lock_mesh": dict(START, look_at=[30.0, 60.0, 0.0])}

# The click held from just after the start: the target selected (the harness clicks on a press it saw released) and
# kept so with Auto Deselect
HOLD = [{"t": 0.0, "click": 0.0}, {"t": 0.02, "click": 1.0}]

# name: (description, control_settings overrides, stick keyframes, duration, control_axes overrides)
SCENARIOS = {
    "scale_up": ("The scale control held up for a second: the drone grows about its camera, the clip planes with it",
                 {}, HOLD + [{"t": 0.0, "scale": 0.0}, {"t": 0.05, "scale": 1.0}], 1.0, {}),
    "zoom_in": ("The zoom control held in for a second: the drone shrinks toward the target's origin",
                {}, HOLD + [{"t": 0.0, "zoom": 0.0}, {"t": 0.05, "zoom": -1.0}], 1.0, {"zoom": "4", "orbit": "none"}),
    "zoom_free": ("The zoom control held in for a second with nothing selected: about the camera",
                  {}, [{"t": 0.0, "zoom": 0.0}, {"t": 0.05, "zoom": -1.0}], 1.0, {"zoom": "4", "orbit": "none"}),
    "lens_clip_bounded": ("Lens clip held out for a second, Bounded: the clip start pushed toward the target, no "
                          "further than a little short of it", {"bounded": True},
                          HOLD + [{"t": 0.0, "lens_clip": 0.0}, {"t": 0.05, "lens_clip": 1.0}], 1.0, {}),
    "lens_clip_free": ("Lens clip held out for a second, not Bounded: both clip planes scaled", {"bounded": False},
                       HOLD + [{"t": 0.0, "lens_clip": 0.0}, {"t": 0.05, "lens_clip": 1.0}], 1.0, {}),
    "scale_loop": ("The scale control held down for two seconds with a loop by 4 between scales 0.5 and 2: the drone "
                   "loops about the target's origin", {"loop": True, "loop_factor": 4.0, "min_scale": 0.5,
                                                       "max_scale": 2.0},
                   HOLD + [{"t": 0.0, "scale": 0.0}, {"t": 0.05, "scale": -1.0}], 2.0, {}),
    "orbit_yaw": ("The orbit switch on and the yaw stick at half for a second: the drone turns about the target's "
                  "origin, the sticks not turning it in place as well",
                  {}, HOLD + [{"t": 0.0, "orbit": 1.0, "yaw": 0.0}, {"t": 0.05, "yaw": 0.5}], 1.0, {}),
    "auto_scale_capped": ("Auto scale on with Max Distance 63 and the throttle held for two seconds: the drone flies away "
                          "from the target's origin (60 away), auto scale growing it in step until 63, then holding it",
                          {"auto_scale": True, "auto_scale_max_distance": 63.0, "auto_scale_max_at_start": False},
                          HOLD + [{"t": 0.0, "throttle": 0.0}, {"t": 0.05, "throttle": -0.8}], 2.0, {}),
    "auto_scale_from_start": ("Auto scale on with Max Distance From the Start and the throttle held for two seconds: the "
                              "drone flies away from the target's origin (60 away at the start), auto scale holding it "
                              "at its starting size",
                              {"auto_scale": True, "auto_scale_max_at_start": True},
                              HOLD + [{"t": 0.0, "throttle": 0.0}, {"t": 0.05, "throttle": -0.8}], 2.0, {}),
    "auto_scale_mesh": ("Auto scale on with its Mesh setting and the throttle held for two seconds: the drone flies at "
                        "the target cube's near face (55 away), auto scale shrinking it with its distance to the face",
                        {"auto_scale": True, "auto_scale_mesh": True, "auto_scale_max_at_start": False},
                        HOLD + [{"t": 0.0, "throttle": 0.0}, {"t": 0.05, "throttle": 0.8}], 2.0, {}),
    "tidal_lock": ("Tidal lock on and the throttle held back for two seconds: the drone's frame turned to keep its down "
                   "toward the target's origin as it flies away", {"tidal_lock": True},
                   HOLD + [{"t": 0.0, "throttle": 0.0}, {"t": 0.05, "throttle": -0.8}], 2.0, {}),
    "tidal_lock_mesh": ("Tidal lock with its Mesh setting, the drone aimed past the target cube's edge and the throttle "
                        "held for two and a half seconds: the way to the cube's nearest point stays straight at its "
                        "face, then turns about its edge, and the frame with it, till just short of the face (the "
                        "sticks that turn the drone are left alone: the add-on's physics turns it a frame at a time, "
                        "the core a tick at a time; and the drone isn't let into the cube)",
                        {"tidal_lock": True, "tidal_lock_mesh": True},
                        HOLD + [{"t": 0.0, "throttle": 0.0}, {"t": 0.05, "throttle": 0.8}], 2.5, {}),
    "orbit_pitch": ("The orbit switch on and the pitch stick at half for a second: the drone swings round the target's "
                    "origin", {}, HOLD + [{"t": 0.0, "orbit": 1.0, "pitch": 0.0}, {"t": 0.05, "pitch": 0.5}], 1.0, {}),
}


def main():
    out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(HERE, "..", "vectors", "features")
    os.makedirs(out, exist_ok=True)
    if not os.path.exists(SCENE):
        os.makedirs(os.path.dirname(SCENE), exist_ok=True)
        subprocess.run([BLENDER, "-b", TEMPLATE, "--python-expr", MAKE_SCENE], check=True, capture_output=True)
    only = set(sys.argv[2:])
    with tempfile.TemporaryDirectory() as work:
        for name, (description, settings, sticks, duration, axes) in SCENARIOS.items():
            if only and name not in only:
                continue
            scene = SCENE
            if axes:
                scene = os.path.join(work, name + ".blend")
                expr = ("import bpy\n" + "".join(f"bpy.context.scene.control_axes.{k} = {v!r}\n" for k, v in axes.items())
                        + f"bpy.ops.wm.save_as_mainfile(filepath={scene!r})\n")
                subprocess.run([BLENDER, "-b", SCENE, "--python-expr", expr], check=True, capture_output=True)
            plan = os.path.join(work, name + ".json")
            with open(plan, "w") as f:
                json.dump({"start": STARTS.get(name, START), "settings": settings, "duration": duration, "sticks": sticks}, f)
            env = dict(os.environ, FEATURES_VECTOR=os.path.join(out, name + ".json"), FEATURES_NAME=name,
                       FEATURES_DESCRIPTION=description)
            run = subprocess.run([BLENDER, "-b", scene, "--python", os.path.join(ADDON, "tools", "flight_sim.py"), "--",
                                  plan, "--out", os.path.join(work, name), "--every", "100000", "--timing",
                                  "--addon", "working", "--probe", os.path.join(HERE, "features_probe.py")],
                                 env=env, capture_output=True, text=True)
            lines = [line for line in run.stdout.splitlines() if line.startswith(("FEATURES", "Traceback", "Error"))]
            print("\n".join(lines) or run.stdout[-2000:] + run.stderr[-2000:])
            # Flown by the thrust: the add-on steps its physics a frame at a time (60 a second), the core a tick at a
            # time, so the core replays such a flight along the add-on's own path ("moved": the replay takes each
            # tick's place from the recording, and checks what the features made of it)
            if any(key.get("throttle") for key in sticks):
                path = os.path.join(out, name + ".json")
                with open(path) as f:
                    vector = json.load(f)
                vector["moved"] = True
                with open(path, "w") as f:
                    json.dump(vector, f, indent=1)


if __name__ == "__main__":
    main()
