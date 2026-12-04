// A cube sphere map's floor, per pixel: the add-on's sphere shader (its sphere.py: SHADER_HEAD, CUBE_CHART_SOURCE,
// SHADER_HELPERS, STAR_HELPERS, CUBE_PAINT_SOURCE and SHADER_MAIN's functions) in Godot's shading language, function for
// function under the add-on's names, for the cube's chart and its star motif (CubeStars). A pixel's ray meets the
// sphere (rayHit()), its point is measured from the anchor scaled by N (surfaceOffset()), folded into the chart's domain
// and turned into an offset from the folded anchor, or from the cube's corner when nearer it (chartOf(),
// inverseDifference(): Rancic's conformal cube backward, every step a difference with no cancellation, in float32),
// then every level's stars are painted over the coarser ones' from that offset in the level's cells (levelAt(),
// paintAt()). sphere.gdshader is the pass that draws it; sphere_tiles.gdshader the tile pass (tileMain()).
//
// What both layouts share is included here in the add-on's order: sphere_head.gdshaderinc (the uniforms, which it lists,
// the shared defines and SHADER_HEAD), sphere_helpers.gdshaderinc (SHADER_HELPERS, STAR_HELPERS) and
// sphere_main.gdshaderinc (SHADER_MAIN); sphere_ico.gdshaderinc is the icosahedron's layout.
//
// Left out: the Sierpinski motifs (sphere_sierpinski.py: paintAt()'s cuts is kept for them, the stars don't count any),
// the planet's image under the motif (planet.py's planetColor()), the lower resolution pass scaled up (COMPOSITE) and
// the Earth's air (tiles3d.FOG_SOURCE's fogged(): the pass's fog is fog.gdshaderinc's).
//
// What differs from the add-on's here: starParity() is a star's color index, which the add-on writes out three times
// (sphere_main.gdshaderinc says what differs there).
//
// The cube's rows of the uniforms:
//   uRefA0..4, uRefC0..4  reference_rows() of a Reference: (z0.re, z0.im, Z0.re, Z0.im), (v0.re, v0.im, w0.re, w0.im),
//                         (n0.x, n0.y, n0.z, s0), (t, r, rho1, sigma), (scale, the Newton steps, 0, 0)
//   er_level_rows, a level's LEVEL_ROWS (6) rows, the first five CubeStars.level_rows()'s:
//      0  kappa from the anchor and from the corner (chart_sign 2^(e_delta + level) of each Reference: dz~ to the
//         level's cells), 1 on level 0 (its parity is the fold's), 1 if the level is drawn in plain float32 (fine)
//      1  the folded anchor's place in its cell (level_data_exact()'s words, three float32s a value whose sum is it):
//         fx's three, fy's first
//      2  fy's other two, fx + fy's first two
//      3  fx + fy's third, fx - fy's three
//      4  the anchor's cell's parities along a and b, the cube corner's cell from the anchor's in cells (a, b)
//      5  nothing (the icosahedron's sixth)
//   uFold  a signed permutation

// The chart's and the fold's constants (cube_chart_defines())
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
// How many times more or less a pixel's footprint along the cells' axes (the larger: tileMain()'s) may be on the far
// side of a wall than its tile's middle's: the cube's folds only swap and flip a face's axes, which leaves it as it was
const float FOLD_SPREAD = 1.0;

#include "res://sphere_head.gdshaderinc"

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

#include "res://sphere_helpers.gdshaderinc"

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

#include "res://sphere_main.gdshaderinc"
