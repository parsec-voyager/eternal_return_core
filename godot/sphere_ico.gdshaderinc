// An icosahedron sphere map's floor, per pixel: the add-on's sphere shader for its second layout (sphere.py's
// fragment_source() for sphere_ico.STARS: SHADER_HEAD, sphere_ico.CHART_SOURCE, SHADER_HELPERS, STAR_HELPERS,
// sphere_ico.PAINT_SOURCE and SHADER_MAIN's functions) in Godot's shading language, function for function under the
// add-on's names, for the conformal icosahedron's chart and its star motif (IcoStars). A pixel's ray meets the sphere
// and its point is measured from the anchor scaled by N as on the cube (sphere_main.gdshaderinc), folded into 1/120 of
// the sphere (the domain between WALL0..2, where the anchor's weights are sorted) and turned into an offset from the
// folded anchor, or from the domain's corner V (an icosahedron corner) when nearer it, along the face's x and y
// (inverseDifference(): the chart backward, w = stereographic, G(T) = w^5, T = xi^6, every step a difference with no
// cancellation, in float32). Every level's motif is painted over the coarser ones' from the pixel's nearest lattice
// corner (paintAt()): a 12-point rosette's outline at every corner (a 10-point sun where five faces meet) and gold bars
// along the triangles' edges, their sides and ends exact in skew coordinates (I along the face's first edge, J along
// its second). sphere_ico.gdshader is the pass that draws it; sphere_ico_tiles.gdshader the tile pass (tileMain()).
//
// What both layouts share is included here in the add-on's order: sphere_head.gdshaderinc (the uniforms, which it lists,
// the shared defines and SHADER_HEAD), sphere_helpers.gdshaderinc (SHADER_HELPERS, STAR_HELPERS) and
// sphere_main.gdshaderinc (SHADER_MAIN); sphere.gdshaderinc is the cube's layout.
//
// The defines (sphere_ico.chart_defines() and star_defines(), the engine's sphere_ico::chart_defines() and
// IcoStars::defines(), the same numbers bit for bit) are written here as constants, each the add-on's repr(), as its
// make_shader() puts them in its source. Left out: the gasket (sphere_sierpinski.py's GASKET) and the planet's image
// under the motif.
//
// Where the add-on's GLSL had to change for Godot's language (everything else is token for token):
// - a struct's members one to a declaration (Level's wI, wJ, wS, wX, wY and wM were one declaration)
// - the level rows from the uniform array er_level_rows, not the uniform buffer levelValues.rows
// - the series' table a constant array (SERIES, as the cube's), not SERIES_TABLE's chain of ifs
// - the defines constants, and VERTEX_LOOKUP's text (vertex_lookup_source()) written out as icoVertex()
//
// The icosahedron's rows of the uniforms:
//   uRefA0..4, uRefC0..4  reference_rows() of an IcoReference: (xi~.re, xi~.im, T~.re, T~.im), (w~.re, w~.im, w.re,
//                         w.im), (n0.x, n0.y, n0.z, s0), (t, r, rho1, sigma), (scale, the Newton steps, 0, 0)
//   er_level_rows, a level's LEVEL_ROWS (6) rows, IcoStars.level_rows():
//      0  kappa from the anchor and from V (2^(e_delta + level) of each IcoReference: dxi~ to the level's triangles),
//         2^level mod 4 (0 from level 2), how many cells the anchor's is from V
//      1  the folded anchor's place in its triangle in skew coordinates (level_data_exact()'s words, three float32s a
//         value whose sum is it): I's three, J's first
//      2  J's other two, I + J's first two
//      3  I + J's third, I + J / 2's three
//      4  J + I / 2's three, (J - I) / 2's first
//      5  (J - I) / 2's other two, the anchor's cell's indices along I and J mod 4
//   uFold  a rotation or reflection, in floats

