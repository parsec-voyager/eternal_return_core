// The Earth's air (ErEarth: the add-on's tiles3d.FOG_SOURCE): a point's color seen through the air between it and the
// camera, two layers each thinning with height as e^(-h / H): haze (er_air_haze) and the clear air itself
// (er_air_clear), each its extinction at the ground per drawn unit (rgb) and its H. er_air: the camera's height, its
// distance c from the planet's center, the far end's height error per unit of distance, and whether there's air at all;
// er_air_up the way up from the camera (world axes). Set every frame by ErEarth (earth.rs set_air()), in drawn units.
// Along a straight line, a layer's thickness is its average density between the ends' heights, (e^-a - e^-b) / (b - a)
// at a and b scale heights up, exact while the height changes evenly along it (from space down to the ground, nearly).
// The end's height from the camera's, without cancellation however far the center is: |c up + v| - c =
// (2 c v.up + |v|^2) / (|c up + v| + c), all over c, so c^2 never overflows.
// The far end's height is only as true as the tiles drawn there: Google's coarse tiles, drawn far away, are rough shapes
// whose vertices are up to 200 km under sea level and 40 km over it. So a tile's height is its vertices'
// (er_air_height() in the vertex shader, interpolated, not the flat triangle's), trusted as far as its detail goes:
// tiles are picked for their error on screen, so their geometric error grows with distance, about er_air.z times it. In
// each layer the height counts by 1 / (1 + (error / H)^2): fully nearby, among mountains, and not at all from space,
// where the ground is taken as sea level, smoothly. Heights below sea level count as sea level.

global uniform vec4 er_air;
global uniform vec3 er_air_up;
// Where in the world the camera those are for is (the headset's head, the point between its eyes: earth_sky.gdshader
// takes each eye's own place from it)
global uniform vec3 er_air_at;
global uniform vec4 er_air_haze;
global uniform vec4 er_air_clear;
global uniform vec3 er_air_color;

// The height of the view-space point at over the planet (view: the world's turn into the view's)
float er_air_height(vec3 at, mat4 view) {
	if (er_air.w < 0.5) {
		return 0.0;
	}
	float er_c = er_air.y;
	float er_q = min(length(at) / er_c, 1.0e15);
	float er_rise = 2.0 * dot(at, (view * vec4(er_air_up, 0.0)).xyz) / er_c + er_q * er_q;
	return er_air.x + er_c * er_rise / (sqrt(max(0.0, 1.0 + er_rise)) + 1.0);
}

// A layer of scale height H: its average density between the camera and a point h1 high, error the point's height error
float er_air_layer(float h1, float H, float error) {
	float er_trust = error / H;
	float er_a = max(er_air.x, 0.0) / H;
	float er_b = max(h1, 0.0) / H / (1.0 + er_trust * er_trust);
	return abs(er_b - er_a) > 1.0e-3 ? (exp(-er_a) - exp(-er_b)) / (er_b - er_a) : exp(-0.5 * (er_a + er_b));
}

// color (linear) at view-space point at, h1 high, seen through the air
vec3 er_air_over(vec3 color, vec3 at, float h1) {
	if (er_air.w < 0.5) {
		return color;
	}
	float er_d = length(at);
	float er_error = er_air.z * er_d;
	vec3 er_depth = er_d * (er_air_haze.rgb * er_air_layer(h1, er_air_haze.w, er_error)
			+ er_air_clear.rgb * er_air_layer(h1, er_air_clear.w, er_error));
	vec3 er_left = exp(-er_depth);
	return color * er_left + er_air_color * (1.0 - er_left);
}
