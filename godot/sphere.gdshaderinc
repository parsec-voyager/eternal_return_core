// A sphere map's floor, per pixel: the add-on's sphere shader (its sphere.py: SHADER_HEAD, CUBE_CHART_SOURCE,
// SHADER_HELPERS, STAR_HELPERS, CUBE_PAINT_SOURCE and SHADER_MAIN's functions) in Godot's shading language, function for
// function under the add-on's names, for the cube's chart and its star motif (CubeStars). A pixel's ray meets the
// sphere (rayHit()), its point is measured from the anchor scaled by N (surfaceOffset()), folded into the chart's domain
// and turned into an offset from the folded anchor, or from the cube's corner when nearer it (chartOf(),
// inverseDifference(): Rancic's conformal cube backward, every step a difference with no cancellation, in float32),
// then every level's stars are painted over the coarser ones' from that offset in the level's cells (levelAt(),
// paintAt()). sphere.gdshader is the pass that draws it; sphere_tiles.gdshader the tile pass (tileMain()).
//
// Left out: the icosahedron's chart and motifs (sphere_ico.py), the Sierpinski motifs (sphere_sierpinski.py: paintAt()'s
// cuts is kept for them, the stars don't count any), the planet's image under the motif (planet.py's planetColor()),
// the lower resolution pass scaled up (COMPOSITE) and the Earth's air (tiles3d.FOG_SOURCE's fogged(): the pass's fog is
// fog.gdshaderinc's).
//
// What differs from the add-on's, and why:
// - A pixel's ray is the view's own (ErView, er_view()), not uRayMatrix's: the headset draws two eyes in one pass, each
//   with its own projection, so the rays' matrix is worked out in the shader from Godot's per-eye matrices and
//   uMapFromWorld (the add-on's to_map()'s inverse, which it multiplied into uRayMatrix). rayHit() and surfaceOffset()
//   take the view; uPixelSize is the view's too.
// - The add-on's main() is the pass's fragment() (sphere.gdshader): its painting, from the chart to the sunlight, is
//   floorColor() here. tileMain() returns its bits instead of writing them, tileHas() reads them, and starParity() is
//   a star's color index, which the add-on writes out three times.
// - The uniform buffers are plain uniform arrays of rows, the rows in the add-on's order under the add-on's names
//   (the names are defines for the rows, as in make_shader()):
//
//   er_sphere_rows[26], values_buffer()'s SPHERE_ROWS, each value through clamp32():
//      0 uCamera        the camera's place in map coordinates from the anchor's point on the sphere (the view's middle,
//                       between the eyes), kappa = 1 / R in map units (World.kappa, 0 once below any float)
//      1 uNormal        n(A) in cube axes (Plan.normal = World.normal()), rho (map units per unit)
//      2 uWalls         the folded anchor's distances from the domain's three walls, N times (Plan.walls =
//                       Reference.wall_distances()), 0
//      3 uCornerOffset  the domain's corner's offset from the folded anchor (Charts.m_corner), 0
//      4..8  uRefA0..4  reference_rows(plan.charts.anchor, plan.newton[0]), the folded anchor's Reference:
//                       (z0.re, z0.im, Z0.re, Z0.im), (v0.re, v0.im, w0.re, w0.im), (n0.x, n0.y, n0.z, s0),
//                       (t, r, rho1, sigma), (scale, the Newton steps, 0, 0)
//      9..13 uRefC0..4  reference_rows(plan.charts.corner, plan.newton[1]), the same of the domain's corner's Reference
//     14 uBase          the color under every level drawn (Plan.base, linear), how many levels are drawn
//     15..19 uFog, uAir, uUp, uHaze, uClearAir   the add-on's fog rows (fog_rows()): not read here
//     20 uSun           the sun's direction in map coordinates (unit), 0
//     21 uPixelSize     not read here (the view's own, er_view())
//     22 uTiles         the main pass's size in pixels, the tile pass's in tiles (0, 0 without a tile pass: every level
//                       is walked for every pixel)
//     23 uMotif         Plan.base_cuts (the Sierpinski motifs' count: 0 for the stars), 1 (OPAQUE_ONE), 1 for the
//                       sphere's depth behind everything else 0, 0
//     24..25 uPlanet, uPlanetGrid   the planet's rows: not read here
//
//   er_level_rows[LEVEL_ROWS * MAX_LEVELS], level_buffer(): LEVEL_ROWS (6) rows a level drawn, coarse to fine, the
//   first five CubeStars.level_rows()'s:
//      0  kappa from the anchor and from the corner (chart_sign 2^(e_delta + level) of each Reference: dz~ to the
//         level's cells), 1 on level 0 (its parity is the fold's), 1 if the level is drawn in plain float32 (fine)
//      1  the folded anchor's place in its cell (level_data_exact()'s words, three float32s a value whose sum is it):
//         fx's three, fy's first
//      2  fy's other two, fx + fy's first two
//      3  fx + fy's third, fx - fy's three
//      4  the anchor's cell's parities along a and b, the cube corner's cell from the anchor's in cells (a, b)
//      5  nothing (the icosahedron's sixth)
//
//   uFold            mat3, the anchor's fold G (World.G, a signed permutation: values_buffer()'s fourth matrix)
//   uMapFromWorld    mat3, world directions to map directions (to_map()'s M inverse)
//
// Float32 throughout, as on the add-on's GPU: the Mobile renderer's fragment shaders are highp, which this needs.

const int SPHERE_ROWS = 26;
const int LEVEL_ROWS = 6;
const int MAX_LEVELS = 48;

uniform vec4 er_sphere_rows[SPHERE_ROWS];
uniform vec4 er_level_rows[LEVEL_ROWS * MAX_LEVELS];
uniform mat3 uFold;
uniform mat3 uMapFromWorld;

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

