"""godot/look/basic_bright.exr made from Blender's own (run by Blender's Python, which has OpenImageIO):
    Blender -b --factory-startup --python tools/look/matcap.py -- <Blender's datafiles/studiolights/matcap/basic_bright.exr> godot/look/basic_bright.exr
Blender's file holds two layers, diffuse and specular, DWAA-compressed, which Godot's EXR reader can't open. The add-on's
Rendered look (tools/fog_look.py) reads it through an Image Texture node, which gives the first layer: the diffuse one.
That layer alone is written, RGB half floats, ZIP-compressed, rows as they were."""
import sys

import OpenImageIO as oiio

source, out = sys.argv[sys.argv.index("--") + 1:][:2]
reader = oiio.ImageInput.open(source)
spec = reader.spec()
names = list(spec.channelnames)
pixels = reader.read_image(oiio.FLOAT)
reader.close()
diffuse = [names.index(f"diffuse.{c}") for c in "RGB"]
written = oiio.ImageSpec(spec.width, spec.height, 3, oiio.HALF)
written.channelnames = ("R", "G", "B")
written.attribute("compression", "zip")
writer = oiio.ImageOutput.create(out)
writer.open(out, written)
writer.write_image(pixels[..., diffuse].copy())
writer.close()
print(f"matcap: {spec.width} x {spec.height}, the diffuse layer of {names}, written to {out}")
