"""A Blender MatCap as files Godot reads (run by Blender's Python, which has OpenImageIO):
    Blender -b --factory-startup --python tools/look/matcap.py -- <Blender's datafiles/studiolights/matcap/NAME.exr> godot/look/NAME.exr
Blender's file holds two layers, diffuse and specular, DWAA-compressed, which Godot's EXR reader can't open. Each is
written as its own file, RGB half floats, ZIP-compressed, rows as they were: the diffuse one as given, the specular one
beside it as NAME_specular.exr. The add-on's Rendered look (tools/fog_look.py) reads a MatCap through an Image Texture
node, which gives the first layer, the diffuse one (godot/look/basic_bright.exr: look.gdshaderinc's); Solid mode's
MatCap light is the color times the diffuse layer plus the specular one (a scene map's look: fullmetal)."""
import os
import sys

import OpenImageIO as oiio

source, out = sys.argv[sys.argv.index("--") + 1:][:2]
reader = oiio.ImageInput.open(source)
spec = reader.spec()
names = list(spec.channelnames)
pixels = reader.read_image(oiio.FLOAT)
reader.close()
for layer, path in (("diffuse", out), ("specular", os.path.splitext(out)[0] + "_specular.exr")):
    if f"{layer}.R" not in names:
        continue
    channels = [names.index(f"{layer}.{c}") for c in "RGB"]
    written = oiio.ImageSpec(spec.width, spec.height, 3, oiio.HALF)
    written.channelnames = ("R", "G", "B")
    written.attribute("compression", "zip")
    writer = oiio.ImageOutput.create(path)
    writer.open(path, written)
    writer.write_image(pixels[..., channels].copy())
    writer.close()
    print(f"matcap: {spec.width} x {spec.height}, the {layer} layer of {os.path.basename(source)}, written to {path}")