// The chart's and the fold's constants (cube_chart_defines()); PI is Godot's own
const int TERMS = 14;
const float SERIES[14] = float[14](0.0, 1.47713062600964, -0.38183510510174, -0.05573058001191, -0.00895883606818,
		-0.00791315785221, -0.00486625437708, -0.00329251751279, -0.00235481488325, -0.00175870527475,
		-0.00135681133278, -0.00107459847699, -0.00086944475948, -0.00071607115121);
const vec2 MOBIUS_DET = vec2(-1.2679491924311226, 1.2679491924311226);
const vec2 CC = vec2(-0.3660254037844386, 0.3660254037844386);
const vec2 I13 = vec2(0.8660254037844387, 0.49999999999999994);
const vec3 WALL0 = vec3(0.0, 0.0, 1.0);
const vec3 WALL1 = vec3(0.0, 0.7071067811865476, -0.7071067811865476);
const vec3 WALL2 = vec3(0.7071067811865476, -0.7071067811865476, 0.0);
const int FOLD_STEPS = 12;
const float HALF_PI = 1.5707963267948966;
const float SQRT_HALF = 0.7071067811865476;
// How far off a rough place in a cell may be, per cell of the pixel's offset from the anchor (and one)
const float ROUGH = 0.000244140625;
// The tile pass's tiles (TILE x TILE pixels of the main pass), and how much more a pixel's footprint may be than at its
// tile's middle
const float TILE = 8.0;
const float SPREAD = 1.25;

// The star motif's constants (star_defines()): its lines in cell units, dyadic fractions with few bits, and its colors
// (linear)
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

// One of the chart's references (the engine's sphere_chart Reference), from the uniform rows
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

// ----- CUBE_CHART_SOURCE: the cube's chart backward -----

// z with z^4 = Z in the domain's sector, continued past its uWalls
vec2 fourthRoot(vec2 Z) {
	float a = atan(Z.y, Z.x);
	if (a <= HALF_PI) {
		a += 2.0 * PI;
	}
	// |Z| from Z scaled by its larger part: length() squares Z's parts, below float32's within 3e-5 of a view's size
	// from the cube's corner
	float big = max(abs(Z.x), abs(Z.y));
	float r = big > 0.0 ? sqrt(sqrt(big)) * sqrt(sqrt(length(Z / big))) : 0.0;
	return r * vec2(cos(0.25 * a), sin(0.25 * a));
}

// The chart backward (Reference.inverse_difference()): dz~ for a folded offset m from the reference, and d(dz~)/dm along
// two pixel steps dm1, dm2
vec2 inverseDifference(Ref f, vec3 m, vec3 dm1, vec3 dm2, out vec2 g1, out vec2 g2) {
	vec3 dn = m / f.scale;
	float X0 = f.n0.y, Y0 = f.n0.z, Z0n = f.n0.x;
	vec2 dw = (vec2(dn.y, dn.z) * (1.0 + Z0n) - vec2(X0, Y0) * dn.x) / ((1.0 + Z0n + f.sigma * dn.x) * (1.0 + Z0n));
	vec2 w1 = f.w0 + f.sigma * dw;
	vec2 du = cdiv(cmul(MOBIUS_DET, dw), cmul(vec2(1.0, 0.0) - cmul(CC, w1), vec2(1.0, 0.0) - cmul(CC, f.w0)));
	vec2 dv = cdiv(du, I13);
	vec2 v1 = f.v0 + f.rho1 * dv;
	vec2 dW = cmul(vec2(0.0, -1.0), cmul(dv, csq(v1) + cmul(v1, f.v0) + csq(f.v0)));
	vec2 Z0abs = f.t * f.Z0;
	vec2 dZ = cdiv(dW, seriesSlope(Z0abs));
	for (int i = 0; i < f.newton; i++) {
		vec2 Zi = f.Z0 + f.rho1 * dZ;
		dZ -= cdiv(cmul(dZ, seriesDivided(Z0abs, f.t * Zi)) - dW, seriesSlope(f.t * Zi));
	}
	vec2 Z1 = f.Z0 + f.rho1 * dZ;
	vec2 z1 = fourthRoot(Z1);
	vec2 q = cmul(z1 + f.z0, csq(z1) + csq(f.z0));
	vec2 dz = dot(q, q) > 0.0 ? cdiv(dZ, q) : (z1 - f.z0) / max(f.rho1, 1.0e-30);
	// The pixel's steps: the chain's complex derivative, then the stereographic projection's
	vec3 n1 = f.n0 + f.sigma * dn;
	vec2 zz = dot(z1, z1) > 0.0 ? z1 : vec2(1.0e-30, 0.0);
	vec2 chain = cdiv(cmul(vec2(0.0, -3.0), csq(v1)), cmul(cmul(4.0 * cmul(csq(zz), zz), seriesSlope(f.t * Z1)), I13));
	vec2 oneMinus = vec2(1.0, 0.0) - cmul(CC, w1);
	chain = cdiv(cmul(chain, MOBIUS_DET), csq(oneMinus));
	float iz = 1.0 / ((1.0 + n1.x) * (1.0 + n1.x));
	// dw = ((dX + i dY)(1 + Z) - (X + i Y) dZ) / (1 + Z)^2, with n = (Z, X, Y)
	vec2 a1 = (vec2(dm1.y, dm1.z) * (1.0 + n1.x) - vec2(n1.y, n1.z) * dm1.x) * iz / f.scale;
	vec2 a2 = (vec2(dm2.y, dm2.z) * (1.0 + n1.x) - vec2(n1.y, n1.z) * dm2.x) * iz / f.scale;
	g1 = cmul(chain, a1);
	g2 = cmul(chain, a2);
	return dz;
}

// ----- SHADER_HELPERS -----

float clip01(float x) { return clamp(x, 0.0, 1.0); }

