// A cube sphere map's binary carpet, per pixel: the add-on's sphere_sierpinski.py's CARPET_SOURCE (its Carpet's part of
// the sphere shader) in Godot's shading language, function for function under the add-on's names. Pascal's triangle
// mod 2 from every face's corners: measured from a face's edges toward its middle, each cell of a level has its quarter
// toward the face's middle cut out, outlined along its two inner sides; the face's middle is the first level's cut-out,
// and three faces' right-angled gaskets meet at each cube corner. A cut-out is colored by its level, bright where its
// points have been cut out an odd number of times and dim where even (paintAt() counts them as it walks the levels,
// from the plan's count above the levels drawn: uMotif.x). The carpet is mirrored across the face's middle lines and
// the cube's edges, walls of the chart's domain, so a cell past one is read mirrored. Every edge is at 0, 1/2 or 1 of
// a level's cells, so it's placed exactly at any level (lineAt()). Included after the cube's chart (sphere.gdshaderinc),
// before sphere_main.gdshaderinc: sphere_carpet.gdshader draws it, sphere_carpet_tiles.gdshader is its tile pass
// (tileClear()).
//
// Where the add-on's GLSL had to change for Godot's language (everything else is token for token, but for the braces'
// and the indentation's style):
// - a struct's members one to a declaration (Level's wa, wb; lowCell, highCell; bright, dim and CarpetAxis's place,
//   pastHalf, pastOne; middle, edge were one declaration each)
// - the level rows from the uniform array er_level_rows, not the uniform buffer levelValues.rows
// - showLevel(), tooFine() and outlineWidth() take the view's footprint, F er_low_fine (sphere_sierpinski.gdshaderinc
//   says why), the add-on's where er_low_fine is 1 (every pass but the lower resolution one)
//
// A level's LEVEL_ROWS (6) rows of er_level_rows, sphere_sierpinski.Carpet.level_rows() (the engine's Carpet's):
//   0  kappa from the anchor and from the corner (chart_sign 2^(e_delta + level) of each Reference: dz~ to the level's
//      cells), the cells from the cube corner's below which the carpet is mirrored (the face's middle line), 0
//   1  the folded anchor's place in its cell along a and b (level_data_exact()'s words, three float32s a value whose
//      sum is it): a's three, b's first
//   2  b's other two, the cells (from the anchor's) below which the carpet is mirrored along a, and from which on (the
//      cube's edge)
//   3  the same two along b, 0, 0
//   4  the level's cut-outs' bright color (linear), 0
//   5  their dim color, 0

#include "res://sphere_sierpinski.gdshaderinc"

// ----- sphere_sierpinski.CARPET_SOURCE -----

// How much a level shows, its cells 1 / F pixels across (F the footprint in cells), and whether it's too fine for any
float showLevel(float F) { return smoothstep(SHOW_FROM, SHOW_FULL, 1.0 / max(F * er_low_fine, 1.0e-30)); }
bool tooFine(float F) { return F * er_low_fine * SHOW_FROM >= 1.0; }
float outlineWidth(float F) { return clamp(OUTLINE, OUTLINE_MIN * F * er_low_fine, OUTLINE_MAX * F * er_low_fine); }

// A level's rows (sphere_sierpinski.Carpet.level_rows()): the anchor's place in its cell along a and b, the cells (from
// the reference's) below which the carpet is mirrored across the face's middle line, and from which on across the
// cube's edge, and the cut-outs' colors
struct Level {
	vec4 t0;
	vec3 wa;
	vec3 wb;
	vec2 lowCell;
	vec2 highCell;
	vec3 bright;
	vec3 dim;
	float toCorner;     // how far the anchor's cell is from the cube corner's, in cells along both axes
};

Level levelAt(int i, bool useCorner) {
	Level L;
	L.t0 = er_level_rows[LEVEL_ROWS * i];
	vec4 t2 = er_level_rows[LEVEL_ROWS * i + 2];
	vec4 t3 = er_level_rows[LEVEL_ROWS * i + 3];
	L.bright = er_level_rows[LEVEL_ROWS * i + 4].rgb;
	L.dim = er_level_rows[LEVEL_ROWS * i + 5].rgb;
	L.toCorner = abs(t2.w) + abs(t3.y);
	if (useCorner) {
		L.wa = vec3(0.0); L.wb = L.wa;
		L.lowCell = vec2(L.t0.z); L.highCell = vec2(0.0);
	} else {
		vec4 t1 = er_level_rows[LEVEL_ROWS * i + 1];
		L.wa = t1.xyz; L.wb = vec3(t1.w, t2.xy);
		L.lowCell = vec2(t2.z, t3.x); L.highCell = vec2(t2.w, t3.y);
	}
	return L;
}

vec3 holeColor(Level L, float cuts) {
	return mod(cuts, 2.0) > 0.5 ? L.bright : L.dim;
}

// The rough place along an axis (x, in cells from the reference's): in its cell, from the side toward the face's middle
float roughPlace(float x, float low, float high) {
	float k = floor(x);
	return k < low || k >= high ? 1.0 - (x - k) : x - k;
}

