"""Every recorded flight-features scenario (tools/record_reference_features.py's SCENARIOS), and flights on the maps with
their own measures and configs (MAPS), flown through the add-on's own flight with tools/core_shadow_probe.py beside it:
the core's flight (eternal_return_flight, as Godot's host flies) against the add-on's, tick by tick (TODO.md section
9's shadow run). Run with the system Python, from the repo root, after building the binding into
python/eternal_return_core/_native.abi3.so (its Scene and Drone; or SHADOW_NATIVE):

    python3 tools/core_shadow_all.py [scenario ...]

Prints each scenario's SHADOW lines: its ticks, how many parted, the worst of each measure (and its tick), how many
times the settings changed in flight, the scaling configs applied (a click's, a let go's default_config) and how many
the core's Scene.apply_config() made other settings of, and the first that parted. The maps
are the test maps in ~/blender_tests; a scenario whose map edits the scene (gravity on, a control's axis) flies a copy
of it in a temporary folder, never the map itself.
"""
import importlib.util
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("record_reference_features", os.path.join(HERE, "record_reference_features.py"))
rec = importlib.util.module_from_spec(spec)
spec.loader.exec_module(rec)

TESTS = os.path.expanduser("~/blender_tests")
# The scene's drone pulled at Earth's gravity (negative: toward the selected object, or down the drone's own Z)
GRAVITY = "bpy.context.scene.drone_physics.gravity = -9.81"
# A dive: the click held from just after the start, the throttle eased in from half a second to 1.5 s
DIVE = lambda throttle: [{"t": 0.0, "throttle": 0.0, "click": 0}, {"t": 0.02, "click": 1}, {"t": 0.5, "throttle": 0.0},
                         {"t": 1.5, "throttle": throttle}]
GYRE = {"location": [44.0, -18.0, 22.0], "click_at": [0.0, 0.0, 0.0], "look_at": [0.0, 0.0, 0.0], "scale": 1.0,
        "clip": [0.5, 50000.0], "click_select": "Gyre+0"}
HABITAT = {"start": {"relative_to": "Habitat", "click_select": "Habitat", "location": [10.0, 20.0, 25.0],
                     "look_at": [18.0, 0.0, 0.0], "scale": 1.0, "clip": [0.5, 50000.0]},
           "duration": 12.0, "object_properties": {"Habitat": {"spin_rpm": 0.0}}, "sticks": DIVE(0.3)}
SPHERE = {"start": {"click_select": "Sphere", "look_at": [0.0, 0.0, 0.0], "track": True}, "duration": 20.0,
          "sticks": DIVE(0.6)}
MANDELBROT = {"relative_to": "Mandelbrot", "scale": 1.0, "clip": [0.5, 50000.0]}