float band(float loEdge, float hiEdge, float F, float halfWidth) {
	F = max(F, 1.0e-30);
	return clip01((min(0.5 * F, loEdge) + min(0.5 * F, hiEdge)) / F) * clip01(2.0 * halfWidth / F);
}

// band() and spanCover() for F already kept from 0, and its reciprocal
float bandScaled(float loEdge, float hiEdge, float F, float invF, float halfWidth) {
	return clip01((min(0.5 * F, loEdge) + min(0.5 * F, hiEdge)) * invF) * clip01(2.0 * halfWidth * invF);
}

float spanScaled(float low, float high, float F, float invF) {
	return clip01((min(0.5 * F, low) + min(0.5 * F, high)) * invF);
}

float spanCover(float low, float high, float F) {
	F = max(F, 1.0e-30);
	return clip01((min(0.5 * F, low) + min(0.5 * F, high)) / F);
}

// cellOffset() and lineAt() take hi - (k + f), exact, through OPAQUE_ONE (a uniform 1) before adding the pixel's
// offset d: a compiler with fast math (Metal's) is free to make (hi - (k + f)) + d into (hi + d) - (k + f), which rounds
// d to hi's precision (2^-24 of a cell). On a coarse level whose line crosses a view a few millionths of a cell wide,
// that smears the line over a hundred pixels.

// The pixel's cell from the reference's (an integer), exactly near the cells' edges
float cellOffset(vec3 w, float d) {
	float k = floor(w.x + d + w.y + w.z);
	float x0 = ((((w.x - k) * OPAQUE_ONE) + d) + w.y) + w.z;
	if (x0 < 0.0) { k -= 1.0; }
	else if (x0 >= 1.0) { k += 1.0; }
	return k;
}

// The pixel's own cell's coordinate minus a line's f: hi - (k + f) is exact for f with few bits, then the rest
float lineAt(vec3 w, float k, float f, float d) {
	return ((((w.x - (k + f)) * OPAQUE_ONE) + d) + w.y) + w.z;
}

// ----- STAR_HELPERS -----

vec3 squareColor(int p) {
	return p == 0 ? SQUARE0 : p == 1 ? SQUARE1 : p == 2 ? SQUARE2 : SQUARE3;
}

vec3 tipColor(int p) {
	return p == 0 ? TIP0 : p == 1 ? TIP1 : p == 2 ? TIP2 : TIP3;
}

// Whether a level is too fine to draw for a pixel of footprint F (its cells): its star's outline under FINEST_PIXELS
bool tooFine(float F) {
	return RING < FINEST_PIXELS * F;
}

// ----- CUBE_PAINT_SOURCE: the cube's star motif, levels and fold colors -----

float starDistance(float u, float w) {
	float sector = 2.0 * PI / SUN_POINTS;
	float rho = length(vec2(u, w));
	float phi = mod(atan(w, u), sector);
	phi = abs(phi - 0.5 * sector);
	vec2 p = rho * vec2(cos(phi), sin(phi));
	vec2 a = vec2(SUN_INNER, 0.0);
	vec2 b = SUN_OUTER * vec2(cos(0.5 * sector), sin(0.5 * sector));
	vec2 e = b - a;
	float t = clamp(dot(p - a, e) / dot(e, e), 0.0, 1.0);
	return length(p - a - t * e);
}

// Whether a pixel at (fx, fy) in its cell, F its footprint across the cell's axes (the larger), is so far from every
// line of the motif (but the sun's) that it covers none of it: a gold line's band is HALF_LINE either side of it, the
// star's outline is a square's and a diamond's, HALF_RING either side (RING_DIAGONAL / sqrt 2 across the diamond's
// sides, the same to 1%), and a pixel covers a band's share of its footprint, F / 2 across the cell's axes and up to
// F / sqrt 2 across the diagonals. off: how far off fx and fy may be.
bool clearOfLines(float fx, float fy, float F, float off) {
	float u = abs(fx - 0.5), w = abs(fy - 0.5);
	float edge = min(min(fx, 1.0 - fx), min(fy, 1.0 - fy));
	float star = min(max(u, w) - S_HALF, (u + w - STAR) * SQRT_HALF);
	return edge >= LINE + 0.5 * F + off && abs(star) >= STAR_HALF_WIDTH + F + 2.0 * off;
}

// Whether a pixel at (fx, fy) in its cell, off as in clearOfLines(), is so deep inside one of the motif's bands that it
// covers the pixel whole (paintLevel() and paintFine() would mix its color in at cover 1): 1 a gold line's, 2 the
// star's outline where it's the square's, 3 where it's the diamond's, 0 if that can't be said
int deepInside(float fx, float fy, float F, float off) {
	float m1 = 0.5 * F + off;                 // across the cell's axes
	float m2 = SQRT_HALF * F + 2.0 * off;     // across the diagonals (the diamond's sides)
	// Gold lines: inside one (along its span) and clear of the other
	float ey = min(fy, 1.0 - fy), ex = min(fx, 1.0 - fx);
	bool inH = ey <= LINE - m1 && fx >= GAP + m1 && fx <= 1.0 - GAP - m1;
	bool outH = ey >= LINE + m1 || fx <= GAP - m1 || fx >= 1.0 - GAP + m1;
	bool inV = ex <= LINE - m1 && fy >= GAP + m1 && fy <= 1.0 - GAP - m1;
	bool outV = ex >= LINE + m1 || fy <= GAP - m1 || fy >= 1.0 - GAP + m1;
	if (2.0 * LINE >= F && (inH || inV) && (inH || outH) && (inV || outV)) {
		return 1;
	}
	if (!(outH && outV)) {
		return 0;
	}
	// The star's outline: inside its outer boundary (the square's or the diamond's) by a pixel's half and outside its
	// inner (both) by one, so its cover is 1; colored by whichever is nearer, which has to be clear
	float u = abs(fx - 0.5), w = abs(fy - 0.5);
	float sqC = max(u, w) - S_HALF;
	float diC = (u + w - STAR) * SQRT_HALF;
	bool inOuter = sqC - HALF_RING <= -m1 || diC - RING_DIAGONAL * SQRT_HALF <= -m2;
	bool outInner = sqC + HALF_RING >= m1 && diC + RING_DIAGONAL * SQRT_HALF >= m2;
	if (2.0 * HALF_RING >= F && inOuter && outInner && abs(sqC - diC) > 3.0 * off) {
		return sqC < diC ? 2 : 3;
	}
	return 0;
}

