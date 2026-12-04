// An icosahedron sphere map's Sierpinski globe, per pixel: the add-on's sphere_sierpinski.py's GASKET_SOURCE (its
// Gasket's part of the sphere shader) in Godot's shading language, function for function under the add-on's names.
// Every triangle's middle quarter is cut out and outlined, at every level, so all 20 faces are nested Sierpinski
// gaskets, five of them meeting at each of the icosahedron's 12 corners. A cut-out is colored by its level, bright or
// dim by the way its triangle points (each cut turns a point's triangle round, so a cut-out pointing as its face does
// was cut an even number of times): each level needs only its own place, no count. Places are in skew coordinates (I,
// J and I + J, of which a triangle's height is 1), whose middle lines, where any is k + 1/2, are the only edges, placed
// exactly at any level (lineAt()). Included after the icosahedron's chart (sphere_ico.gdshaderinc), before
// sphere_main.gdshaderinc: sphere_gasket.gdshader draws it, sphere_gasket_tiles.gdshader is its tile pass
// (tileClear()).
//
// Where the add-on's GLSL had to change for Godot's language (everything else is token for token, but for the braces'
// and the indentation's style):
// - a struct's members one to a declaration (Level's wI, wJ, wS and bright, dim were one declaration each)
// - the level rows from the uniform array er_level_rows, not the uniform buffer levelValues.rows
// - showLevel(), tooFine() and the outlines' width take the view's footprint, F er_low_fine
//   (sphere_sierpinski.gdshaderinc says why), the add-on's where er_low_fine is 1 (every pass but the lower resolution
//   one)
// - in the lower resolution pass, a pixel's ink is its three middle lines' covers' union, not the largest of them: the
//   lines cross everywhere (every two families at a point of every triangle), and in a pixel bigger than the view's
//   the largest cover leaves out more of each crossing, so the pass's picture came out lighter than the view's (by 3
//   to 4 of 255 on average at half the pixels, a quarter of its 16 x 16 blocks more than 6 apart: sphere_modes.gd).
//   The union is near the lines' true share of the pixel; the view's pixels keep the add-on's largest cover.
//
// A level's LEVEL_ROWS (6) rows of er_level_rows, sphere_sierpinski.Gasket.level_rows() (the engine's Gasket's):
//   0  kappa from the anchor and from V (2^(e_delta + level) of each IcoReference: dxi~ to the level's triangles), how
//      many cells the anchor's is from V, 0
//   1  the folded anchor's place in its triangle in skew coordinates (level_data_exact()'s words, three float32s a
//      value whose sum is it): I's three, J's first
//   2  J's other two, I + J's first two
//   3  I + J's third, 0, 0, 0
//   4  the level's cut-outs' bright color (linear), 0
//   5  their dim color, 0

#include "res://sphere_sierpinski.gdshaderinc"

// ----- sphere_sierpinski.GASKET_SOURCE -----

float showLevel(float F) { return smoothstep(SHOW_FROM, SHOW_FULL, 1.0 / max(F * er_low_fine, 1.0e-30)); }
bool tooFine(float F) { return F * er_low_fine * SHOW_FROM >= 1.0; }

// A level's rows (sphere_sierpinski.Gasket.level_rows()): the anchor's place in skew coordinates I, J, I + J, how many
// cells it is from V, the cut-outs' colors
struct Level {
	vec4 t0;
	vec3 wI;
	vec3 wJ;
	vec3 wS;
	vec3 bright;
	vec3 dim;
	float toCorner;
};

Level levelAt(int i, bool useCorner) {
	Level L;
	L.t0 = er_level_rows[LEVEL_ROWS * i];
	L.toCorner = L.t0.z;
	L.bright = er_level_rows[LEVEL_ROWS * i + 4].rgb;
	L.dim = er_level_rows[LEVEL_ROWS * i + 5].rgb;
	if (useCorner) {
		L.wI = vec3(0.0); L.wJ = L.wI; L.wS = L.wI;
	} else {
		vec4 t1 = er_level_rows[LEVEL_ROWS * i + 1];
		vec4 t2 = er_level_rows[LEVEL_ROWS * i + 2];
		vec4 t3 = er_level_rows[LEVEL_ROWS * i + 3];
		L.wI = t1.xyz; L.wJ = vec3(t1.w, t2.xy); L.wS = vec3(t2.zw, t3.x);
	}
	return L;
}

