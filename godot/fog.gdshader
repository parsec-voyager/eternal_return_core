// A scene's fog as the add-on's Rendered viewport has it (its tools/fog_look.py): over a surface d away, each channel c
// of its light fades as exp(-d / (extinction_c D)) while the sky's light (the fog color) builds up as
// 1 - exp(-d / (airlight_c D)), D the fog distance at the drone's scale, so far things go blue before they're gone;
// the sky itself is left alone. The light the fog builds up to is the sky's own that way (sky.gdshader's: the fog color,
// and toward the sun its glow), so what's far enough is the sky exactly, and nothing shows as a silhouette against the
// sun's glow as it comes in at the clip end. The sun's disc comes in only once a thing's own light is all but gone
// (DISC_FROM to DISC_WHOLE of it left): never through something still seen, and whole by the clip end. Drawn over the whole screen from the depth buffer. Colors
// linear, as Blender's are.
shader_type spatial;
render_mode unshaded, depth_draw_never, depth_test_disabled, cull_disabled, fog_disabled, shadows_disabled;

uniform sampler2D screen : hint_screen_texture, filter_nearest;
uniform sampler2D depth : hint_depth_texture, filter_nearest;
uniform vec3 fog_color = vec3(0.114, 0.352, 0.913);
uniform float distance = 1.0;
uniform vec3 extinction = vec3(0.18, 0.35, 1.8);
uniform vec3 airlight = vec3(2.6);
// The sky's sun (sky.gdshader's, set with it)
uniform vec3 sun_direction = vec3(0.0);
uniform vec3 sun_color = vec3(1.0);
uniform float whole = 1.0;
uniform float starts = 1.0;
uniform float brightness = 0.0;
uniform vec3 glow_strength = vec3(0.0);
uniform vec3 glow_width = vec3(1.0);

// A thing's own light left (its brightest channel's) where the sun's disc starts showing through the fog, and where it's
// whole: at the clip end (2.17 fog distances) some 0.2% is left
const float DISC_FROM = 0.02;
const float DISC_WHOLE = 0.002;

// The sky's light the way world direction eye looks (sky.gdshader's sky()), the sun's disc in it times disc
vec3 sky_light(vec3 eye, float disc_share) {
	vec3 color = fog_color;
	if (length(sun_direction) > 0.0) {
		float f = dot(normalize(eye), normalize(sun_direction));
		vec3 glow = glow_strength * exp((vec3(f) - 1.0) / glow_width);
		float disc = smoothstep(starts, whole, f);
		color += (glow.x + glow.y + glow.z + brightness * disc * disc_share) * sun_color;
	}
	return color;
}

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
		vec3 at = view.xyz / view.w;
		float d = length(at);
		vec3 left = exp(-d / (extinction * distance));
		float seen = max(left.r, max(left.g, left.b));
		vec3 air = sky_light((INV_VIEW_MATRIX * vec4(at, 0.0)).xyz, smoothstep(DISC_FROM, DISC_WHOLE, seen));
		ALBEDO = surface * left + air * (1.0 - exp(-d / (airlight * distance)));
	}
}