// Whether a pixel at (u, w) from the middle of the cube corner's cell is so far from its sun's outline that it covers
// none of it: the outline lies between SUN_INNER and SUN_OUTER from the middle, HALF_RING either side
bool clearOfSun(float u, float w, float F, float off) {
	float rho = length(vec2(u, w));
	float margin = HALF_RING + 0.5 * F + 2.0 * off;
	return rho < SUN_INNER - margin || rho > SUN_OUTER + margin;
}

// A star's color index: the cell's parities and the level's, or on level 0 the fold's (parity0)
int starParity(vec3 parity, float ka, float kb, int parity0) {
	int p = int(mod(parity.x + ka, 2.0) + mod(parity.y + kb, 2.0) + parity.z + 0.5);
	if (parity.z > 0.5) {
		p = parity0;
	}
	return p % 4;
}

// One level (sphere.paint_level in the add-on's tests): d the pixel's offset from the reference in this level's cells,
// ga, gb its gradients along the in-face axes per pixel step
vec3 paintLevel(vec3 color, vec3 wa, vec3 wb, vec3 ws, vec3 wd, vec3 parity, vec2 cornerCell, vec2 d, vec2 ga,
		vec2 gb, int parity0) {
	float Fx = abs(ga.x) + abs(ga.y);
	float Fy = abs(gb.x) + abs(gb.y);
	{
		// Most pixels of a coarse level are nowhere near its lines: a rough place in the cell tells, good to float32's
		// rounding of the pixel's offset (and the chart's, far below ROUGH), and the exact lines are only worked out
		// near them
		float xa = (wa.x + d.x) + wa.y, xb = (wb.x + d.y) + wb.y;
		float fx = xa - floor(xa), fy = xb - floor(xb);
		bool sunCell = floor(xa) == cornerCell.x && floor(xb) == cornerCell.y;
		float off = ROUGH * (1.0 + abs(d.x) + abs(d.y));
		float F = max(Fx, Fy);
		bool sunClear = !sunCell || clearOfSun(fx - 0.5, fy - 0.5, F, off);
		if (!sunClear) {
			// Near the sun: its outline's distance from the rough place, which is off by no more than the place
			float sunDistance = starDistance(fx - 0.5, fy - 0.5);
			if (sunDistance <= HALF_RING - 0.5 * F - 2.0 * off && 2.0 * HALF_RING >= F) {
				return mix(color, SUN, 1.0);
			}
			sunClear = sunDistance >= HALF_RING + 0.5 * F + 2.0 * off;
		}
		if (sunClear && clearOfLines(fx, fy, F, off)) {
			return color;
		}
		// And most of the rest are deep inside a band, which covers them whole: its color, as the exact path below
		// would mix it in, cover 1 (a coarse level's band is many pixels wide, so only its edges need the exact lines)
		int inside = sunClear ? deepInside(fx, fy, F, off) : 0;
		if (inside == 1) {
			return mix(color, GOLD, 1.0);
		}
		if (inside >= 2) {
			int p = starParity(parity, floor(xa), floor(xb), parity0);
			return mix(color, inside == 2 ? squareColor(p) : tipColor(p), 1.0);
		}
	}
	float Fs = (abs(ga.x + gb.x) + abs(ga.y + gb.y)) * SQRT_HALF;
	float Fm = (abs(ga.x - gb.x) + abs(ga.y - gb.y)) * SQRT_HALF;
	float ka = cellOffset(wa, d.x);
	float kb = cellOffset(wb, d.y);
	float ks = ka + kb, kd = ka - kb;
	float ds = d.x + d.y, dd = d.x - d.y;
	// Gold lines along the nearest of the cell's edges, from GAP to 1 - GAP along it
	float x0 = lineAt(wa, ka, 0.0, d.x), y0 = lineAt(wb, kb, 0.0, d.y);
	float loH = y0 < 0.5 ? lineAt(wb, kb, -LINE, d.y) : lineAt(wb, kb, 1.0 - LINE, d.y);
	float hiH = y0 < 0.5 ? -lineAt(wb, kb, LINE, d.y) : -lineAt(wb, kb, 1.0 + LINE, d.y);
	float loV = x0 < 0.5 ? lineAt(wa, ka, -LINE, d.x) : lineAt(wa, ka, 1.0 - LINE, d.x);
	float hiV = x0 < 0.5 ? -lineAt(wa, ka, LINE, d.x) : -lineAt(wa, ka, 1.0 + LINE, d.x);
	float coverH = band(loH, hiH, Fy, LINE) * spanCover(lineAt(wa, ka, GAP, d.x), -lineAt(wa, ka, 1.0 - GAP, d.x), Fx);
	float coverV = band(loV, hiV, Fx, LINE) * spanCover(lineAt(wb, kb, GAP, d.y), -lineAt(wb, kb, 1.0 - GAP, d.y), Fy);
	color = mix(color, GOLD, max(coverH, coverV));
	// The star's outline, between its outer and inner boundaries, each a square and a diamond
	vec4 sidesC = vec4(lineAt(wa, ka, 0.5 + S_HALF, d.x), -lineAt(wa, ka, 0.5 - S_HALF, d.x),
			lineAt(wb, kb, 0.5 + S_HALF, d.y), -lineAt(wb, kb, 0.5 - S_HALF, d.y));
	float sqC = max(max(sidesC.x, sidesC.y), max(sidesC.z, sidesC.w));
	float FSq = max(sidesC.x, sidesC.y) >= max(sidesC.z, sidesC.w) ? Fx : Fy;
	vec4 diagC = vec4(lineAt(ws, ks, 1.0 + STAR, ds), -lineAt(ws, ks, 1.0 - STAR, ds),
			lineAt(wd, kd, STAR, dd), -lineAt(wd, kd, -STAR, dd));
	float diC = max(max(diagC.x, diagC.y), max(diagC.z, diagC.w)) * SQRT_HALF;
	float FDi = max(diagC.x, diagC.y) >= max(diagC.z, diagC.w) ? Fs : Fm;
	float sqOut = max(max(lineAt(wa, ka, 0.5 + S_HALF + HALF_RING, d.x), -lineAt(wa, ka, 0.5 - S_HALF - HALF_RING, d.x)),
			max(lineAt(wb, kb, 0.5 + S_HALF + HALF_RING, d.y), -lineAt(wb, kb, 0.5 - S_HALF - HALF_RING, d.y)));
	float sqIn = max(max(lineAt(wa, ka, 0.5 + S_HALF - HALF_RING, d.x), -lineAt(wa, ka, 0.5 - S_HALF + HALF_RING, d.x)),
			max(lineAt(wb, kb, 0.5 + S_HALF - HALF_RING, d.y), -lineAt(wb, kb, 0.5 - S_HALF + HALF_RING, d.y)));
	float diOut = max(max(lineAt(ws, ks, 1.0 + STAR + RING_DIAGONAL, ds), -lineAt(ws, ks, 1.0 - STAR - RING_DIAGONAL, ds)),
			max(lineAt(wd, kd, STAR + RING_DIAGONAL, dd), -lineAt(wd, kd, -STAR - RING_DIAGONAL, dd))) * SQRT_HALF;
	float diIn = max(max(lineAt(ws, ks, 1.0 + STAR - RING_DIAGONAL, ds), -lineAt(ws, ks, 1.0 - STAR + RING_DIAGONAL, ds)),
			max(lineAt(wd, kd, STAR - RING_DIAGONAL, dd), -lineAt(wd, kd, -STAR + RING_DIAGONAL, dd))) * SQRT_HALF;
	float Fq = max(FSq, 1.0e-30), Fd = max(FDi, 1.0e-30);
	float dOut = min(sqOut / Fq, diOut / Fd);
	float dIn = min(sqIn / Fq, diIn / Fd);
	float cover = max(0.0, clip01(0.5 - dOut) - clip01(0.5 - dIn));
	int p = starParity(parity, ka, kb, parity0);
	color = mix(color, sqC < diC ? squareColor(p) : tipColor(p), cover);
	// The sun, in the cell centered on the cube's corner
	if (ka == cornerCell.x && kb == cornerCell.y) {
		float su = lineAt(wa, ka, 0.5, d.x), sw = lineAt(wb, kb, 0.5, d.y);
		if (!clearOfSun(su, sw, max(Fx, Fy), 0.0)) {
			float dist = starDistance(su, sw);
			color = mix(color, SUN, band(dist + HALF_RING, HALF_RING - dist, max(Fx, Fy), HALF_RING));
		}
	}
	return color;
}

