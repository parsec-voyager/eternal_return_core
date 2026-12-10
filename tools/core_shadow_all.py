"""Every recorded flight-features scenario (tools/record_reference_features.py's SCENARIOS) flown through the add-on's
own flight with tools/core_shadow_probe.py beside it: the core's flight (eternal_return_flight, as Godot's host flies)
against the add-on's, tick by tick (TODO.md section 9's shadow run). Run with the system Python, from the repo root,
after building the binding into python/eternal_return_core/_native.abi3.so (its Scene and Drone):

    python3 tools/core_shadow_all.py [scenario ...]

Prints each scenario's SHADOW lines: its ticks, how many parted, the worst of each measure, and the first that parted.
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


def main():
    only = set(sys.argv[1:])
    with tempfile.TemporaryDirectory() as work:
        for name, (_description, settings, sticks, duration, axes) in rec.SCENARIOS.items():
            if only and name not in only:
                continue
            scene = rec.SCENE
            if axes:
                scene = os.path.join(work, name + ".blend")
                expr = ("import bpy\n" + "".join(f"bpy.context.scene.control_axes.{k} = {v!r}\n" for k, v in axes.items())
                        + f"bpy.ops.wm.save_as_mainfile(filepath={scene!r})\n")
                subprocess.run([rec.BLENDER, "-b", rec.SCENE, "--python-expr", expr], check=True, capture_output=True)
            plan = os.path.join(work, name + ".json")
            with open(plan, "w") as f:
                json.dump({"start": rec.STARTS.get(name, rec.START), "settings": settings, "duration": duration,
                           "sticks": sticks}, f)
            run = subprocess.run([rec.BLENDER, "-b", scene, "--python", os.path.join(rec.ADDON, "tools", "flight_sim.py"),
                                  "--", plan, "--out", os.path.join(work, name), "--every", "100000", "--timing",
                                  "--addon", "working", "--probe", os.path.join(HERE, "core_shadow_probe.py")],
                                 capture_output=True, text=True)
            lines = [line for line in run.stdout.splitlines() if line.startswith("SHADOW") or "Traceback" in line]
            print(f"== {name}")
            print("\n".join(lines[:6]) or run.stdout[-1500:] + run.stderr[-1500:])
            sys.stdout.flush()


if __name__ == "__main__":
    main()
