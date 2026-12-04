"""The views of godot/tests/sphere_shader_fixture.json (or sphere_ico_shader_fixture.json, the icosahedron's;
sphere_carpet_shader_fixture.json and sphere_gasket_shader_fixture.json, the Sierpinski motifs') drawn by the add-on's
own sphere shader, for godot/tests/sphere_shader_check.gd to compare the Godot shaders' pictures with (its
--reference=<folder>): each view's world (its layout's: the add-on picks the shader by the world's text and the map's
"motif" setting, the views' plan's, the stars where it says none), camera and clip end given to the add-on's draw
(sphere.py's Floor.draw_view(), into an offscreen: its plan, its tile pass and its main pass, no fog), its picture saved
as <folder>/sphere_<name>.png, the sky the check's (magenta). Needs Blender with a window (the GPU), which it closes
itself:

    Blender --factory-startup --no-window-focus --python tools/sphere_shader_reference.py -- \
        <the add-on's inner eternal_return folder> godot/tests/sphere_shader_fixture.json <folder>
"""

import json
import math
import os
import struct
import sys
import traceback
import zlib

ADDON, FIXTURE, OUT = sys.argv[sys.argv.index("--") + 1:][:3]
sys.path.insert(0, ADDON)

import bpy  # noqa: E402
import gpu  # noqa: E402
import numpy as np  # noqa: E402
import sphere  # noqa: E402
import sphere_ico  # noqa: E402
from mathutils import Matrix  # noqa: E402

SKY = (255, 0, 255)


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
    plan = view["plan"]
    weights = [int(c) for c in plan["anchor"]]
    if plan.get("layout") == sphere_ico.LAYOUT:
        world = sphere_ico.IcoWorld(plan["n"], (tuple(plan["face"]), weights), plan["rho"])
    else:
        world = sphere.World(plan["n"], weights, plan["rho"])
    empty[sphere.STATE] = world.text()
    sphere._worlds.clear()
    height = view["height"]
    width = height * 16 // 9
    # The camera's matrix: its x, its up and against the way it looks, at its place (the map's origin is the world's)
    looks, up = np.array(view["looks"]), np.array(view["up"])
    camera = np.eye(4)
    camera[:3, 0], camera[:3, 1], camera[:3, 2], camera[:3, 3] = np.cross(looks, up), up, -looks, view["camera"]
    far = view["far"]
    near = 1.0e-7 * far
    f = 1.0 / math.tan(math.radians(view["fov"]) / 2.0)
    window = np.array([[f * height / width, 0.0, 0.0, 0.0], [0.0, f, 0.0, 0.0],
                       [0.0, 0.0, (far + near) / (near - far), 2.0 * far * near / (near - far)], [0.0, 0.0, -1.0, 0.0]])
    offscreen = gpu.types.GPUOffScreen(width, height, format='RGBA16F')
    with offscreen.bind():
        gpu.state.active_framebuffer_get().clear(color=(0.0, 0.0, 0.0, 0.0), depth=1.0)
    sphere.floor().draw_view(scene, empty, Matrix(np.linalg.inv(camera).tolist()), Matrix(window.tolist()), width,
                             height, far, 1.0, 1.0, into=offscreen)
    with offscreen.bind():
        pixels = np.array(gpu.state.active_framebuffer_get().read_color(0, 0, width, height, 4, 0, 'FLOAT').to_list(),
                          dtype=np.float64).reshape(height, width, 4)[::-1]
    offscreen.free()
    drawn = sphere.floor().plans[empty.name][1]
    assert drawn.levels == plan["levels"], (drawn.levels, plan["levels"])
    return np.where(pixels[..., 3:] > 0.5, srgb(pixels[..., :3]), np.array(SKY, np.uint8))


def run():
    try:
        views = json.load(open(FIXTURE))["views"]
        scene = bpy.context.scene
        # No fog, and nothing in the scene but the map's object: no sun, so the add-on's own, the fixture's
        scene["fog_distance"] = 1.0e30
        for obj in list(scene.objects):
            bpy.data.objects.remove(obj)
        empty = bpy.data.objects.new("Sphere", None)
        scene.collection.objects.link(empty)
        empty[sphere.PROPERTY] = {"rho": views[0]["plan"]["rho"], "motif": views[0]["plan"].get("motif", "stars")}
        os.makedirs(OUT, exist_ok=True)
        for view in views:
            save_png(os.path.join(OUT, "sphere_%s.png" % view["name"]), draw(view, empty, scene))
            print("REFERENCE %s saved" % view["name"], flush=True)
        print("REFERENCE DONE", flush=True)
    except Exception:
        traceback.print_exc()
        print("REFERENCE FAILED", flush=True)
    sys.stdout.flush()
    os._exit(0)


# Once the window is up: the GPU has no context before
bpy.app.timers.register(run, first_interval=1.0)