// One axis of the carpet at a pixel, exactly (lineAt()): its place in its cell from the cell's side toward the face's
// middle line, and that minus 1/2 and minus 1, each exact near 0; whether that side is the middle line (across which the
// cut-out carries on, mirrored), and whether the other is the cube's edge (past which the next cell is this one
// mirrored, so it has no cut-out there). Cells below low are mirrored across the middle line, from high on across the
// edge.
struct CarpetAxis {
	float place;
	float pastHalf;
	float pastOne;
	bool middle;
	bool edge;
};

CarpetAxis carpetAxis(vec3 w, float d, float low, float high) {
	float k = cellOffset(w, d);
	float x = lineAt(w, k, 0.0, d), h = lineAt(w, k, 0.5, d), y = lineAt(w, k, 1.0, d);
	bool mirrored = k < low || k >= high;
	CarpetAxis A;
	A.place = mirrored ? -y : x;
	A.pastHalf = mirrored ? -h : h;
	A.pastOne = mirrored ? -x : y;
	A.middle = k == low || k == low - 1.0;
	A.edge = k == high - 1.0 || k == high;
	return A;
}

// How much of a pixel F wide along an axis is in its cell's span from 0 (open on the middle line) to toEnd past it,
// or in the next cell's from its start
float carpetSpans(CarpetAxis A, float toEnd, float F, float invF) {
	float own = spanScaled(A.middle ? 1.0e30 : A.place, toEnd, F, invF);
	return own + (A.edge ? 0.0 : spanScaled(A.pastOne, 1.0e30, F, invF));
}

// One level painted over color (sphere.paint_level's interface): d the pixel's offset from the reference in this
// level's cells, ga, gb its steps per pixel; cuts counts the times the pixel has been cut out, coarse to fine
vec3 paintAt(vec3 color, Level L, vec2 d, vec2 ga, vec2 gb, vec4 info, inout float cuts) {
	float Fx = max(abs(ga.x) + abs(ga.y), 1.0e-30), Fy = max(abs(gb.x) + abs(gb.y), 1.0e-30);
	float show = showLevel(max(Fx, Fy));
	// Most pixels are far from the level's edges: a rough place tells which part of its cell a pixel is in (good to
	// float32's rounding of its offset). An outline reaches at most a pixel past its line, and a pixel half its own.
	float off = ROUGH * (1.0 + abs(d.x) + abs(d.y));
	float ua = roughPlace((L.wa.x + d.x) + (L.wa.y + L.wa.z), L.lowCell.x, L.highCell.x);
	float ub = roughPlace((L.wb.x + d.y) + (L.wb.y + L.wb.z), L.lowCell.y, L.highCell.y);
	float ma = 1.5 * Fx + off, mb = 1.5 * Fy + off;
	if ((ua > 0.5 + ma && ua < 1.0 - ma) || (ub > 0.5 + mb && ub < 1.0 - mb)) {
		return color;
	}
	if (ua > ma && ua < 0.5 - ma && ub > mb && ub < 0.5 - mb) {
		cuts += 1.0;
		return mix(color, holeColor(L, cuts), show);
	}
	// Near an edge: every distance exactly
	CarpetAxis A = carpetAxis(L.wa, d.x, L.lowCell.x, L.highCell.x);
	CarpetAxis B = carpetAxis(L.wb, d.y, L.lowCell.y, L.highCell.y);
	float ix = 1.0 / Fx, iy = 1.0 / Fy;
	// The cut-out: the quarter of the cell toward the face's middle, and of the next cells'
	float cover = carpetSpans(A, -A.pastHalf, Fx, ix) * carpetSpans(B, -B.pastHalf, Fy, iy);
	color = mix(color, holeColor(L, cuts + 1.0), show * cover);
	if (A.pastHalf < 0.0 && B.pastHalf < 0.0) {
		cuts += 1.0;
	}
	// Its outline along its two inner sides, each on past the corner by the other's half-width, so they meet square
	float ha = outlineWidth(Fx), hb = outlineWidth(Fy);
	float inkA = spanScaled(A.pastHalf + ha, ha - A.pastHalf, Fx, ix) * carpetSpans(B, hb - B.pastHalf, Fy, iy);
	float inkB = spanScaled(B.pastHalf + hb, hb - B.pastHalf, Fy, iy) * carpetSpans(A, ha - A.pastHalf, Fx, ix);
	return mix(color, INK, show * max(inkA, inkB));
}

// tileMain()'s test of a level (see the stars' tileClear()): every pixel of the tile is in the far half of its cell
// along one axis, clear of the outlines, so none is cut out
bool tileClear(Level L, vec2 d, float F, float r, bool useCorner) {
	float far = abs(d.x) + abs(d.y) + 2.0 * r + (useCorner ? L.toCorner : 0.0);
	float m = 2.0 * ROUGH * (2.0 + far) + r + 1.5 * F;
	float ua = roughPlace((L.wa.x + d.x) + (L.wa.y + L.wa.z), L.lowCell.x, L.highCell.x);
	float ub = roughPlace((L.wb.x + d.y) + (L.wb.y + L.wb.z), L.lowCell.y, L.highCell.y);
	return (ua > 0.5 + m && ua < 1.0 - m) || (ub > 0.5 + m && ub < 1.0 - m);
}

vec4 foldInfo(mat3 F) {
	return vec4(0.0);
}