// The chart's and the fold's constants (chart_defines())
const int TERMS = 16;
const float SERIES[16] = float[16](0.0, 0.11875353545711158, -0.02216091771702479, -0.0026737522603581497,
		-0.0011558386656877237, -0.0006346533904576638, -0.0003941506819602046, -0.00021322378148917352,
		-9.886573258592971e-05, -6.122682460255621e-05, -3.337562484288948e-05, -1.6342447518487735e-05,
		-6.840938319080697e-06, -2.088127976450814e-06, -1.1655195121373294e-07, 1.098062921074903e-06);
const vec3 WALL0 = vec3(0.0, 0.0, 1.0);
const vec3 WALL1 = vec3(0.0, 0.5877852522924731, -0.8090169943749475);
const vec3 WALL2 = vec3(0.5257311121191337, -0.8506508083520399, 0.0);
const int FOLD_STEPS = 18;
const float ROOT3_HALF = 0.8660254037844386;
const float INV_ROOT3 = 0.5773502691896258;

// The star motif's own constants (sphere_ico.star_defines()): the rosette's and the bars' in triangle sides (the bars'
// in skew units, dyadic), the rosette's 15-degree mirror and inner corner, the domain's corners V, V1, V2
const float ROSETTE_OUTER = 0.34;
const float ROSETTE_INNER = 0.21080000000000002;
const float BAR_SKEW = 0.0126953125;
const float BAR_FROM = 0.359375;
const vec2 N15 = vec2(-0.25881904510252074, 0.9659258262890683);
const vec2 INNER15 = vec2(0.20361716418173562, 0.054559054707611375);
const vec3 V_DOMAIN0 = vec3(1.0, 0.0, 0.0);
const vec3 V_DOMAIN1 = vec3(0.4472135954999578, 0.894427190999916, 0.0);
const vec3 V_DOMAIN2 = vec3(0.4472135954999578, 0.27639320225002095, 0.8506508083520401);
// Within a corner's own hexagon, only its own lines and rosette show while a tile reaches less than this
const float TILE_REACH = 0.1;
// How many times more or less a pixel's footprint along the cells' axes (the larger: tileMain()'s) may be on the far
// side of a wall than its tile's middle's. Not the add-on's (it had none: 1, as the cube's): the icosahedron's walls
// cross a face at 30 degrees to its edges, so a fold turns a pixel's steps by 60 degrees, which makes that footprint
// up to 1.37 times more or less, past SPREAD. With 1, next to a corner where five faces meet (where ten walls do),
// lines a pixel's edge just covers were left out of its tile: a few dozen pixels in a Quest eye's view. sqrt(2):
// any turn.
const float FOLD_SPREAD = 1.4142135623730951;

#include "res://sphere_head.gdshaderinc"

// ----- sphere_ico.CHART_SOURCE: the icosahedron's chart backward -----

// x with x^p = Z, arg Z taken in (-90, 270] degrees (sphere_chart.sector_root()). |Z| from Z scaled by its larger
// part: length() squares Z's parts, and T = xi^6 is below float32's squares within 6e-4 of a view's size from V, where
// every pixel came out at V (a dark hole, a deep dive at an icosahedron corner)
vec2 sectorRoot(vec2 Z, float p) {
	float a = atan(Z.y, Z.x);
	if (a <= -HALF_PI) {
		a += 2.0 * PI;
	}
	float big = max(abs(Z.x), abs(Z.y));
	float r = big > 0.0 ? pow(big, 1.0 / p) * pow(length(Z / big), 1.0 / p) : 0.0;
	return r * vec2(cos(a / p), sin(a / p));
}

// (x1^p - x0^p) / (x1 - x0)
vec2 powerDivided(vec2 x0, vec2 x1, int p) {
	vec2 total = vec2(0.0);
	vec2 power0 = vec2(1.0, 0.0);
	for (int j = 0; j < p; j++) {
		total = cmul(total, x1) + power0;
		power0 = cmul(power0, x0);
	}
	return total;
}