// paintLevel() for a level whose cells are small next to the view (a fine level): the pixel's place in its cell in plain
// float32 is good to far below its footprint there, so every band comes from its center line and half-width
vec3 paintFine(vec3 color, vec3 wa, vec3 wb, vec3 parity, vec2 cornerCell, vec2 d, vec2 ga, vec2 gb, int parity0) {
	float Fx = abs(ga.x) + abs(ga.y);
	float Fy = abs(gb.x) + abs(gb.y);
	float F = max(Fx, Fy);
	float xa = (wa.x + d.x) + (wa.y + wa.z), xb = (wb.x + d.y) + (wb.y + wb.z);
	float ka = floor(xa), kb = floor(xb);
	float fx = xa - ka, fy = xb - kb;
	bool sunCell = ka == cornerCell.x && kb == cornerCell.y;
	bool sunClear = !sunCell || clearOfSun(fx - 0.5, fy - 0.5, F, 0.0);
	// Each part only near it (clearOfLines(), part by part): most of a pixel's painted levels are near one of them
	float u = fx - 0.5, w = fy - 0.5;
	float au = abs(u), aw = abs(w);
	float ey = min(fy, 1.0 - fy), ex = min(fx, 1.0 - fx);
	float sqC = max(au, aw) - S_HALF;
	float diC = (au + aw - STAR) * SQRT_HALF;
	bool nearGold = min(ex, ey) < LINE + 0.5 * F;
	bool nearStar = abs(min(sqC, diC)) < STAR_HALF_WIDTH + F;
	if (sunClear && !nearGold && !nearStar) {
		return color;
	}
	float Fxs = max(Fx, 1.0e-30), Fys = max(Fy, 1.0e-30);
	float ix = 1.0 / Fxs, iy = 1.0 / Fys;
	if (nearGold) {
		// Gold lines along the nearest of the cell's edges, from GAP to 1 - GAP along it
		float coverH = bandScaled(ey + LINE, LINE - ey, Fys, iy, LINE) * spanScaled(fx - GAP, 1.0 - GAP - fx, Fxs, ix);
		float coverV = bandScaled(ex + LINE, LINE - ex, Fxs, ix, LINE) * spanScaled(fy - GAP, 1.0 - GAP - fy, Fys, iy);
		color = mix(color, GOLD, max(coverH, coverV));
	}
	if (nearStar) {
		// The star's outline
		float Fs = (abs(ga.x + gb.x) + abs(ga.y + gb.y)) * SQRT_HALF;
		float Fm = (abs(ga.x - gb.x) + abs(ga.y - gb.y)) * SQRT_HALF;
		float iq = au >= aw ? ix : iy;
		float id = 1.0 / max(u * w >= 0.0 ? Fs : Fm, 1.0e-30);
		float dOut = min((sqC - HALF_RING) * iq, (diC - RING_DIAGONAL * SQRT_HALF) * id);
		float dIn = min((sqC + HALF_RING) * iq, (diC + RING_DIAGONAL * SQRT_HALF) * id);
		float cover = max(0.0, clip01(0.5 - dOut) - clip01(0.5 - dIn));
		int p = starParity(parity, ka, kb, parity0);
		color = mix(color, sqC < diC ? squareColor(p) : tipColor(p), cover);
	}
	if (!sunClear) {
		float dist = starDistance(u, w);
		color = mix(color, SUN, band(dist + HALF_RING, HALF_RING - dist, F, HALF_RING));
	}
	return color;
}

