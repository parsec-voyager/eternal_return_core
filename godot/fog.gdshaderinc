// A scene's fog as the add-on's Rendered viewport has it (its tools/fog_look.py): over a surface d away, each channel c
// of its light fades as exp(-d / (extinction_c D)) while the sky's light (the fog color) builds up as
// 1 - exp(-d / (airlight_c D)), D the fog distance at the drone's scale, so far things go blue before they're gone;
// the sky itself is left alone. The light the fog builds up to is the sky's own that way (sky.gdshader's: the fog color,
// and toward the sun its glow), so what's far enough is the sky exactly, and nothing shows as a silhouette against the
// sun's glow as the clip end takes it. The sun's disc comes in only once a thing's own light is all but gone (DISC_FROM
// to DISC_WHOLE of it left): never through something still seen, and whole by the clip end. Colors linear, as Blender's
// are. Shared by the screen's fog (fog.gdshader, drawn over the view from its depth) and the headset's (each material's
// own: two eyes, no one screen's depth to read), main.gd setting these global uniforms (project.godot's shader_globals)
// for both: er_fog_in_materials the headset's.

global uniform bool er_fog_in_materials;
global uniform vec3 er_fog_color;
global uniform float er_fog_distance;
global uniform vec3 er_fog_extinction;
global uniform vec3 er_fog_airlight;
// The sky's sun (sky.gdshader's, set with it): its direction (none: no sun), color, the disc's edge (the cosines where it
// starts and where it's whole), its brightness, and its glow's three terms, each strength exp((cos angle - 1) / width)
#define ER_SUN_DECLARED
global uniform vec3 er_sun_direction;
global uniform vec3 er_sun_color;
global uniform float er_sun_whole;
global uniform float er_sun_starts;
global uniform float er_sun_brightness;
global uniform vec3 er_glow_strength;
global uniform vec3 er_glow_width;

// A thing's own light left (its brightest channel's) where the sun's disc starts showing through the fog, and where it's
// whole: at the clip end (2.17 fog distances) some 0.2% is left
const float ER_DISC_FROM = 0.02;
const float ER_DISC_WHOLE = 0.002;

// The sky's light the way world direction eye looks (sky.gdshader's sky()), the sun's disc in it times disc_share
// (Its names, as all the include's, the materials' uniforms never are: Godot's compiler took a local named as a
// uniform for the uniform)
vec3 er_sky_light(vec3 eye, float disc_share) {
	vec3 er_light = er_fog_color;
	if (length(er_sun_direction) > 0.0) {
		float er_f = dot(normalize(eye), normalize(er_sun_direction));
		vec3 er_glow = er_glow_strength * exp((vec3(er_f) - 1.0) / er_glow_width);
		float er_disc = smoothstep(er_sun_starts, er_sun_whole, er_f);
		er_light += (er_glow.x + er_glow.y + er_glow.z + er_sun_brightness * er_disc * disc_share) * er_sun_color;
	}
	return er_light;
}

// The fog over a surface at view-space point at (the world turned by inv_view): the share of each channel of its light
// left, and the sky's light built up in front of it
struct ErFog {
	vec3 left;
	vec3 air;
};

ErFog er_fog_at(vec3 at, mat4 inv_view) {
	ErFog er_fog;
	float er_d = length(at);
	er_fog.left = exp(-er_d / (er_fog_extinction * er_fog_distance));
	float er_seen = max(er_fog.left.r, max(er_fog.left.g, er_fog.left.b));
	vec3 er_eye = (inv_view * vec4(at, 0.0)).xyz;
	er_fog.air = er_sky_light(er_eye, smoothstep(ER_DISC_FROM, ER_DISC_WHOLE, er_seen))
		* (1.0 - exp(-er_d / (er_fog_airlight * er_fog_distance)));
	return er_fog;
}

// The headset's fog in a material's fragment() (none on the screen, where fog.gdshader draws it): tint its colors
// (ALBEDO, EMISSION) and set FOG to fog. Godot's FOG mixes the lit color toward FOG.rgb by FOG.a, one share for all three
// channels: FOG.a takes away all but the brightest channel's share left, the tint the rest of each channel's, and
// FOG.rgb is the air over FOG.a, so the result is the screen's: each channel's light times its share left, plus the air.
struct ErMaterialFog {
	vec3 tint;
	vec4 fog;
};

ErMaterialFog er_material_fog(vec3 vertex, mat4 inv_view) {
	ErMaterialFog er_out;
	er_out.tint = vec3(1.0);
	er_out.fog = vec4(0.0);
	if (er_fog_in_materials && er_fog_distance > 0.0) {
		ErFog er_fog = er_fog_at(vertex, inv_view);
		float er_seen = max(er_fog.left.r, max(er_fog.left.g, er_fog.left.b));
		er_out.tint = er_fog.left / max(er_seen, 1e-30);
		er_out.fog = vec4(er_fog.air / max(1.0 - er_seen, 1e-6), 1.0 - er_seen);
	}
	return er_out;
}