// The icosahedron's chart backward (sphere_chart.IcoReference.inverse_difference()): dxi~ for a folded offset m from
// the reference, and its steps along two pixel steps dm1, dm2. The Ref's z0 is xi~, Z0 T~, v0 w~, w0 the absolute w.
vec2 inverseDifference(Ref f, vec3 m, vec3 dm1, vec3 dm2, out vec2 g1, out vec2 g2) {
	vec3 dn = m / f.scale;
	float X0 = f.n0.y, Y0 = f.n0.z, Z0n = f.n0.x;
	vec2 dw = (vec2(dn.y, dn.z) * (1.0 + Z0n) - vec2(X0, Y0) * dn.x) / ((1.0 + Z0n + f.sigma * dn.x) * (1.0 + Z0n));
	vec2 w1 = f.v0 + f.rho1 * dw;
	vec2 dG = cmul(dw, powerDivided(f.v0, w1, 5));
	vec2 T0abs = f.t * f.Z0;
	vec2 dT = cdiv(dG, seriesSlope(T0abs));
	for (int i = 0; i < f.newton; i++) {
		vec2 T1 = f.Z0 + f.rho1 * dT;
		dT -= cdiv(cmul(dT, seriesDivided(T0abs, f.t * T1)) - dG, seriesSlope(f.t * T1));
	}
	vec2 T1 = f.Z0 + f.rho1 * dT;
	vec2 xi1 = sectorRoot(T1, 6.0);
	vec2 q = powerDivided(f.z0, xi1, 6);
	vec2 dxi = dot(q, q) > 0.0 ? cdiv(dT, q) : (xi1 - f.z0) / max(f.rho1, 1.0e-30);
	// The pixel's steps: 5 w^4 / (6 xi^5 G'(T)), then the stereographic projection's
	vec3 n1 = f.n0 + f.sigma * dn;
	vec2 xx = dot(xi1, xi1) > 0.0 ? xi1 : vec2(1.0e-30, 0.0);
	vec2 w2 = csq(w1);
	vec2 x2 = csq(xx);
	vec2 chain = cdiv(5.0 * csq(w2), cmul(6.0 * cmul(csq(x2), xx), seriesSlope(f.t * T1)));
	float iz = 1.0 / ((1.0 + n1.x) * (1.0 + n1.x));
	vec2 a1 = (vec2(dm1.y, dm1.z) * (1.0 + n1.x) - vec2(n1.y, n1.z) * dm1.x) * iz / f.scale;
	vec2 a2 = (vec2(dm2.y, dm2.z) * (1.0 + n1.x) - vec2(n1.y, n1.z) * dm2.x) * iz / f.scale;
	g1 = cmul(chain, a1);
	g2 = cmul(chain, a2);
	return dxi;
}

#include "res://sphere_helpers.gdshaderinc"

// ----- sphere_ico.PAINT_SOURCE: the icosahedron's star motif, levels and fold colors -----

// The number of the icosahedron vertex nearest a direction (in the domain's frame): vertex_lookup_source()'s
int icoVertex(vec3 v) {
	int best = 0;
	float most = dot(v, vec3(1.0, 0.0, 0.0));
	float d;
	d = dot(v, vec3(0.4472135954999578, 0.894427190999916, 0.0)); if (d > most) { most = d; best = 1; }
	d = dot(v, vec3(0.4472135954999578, 0.27639320225002095, 0.8506508083520401)); if (d > most) { most = d; best = 2; }
	d = dot(v, vec3(0.4472135954999578, 0.27639320225002095, -0.8506508083520401)); if (d > most) { most = d; best = 3; }
	d = dot(v, vec3(0.4472135954999578, -0.723606797749979, 0.5257311121191335)); if (d > most) { most = d; best = 4; }
	d = dot(v, vec3(0.4472135954999578, -0.723606797749979, -0.5257311121191335)); if (d > most) { most = d; best = 5; }
	d = dot(v, vec3(-0.44721359549995826, 0.7236067977499788, 0.5257311121191335)); if (d > most) { most = d; best = 6; }
	d = dot(v, vec3(-0.44721359549995826, 0.7236067977499788, -0.5257311121191335)); if (d > most) { most = d; best = 7; }
	d = dot(v, vec3(-0.44721359549995826, -0.27639320225002095, 0.8506508083520399)); if (d > most) { most = d; best = 8; }
	d = dot(v, vec3(-0.44721359549995826, -0.27639320225002095, -0.8506508083520399)); if (d > most) { most = d; best = 9; }
	d = dot(v, vec3(-0.44721359549995826, -0.894427190999916, 2.220446049250313e-16)); if (d > most) { most = d; best = 10; }
	d = dot(v, vec3(-1.0000000000000002, -5.551115123125783e-16, 2.220446049250313e-16)); if (d > most) { most = d; best = 11; }
	return best;
}

