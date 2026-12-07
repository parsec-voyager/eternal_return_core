shader_type spatial;
render_mode unshaded, cull_disabled, depth_draw_never, fog_disabled, shadows_disabled;
// The sky over the Earth (ErEarth: the add-on's space.py), from the ground up into space with stars. Drawn on a
// quad over the whole view at the far plane (main.gd's), not as Godot's sky: a sky shader isn't told which of a
// headset's eyes it draws for, and this sky is the planet's own shape, seen from where the eye is. High up the drone
// is the size of a continent and its eyes thousands of kilometers apart: worked out from one point for both, the
// planet's disc stood beside the tiles' globe, a different way for each eye. Here each eye's own height, distance
// from the center and way up are taken from the air's (worked out for the point between the eyes) by its offset. Its brightness
// along a view ray is how much clear air the ray passes through to space, counted in the sea-level zenith's columns (air
// mass, m): the sky is the air's color times 1 - e^(-K m), so on the ground, where every direction looks through at
// least a column of air, it's that color everywhere, and climbing out of the air, the zenith darkens first, through deep
// blue to black, while the horizon, looked at through hundreds of kilometers of air, stays bright: from space, a thin
// glowing limb around the planet. The stars come in as the sky goes dark, fixed to the Earth's axes.
//
// Air mass along a ray from height h (in scale heights, r = R + h from the center): looking up or level, e^-h Ch(x, mu),
// x = r / H, mu the cosine from straight up, Ch the Chapman function, sqrt(pi x / 2) erfcx(mu sqrt(x / 2)), erfcx(y) ~
// 2 / (sqrt(pi) (y + sqrt(y^2 + 4 / pi))); looking down past the planet, the ray dips to its lowest point, hMin, and
// climbs out again: 2 e^-hMin Ch(xMin, 0) - e^-h Ch(x, -mu). A ray that would meet the ground sees the planet, not the
// sky (where it isn't drawn yet, the air's color).
//
// The stars: a cube's six faces each cut into cells, in three layers (cells across a face, the chance a cell has a
// star, its brightest), a star at a random place in its cell, drawn as a small round spot of a pixel or two.
#include "res://air.gdshaderinc"

// Radians a pixel spans (a star's spot is STAR_SIZE pixels)
uniform float pixel_angle = 0.001;
// A test's (main.gd --sky-one-eye): 1 takes both eyes' sky from the point between them, as a sky shader had to
uniform float one_eye = 0.0;
// A test's (main.gd --sky-from-view): 1 takes an eye's place from the view's own origin, as it was (see fragment())
uniform float from_view = 0.0;

const float SKY_K = 4.0;
const float STAR_SIZE = 0.65;
const float SQRT_PI = 1.7724538509055159;

float erfcx(float y) {
	return 2.0 / (SQRT_PI * (y + sqrt(y * y + 4.0 / PI)));
}

float chapman(float x, float mu) {
	return sqrt(0.5 * PI * x) * erfcx(mu * sqrt(0.5 * x));
}

// The clear air's columns along a ray from height h (scale heights), x = r / H, mu its cosine from straight up
float air_mass(float h, float x, float mu) {
	if (mu >= 0.0) {
		return exp(-h) * chapman(x, mu);
	}
	// x - x sqrt(1 - mu^2), without cancellation: how far below the camera the ray's lowest point is
	float drop = x * mu * mu / (1.0 + sqrt(max(0.0, 1.0 - mu * mu)));
	float h_min = h - drop;
	if (h_min < 0.0) {
		return 1.0e4;
	}
	return 2.0 * exp(-h_min) * chapman(x - drop, 0.0) - exp(-h) * chapman(x, -mu);
}

float hash(vec3 p) {
	p = fract(p * vec3(0.1031, 0.1030, 0.0973));
	p += dot(p, p.yzx + 33.33);
	return fract((p.x + p.y) * p.z);
}