// Level i's rows of er_level_rows (level_buffer()), measured from the anchor or from the cube's corner
struct Level {
	vec4 t0;
	vec3 wa;
	vec3 wb;
	vec3 ws;
	vec3 wd;
	vec3 par;
	vec2 cornerCell;
	float toCorner;     // how far the anchor's cell is from the cube corner's, in cells along both axes
};

Level levelAt(int i, bool useCorner) {
	Level L;
	L.t0 = er_level_rows[LEVEL_ROWS * i];
	vec4 t4 = er_level_rows[LEVEL_ROWS * i + 4];
	L.toCorner = abs(t4.z) + abs(t4.w);
	if (useCorner) {
		L.wa = vec3(0.5, 0.0, 0.0); L.wb = L.wa; L.ws = vec3(1.0, 0.0, 0.0); L.wd = vec3(0.0);
		L.par = vec3(L.t0.z); L.cornerCell = vec2(0.0);
	} else {
		vec4 t1 = er_level_rows[LEVEL_ROWS * i + 1];
		vec4 t2 = er_level_rows[LEVEL_ROWS * i + 2];
		vec4 t3 = er_level_rows[LEVEL_ROWS * i + 3];
		L.wa = t1.xyz; L.wb = vec3(t1.w, t2.xy); L.ws = vec3(t2.zw, t3.x); L.wd = t3.yzw;
		L.par = vec3(t4.xy, L.t0.z); L.cornerCell = t4.zw;
	}
	return L;
}

// One level painted over color, the pixel d from the reference in its cells (along the in-face axes), ga and gb d's
// steps per pixel; info: foldInfo()'s; cuts: the count the Sierpinski motifs keep, not the stars
vec3 paintAt(vec3 color, Level L, vec2 d, vec2 ga, vec2 gb, vec4 info, inout float cuts) {
	if (L.t0.w > 0.5) {
		return paintFine(color, L.wa, L.wb, L.par, L.cornerCell, d, ga, gb, int(info.x));
	}
	return paintLevel(color, L.wa, L.wb, L.ws, L.wd, L.par, L.cornerCell, d, ga, gb, int(info.x));
}

// tileMain()'s test of a level: whether every pixel of the tile, whose places in the level's cells are within r of d,
// its middle's, and footprints at most F, covers none of the level. Each pixel's rough place is rounded to its own
// offset (as is the middle's), and a pixel measured from the other reference is as far from the anchor as the cube's
// corner is.
bool tileClear(Level L, vec2 d, float F, float r, bool useCorner) {
	float far = abs(d.x) + abs(d.y) + 2.0 * r + (useCorner ? L.toCorner : 0.0);
	float off = 2.0 * ROUGH * (2.0 + far) + r;
	float xa = (L.wa.x + d.x) + (L.wa.y + L.wa.z), xb = (L.wb.x + d.y) + (L.wb.y + L.wb.z);
	vec2 fromSun = vec2(xa, xb) - (L.cornerCell + 0.5);
	bool nearSun = abs(fromSun.x) < 0.5 + off && abs(fromSun.y) < 0.5 + off
			&& !clearOfSun(fromSun.x, fromSun.y, F, off);
	return !nearSun && clearOfLines(xa - floor(xa), xb - floor(xb), F, off);
}

// What the colors need of a pixel's fold F (folded = F unfolded): the level-0 colors, how many of the unfolded cube
// corner's coordinates are positive
vec4 foldInfo(mat3 F) {
	vec3 cornerOrig = transpose(F) * vec3(1.0);
	return vec4((cornerOrig.x > 0.0 ? 1.0 : 0.0) + (cornerOrig.y > 0.0 ? 1.0 : 0.0) + (cornerOrig.z > 0.0 ? 1.0 : 0.0),
			0.0, 0.0, 0.0);
}

// ----- SHADER_MAIN -----

// A view's rays in map coordinates: a pixel at clip coordinates at looks along rays * vec3(at, 1) (the add-on's
// uRayMatrix) from camera (uCamera's place, moved to the eye drawn), a pixel's step being pixel in clip coordinates
// (uPixelSize)
struct ErView {
	mat3 rays;
	vec3 camera;
	vec2 pixel;
};

// A view's rays in view space, from a fragment's INV_PROJECTION_MATRIX and EYE_OFFSET: a pixel at clip coordinates at
// looks along er_view_rays() * vec3(at, 1) from the eye. A clip point (at, 1, 1) is the view-space point h.xyz / h.w,
// h = inv_projection (at, 1, 1), and the eye is at eye_offset there (0 on a screen; the headset's projections are each
// from its own eye), so the ray's direction is h.xyz - h.w eye_offset: linear in at, whatever the projection, which
// is what the pixel's steps need.
mat3 er_view_rays(mat4 inv_projection, vec3 eye_offset) {
	vec4 h0 = inv_projection[0], h1 = inv_projection[1], h2 = inv_projection[2] + inv_projection[3];
	return mat3(h0.xyz - h0.w * eye_offset, h1.xyz - h1.w * eye_offset, h2.xyz - h2.w * eye_offset);
}

