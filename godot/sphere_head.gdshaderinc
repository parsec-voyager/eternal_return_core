// What every layout's sphere floor starts with (the add-on's sphere.py: make_shader()'s uniform buffers and defines, and
// SHADER_HEAD's functions): the uniforms, the defines both layouts share, the star motifs' constants (star_defines(),
// both layouts' stars) and the complex arithmetic, the chart's series and its references. A layout's include
// (sphere.gdshaderinc, the cube's; sphere_ico.gdshaderinc, the icosahedron's) defines its series first (TERMS, SERIES),
// then includes this, its chart, sphere_helpers.gdshaderinc, its motif and sphere_main.gdshaderinc, in the add-on's
// order (its fragment_source()).
//
// The uniform buffers are plain uniform arrays of rows, the rows in the add-on's order under the add-on's names (the
// names are defines for the rows, as in make_shader()):
//
//   er_sphere_rows[26], values_buffer()'s SPHERE_ROWS, each value through clamp32():
//      0 uCamera        the camera's place in map coordinates from the anchor's point on the sphere (the view's middle,
//                       between the eyes), kappa = 1 / R in map units (World.kappa, 0 once below any float)
//      1 uNormal        n(A) in the map's axes (Plan.normal = World.normal()), rho (map units per unit)
//      2 uWalls         the folded anchor's distances from the domain's three walls, N times (Plan.walls =
//                       Reference.wall_distances()), 0
//      3 uCornerOffset  the domain's corner's offset from the folded anchor (Charts.m_corner), 0
//      4..8  uRefA0..4  reference_rows(plan.charts.anchor, plan.newton[0]), the folded anchor's Reference (the layout's
//                       include says what its rows hold)
//      9..13 uRefC0..4  reference_rows(plan.charts.corner, plan.newton[1]), the same of the domain's corner's Reference
//     14 uBase          the color under every level drawn (Plan.base, linear), how many levels are drawn
//     15..19 uFog, uAir, uUp, uHaze, uClearAir   the add-on's fog rows (fog_rows()): not read here
//     20 uSun           the sun's direction in map coordinates (unit), 0
//     21 uPixelSize     not read here (the view's own, er_view())
//     22 uTiles         the main pass's size in pixels (an eye's in a headset), the tile pass's in tiles for each view
//                       (0, 0 without a tile pass: every level is walked for every pixel)
//     23 uMotif         Plan.base_cuts (the Sierpinski motifs' count: 0 for the stars), 1 (OPAQUE_ONE), 1 for the
//                       sphere's depth behind everything else 0, 0
//     24..25 uPlanet, uPlanetGrid   the planet's rows: not read here
//
//   er_level_rows[LEVEL_ROWS * MAX_LEVELS], level_buffer(): LEVEL_ROWS (6) rows a level drawn, coarse to fine, the
//   motif's level_rows() (the layout's include says what they hold), the first row's x and y kappa from the anchor and
//   from the domain's corner (chart_sign 2^(e_delta + level) of each Reference: the chart's offset to the level's cells)
//
//   uFold            mat3, the anchor's fold G (World.G: the cube's a signed permutation, the icosahedron's a rotation or
//                    reflection in floats; values_buffer()'s fourth matrix)
//   uMapFromWorld    mat3, world directions to map directions (to_map()'s M inverse)
//
//   er_tile_rows[TILE_ROWS * TILE_VIEWS], the host's own (the add-on's tile pass had the main pass's uRayMatrix): the
//   views the tile pass works its tiles out for, one for each of the main pass's (the screen's one, the headset's two
//   eyes, by VIEW_INDEX), as the host's camera stood right before the frame was drawn, TILE_ROWS (6) rows each:
//      0..2  the view's rays in map coordinates by columns: a pixel at the view's clip coordinates (x, y), x right and
//            y up, looks along them times (x, y, 1); w: the view's eye from uCamera's place (map units), x, y, z
//      3..5  the rays' inverse by columns: a point from the view's eye times it is (x, y, 1) times its distance
//
//   er_low_fine      the host's own: the view's pixel over the pixel drawn, 1 but in the lower resolution pass
//                    (sphere_pass.gdshaderinc), whose pixels are bigger: its levels stop where the view's would and its
//                    thin lines fade as the view's would (sphere_helpers.gdshaderinc's tooFine() and band()), so its
//                    picture scaled up has the view's levels and the same light, only softer
//
// Float32 throughout, as on the add-on's GPU: the Mobile renderer's fragment shaders are highp, which this needs.

const int SPHERE_ROWS = 26;
const int LEVEL_ROWS = 6;
const int MAX_LEVELS = 48;
const int TILE_ROWS = 6;
const int TILE_VIEWS = 2;

uniform vec4 er_sphere_rows[SPHERE_ROWS];
uniform vec4 er_level_rows[LEVEL_ROWS * MAX_LEVELS];
uniform mat3 uFold;
uniform mat3 uMapFromWorld;
uniform vec4 er_tile_rows[TILE_ROWS * TILE_VIEWS];
uniform float er_low_fine = 1.0;

#define uCamera er_sphere_rows[0]
#define uNormal er_sphere_rows[1]
#define uWalls er_sphere_rows[2]
#define uCornerOffset er_sphere_rows[3]
#define uRefA0 er_sphere_rows[4]
#define uRefA1 er_sphere_rows[5]
#define uRefA2 er_sphere_rows[6]
#define uRefA3 er_sphere_rows[7]
#define uRefA4 er_sphere_rows[8]
#define uRefC0 er_sphere_rows[9]
#define uRefC1 er_sphere_rows[10]
#define uRefC2 er_sphere_rows[11]
#define uRefC3 er_sphere_rows[12]
#define uRefC4 er_sphere_rows[13]
#define uBase er_sphere_rows[14]
#define uSun er_sphere_rows[20]
#define uTiles er_sphere_rows[22]
#define uMotif er_sphere_rows[23]
// A uniform 1 (see cellOffset())
#define OPAQUE_ONE uMotif.y

