"""A Mandelbrot floor's map file for the Godot host (ErMandelbrot, crates/godot/src/mandelbrot.rs), written by hand:
the floor's place and the flight's settings, the latter taken from a map the add-on exported (its "scene", "rig",
"config" and "configs").

    python3 tools/mandelbrot_map.py godot/maps/torus_strapwork.json godot/maps/mandelbrot.mandelbrot.json

The center is two decimal strings (exact to their last digit), units the complex units a meter, the camera where the
drone starts in meters from the center (over the floor, z up); it starts DRONE_HEIGHT of its own meters over the floor.
The add-on's settings of the same names, at its defaults (mandelbrot.py's DEFAULTS): skip_ahead (many iterations at a
jump, deep down), resolution (the share of the view's pixels the set is worked out at), auto_resolution (that share
lowered while frames miss the display's refresh), palette ("earth" or "rainbow"), color_density and color_speed (the
rainbow's color cycles an iteration and palettes a second), filament_glow (the rainbow's color of filaments and bands
finer than a pixel, its gray 0 to white 1) and smooth_filaments (those told by the distance estimate).
"""

import json
import math
import sys


def main(flight_from, out):
    with open(flight_from) as file:
        exported = json.load(file)
    rig = dict(exported["rig"], drone_scale=1.0)
    # The camera looking along +Y (the imaginary axis), 45 degrees under the horizon
    rig["camera_rotation"] = [math.cos(math.pi / 8), math.sin(math.pi / 8), 0.0, 0.0]
    data = {
        "format": 1, "name": "mandelbrot", "center": ["-0.5", "0"], "units": 0.001, "camera": [0.0, -1500.0, 2000.0],
        "iterations": 200, "iterations_per_decade": 250, "fog_distance": 23000.0, "fog_color": [0.114, 0.352, 0.913],
        "skip_ahead": True, "resolution": 0.5, "auto_resolution": True, "palette": "earth", "color_density": 0.03,
        "color_speed": 0.0, "filament_glow": 1.0, "smooth_filaments": False,
        "config": exported.get("config"), "configs": exported["configs"], "scene": exported["scene"], "rig": rig,
    }
    with open(out, "w") as file:
        json.dump(data, file, indent=1)


if __name__ == "__main__":
    main(*sys.argv[1:3])
