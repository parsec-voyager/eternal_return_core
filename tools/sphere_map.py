"""A cube sphere map's map file for the Godot host (ErSphere, crates/godot/src/sphere.rs), written by hand: the world
and where the drone starts, the flight's settings and the sky taken from a map the add-on exported (its "scene", "rig",
"config", "configs" and "sky").

    python3 tools/sphere_map.py godot/maps/torus_strapwork.json godot/maps/sphere_cube.sphere.json

The world is the add-on's World.text(): n (N = 2^n), then the anchor's three numbers in hexadecimal, a point of the
cube's surface (its largest number N); rho is the map units a unit, so the sphere's radius is rho N. "0 0 0 1" is the
globe (N = 1, the top: nothing coarser to climb into) with the anchor at the middle of its +Z face. The camera is where
the drone starts, in map coordinates (the cube's axes, map units, from the anchor's point on the sphere: the sphere's
center is at -rho N n(A)); it starts DRONE_HEIGHT of its own meters over the sphere. Tidal lock is on (in the scene and
the map's config): the drone turns with its flight around the globe, as for the other smooth maps.
"""

import json
import math
import sys

# The globe, its anchor at the +Z face's middle; the drone 2 radii over the sphere, off toward a corner of that face so
# the view takes in three faces
WORLD = "0 0 0 1"
RHO = 1.0
DIRECTION = (0.3, -0.45, 1.0)
DISTANCE = 3.0


def main(flight_from, out):
    with open(flight_from) as file:
        exported = json.load(file)
    rig = dict(exported["rig"], drone_scale=1.0)
    # The camera looking along +Y, 45 degrees under the horizon
    rig["camera_rotation"] = [math.cos(math.pi / 8), math.sin(math.pi / 8), 0.0, 0.0]
    scene = json.loads(json.dumps(exported["scene"]))
    scene["control_settings"]["tidal_lock"] = True
    config = dict(exported.get("config") or {}, tidal_lock=True)
    length = math.sqrt(sum(x * x for x in DIRECTION))
    # From the anchor's point (0, 0, rho N): the center is 1 unit under it, the camera DISTANCE from the center
    camera = [DISTANCE * x / length for x in DIRECTION]
    camera[2] -= RHO
    data = {
        "format": 1, "name": "sphere_cube", "world": WORLD, "rho": RHO, "camera": camera,
        "sky": exported.get("sky"), "config": config, "configs": exported["configs"], "scene": scene, "rig": rig,
    }
    with open(out, "w") as file:
        json.dump(data, file, indent=1)


if __name__ == "__main__":
    main(*sys.argv[1:3])
