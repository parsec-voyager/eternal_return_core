// A scene's sky as the add-on's Solid mode draws it (its solid_sky.py): the fog color everywhere, and the sun's disc
// and glow over it, each glow term's strength exp((cos angle - 1) / width), the disc's edge smoothed between the
// cosines where it starts and where it's whole. Colors linear, as Blender's are.
shader_type sky;

uniform vec3 fog_color = vec3(0.114, 0.352, 0.913);
uniform vec3 sun_direction = vec3(0.0);
uniform vec3 sun_color = vec3(1.0);
uniform float whole = 1.0;
uniform float starts = 1.0;
uniform float brightness = 0.0;
uniform vec3 glow_strength = vec3(0.0);
uniform vec3 glow_width = vec3(1.0);

void sky() {
	vec3 color = fog_color;
	if (length(sun_direction) > 0.0) {
		float f = dot(normalize(EYEDIR), normalize(sun_direction));
		vec3 glow = glow_strength * exp((vec3(f) - 1.0) / glow_width);
		float disc = smoothstep(starts, whole, f);
		color += (glow.x + glow.y + glow.z + brightness * disc) * sun_color;
	}
	COLOR = color;
}
