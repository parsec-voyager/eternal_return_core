"""Record reference stick conversions (raw stick position to thrust and rotation rates) from the Eternal Return
add-on, as golden test vectors for the core's rates module.

This calls the installed add-on's conversion from the outside, with chosen settings and stick positions, and writes
what comes out. It contains none of the add-on's code.

Run headlessly with the add-on installed (no --factory-startup), from the repo root:

    /Applications/Blender.app/Contents/MacOS/Blender -b --python tools/record_reference_rates.py -- vectors/rates

Nothing is saved.
"""
import bpy
import importlib
import itertools
import json
import math
import os
import sys

OUT_DIR = sys.argv[sys.argv.index("--") + 1] if "--" in sys.argv else "vectors/rates"
conversion = importlib.import_module("bl_ext.user_default.dronecam.inputs_conversion")

AXES = ("throttle", "yaw", "pitch", "roll")
MODES = ("ACRO", "3D", "HORIZON", "ANGLE")
POSITIONS = [round(-1.0 + i * 0.05, 10) for i in range(41)] + [-0.999, -0.5001, -0.1, -0.0999, 0.0999, 0.1, 0.999]


def configure(scene, settings):
    controls = scene.controls_parameters
    rates = scene.rotation_controls_actual_rates
    controls.flying_mode = settings["mode"]
    controls.throttle_centered = settings["throttle_centered"]
    scene.throttle_control_power.power = settings["max_thrust"]
    for axis in AXES:
        setattr(controls, axis + "_invert", settings["invert"][axis])
        setattr(controls, axis + "_deadzone", settings["deadzone"][axis] * 100.0)
    for axis in AXES[1:]:
        setattr(rates, axis + "_center_sensitivity", settings["center_rate"][axis])
        setattr(rates, axis + "_max_rate", settings["max_rate"][axis])
        setattr(rates, axis + "_expo", settings["expo"][axis])


def case(name, mode="ACRO", throttle_centered=True, max_thrust=30.0, invert=None, deadzone=0.1, center=145.0,
         max_rate=533.0, expo=0.5):
    def per_axis(value, axes=AXES):
        return value if isinstance(value, dict) else {axis: value for axis in axes}
    return dict(
        name=name,
        mode=mode,
        throttle_centered=throttle_centered,
        max_thrust=max_thrust,
        invert=per_axis(invert or dict(throttle=True, yaw=True, pitch=False, roll=False)),
        deadzone=per_axis(deadzone),
        center_rate={axis: math.radians(v) for axis, v in per_axis(center, AXES[1:]).items()},
        max_rate={axis: math.radians(v) for axis, v in per_axis(max_rate, AXES[1:]).items()},
        expo=per_axis(expo, AXES[1:]),
    )


CASES = [
    case("defaults_acro"),
    case("defaults_3d", mode="3D"),
    case("horizon_uncentered_throttle", mode="HORIZON", throttle_centered=False),
    case("angle_no_deadzone", mode="ANGLE", deadzone=0.0),
    case("3d_uncentered", mode="3D", throttle_centered=False),
    case("no_invert_big_deadzone", invert=dict(throttle=False, yaw=False, pitch=False, roll=False), deadzone=0.25),
    case("all_inverted", invert=dict(throttle=True, yaw=True, pitch=True, roll=True)),
    case("linear_rates", expo=0.0, center=200.0, max_rate=200.0),
    case("full_expo", expo=1.0, center=70.0, max_rate=1000.0),
    case("mixed_axes", deadzone=dict(throttle=0.05, yaw=0.0, pitch=0.2, roll=0.33),
         center=dict(yaw=100.0, pitch=180.0, roll=250.0), max_rate=dict(yaw=400.0, pitch=670.0, roll=900.0),
         expo=dict(yaw=0.2, pitch=0.7, roll=0.35), max_thrust=12.5),
    case("center_above_max", center=600.0, max_rate=300.0, expo=0.5),
]


def record(settings):
    scene = bpy.context.scene
    configure(scene, settings)
    samples = []
    for position in POSITIONS:
        raw = {axis: position for axis in AXES}
        out = conversion.apply_controls_parameters(raw)
        samples.append(dict(stick=position, **{axis: out[axis] for axis in AXES}))
    return dict(settings=settings, samples=samples)


os.makedirs(OUT_DIR, exist_ok=True)
vector = dict(
    description="Raw stick positions (-1..1, the same position on every axis) to commands: thrust in newtons, yaw, "
                "pitch and roll rates in radians per second. Settings: deadzones as fractions, rates in radians "
                "per second.",
    source="Eternal Return add-on (installed), Blender %s" % bpy.app.version_string,
    cases=[record(settings) for settings in CASES],
)
with open(os.path.join(OUT_DIR, "rates.json"), "w") as f:
    json.dump(vector, f, indent=1)
for c in vector["cases"]:
    last = c["samples"][40]
    print("RECORDED %-28s stick 1.0 -> %s" % (c["settings"]["name"], {k: round(last[k], 3) for k in AXES}))