// The view drawn, from its rays in view space (er_view_rays()) and a fragment's INV_VIEW_MATRIX, EYE_OFFSET and
// VIEWPORT_SIZE
ErView er_view(mat3 view_rays, mat4 inv_view, vec3 eye_offset, vec2 viewport_size) {
	mat3 from_view = uMapFromWorld * mat3(inv_view);
	ErView er_v;
	er_v.rays = from_view * view_rays;
	er_v.camera = uCamera.xyz + from_view * eye_offset;
	er_v.pixel = 2.0 / viewport_size;
	return er_v;
}

// The sphere where the view's ray through clip coordinates at meets it (map coordinates, from the camera): the ray's
// direction and the distance along it, or false if it misses (the nearer root as in the add-on's ray_hit())
bool rayHit(ErView view, vec2 at, out vec3 dir, out float t) {
	dir = view.rays * vec3(at, 1.0);
	vec3 c = view.camera;
	float k = uCamera.w;
	vec3 nA = uNormal.xyz;
	float a = k * dot(dir, dir);
	float b = k * dot(dir, c) + dot(dir, nA);
	float q = k * dot(c, c) + 2.0 * dot(c, nA);
	float disc = b * b - a * q;
	t = 0.0;
	if (disc < 0.0 || b >= 0.0 || q <= 0.0) {
		return false;
	}
	t = q / (-b + sqrt(disc));
	return t > 0.0;
}

// N (n(p) - n(A)) for the point t along dir (the add-on's surface_offset()), its steps per pixel along the surface, and
// the sphere's normal there
void surfaceOffset(ErView view, vec3 dir, float t, out vec3 m, out vec3 dm1, out vec3 dm2, out vec3 nn) {
	vec3 c = view.camera;
	float k = uCamera.w;
	vec3 nA = uNormal.xyz;
	float rho = uNormal.w;
	vec3 p = c + t * dir;
	float pn = dot(p, nA);
	float L = sqrt(max(0.0, 1.0 + k * (2.0 * pn + k * dot(p, p))));
	float lift = (2.0 * pn + k * dot(p, p)) / (1.0 + L);
	m = (p - lift * nA) / (rho * L);
	vec3 nu = k * p + nA;
	nn = nu / length(nu);
	vec3 dr1 = view.rays[0] * view.pixel.x;
	vec3 dr2 = view.rays[1] * view.pixel.y;
	vec3 dp1 = t * (dr1 - dir * (dot(nu, dr1) / dot(nu, dir)));
	vec3 dp2 = t * (dr2 - dir * (dot(nu, dr2) / dot(nu, dir)));
	dm1 = (dp1 - nn * dot(nn, dp1)) / (rho * L);
	dm2 = (dp2 - nn * dot(nn, dp2)) / (rho * L);
}

// m folded into the chart's domain (the engine's sphere_chart fold_offsets()), the anchor first, then across the
// domain's walls, and measured from the anchor, or from the domain's corner when nearer it (Charts): dz~ and its steps
// per pixel g1, g2, which reference, what the colors need of the fold (foldInfo()) and the folded m
vec2 chartOf(vec3 m, vec3 dm1, vec3 dm2, out vec2 g1, out vec2 g2, out bool useCorner, out vec4 info, out vec3 mf) {
	mat3 F = uFold;
	m = F * m; dm1 = F * dm1; dm2 = F * dm2;
	for (int i = 0; i < FOLD_STEPS; i++) {
		// The wall it's furthest past, until its reflection doesn't move it
		vec3 dWall = uWalls.xyz + vec3(dot(m, WALL0), dot(m, WALL1), dot(m, WALL2));
		vec3 nu2 = WALL0;
		float dk = dWall.x;
		if (dWall.y < dk) { nu2 = WALL1; dk = dWall.y; }
		if (dWall.z < dk) { nu2 = WALL2; dk = dWall.z; }
		vec3 folded = m - 2.0 * dk * nu2;
		if (!(dk < 0.0) || (folded.x == m.x && folded.y == m.y && folded.z == m.z)) { break; }
		m = folded;
		dm1 -= 2.0 * dot(dm1, nu2) * nu2;
		dm2 -= 2.0 * dot(dm2, nu2) * nu2;
		F = (mat3(1.0) - 2.0 * mat3(nu2.x * nu2, nu2.y * nu2, nu2.z * nu2)) * F;
	}
	info = foldInfo(F);
	mf = m;
	vec3 fromCorner = m - uCornerOffset.xyz;
	useCorner = dot(fromCorner, fromCorner) < 0.25 * dot(m, m);
	if (useCorner) {
		return inverseDifference(cornerRef(), fromCorner, dm1, dm2, g1, g2);
	}
	return inverseDifference(anchorRef(), m, dm1, dm2, g1, g2);
}