// make_shader()'s own defines; PI is Godot's own
const float HALF_PI = 1.5707963267948966;
const float SQRT_HALF = 0.7071067811865476;
// How far off a rough place in a cell may be, per cell of the pixel's offset from the anchor (and one)
const float ROUGH = 0.000244140625;
// The tile pass's tiles (TILE x TILE pixels of the main pass), and how much more a pixel's footprint may be than at its
// tile's middle
const float TILE = 8.0;
const float SPREAD = 1.25;

// Both layouts' star motifs' constants (star_defines()): their lines in cell units, dyadic fractions with few bits, and
// their colors (linear)
const float STAR = 0.359375;
const float S_HALF = 0.25390625;
const float LINE = 0.009765625;
const float GAP = 0.0390625;
const float RING = 0.025390625;
const float RING_DIAGONAL = 0.01806640625;
const float SUN_OUTER = 0.485;
const float SUN_INNER = 0.39;
const float FINEST_PIXELS = 0.3;
const float HALF_RING = 0.0126953125;
const float STAR_HALF_WIDTH = 0.012774878371046025;
const float SUN_POINTS = 16.0;
const vec3 SQUARE0 = vec3(0.010022825574869033, 0.07225258503890293, 1.0);
const vec3 SQUARE1 = vec3(1.0, 0.010022825574869033, 0.5194113142348884);
const vec3 SQUARE2 = vec3(1.0, 0.6072227991795407, 0.010022825574869033);
const vec3 SQUARE3 = vec3(0.010022825574869033, 1.0, 0.10167652127950971);
const vec3 TIP0 = vec3(0.006571403616195701, 0.26066998075057857, 0.5225215539683921);
const vec3 TIP1 = vec3(0.3363362079315489, 0.006571403616195701, 0.5225215539683921);
const vec3 TIP2 = vec3(0.5225215539683921, 0.06258842976749206, 0.006571403616195701);
const vec3 TIP3 = vec3(0.03630648411819382, 0.5225215539683921, 0.006571403616195701);
const vec3 GOLD = vec3(1.0, 0.6453085169194317, 0.03310476657088504);
const vec3 SUN = vec3(1.0, 0.7530329415869131, 0.29569980462568257);

// ----- SHADER_HEAD -----

vec2 cmul(vec2 a, vec2 b) { return vec2(a.x * b.x - a.y * b.y, a.x * b.y + a.y * b.x); }
// a / b with both scaled by b's larger part first: deep down next to a domain's corner both are tiny, and their parts'
// products fell below float32's normal range, which the GPU flushes to 0
vec2 cdiv(vec2 a, vec2 b) {
	float s = max(abs(b.x), abs(b.y));
	a /= s;
	b /= s;
	return vec2(a.x * b.x + a.y * b.y, a.y * b.x - a.x * b.y) / dot(b, b);
}
vec2 csq(vec2 a) { return cmul(a, a); }

// The layout's series' coefficients (the add-on's SERIES_TABLE: SERIES[0] is never asked)
float seriesA(int k) {
	return SERIES[k];
}

// dW/dZ for absolute Z
vec2 seriesSlope(vec2 Z) {
	vec2 dw = vec2(0.0);
	for (int k = TERMS - 1; k >= 1; k--) {
		dw = cmul(dw, Z) + vec2(float(k) * seriesA(k), 0.0);
	}
	return dw;
}

// (W(Z1) - W(Z0)) / (Z1 - Z0) for absolute Z0, Z1, with no cancellation
vec2 seriesDivided(vec2 Z0, vec2 Z1) {
	vec2 total = vec2(seriesA(1), 0.0);
	vec2 divided = vec2(1.0, 0.0);
	vec2 power0 = vec2(1.0, 0.0);
	for (int k = 2; k < TERMS; k++) {
		power0 = cmul(power0, Z0);
		divided = cmul(divided, Z1) + power0;
		total += seriesA(k) * divided;
	}
	return total;
}

// One of the chart's references (the engine's sphere_chart Reference or IcoReference), from the uniform rows
struct Ref {
	vec2 z0;
	vec2 Z0;
	vec2 v0;
	vec2 w0;
	vec3 n0;
	float s0;
	float t;
	float r;
	float rho1;
	float sigma;
	float scale;
	int newton;
};

Ref anchorRef() {
	Ref f;
	f.z0 = uRefA0.xy; f.Z0 = uRefA0.zw; f.v0 = uRefA1.xy; f.w0 = uRefA1.zw; f.n0 = uRefA2.xyz; f.s0 = uRefA2.w;
	f.t = uRefA3.x; f.r = uRefA3.y; f.rho1 = uRefA3.z; f.sigma = uRefA3.w; f.scale = uRefA4.x;
	f.newton = int(uRefA4.y + 0.5);
	return f;
}

Ref cornerRef() {
	Ref f;
	f.z0 = uRefC0.xy; f.Z0 = uRefC0.zw; f.v0 = uRefC1.xy; f.w0 = uRefC1.zw; f.n0 = uRefC2.xyz; f.s0 = uRefC2.w;
	f.t = uRefC3.x; f.r = uRefC3.y; f.rho1 = uRefC3.z; f.sigma = uRefC3.w; f.scale = uRefC4.x;
	f.newton = int(uRefC4.y + 0.5);
	return f;
}
