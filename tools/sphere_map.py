"""A sphere map's map file for the Godot host (ErSphere, crates/godot/src/sphere.rs), the cube's or with ico the
icosahedron's, its motif the layout's Sierpinski motif (the cube's binary carpet, the icosahedron's Sierpinski globe:
the add-on's default) or with stars the stars, written by hand: the world, the motif and where the drone starts, the
flight's settings and the sky taken from a map the add-on exported (its "scene", "rig", "config", "configs" and "sky"),
and its 3D frames if it has them (its "frames", and its "constants" "tunables", which their builds are scheduled by)
unless --no-frames is given; with --planet=<folder>, a planet under the motif (the add-on's "planet" setting: a tile
pyramid made by the add-on's tools/make_planet.py, read in place, so the folder is written as given: "~/" for the home
folder's, or a path from the map file's folder), its handoff and level bias the add-on's defaults unless
--planet-handoff=<texels> or --planet-level-bias=<levels> say.

    python3 tools/sphere_map.py godot/maps/torus_strapwork.json godot/maps/sphere_cube_sierpinski.sphere.json
    python3 tools/sphere_map.py godot/maps/torus_strapwork.json godot/maps/sphere_ico_sierpinski.sphere.json ico
    python3 tools/sphere_map.py godot/maps/torus_strapwork.json godot/maps/sphere_cube.sphere.json cube stars
    python3 tools/sphere_map.py godot/maps/torus_strapwork.json godot/maps/sphere_ico.sphere.json ico stars
    python3 tools/sphere_map.py godot/maps/torus_strapwork.json godot/maps/sphere_cube_bare.sphere.json --no-frames
    python3 tools/sphere_map.py godot/maps/torus_strapwork.json godot/maps/sphere_cube_sierpinski_planet.sphere.json \
        --no-frames --planet=~/blender_tests/sphere/earth/bmng_07
    python3 tools/sphere_map.py godot/maps/torus_strapwork.json godot/maps/sphere_ico_sierpinski_planet.sphere.json \
        ico --no-frames --planet=~/blender_tests/sphere/earth/bmng_07

A map's name is its layout's (sphere_cube, sphere_ico), with _sierpinski after it for the Sierpinski motif's and
_planet after that for a map with a planet: the file names above are the maps' names, as the tests that fly them
(godot/tests/sphere_*.gd) take them.

The planet's map: the map's axes are the planet's, as Earth's are in ECEF coordinates (+z the north pole, +x longitude
0 on the equator), and the sphere's radius is the planet's; the map's own start, sky and settings are kept.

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

The frames are the exported map's as they are (its pieces, colors and settings) but for the coarsest level, at least
FIRST_LEVEL: level 0 is the polyhedron's corners alone (the cube's 8, the icosahedron's 12), which the sphere's chart
has no lattice for. ErSphere draws either layout's (frames.rs's sphere lattice); a map without "frames" has none. A
map's name (its pictures' in the tests) is its layout's and motif's, with frames or without.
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
# The coarsest level of frames a sphere has (parts_sphere: level 0, the polyhedron's corners alone, isn't a lattice its
# chart's domain allows)
FIRST_LEVEL = 1
# A planet's settings without the command line's (the add-on's DEFAULTS: the coarsest motif level drawn over the planet
# has cells this many of its finest texels across; the planet is drawn this many levels coarser than a texel a pixel)
PLANET_HANDOFF = 2.0
PLANET_LEVEL_BIAS = 0.5


def main(flight_from, out, layout="cube", motif=MOTIFS[0], frames=True, planet=None, handoff=PLANET_HANDOFF,
         level_bias=PLANET_LEVEL_BIAS):
    if motif not in MOTIFS:
        raise SystemExit(f"no motif {motif!r}: one of {', '.join(MOTIFS)}")
    world, name, normal = WORLDS[layout]
    if motif != "stars":
        name += "_" + motif
    if planet:
        name += "_planet"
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
    if frames and exported.get("frames"):
        carried = json.loads(json.dumps(exported["frames"]))
        settings = carried["settings"]
        settings["first_level"] = max(float(settings.get("first_level", FIRST_LEVEL)), float(FIRST_LEVEL))
        data["frames"] = carried
        data["constants"] = {"tunables": exported["constants"]["tunables"]}
    if planet:
        data.update(planet=planet, planet_handoff=float(handoff), planet_level_bias=float(level_bias))
    with open(out, "w") as file:
        json.dump(data, file, indent=1)


if __name__ == "__main__":
    flags = dict(a[2:].split("=", 1) if "=" in a else (a[2:], "") for a in sys.argv[1:] if a.startswith("--"))
    unknown = set(flags) - {"no-frames", "planet", "planet-handoff", "planet-level-bias"}
    if unknown:
        raise SystemExit(f"unknown --{', --'.join(sorted(unknown))}: --no-frames leaves the frames out, "
                         "--planet=<folder> puts a planet under the motif (--planet-handoff=, --planet-level-bias=)")
    main(*[a for a in sys.argv[1:] if not a.startswith("--")][:4], frames="no-frames" not in flags,
         planet=flags.get("planet"), handoff=float(flags.get("planet-handoff", PLANET_HANDOFF)),
         level_bias=float(flags.get("planet-level-bias", PLANET_LEVEL_BIAS)))
