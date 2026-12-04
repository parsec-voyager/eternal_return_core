// An icosahedron sphere map's floor with its Sierpinski globe (sphere_ico.gdshaderinc, the icosahedron's chart, and
// sphere_gasket.gdshaderinc, the gasket: the add-on's sphere shader's main pass for sphere_sierpinski.GASKET), drawn by
// a quad over the whole view (sphere_pass.gdshaderinc, which says how: the same pass for every layout and motif).
// sphere_head.gdshaderinc lists every layout's and motif's shaders.
shader_type spatial;
render_mode unshaded, cull_disabled, depth_draw_always, fog_disabled, shadows_disabled;

#include "res://sphere_ico.gdshaderinc"
#include "res://sphere_gasket.gdshaderinc"
#include "res://sphere_main.gdshaderinc"
#include "res://sphere_pass.gdshaderinc"