// Whether a place in a level's triangle, by its skew coordinates' distances from their middle lines (h) and whether
// the triangle points as its face does, is in the triangle's middle, cut out
bool inMiddle(vec3 h, bool up) {
	return up ? h.x < 0.0 && h.y < 0.0 && h.z > 0.0 : h.x > 0.0 && h.y > 0.0 && h.z < 0.0;
}

// One level painted over color (see the carpet's paintAt()): d the pixel's offset from the reference in this level's
// triangles (the face's x, y), ga, gb its steps per pixel
vec3 paintAt(vec3 color, Level L, vec2 d, vec2 ga, vec2 gb, vec4 info, inout float cuts) {
	float dI = d.x - d.y * INV_ROOT3, dJ = 2.0 * INV_ROOT3 * d.y, dS = dI + dJ;
	vec2 gI = ga - gb * INV_ROOT3, gJ = 2.0 * INV_ROOT3 * gb, gS = gI + gJ;
	vec3 Fk = max(vec3(abs(gI.x) + abs(gI.y), abs(gJ.x) + abs(gJ.y), abs(gS.x) + abs(gS.y)), vec3(1.0e-30));
	float show = showLevel(max(abs(ga.x) + abs(ga.y), abs(gb.x) + abs(gb.y)));
	// Most pixels are far from the middle lines, the only edges: the rough place tells whether they're cut out
	float off = ROUGH * (1.0 + abs(dI) + abs(dJ));
	vec3 x = vec3((L.wI.x + dI) + (L.wI.y + L.wI.z), (L.wJ.x + dJ) + (L.wJ.y + L.wJ.z),
			(L.wS.x + dS) + (L.wS.y + L.wS.z));
	vec3 k = floor(x);
	vec3 h = x - k - 0.5;
	if (all(greaterThan(abs(h), 1.5 * Fk + off))) {
		bool up = k.z == k.x + k.y;
		return inMiddle(h, up) ? mix(color, up ? L.bright : L.dim, show) : color;
	}
	// Near one: exactly
	k = vec3(cellOffset(L.wI, dI), cellOffset(L.wJ, dJ), cellOffset(L.wS, dS));
	h = vec3(lineAt(L.wI, k.x, 0.5, dI), lineAt(L.wJ, k.y, 0.5, dJ), lineAt(L.wS, k.z, 0.5, dS));
	bool up = k.z == k.x + k.y;
	// The middle triangle, inside its three sides: how many pixels outside each the pixel is
	vec3 outside = (up ? vec3(h.x, h.y, -h.z) : vec3(-h.x, -h.y, h.z)) / Fk;
	float cover = clip01(0.5 - max(max(outside.x, outside.y), outside.z));
	color = mix(color, up ? L.bright : L.dim, show * cover);
	// Its outline: the middle lines, about a pixel wide
	vec3 w = clamp(vec3(OUTLINE_SKEW), OUTLINE_MIN * Fk * er_low_fine, OUTLINE_MAX * Fk * er_low_fine);
	vec3 lines = vec3(spanCover(h.x + w.x, w.x - h.x, Fk.x), spanCover(h.y + w.y, w.y - h.y, Fk.y),
			spanCover(h.z + w.z, w.z - h.z, Fk.z));
	float ink = max(max(lines.x, lines.y), lines.z);
	if (er_low_fine < 1.0) {
		ink = 1.0 - (1.0 - lines.x) * (1.0 - lines.y) * (1.0 - lines.z);
	}
	return mix(color, INK, show * ink);
}

// tileMain()'s test of a level: every pixel of the tile is clear of the middle lines (whose outlines reach 1.5
// footprints, at most 2 F in skew units, as the tile's reach is at most 2 r) and outside the middle triangle
bool tileClear(Level L, vec2 d, float F, float r, bool useCorner) {
	float far = abs(d.x) + abs(d.y) + 2.0 * r + (useCorner ? L.toCorner : 0.0);
	float m = 2.0 * ROUGH * (2.0 + far) + 2.0 * r + 3.0 * F;
	float dI = d.x - d.y * INV_ROOT3, dJ = 2.0 * INV_ROOT3 * d.y, dS = dI + dJ;
	vec3 x = vec3((L.wI.x + dI) + (L.wI.y + L.wI.z), (L.wJ.x + dJ) + (L.wJ.y + L.wJ.z),
			(L.wS.x + dS) + (L.wS.y + L.wS.z));
	vec3 k = floor(x);
	vec3 h = x - k - 0.5;
	return all(greaterThan(abs(h), vec3(m))) && !inMiddle(h, k.z == k.x + k.y);
}

vec4 foldInfo(mat3 F) {
	return vec4(0.0);
}
