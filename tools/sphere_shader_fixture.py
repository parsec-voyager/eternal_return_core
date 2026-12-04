"""The uniforms godot/tests/sphere_shader_check.gd draws each layout's shader for each motif with (godot/sphere.gdshader,
the cube's stars; sphere_ico.gdshader, the icosahedron's; sphere_carpet.gdshader, the cube's binary carpet;
sphere_gasket.gdshader, the icosahedron's Sierpinski globe): a few views of a sphere map of each, each one's rows exactly
as the add-on fills its shader's uniform buffers for it (sphere.py's Plan, values_buffer() and level_buffer(), run here
without Blender), so the Godot shaders are checked on the add-on's own numbers, and the engine's port of the plan has
them to compare its own with.

    <Blender's Python> tools/sphere_shader_fixture.py <the add-on's inner eternal_return folder> \
        > godot/tests/sphere_shader_fixture.json
    <Blender's Python> tools/sphere_shader_fixture.py <the add-on's inner eternal_return folder> ico \
        > godot/tests/sphere_ico_shader_fixture.json
    <Blender's Python> tools/sphere_shader_fixture.py <the add-on's inner eternal_return folder> carpet \
        > godot/tests/sphere_carpet_shader_fixture.json
    <Blender's Python> tools/sphere_shader_fixture.py <the add-on's inner eternal_return folder> gasket \
        > godot/tests/sphere_gasket_shader_fixture.json

(Blender's Python for its numpy: /Applications/Blender.app/Contents/Resources/<version>/python/bin/python3.x.)

A view: its name; "rows", values_buffer()'s SPHERE_ROWS; "levels", level_buffer()'s rows of the levels drawn (LEVEL_ROWS
a level); "fold", World.G by rows; and the camera the rows were made for, the map's axes and origin (the anchor's point on
the sphere) being the world's: its place "camera", the way it "looks", its "up", its vertical field of view "fov"
(degrees), its picture's "height" (pixels), which the plan's finest level follows, and its clip end "far"; the sphere's
"radius" (map units; none where it has no float); and "plan", what the add-on's plan was made of and came to (an
icosahedron's: its "layout", its anchor's "face" and its weights as the "anchor"; a Sierpinski motif's: its "motif",
the stars' saying none). The views' names start with their fixture's word (ico_, carpet_, gasket_; the cube's stars'
none), so their pictures are apart.
tools/sphere_shader_reference.py draws the same views with the add-on's own shader, for the check to compare with.
"""

import json
import math
import sys

import numpy as np

sys.path.insert(0, sys.argv[1])
import sphere  # noqa: E402
import sphere_ico  # noqa: E402
import sphere_sierpinski  # noqa: E402

FOV = 75.0
HEIGHT = 540
SUN = (0.35, -0.45, 0.82)
# The fixture's word (its views' names' start): the cube's stars have none
WORD = {"cube": "", "ico": "ico_", "carpet": "carpet_", "gasket": "gasket_"}
# The motif drawn (Sierpinski's on both layouts: the carpet's or the gasket's by the world's)
SIERPINSKI = False


def unit(v):
    v = np.asarray(v, dtype=float)
    return v / np.linalg.norm(v)


