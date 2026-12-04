// A cube sphere map's floor (sphere.gdshaderinc's, which says how it goes: the add-on's sphere shader's main pass),
// drawn by a quad over the whole view (sphere_pass.gdshaderinc, which says how: the same pass for every layout;
// sphere_ico.gdshader is the icosahedron's).
shader_type spatial;
render_mode unshaded, cull_disabled, depth_draw_always, fog_disabled, shadows_disabled;

#include "res://sphere.gdshaderinc"
#include "res://sphere_pass.gdshaderinc"