# name: (description, the map, its flight plan (or a plan file's path), Python run on a copy of the map first (None:
# the map as it is))
MAPS = {
    "wrap": ("Wrap on (a range of 80), the throttle held back for three seconds: the drone flies out of the range "
             "and wraps", rec.SCENE,
             {"start": rec.START, "settings": {"wrap": True, "wrap_range": [-40.0, 40.0]}, "duration": 3.0,
              "sticks": rec.HOLD + [{"t": 0.0, "throttle": 0.0}, {"t": 0.05, "throttle": -0.9}]}, None),
    "darb_dive": ("A full-throttle dive at the flat Darb torus's vertex: a surface map measured through the map, its "
                  "loops and recenters relabeled, stop at surface's crossing",
                  f"{TESTS}/darb_surface/darb_torus.blend",
                  {"start": {"click_select": "DarbTorus", "look_at": [0.0, -60.0859430858067, 8.782375786985668],
                             "track": True}, "duration": 20.0, "sticks": DIVE(1.0)}, None),
    "sphere_dive": ("A dive at the cube sphere: a sphere map's loop", f"{TESTS}/sphere/sphere_cube.blend", SPHERE, None),
    "gems_dive": ("The gem galaxy's 30 s dive: an endless fractal's own measure, its anchor's loops and recenters, Keep "
                  "Drone at Origin", f"{TESTS}/gem_galaxy/gem_galaxy.blend",
                  f"{TESTS}/gem_galaxy/flights/gems_dive.json", None),
    "gravity_toward": ("Gravity on with the target selected, the sticks at rest for two seconds: the drone falls toward "
                       "the target's origin", rec.SCENE, {"start": rec.START, "duration": 2.0, "sticks": rec.HOLD},
                       GRAVITY),
    "gravity_mesh": ("Gravity on with its Mesh setting, auto scale and tidal lock to the mesh, the drone aimed past the "
                     "target cube's edge, the sticks at rest for four seconds: it falls toward the cube's nearest point, "
                     "shrinking and turning as it nears", rec.SCENE,
                     {"start": rec.STARTS["tidal_lock_mesh"], "duration": 4.0, "sticks": rec.HOLD,
                      "settings": {"gravity_mesh": True, "auto_scale": True, "auto_scale_mesh": True,
                                   "auto_scale_max_at_start": False, "tidal_lock": True, "tidal_lock_mesh": True}},
                     GRAVITY),
    "gravity_let_go": ("Gravity on, the target held selected with tidal lock for 0.6 s, then let go (Auto Deselect): the "
                       "drone falls toward the target, then down its own Z as tidal lock left it", rec.SCENE,
                       {"start": rec.START, "duration": 2.0, "settings": {"auto_deselect": True, "tidal_lock": True},
                        "sticks": rec.HOLD + [{"t": 0.6, "click": 1.0}, {"t": 0.61, "click": 0.0}]}, GRAVITY),
    "gyre_dive": ("The Gyre's fast dive: its scaling config clicked (loop by 4, auto scale, the scale between 0.245 and "
                  "1), two loops", f"{TESTS}/gyre/gyre.blend",
                  {"start": GYRE, "duration": 10.0, "sticks": DIVE(0.6)}, None),
    "gyre_fit": ("The Gyre's dive from scale 2: its config's scale range doesn't hold the drone, which loops into it the "
                 "tick after the click (fit_scale_range())", f"{TESTS}/gyre/gyre.blend",
                 {"start": dict(GYRE, scale=2.0), "duration": 4.0, "sticks": DIVE(0.6)}, None),
    "gyre_let_go": ("The Gyre's dive let go at 4 s (Auto Deselect): the scene's default_config applied mid-flight",
                    f"{TESTS}/gyre/gyre.blend",
                    {"start": GYRE, "duration": 6.0, "settings": {"auto_deselect": True},
                     "sticks": DIVE(0.6) + [{"t": 4.0, "click": 1}, {"t": 4.01, "click": 0}]}, None),
    "habitat_dive": ("The Habitat's dive along its axis: its config's Split Axes auto scale and wrap, turned, loops by 2",
                     f"{TESTS}/habitat/habitat.blend", HABITAT, None),
    "habitat_gravity": ("The Habitat's dive with gravity on: pulled along auto scale's turned Split Axes, loops and a "
                        "wrap", f"{TESTS}/habitat/habitat.blend", HABITAT, GRAVITY),
    "mandelbrot_dive": ("A 30 s dive at the Mandelbrot floor, its config's auto scale to the mesh: some 80 loops about "
                        "the point below (the floor's mapping follows, mandelbrot.loop(), nothing the core sees)",
                        f"{TESTS}/mandelbrot/mandelbrot_exact.blend",
                        {"start": dict(MANDELBROT, location=[-6.0, 0.0, 6.0], click_at=[0.0, 0.0, 0.0],
                                       look_at=[0.0, 0.0, 0.0], track=True), "duration": 30.0, "sticks": DIVE(0.5)},
                        None),
    "mandelbrot_climb": ("A 20 s climb away from the Mandelbrot floor, Max Distance From the Start off: the drone grows "
                         "and loops down, some 30 times", f"{TESTS}/mandelbrot/mandelbrot_exact.blend",
                         {"start": dict(MANDELBROT, location=[0.0, 0.0, 9.0], click_at=[10.0, 0.0, 0.0], turn_at=0.3,
                                        look_at=[40.0, 0.0, 30.0]),
                          "settings": {"auto_scale_max_at_start": False}, "duration": 20.0, "sticks": DIVE(0.6)},
                         None),
    "earth_dive": ("A dive at the Earth (the Blue Marble planet on the cube sphere): its config, loops by 8, recenters",
                   f"{TESTS}/sphere/earth/earth.blend", SPHERE, None),
    "earth_gravity": ("The Earth dive with gravity on: pulled to the ground straight below", f"{TESTS}/sphere/earth/earth.blend",
                      SPHERE, GRAVITY),
    "google_earth_dive": ("An 8 s dive at the Earth of 3D tiles: no tile streams without a window to draw in, so it's "
                          "measured to the sphere at the valley level it starts with (tiles_base)",
                          f"{TESTS}/sphere/earth/google_earth.blend", dict(SPHERE, duration=8.0), None),
}


def fly(name, scene, plan, work):
    """One flight with the probe beside it: its SHADOW lines (the first six), or the end of its output if it has none"""
    path = os.path.join(work, name + ".json")
    with open(path, "w") as f:
        json.dump(plan, f)
    run = subprocess.run([rec.BLENDER, "-b", scene, "--python", os.path.join(rec.ADDON, "tools", "flight_sim.py"),
                          "--", path, "--out", os.path.join(work, name), "--every", "100000", "--timing",
                          "--addon", "working", "--probe", os.path.join(HERE, "core_shadow_probe.py")],
                         capture_output=True, text=True)
    lines = [line for line in run.stdout.splitlines() if line.startswith("SHADOW") or "Traceback" in line]
    return "\n".join(lines[:6]) or run.stdout[-1500:] + run.stderr[-1500:]


def edited(scene, name, edits, work):
    """A copy of the scene with edits (Python) run on it, in work"""
    copy = os.path.join(work, name + ".blend")
    expr = "import bpy\n" + edits + f"\nbpy.ops.wm.save_as_mainfile(filepath={copy!r})\n"
    subprocess.run([rec.BLENDER, "-b", scene, "--python-expr", expr], check=True, capture_output=True)
    return copy


def main():
    only = set(sys.argv[1:])
    with tempfile.TemporaryDirectory() as work:
        for name, (_description, settings, sticks, duration, axes) in rec.SCENARIOS.items():
            if only and name not in only:
                continue
            scene = rec.SCENE
            if axes:
                scene = edited(rec.SCENE, name, "".join(f"bpy.context.scene.control_axes.{k} = {v!r}\n"
                                                        for k, v in axes.items()), work)
            plan = {"start": rec.STARTS.get(name, rec.START), "settings": settings, "duration": duration,
                    "sticks": sticks}
            print(f"== {name}\n{fly(name, scene, plan, work)}")
            sys.stdout.flush()
        for name, (_description, scene, plan, edits) in MAPS.items():
            if only and name not in only:
                continue
            if isinstance(plan, str):
                with open(plan) as f:
                    plan = json.load(f)
            if edits:
                scene = edited(scene, name, edits, work)
            print(f"== {name}\n{fly(name, scene, plan, work)}")
            sys.stdout.flush()


if __name__ == "__main__":
    main()
