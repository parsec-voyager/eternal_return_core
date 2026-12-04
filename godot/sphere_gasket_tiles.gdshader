// An icosahedron sphere map's tile pass with its Sierpinski globe (sphere_main.gdshaderinc's tileMain() with
// sphere_gasket.gdshaderinc's tileClear(): the add-on's shader with MASK for sphere_sierpinski.GASKET), drawn by a canvas
// item over a SubViewport of its own (sphere_tile_pass.gdshaderinc, which says how: the same pass for every layout and
// motif). sphere_head.gdshaderinc lists every layout's and motif's shaders.
shader_type canvas_item;
render_mode unshaded, blend_disabled;

#include "res://sphere_ico.gdshaderinc"
#include "res://sphere_gasket.gdshaderinc"
#include "res://sphere_main.gdshaderinc"
#include "res://sphere_tile_pass.gdshaderinc"
