"""A sphere map's map file for the Godot host (ErSphere, crates/godot/src/sphere.rs), the cube's or with ico the
icosahedron's, its motif the layout's Sierpinski motif (the cube's binary carpet, the icosahedron's Sierpinski globe:
the add-on's default) or with stars the stars, written by hand: the world, the motif and where the drone starts, the
flight's settings and the sky taken from a map the add-on exported (its "scene", "rig", "config", "configs" and "sky").

    python3 tools/sphere_map.py godot/maps/torus_strapwork.json godot/maps/sphere_cube_sierpinski.sphere.json
    python3 tools/sphere_map.py godot/maps/torus_strapwork.json godot/maps/sphere_ico_sierpinski.sphere.json ico
    python3 tools/sphere_map.py godot/maps/torus_strapwork.json godot/maps/sphere_cube.sphere.json cube stars
    python3 tools/sphere_map.py godot/maps/torus_strapwork.json godot/maps/sphere_ico.sphere.json ico stars

A map's name is its layout's (sphere_cube, sphere_ico), with _sierpinski after it for the Sierpinski motif's: the file
names above are the maps' names, as the tests that fly them (godot/tests/sphere_*.gd) take them.

The world is the add-on's World.text(). The cube's: n (N = 2^n), then the anchor's three numbers in hexadecimal, a point
of the cube's surface (its largest number N); "0 0 0 1" is the globe (N = 1, the top: nothing coarser to climb into)
with the anchor at the middle of its +Z face. The icosahedron's (sphere_ico.IcoWorld.text()): "ico", n, the numbers of
a face's three corners (sphere_chart.ICO_FACES), then the anchor's weights on them in hexadecimal, summing to N; "ico 0 0
1 2 1 0 0" is the globe with the anchor at corner 0, where five faces meet, whose normal is +X (the icosahedron's
vertices in sphere_chart.ico_geometry(): the globe's only lattice points are its 12 corners). rho is the map units a
unit, so the sphere's radius is rho N. The camera is where the drone starts, in map coordinates (the layout's axes, map
units, from the anchor's point on the sphere: the sphere's center is at -rho N n(A)); it starts DRONE_HEIGHT of its own
meters over the sphere, the same place about the center on both maps. Tidal lock is on (in the scene and the map's
config): the drone turns with its flight around the globe, as for the other smooth maps.
"""

import json
import math
import sys

# Each layout's globe, its map's name and the anchor's normal: the cube's anchor at the +Z face's middle, the
# icosahedron's at its corner 0
WORLDS = {
    "cube": ("0 0 0 1", "sphere_cube", (0.0, 0.0, 1.0)),
    "ico": ("ico 0 0 1 2 1 0 0", "sphere_ico", (1.0, 0.0, 0.0)),
}
RHO = 1.0
# The drone 2 radii over the sphere, toward DIRECTION from its center: on the cube off toward a corner of the +Z face so
# the view takes in three faces; on the icosahedron over the faces between corners 2 and 8
DIRECTION = (0.3, -0.45, 1.0)
DISTANCE = 3.0
# The motifs by their names in a map (the add-on's map object's "motif" setting), the first the add-on's default
MOTIFS = ("sierpinski", "stars")


def main(flight_from, out, layout="cube", motif=MOTIFS[0]):
    if motif not in MOTIFS:
        raise SystemExit(f"no motif {motif!r}: one of {', '.join(MOTIFS)}")
    world, name, normal = WORLDS[layout]
    if motif != "stars":
        name += "_" + motif
    with open(flight_from) as file:
        exported = json.load(file)
    rig = dict(exported["rig"], drone_scale=1.0)
    # The camera looking along +Y, 45 degrees under the horizon
    rig["camera_rotation"] = [math.cos(math.pi / 8), math.sin(math.pi / 8), 0.0, 0.0]
    scene = json.loads(json.dumps(exported["scene"]))
    scene["control_settings"]["tidal_lock"] = True
    config = dict(exported.get("config") or {}, tidal_lock=True)
    length = math.sqrt(sum(x * x for x in DIRECTION))
    # From the anchor's point: the center is 1 unit under it (N = 1), the camera DISTANCE from the center
    camera = [-RHO * n + DISTANCE * x / length for n, x in zip(normal, DIRECTION)]
    data = {
        "format": 1, "name": name, "world": world, "motif": motif, "rho": RHO, "camera": camera,
        "sky": exported.get("sky"), "config": config, "configs": exported["configs"], "scene": scene, "rig": rig,
    }
    with open(out, "w") as file:
        json.dump(data, file, indent=1)


if __name__ == "__main__":
    main(*sys.argv[1:5])
