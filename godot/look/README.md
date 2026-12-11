Blender's MatCaps (its `datafiles/studiolights/matcap/`), written for Godot by `tools/look/matcap.py`:
`basic_bright.exr`, which the add-on's Rendered look multiplies every color by (`tools/fog_look.py`) and
`look.gdshaderinc` does here; `fullmetal.exr` and `fullmetal_specular.exr`, the two layers of the MatCap the user's
scene maps' Solid views are lit by (a scene map's "look"). Blender's matcap images are licensed as CC0 or public
domain (the `license.txt` beside them in Blender).
