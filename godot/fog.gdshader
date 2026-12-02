// A scene's fog as the add-on's Rendered viewport has it (its tools/fog_look.py): over a surface d away, each channel c
// of its light fades as exp(-d / (extinction_c D)) while the sky's light (the fog color) builds up as
// 1 - exp(-d / (airlight_c D)), D the fog distance at the drone's scale, so far things go blue before they're gone;
// the sky itself is left alone. Drawn over the whole screen from the depth buffer. Colors linear, as Blender's are.
shader_type spatial;
render_mode unshaded, depth_draw_never, depth_test_disabled, cull_disabled, fog_disabled, shadows_disabled;

uniform sampler2D screen : hint_screen_texture, filter_nearest;
uniform sampler2D depth : hint_depth_texture, filter_nearest;
uniform vec3 fog_color = vec3(0.114, 0.352, 0.913);
uniform float distance = 1.0;
uniform vec3 extinction = vec3(0.18, 0.35, 1.8);
uniform vec3 airlight = vec3(2.6);

void vertex() {
	// The whole screen, whatever the camera
	POSITION = vec4(VERTEX.xy, 1.0, 1.0);
}

void fragment() {
	vec3 surface = texture(screen, SCREEN_UV).rgb;
	float z = texture(depth, SCREEN_UV).r;
	if (z <= 0.0) {
		// Nothing drawn there (the depth is reversed: 0 is the far plane): the sky, as it is
		ALBEDO = surface;
	} else {
		vec4 view = INV_PROJECTION_MATRIX * vec4(SCREEN_UV * 2.0 - 1.0, z, 1.0);
		float d = length(view.xyz / view.w);
		ALBEDO = surface * exp(-d / (extinction * distance)) + fog_color * (1.0 - exp(-d / (airlight * distance)));
	}
}