// The tile pass: for each tile of TILE x TILE pixels of the main pass, which levels may have anything of the motif in
// it (the motif's tileClear()), so the main pass walks only those. A level walked past its early-out costs a pixel as
// much as painting one, and most pixels walk twenty or more levels to paint three, so this is most of the main pass's
// time saved. Conservative: worked out at the tile's middle, every pixel's place in a level's cells is within r of it
// (folds never move points apart, but a fold across a wall can turn a's spread into b's, so r is both), its footprint
// within SPREAD of the middle's; where that can't be said (the limb, rays that turn too fast across the tile, the cube's
// corner where the chart's stretch grows without bound) every level is walked. Bits: 16 levels in each of r, g, b, so
// what it's drawn into has to hold whole numbers up to 65535 a channel (the add-on's is RGBA32F). view: the main pass's,
// its pixel the main pass's; ndc: the tile pass's clip coordinates.
vec4 tileMain(ErView view, vec2 ndc) {
	vec2 size = uTiles.xy;
	vec2 tile = floor((ndc * 0.5 + 0.5) * uTiles.zw);
	vec2 at = ((tile + 0.5) * TILE) / size * 2.0 - 1.0;
	vec3 every = vec3(65535.0);
	vec3 dir;
	vec3 cornerDir[4];
	float t;
	float cornerT[4];
	bool middle = rayHit(view, at, dir, t);
	int hits = 0;
	for (int j = 0; j < 4; j++) {
		vec2 corner = vec2(float(j & 1), float(j >> 1)) * 2.0 - 1.0;
		vec3 dirJ;
		float tJ;
		if (rayHit(view, at + corner * (0.5 * TILE) * view.pixel, dirJ, tJ)) {
			hits++;
		}
		cornerDir[j] = dirJ;
		cornerT[j] = tJ;
	}
	if (hits == 0 && !middle) {
		return vec4(0.0);
	}
	if (hits < 4 || !middle) {
		return vec4(every, 1.0);
	}
	vec3 m, dm1, dm2, nn;
	surfaceOffset(view, dir, t, m, dm1, dm2, nn);
	// How much the tile's corners stray from the middle's linear steps, and their steps from the middle's
	float stretch = 1.0;
	for (int j = 0; j < 4; j++) {
		vec2 corner = vec2(float(j & 1), float(j >> 1)) * 2.0 - 1.0;
		vec3 mj, dm1j, dm2j, nnj;
		surfaceOffset(view, cornerDir[j], cornerT[j], mj, dm1j, dm2j, nnj);
		vec3 straight = (0.5 * TILE) * (corner.x * dm1 + corner.y * dm2);
		if (length(mj - m - straight) > 0.25 * length(straight)) {
			return vec4(every, 1.0);
		}
		stretch = max(stretch, max(length(dm1j) / length(dm1), length(dm2j) / length(dm2)));
	}
	if (stretch > 1.5) {
		return vec4(every, 1.0);
	}
	vec2 g1, g2;
	bool useCorner;
	vec4 info;
	vec3 mf;
	vec2 dz = chartOf(m, dm1, dm2, g1, g2, useCorner, info, mf);
	float reach = (0.5 * TILE) * (length(dm1) + length(dm2)) * stretch;
	vec3 toCorner = mf - uCornerOffset.xyz;
	if (dot(toCorner, toCorner) < 16.0 * reach * reach) {
		return vec4(every, 1.0);
	}
	float spread = SPREAD * stretch;
	vec3 bits = vec3(0.0);
	int levels = int(uBase.w);
	for (int i = 0; i < levels; i++) {
		Level L = levelAt(i, useCorner);
		float kappa = useCorner ? L.t0.y : L.t0.x;
		vec2 d = kappa * dz;
		float Fx = abs(kappa) * (abs(g1.x) + abs(g2.x));
		float Fy = abs(kappa) * (abs(g1.y) + abs(g2.y));
		// Every pixel of the tile is past its finest level (the main pass's break)
		if (tooFine(max(Fx, Fy) / spread)) {
			break;
		}
		float r = (0.5 * TILE) * (Fx + Fy) * spread;
		if (!tileClear(L, d, max(Fx, Fy) * spread, r, useCorner)) {
			float bit = exp2(float(i & 15));
			if (i < 16) { bits.x += bit; }
			else if (i < 32) { bits.y += bit; }
			else { bits.z += bit; }
		}
	}
	return vec4(bits, 1.0);
}

// Whether the tile pass's bits (a tile's texel of it, as tileMain() wrote it) have level i
bool tileHas(vec3 mask, int i) {
	uvec3 bits = uvec3(mask + 0.5);
	uint word = i < 16 ? bits.x : i < 32 ? bits.y : bits.z;
	return ((word >> uint(i & 15)) & 1u) != 0u;
}

// The floor's color at a pixel the view's ray hit (the add-on's main(), from its surfaceOffset() to its sunlight):
// every level the tile pass left it (mask: its tile's texel, see tileHas(); every: no tile pass, every level walked)
// painted over uBase, coarse to fine, then a little sunlight, so the globe reads as round. m, dm1, dm2 and nn are
// surfaceOffset()'s.
vec3 floorColor(vec3 m, vec3 dm1, vec3 dm2, vec3 nn, vec3 mask, bool every) {
	vec2 g1, g2;
	bool useCorner;
	vec4 info;
	vec3 mf;
	vec2 dz = chartOf(m, dm1, dm2, g1, g2, useCorner, info, mf);
	vec3 color = uBase.rgb;
	// The times the pixel's been cut out above the levels drawn (a Sierpinski motif's count, Plan.base_cuts): a level
	// the tile pass leaves out cuts out none of its pixels
	float cuts = uMotif.x;
	int levels = int(uBase.w);
	for (int i = 0; i < levels; i++) {
		if (!every && !tileHas(mask, i)) {
			continue;
		}
		Level L = levelAt(i, useCorner);
		float kappa = useCorner ? L.t0.y : L.t0.x;
		vec2 d = kappa * dz;
		vec2 h1 = kappa * g1, h2 = kappa * g2;
		vec2 ga = vec2(h1.x, h2.x), gb = vec2(h1.y, h2.y);
		float Fmax = max(abs(ga.x) + abs(ga.y), abs(gb.x) + abs(gb.y));
		if (tooFine(Fmax)) {
			break;
		}
		color = paintAt(color, L, d, ga, gb, info, cuts);
	}
	return color * (0.62 + 0.38 * max(0.0, dot(nn, uSun.xyz)));
}