def view(name, n, anchor, rho, height_units, tilt, heading, back=0.0, face=None):
    """A view of World(n, anchor, rho) (with a face, the icosahedron's IcoWorld(n, (face, anchor), rho)) from
    height_units map units over the anchor's point (back map units back along the way it looks), looking tilt degrees
    below the horizon there, heading degrees around the normal; of the stars, or with SIERPINSKI the layout's
    Sierpinski motif"""
    ico = face is not None
    world = sphere_ico.IcoWorld(n, (tuple(face), anchor), rho) if ico else sphere.World(n, anchor, rho)
    if SIERPINSKI:
        motif = sphere_sierpinski.GASKET if ico else sphere_sierpinski.CARPET
    else:
        motif = sphere_ico.STARS if ico else sphere.CUBE_STARS
    normal = world.normal()
    east = unit(np.cross(normal, (0.0, 0.0, 1.0) if abs(normal[2]) < 0.9 else (0.0, 1.0, 0.0)))
    north = np.cross(east, normal)
    ahead = math.cos(math.radians(heading)) * north + math.sin(math.radians(heading)) * east
    looks = unit(math.cos(math.radians(tilt)) * ahead - math.sin(math.radians(tilt)) * normal)
    up = unit(normal - looks * float(normal @ looks)) if tilt < 89.0 else ahead
    # Map coordinates are from the anchor's point on the sphere, whose center is R = rho N down its normal
    camera = height_units * normal - back * looks
    radius = rho * world.N if n < 1000 else math.inf
    clip_end = 1.0e4 * max(height_units, 1.0)
    pixel_angle = 2.0 * math.tan(math.radians(FOV) / 2.0) / HEIGHT
    plan = sphere.Plan(world, camera, pixel_angle, clip_end, motif)
    rows = {name: (0.0, 0.0, 0.0, 0.0) for name in sphere.SPHERE_ROWS}
    rows.update({
        "uCamera": (*camera, world.kappa),
        "uNormal": (*plan.normal, world.rho),
        "uWalls": (*plan.walls, 0.0),
        "uCornerOffset": (*plan.charts.m_corner, 0.0),
        "uBase": (*sphere.srgb_to_linear(plan.base), float(len(plan.levels))),
        "uSun": (*unit(SUN), 0.0),
        "uPixelSize": (2.0 / (HEIGHT * 16 // 9), 2.0 / HEIGHT, 0.0, 0.0),
        # No tile pass: every level walked
        "uTiles": (float(HEIGHT * 16 // 9), float(HEIGHT), 0.0, 0.0),
        "uMotif": (float(plan.base_cuts), 1.0, 0.0, 0.0),
        "uPlanetGrid": (1.0, 1.0, 1.0, 1.0),
    })
    for i, row in enumerate(sphere.reference_rows(plan.charts.anchor, plan.newton[0])):
        rows[f"uRefA{i}"] = row
    for i, row in enumerate(sphere.reference_rows(plan.charts.corner, plan.newton[1])):
        rows[f"uRefC{i}"] = row
    # level_buffer(), without its GPU buffer
    levels = np.zeros((len(plan.levels), sphere.LEVEL_ROWS, 4), np.float32)
    anchor_ref, corner_ref = plan.charts.anchor, plan.charts.corner
    sign = world.chart_sign
    for i, (level, data) in enumerate(zip(plan.levels, plan.data)):
        kappas = (sign * math.ldexp(1.0, anchor_ref.e_delta + level), sign * math.ldexp(1.0, corner_ref.e_delta + level))
        for k, row in enumerate(plan.motif.level_rows(world, level, data, *kappas, level >= plan.fine_from)):
            levels[i, k] = [sphere.clamp32(v) for v in row]

    def row32(row):
        return [float(np.float32(sphere.clamp32(v))) for v in row]

    made = {"n": n, "anchor": [str(c) for c in anchor], "rho": rho, "levels": plan.levels, "finest": plan.finest,
            "fine_from": plan.fine_from, "newton": list(plan.newton)}
    if ico:
        made.update(layout=sphere_ico.LAYOUT, face=list(face))
    if SIERPINSKI:
        made.update(motif=motif.name)
    return {
        "name": name,
        "rows": [row32(rows[name]) for name in sphere.SPHERE_ROWS],
        "levels": [[float(v) for v in row] for row in levels.reshape(-1, 4)],
        "fold": [float(v) for v in world.G.ravel()],
        "camera": [float(v) for v in camera],
        "radius": radius if radius < 1.0e30 else None,
        "looks": [float(v) for v in looks],
        "up": [float(v) for v in up],
        "fov": FOV,
        "height": HEIGHT,
        "far": clip_end,
        "plan": made,
    }


def ico_views():
    """The icosahedron's views, on the face of the first three corners (sphere_chart.ICO_FACES' first), its weights on
    them summing to N (the gasket's from the same places as the stars')"""
    N20, N30, N200 = 1 << 20, 1 << 30, 1 << 200
    face = (0, 1, 2)
    return [
        # The whole globe from over a corner, where five faces meet, turned so a face's middle and five more corners show
        view("ico_globe", 0, [1, 0, 0], 1.0, 1.3, 84.0, 30.0, face=face),
        # The globe's corner up close, its 10-point sun with the five faces' rosettes and bars around it, straight down
        view("ico_globe_corner", 0, [1, 0, 0], 1.0, 0.35, 90.0, 0.0, face=face),
        # Low over a face a million units deep, toward the horizon: the lattice's rosettes and bars in perspective. The
        # anchor's weights a third and a fifth of N, by a coarse level's rosette, whose band is green over much of the
        # view
        view("ico_dive", 20, [N20 - N20 // 3 - N20 // 5, N20 // 3, N20 // 5], 1.0, 6.0, 24.0, 35.0, face=face),
        # Next to a corner where five faces meet, a billion units deep: measured from the corner's reference, folded
        # across its walls
        view("ico_corner", 30, [N30 - 5, 3, 2], 1.0, 14.0, 50.0, 200.0, face=face),
        # 2^200 units deep, where 1 / R is below any float32: the sphere flat under the view, its numbers all scaled.
        # The weights a fifth and a ninth of N, off every coarse level's rosette (a third and a fifth there lie in one's
        # outline, which fills the view with its color)
        view("ico_deep", 200, [N200 - N200 // 5 - N200 // 9 - 4, N200 // 5 + 3, N200 // 9 + 1], 1.0, 3.0, 35.0, 110.0,
             face=face),
    ]


def main():
    global SIERPINSKI
    which = (sys.argv[2:3] or ["cube"])[0]
    SIERPINSKI = which in ("carpet", "gasket")
    if which in ("ico", "gasket"):
        views = ico_views()
        # (the gasket's views named as the icosahedron's stars', their word swapped)
        for v in views:
            v["name"] = WORD[which] + v["name"][len("ico_"):]
        sys.stdout.write('{"views": [\n' + ",\n".join(json.dumps(v) for v in views) + "\n]}\n")
        return
    N20, N30, N200 = 1 << 20, 1 << 30, 1 << 200
    views = [
        # The whole globe from over a face's middle, turned so three faces show
        view("globe", 0, [1, 0, 0], 1.0, 1.3, 84.0, 30.0),
        # The globe's corner, its 6-point star and sun, straight down
        view("globe_corner", 0, [1, 1, 1], 1.0, 1.0, 90.0, 0.0),
        # Low over a face a million units deep, toward the horizon: the lattice's stars in perspective. The anchor a
        # third of the way along both axes, which is between the stars and off the lines of every coarse level: one of
        # their bands across the anchor would fill the view with its color.
        view("dive", 20, [N20, N20 // 3, -(N20 // 3)], 1.0, 6.0, 24.0, 35.0),
        # Next to a cube corner a billion units deep, measured from the corner's reference, folded across its walls
        view("corner", 30, [N30 - 2, N30, -(N30 - 3)], 1.0, 14.0, 50.0, 200.0),
        # 2^200 units deep, where 1 / R is below any float32: the sphere flat under the view, its numbers all scaled
        view("deep", 200, [N200 // 3 + 5, -N200, N200 // 5], 1.0, 3.0, 35.0, 110.0),
    ]
    for v in views:
        v["name"] = WORD[which] + v["name"]
    # A view a line
    sys.stdout.write('{"views": [\n' + ",\n".join(json.dumps(v) for v in views) + "\n]}\n")


main()
