// A sphere map's tile pass (sphere.gdshaderinc's tileMain(), the add-on's shader with MASK): drawn by a quad over a
// picture of uTiles.zw pixels, one for each tile of TILE x TILE pixels of the main pass, which levels the main pass
// has to walk there, 16 levels' bits as a whole number in each of r, g and b. The picture has to keep whole numbers up
// to 65535 a channel (32-bit floats: half floats keep them only up to 2048), which a SubViewport's doesn't: until the
// host has such a target the main pass walks every level (uTiles.zw = 0), and this is only known to compile.
// The view is the main pass's, so its camera's matrices and the main pass's size in pixels come as uniforms: this
// pass's own are its small picture's.
shader_type spatial;
render_mode unshaded, cull_disabled, depth_draw_never, depth_test_disabled, fog_disabled, shadows_disabled;

#include "res://sphere.gdshaderinc"

// The main pass's INV_PROJECTION_MATRIX and INV_VIEW_MATRIX (one eye's: the headset's two eyes each need their own
// tile pass, or one from the middle with a wider margin)
uniform mat4 main_inv_projection;
uniform mat4 main_inv_view;

varying vec2 ndc;

void vertex() {
	ndc = VERTEX.xy;
	POSITION = vec4(VERTEX.xy, 1.0, 1.0);
}

void fragment() {
	ErView view = er_view(er_view_rays(main_inv_projection, vec3(0.0)), main_inv_view, vec3(0.0), uTiles.xy);
	vec4 bits = tileMain(view, ndc);
	ALBEDO = bits.rgb;
}