// The 12-point rosette's outline distance from q (from its middle, in triangle sides) and which of its 30-degree
// sectors q is in (sphere_ico.rosette_distance())
float rosetteDistance(vec2 q, out int sector) {
	int flips = 0;
	if (q.x < 0.0) { q.x = -q.x; flips++; }
	if (q.y < 0.0) { q.y = -q.y; flips++; }
	if (q.y > q.x) { q = q.yx; }
	float s30 = dot(q, vec2(-0.5, ROOT3_HALF));
	if (s30 > 0.0) { q -= 2.0 * s30 * vec2(-0.5, ROOT3_HALF); flips++; }
	float s15 = dot(q, N15);
	if (s15 > 0.0) { q -= 2.0 * s15 * N15; }
	sector = flips & 1;
	vec2 a = vec2(ROSETTE_OUTER, 0.0);
	vec2 e = INNER15 - a;
	float t = clamp(dot(q - a, e) / dot(e, e), 0.0, 1.0);
	return length(q - a - t * e);
}

// A level's rows (sphere_ico.IcoStars.level_rows()): the anchor's place (words) in skew coordinates and the
// combinations the bars need, its cell's indices mod 4, 2^level mod 4, and how many cells it is from V
struct Level {
	vec4 t0;
	vec3 wI;
	vec3 wJ;
	vec3 wS;
	vec3 wX;
	vec3 wY;
	vec3 wM;
	vec2 cellMod;
	float toCorner;
};

Level levelAt(int i, bool useCorner) {
	Level L;
	L.t0 = er_level_rows[LEVEL_ROWS * i];
	L.toCorner = L.t0.w;
	if (useCorner) {
		L.wI = vec3(0.0); L.wJ = L.wI; L.wS = L.wI; L.wX = L.wI; L.wY = L.wI; L.wM = L.wI;
		L.cellMod = vec2(0.0);
	} else {
		vec4 t1 = er_level_rows[LEVEL_ROWS * i + 1];
		vec4 t2 = er_level_rows[LEVEL_ROWS * i + 2];
		vec4 t3 = er_level_rows[LEVEL_ROWS * i + 3];
		vec4 t4 = er_level_rows[LEVEL_ROWS * i + 4];
		vec4 t5 = er_level_rows[LEVEL_ROWS * i + 5];
		L.wI = t1.xyz; L.wJ = vec3(t1.w, t2.xy); L.wS = vec3(t2.zw, t3.x); L.wX = t3.yzw; L.wY = t4.xyz;
		L.wM = vec3(t4.w, t5.xy); L.cellMod = t5.zw;
	}
	return L;
}

// The lattice corner nearest a rough place (I, J), as the hexagonal grid rounds (sphere_ico.nearest_corner())
vec2 nearestCorner(float I, float J) {
	float K = -I - J;
	float rI = floor(I + 0.5), rJ = floor(J + 0.5), rK = floor(K + 0.5);
	float eI = abs(rI - I), eJ = abs(rJ - J), eK = abs(rK - K);
	if (eI > eJ && eI > eK) {
		rI = -rJ - rK;
	} else if (eJ > eK) {
		rJ = -rI - rK;
	}
	return vec2(rI, rJ);
}

