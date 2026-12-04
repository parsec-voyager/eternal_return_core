// A cube sphere map's tile pass (sphere.gdshaderinc's tileMain(), the add-on's shader with MASK), drawn by a canvas item
// over a SubViewport of its own (sphere_tile_pass.gdshaderinc, which says how: the same pass for every layout;
// sphere_ico_tiles.gdshader is the icosahedron's).
shader_type canvas_item;
render_mode unshaded, blend_disabled;

#include "res://sphere.gdshaderinc"
#include "res://sphere_tile_pass.gdshaderinc"