// One layer of stars along a direction d (the stars' axes): its cube face, the cell, and the star in it, if any
vec3 star_layer(vec3 d, float cells, float chance, float brightest, float layer) {
	vec3 a = abs(d);
	float face;
	vec2 uv;
	if (a.x >= a.y && a.x >= a.z) {
		face = d.x > 0.0 ? 0.0 : 1.0;
		uv = d.yz / a.x;
	} else if (a.y >= a.z) {
		face = d.y > 0.0 ? 2.0 : 3.0;
		uv = d.xz / a.y;
	} else {
		face = d.z > 0.0 ? 4.0 : 5.0;
		uv = d.xy / a.z;
	}
	vec2 g = (uv * 0.5 + 0.5) * cells;
	vec2 cell = floor(g);
	vec3 seed = vec3(cell, face * 7.0 + layer * 61.0);
	if (hash(seed) > chance) {
		return vec3(0.0);
	}
	vec2 at = cell + 0.2 + 0.6 * vec2(hash(seed + 11.0), hash(seed + 23.0));
	// The star's direction, and the angle to it in pixels: round on the sky, wherever on the cube's face it is
	vec2 st = at / cells * 2.0 - 1.0;
	vec3 star = face < 2.0 ? vec3(face < 1.0 ? 1.0 : -1.0, st) :
			face < 4.0 ? vec3(st.x, face < 3.0 ? 1.0 : -1.0, st.y) : vec3(st, face < 5.0 ? 1.0 : -1.0);
	float distance_ = length(cross(d, normalize(star))) / pixel_angle;
	float spot = exp(-0.5 * distance_ * distance_ / (STAR_SIZE * STAR_SIZE));
	float tint = hash(seed + 37.0);
	vec3 color = mix(vec3(1.0, 0.82, 0.66), vec3(0.72, 0.84, 1.0), tint);
	return color * brightest * pow(hash(seed + 51.0), 3.0) * spot;
}

void vertex() {
	// The whole view, whatever the camera, a hair nearer than the far plane (the depth is reversed: 0 is the far
	// plane, and what's drawn at the clip end is some 1e-5): behind everything drawn
	POSITION = vec4(VERTEX.xy, 1.0e-7, 1.0);
}

void fragment() {
	// The way this pixel looks from its eye, and the eye from the point between the eyes (the view's origin: one
	// eye's offset is zero on the screen), in the world's axes
	vec4 near = INV_PROJECTION_MATRIX * vec4(SCREEN_UV * 2.0 - 1.0, 1.0, 1.0);
	vec3 dir = normalize((INV_VIEW_MATRIX * vec4(near.xyz / near.w - EYE_OFFSET, 0.0)).xyz);
	// The eye from the head (the air's numbers are the head's: er_air_at), by where the eye is in the world. Not by
	// its offset from the view's origin: with two eyes that origin is the one camera's whose view holds both of
	// theirs, some centimeters behind the head, and the sky's planet was that far off the tiles' globe. Nothing to
	// see while the Earth is meters away; a drone grown until the Earth is a ball at arm's length saw a blue orb
	// beside it wherever the Earth stood off the view's middle (the user, 4 and 6 December 2026)
	vec3 eye = (1.0 - one_eye) * mix((INV_VIEW_MATRIX * vec4(EYE_OFFSET, 1.0)).xyz - er_air_at,
			(INV_VIEW_MATRIX * vec4(EYE_OFFSET, 0.0)).xyz, from_view);
	// The eye's own distance from the center, height and way up: |c up + e| = c sqrt(1 + rise), its height the
	// air's plus c rise / (sqrt(1 + rise) + 1), without cancellation however far the center is (air.gdshaderinc)
	float c = max(er_air.y, 1.0e-30);
	vec3 off = eye / c;
	float rise = 2.0 * dot(er_air_up, off) + dot(off, off);
	float grow = sqrt(max(0.0, 1.0 + rise));
	float height = er_air.x + c * rise / (grow + 1.0);
	vec3 up = (er_air_up + off) / max(grow, 1.0e-30);
	float mu = dot(dir, up);
	// The eye's height and its distance from the center, in the clear air's scale heights
	float H = max(er_air_clear.w, 1.0e-30);
	float m = air_mass(clamp(height / H, -1.0e30, 1.0e30), min(c * grow / H, 1.0e30), mu);
	float light = clamp((1.0 - exp(-SKY_K * m)) / (1.0 - exp(-SKY_K)), 0.0, 1.0);
	vec3 color = er_air_color * light;
	if (light < 0.999) {
		// The Earth's axes (z up) from Godot's (y up)
		vec3 d = vec3(dir.x, -dir.z, dir.y);
		vec3 stars = star_layer(d, 96.0, 0.012, 1.0, 0.0) + star_layer(d, 192.0, 0.006, 0.55, 1.0)
				+ star_layer(d, 320.0, 0.004, 0.3, 2.0);
		color += stars * (1.0 - light);
	}
	ALBEDO = color;
	// (drawn with what's see-through, after everything solid: only the pixels nothing else covers are worked out)
	ALPHA = 1.0;
}