// Whether a place dI, dJ from its nearest corner (skew), its footprint F (triangle sides), is so far from the corner's
// rosette and the bars along its three lines that it covers none of them, off as in clearOfLines() (the rosette is
// between ROSETTE_INNER and ROSETTE_OUTER from the corner, a bar's sides BAR_SKEW from its line, its end BAR_FROM from
// the corner along it)
bool icoClear(float dI, float dJ, float F, float off) {
	vec2 q = vec2(dI + 0.5 * dJ, ROOT3_HALF * dJ);
	float rho = length(q);
	float m = HALF_RING + 0.5 * F + 2.0 * off;
	if (rho >= ROSETTE_INNER - m && rho <= ROSETTE_OUTER + m) {
		return false;
	}
	// In skew units a footprint F is at most 2 F across, and F along
	float across = BAR_SKEW + F + 2.0 * off;
	float along = BAR_FROM - F - 2.0 * off;
	return (abs(dJ) >= across || abs(dI + 0.5 * dJ) <= along)
		&& (abs(dI) >= across || abs(dJ + 0.5 * dI) <= along)
		&& (abs(dI + dJ) >= across || abs(0.5 * (dJ - dI)) <= along);
}

// One bar: across, its line's side distances lo (from -BAR_SKEW) and hi (to BAR_SKEW), exact; along, its end's
// distance (past BAR_FROM from the corner), exact; F the footprints across and along
float barCover(float lo, float hi, float alongPast, float Facross, float Falong) {
	return band(lo, hi, Facross, BAR_SKEW) * spanCover(alongPast, 1.0e30, Falong);
}

