// An icosahedron sphere map's tile pass (sphere_ico.gdshaderinc's tileMain(), the add-on's shader with MASK on its
// second layout), drawn by a canvas item over a SubViewport of its own (sphere_tile_pass.gdshaderinc, which says how:
// the same pass for every layout; sphere_tiles.gdshader is the cube's).
shader_type canvas_item;
render_mode unshaded, blend_disabled;

#include "res://sphere_ico.gdshaderinc"
#include "res://sphere_tile_pass.gdshaderinc"
