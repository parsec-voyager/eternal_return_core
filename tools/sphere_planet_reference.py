"""The views godot/tests/sphere_planet_check.gd drew of a sphere map with a planet, drawn again by the add-on's own
sphere shader with its own planet (planet.py: its pyramid reader, its tiles' loading, its atlas and its planetColor()),
for the check to compare its pictures with (its --reference=<folder>): the check writes each map's views with --out
(<map>_views.json: the world's text, the camera's place and its rays in map units, the picture's size and clip end,
the sun's direction and the map's settings); here each is given to the add-on's draw (sphere.py's Floor.draw_view(),
into an offscreen: its plan, its tile pass and its main pass, the planet's tiles loaded draw after draw until the view
has them all, no fog and none of the Earth's air, which the host leaves out), its picture saved as
<folder>/<map>_<view>.png, the sky magenta. Needs Blender with a window (the GPU), which it closes itself:

    Blender --factory-startup --no-window-focus --python tools/sphere_planet_reference.py -- \
        <the add-on's inner eternal_return folder> <folder of the check's --out> <folder>
"""

import glob
import json
import math
import os
import struct
import sys
import traceback
import zlib

ADDON, VIEWS, OUT = sys.argv[sys.argv.index("--") + 1:][:3]
sys.path.insert(0, ADDON)

import bpy  # noqa: E402
import gpu  # noqa: E402
import numpy as np  # noqa: E402
import sphere  # noqa: E402
import sphere_ico  # noqa: E402
from mathutils import Matrix, Vector  # noqa: E402

SKY = (255, 0, 255)
# Draws a view may take to load its planet's tiles (each loads what LOAD_BUDGET allows)
MOST_DRAWS = 2000


def save_png(path, rgb):
    """rgb (height, width, 3) uint8, top row first"""
    height, width, _ = rgb.shape
    rows = np.concatenate([np.zeros((height, 1), np.uint8), rgb.reshape(height, width * 3)], axis=1)

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
                + chunk(b"IDAT", zlib.compress(rows.tobytes(), 6)) + chunk(b"IEND", b""))


def srgb(linear):
    """Linear light as sRGB, 0 to 255"""
    c = np.clip(linear, 0.0, 1.0)
    return np.rint(255.0 * np.where(c <= 0.0031308, 12.92 * c, 1.055 * c ** (1.0 / 2.4) - 0.055)).astype(np.uint8)


def draw(view, empty, scene):
    """A view as the add-on draws it, once its planet's tiles are in"""
    text = view["text"]
    empty[sphere.STATE] = text
    sphere._worlds.clear()
    width, height = view["size"]
    # The rays by columns: across (its tangent), up (its tangent) and ahead
    rays = np.array(view["rays"], dtype=np.float64).reshape(3, 3)
    across, up, ahead = rays[0], rays[1], rays[2]
    looks = ahead / np.linalg.norm(ahead)
    upward = up / np.linalg.norm(up)
    camera = np.eye(4)
    camera[:3, 0], camera[:3, 1], camera[:3, 2], camera[:3, 3] = np.cross(looks, upward), upward, -looks, view["camera"]
    far = view["far"]
    near = 1.0e-7 * far
    f = np.linalg.norm(ahead) / np.linalg.norm(up)
    window = np.array([[f * height / width, 0.0, 0.0, 0.0], [0.0, f, 0.0, 0.0],
                       [0.0, 0.0, (far + near) / (near - far), 2.0 * far * near / (near - far)], [0.0, 0.0, -1.0, 0.0]])
    offscreen = gpu.types.GPUOffScreen(width, height, format='RGBA16F')
    view_matrix = Matrix(np.linalg.inv(camera).tolist())
    planet = sphere.planet_of(empty)
    for draws in range(MOST_DRAWS):
        with offscreen.bind():
            gpu.state.active_framebuffer_get().clear(color=(0.0, 0.0, 0.0, 0.0), depth=1.0)
        sphere.floor().draw_view(scene, empty, view_matrix, Matrix(window.tolist()), width, height, far, 1.0, 1.0,
                                 into=offscreen)
        if planet is None or planet.missing == 0:
            break
    with offscreen.bind():
        pixels = np.array(gpu.state.active_framebuffer_get().read_color(0, 0, width, height, 4, 0, 'FLOAT').to_list(),
                          dtype=np.float64).reshape(height, width, 4)[::-1]
    offscreen.free()
    plan = sphere.floor().plans[empty.name][1]
    print("REFERENCE %s: %d draws, %d tiles loaded, %d to load, levels %s, the planet %s" % (
        view["name"], draws + 1, planet.loads, planet.missing, plan.levels, "under" if plan.on_planet else "covered"),
        flush=True)
    return np.where(pixels[..., 3:] > 0.5, srgb(pixels[..., :3]), np.array(SKY, np.uint8)), plan.levels


def run():
    try:
        # The Earth's air (its sky behind the sphere and its fog in meters, sphere.air_view()) is the add-on's alone:
        # the Godot host's sky and fog are its own, so the views are drawn as on any other sphere, the sky left clear
        sphere.air_view = lambda obj, world, camera: None
        scene = bpy.context.scene
        # No fog (on the Earth its air's: fog_distance meters at sea level), and nothing in the scene but the map's
        # object and its sun
        scene["fog_distance"] = 1.0e30
        for obj in list(scene.objects):
            bpy.data.objects.remove(obj)
        os.makedirs(OUT, exist_ok=True)
        for path in sorted(glob.glob(os.path.join(VIEWS, "*_views.json"))):
            views = json.load(open(path))
            first = views[0]
            empty = bpy.data.objects.new("Sphere", None)
            scene.collection.objects.link(empty)
            empty[sphere.PROPERTY] = {"rho": first["rho"], "motif": first["motif"], "planet": first["planet"],
                                      "planet_handoff": first["planet_handoff"],
                                      "planet_level_bias": first["planet_level_bias"]}
            # The map's sun: its z axis toward the sun, as the add-on reads a sun lamp
            lamp = bpy.data.objects.new("Sun", bpy.data.lights.new("Sun", 'SUN'))
            scene.collection.objects.link(lamp)
            lamp.matrix_world = Vector(first["sun"]).to_track_quat('Z', 'Y').to_matrix().to_4x4()
            levels = {}
            for view in views:
                picture, levels[view["name"]] = draw(view, empty, scene)
                save_png(os.path.join(OUT, "%s_%s.png" % (view["map"], view["name"])), picture)
            with open(os.path.join(OUT, os.path.basename(path).replace("_views.json", "_levels.json")), "w") as f:
                json.dump(levels, f)
            bpy.data.objects.remove(empty)
            bpy.data.objects.remove(lamp)
            sphere.forget() if hasattr(sphere, "forget") else None
        print("REFERENCE DONE", flush=True)
    except Exception:
        traceback.print_exc()
        print("REFERENCE FAILED", flush=True)
    sys.stdout.flush()
    os._exit(0)


# Once the window is up: the GPU has no context before
bpy.app.timers.register(run, first_interval=1.0)
