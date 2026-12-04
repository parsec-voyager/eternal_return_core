// An icosahedron sphere map's floor (sphere_ico.gdshaderinc's, which says how it goes: the add-on's sphere shader's main
// pass on its second layout), drawn by a quad over the whole view (sphere_pass.gdshaderinc, which says how: the same
// pass for every layout; sphere.gdshader is the cube's).
shader_type spatial;
render_mode unshaded, cull_disabled, depth_draw_always, fog_disabled, shadows_disabled;

#include "res://sphere_ico.gdshaderinc"
#include "res://sphere_pass.gdshaderinc"