// One level painted over color: d the pixel's offset from the reference in this level's triangles (the face's x, y),
// ga, gb its steps per pixel; info: foldInfo()'s (the face's corners' numbers, and whether the fold mirrors); cuts:
// the Sierpinski motifs' count, not the stars'
vec3 paintAt(vec3 color, Level L, vec2 d, vec2 ga, vec2 gb, vec4 info, inout float cuts) {
	// Skew offsets and their steps
	float dI = d.x - d.y * INV_ROOT3, dJ = 2.0 * INV_ROOT3 * d.y;
	vec2 gI = ga - gb * INV_ROOT3, gJ = 2.0 * INV_ROOT3 * gb;
	float F = max(abs(ga.x) + abs(ga.y), abs(gb.x) + abs(gb.y));
	float xI = (L.wI.x + dI) + (L.wI.y + L.wI.z), xJ = (L.wJ.x + dJ) + (L.wJ.y + L.wJ.z);
	vec2 k = nearestCorner(xI, xJ);
	// The rough offset tells most pixels they're clear of everything
	if (icoClear(xI - k.x, xJ - k.y, F, ROUGH * (1.0 + abs(dI) + abs(dJ)))) {
		return color;
	}
	// The exact offsets from the corner, and every side and end from them
	float eI = lineAt(L.wI, k.x, 0.0, dI), eJ = lineAt(L.wJ, k.y, 0.0, dJ);
	float FI = abs(gI.x) + abs(gI.y), FJ = abs(gJ.x) + abs(gJ.y);
	float FS = abs(gI.x + gJ.x) + abs(gI.y + gJ.y);
	float FX = abs(ga.x) + abs(ga.y);
	vec2 gY = gJ + 0.5 * gI, gM = 0.5 * (gJ - gI);
	float FY = abs(gY.x) + abs(gY.y), FM = abs(gM.x) + abs(gM.y);
	float dS = dI + dJ, dX = d.x, dY = dJ + 0.5 * dI, dM = 0.5 * (dJ - dI);
	float kS = k.x + k.y, kX = k.x + 0.5 * k.y, kY = k.y + 0.5 * k.x, kM = 0.5 * (k.y - k.x);
	// Gold bars along the corner's three lines: J = k.y (the first edge's direction), I = k.x, I + J = kS
	float aX = lineAt(L.wX, kX, 0.0, dX), aY = lineAt(L.wY, kY, 0.0, dY), aM = lineAt(L.wM, kM, 0.0, dM);
	float pastX = aX >= 0.0 ? lineAt(L.wX, kX, BAR_FROM, dX) : -lineAt(L.wX, kX, -BAR_FROM, dX);
	float pastY = aY >= 0.0 ? lineAt(L.wY, kY, BAR_FROM, dY) : -lineAt(L.wY, kY, -BAR_FROM, dY);
	float pastM = aM >= 0.0 ? lineAt(L.wM, kM, BAR_FROM, dM) : -lineAt(L.wM, kM, -BAR_FROM, dM);
	float gold = barCover(lineAt(L.wJ, k.y, -BAR_SKEW, dJ), -lineAt(L.wJ, k.y, BAR_SKEW, dJ), pastX, FJ, FX);
	gold = max(gold, barCover(lineAt(L.wI, k.x, -BAR_SKEW, dI), -lineAt(L.wI, k.x, BAR_SKEW, dI), pastY, FI, FY));
	gold = max(gold, barCover(lineAt(L.wS, kS, -BAR_SKEW, dS), -lineAt(L.wS, kS, BAR_SKEW, dS), pastM, FS, FM));
	color = mix(color, GOLD, gold);
	// The rosette, colored by the corner's weights on its face's corners' numbers, its sectors alternating (a mirror
	// turns their order round)
	int sector;
	float dist = rosetteDistance(vec2(eI + 0.5 * eJ, ROOT3_HALF * eJ), sector);
	float cover = band(dist + HALF_RING, HALF_RING - dist, F, HALF_RING);
	if (cover > 0.0) {
		int m1 = int(mod(L.cellMod.x + k.x, 4.0) + 0.5), m2 = int(mod(L.cellMod.y + k.y, 4.0) + 0.5);
		int m0 = (int(L.t0.z + 0.5) + 8 - m1 - m2) % 4;
		int p = (int(info.x) * m0 + int(info.y) * m1 + int(info.z) * m2) % 4;
		color = mix(color, (sector ^ int(info.w)) == 0 ? squareColor(p) : tipColor(p), cover);
	}
	return color;
}

// tileMain()'s test of a level (see the cube's tileClear()): within a corner's own hexagon only its own rosette and
// lines show, while the tile reaches less than TILE_REACH
bool tileClear(Level L, vec2 d, float F, float r, bool useCorner) {
	if (r > TILE_REACH) {
		return false;
	}
	float far = abs(d.x) + abs(d.y) + 2.0 * r + (useCorner ? L.toCorner : 0.0);
	float off = 2.0 * ROUGH * (2.0 + far) + 2.0 * r;
	float dI = d.x - d.y * INV_ROOT3, dJ = 2.0 * INV_ROOT3 * d.y;
	float xI = (L.wI.x + dI) + (L.wI.y + L.wI.z), xJ = (L.wJ.x + dJ) + (L.wJ.y + L.wJ.z);
	vec2 k = nearestCorner(xI, xJ);
	return icoClear(xI - k.x, xJ - k.y, F, off);
}

// What the colors need of a pixel's fold F (folded = F unfolded): the numbers of the face's corners it took to V, V1,
// V2, and whether it mirrors
vec4 foldInfo(mat3 F) {
	mat3 back = transpose(F);
	return vec4(float(icoVertex(back * V_DOMAIN0)), float(icoVertex(back * V_DOMAIN1)), float(icoVertex(back * V_DOMAIN2)),
			determinant(F) < 0.0 ? 1.0 : 0.0);
}

#include "res://sphere_main.gdshaderinc"
