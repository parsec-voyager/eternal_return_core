// An icosahedron sphere map's star motif (IcoStars), per pixel: the add-on's sphere.py's STAR_HELPERS (both layouts'
// stars', sphere_stars.gdshaderinc) and sphere_ico.PAINT_SOURCE in Godot's shading language, function for function
// under the add-on's names. Every level's motif is painted over the coarser ones' from the pixel's nearest lattice
// corner (paintAt()): a 12-point rosette's outline at every corner (a 10-point sun where five faces meet) and gold bars
// along the triangles' edges, their sides and ends exact in skew coordinates (I along the face's first edge, J along
// its second). Included after the icosahedron's chart (sphere_ico.gdshaderinc), before sphere_main.gdshaderinc:
// sphere_ico.gdshader draws it, sphere_ico_tiles.gdshader is its tile pass (tileClear()).
//
// The defines (sphere_ico.star_defines(), the engine's IcoStars::defines(), the same numbers bit for bit) are written
// here as constants, each the add-on's repr(). Where the add-on's GLSL had to change for Godot's language (everything
// else is token for token):
// - a struct's members one to a declaration (Level's wI, wJ, wS, wX, wY and wM were one declaration)
// - the level rows from the uniform array er_level_rows, not the uniform buffer levelValues.rows
// - the defines constants, and VERTEX_LOOKUP's text (vertex_lookup_source()) written out as icoVertex()
//
// A level's LEVEL_ROWS (6) rows of er_level_rows, IcoStars.level_rows():
//   0  kappa from the anchor and from V (2^(e_delta + level) of each IcoReference: dxi~ to the level's triangles),
//      2^level mod 4 (0 from level 2), how many cells the anchor's is from V
//   1  the folded anchor's place in its triangle in skew coordinates (level_data_exact()'s words, three float32s a
//      value whose sum is it): I's three, J's first
//   2  J's other two, I + J's first two
//   3  I + J's third, I + J / 2's three
//   4  J + I / 2's three, (J - I) / 2's first
//   5  (J - I) / 2's other two, the anchor's cell's indices along I and J mod 4

#include "res://sphere_stars.gdshaderinc"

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
