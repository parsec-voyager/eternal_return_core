// What both layouts' star motifs share (the add-on's sphere.py: star_defines()'s constants and STAR_HELPERS, which each
// star motif's paint_source() puts before its own): their lines in cell units and their colors, a star's colors by its
// parity, and the finest level they draw. Included first by each layout's stars (sphere_cube_stars.gdshaderinc,
// sphere_ico_stars.gdshaderinc); the Sierpinski motifs have none of it (they say how fine a level shows themselves).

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

// ----- STAR_HELPERS -----

vec3 squareColor(int p) {
	return p == 0 ? SQUARE0 : p == 1 ? SQUARE1 : p == 2 ? SQUARE2 : SQUARE3;
}

vec3 tipColor(int p) {
	return p == 0 ? TIP0 : p == 1 ? TIP1 : p == 2 ? TIP2 : TIP3;
}

// Whether a level is too fine to draw for a pixel of footprint F (its cells): its star's outline under FINEST_PIXELS
// of the view's pixels (er_low_fine: the lower resolution pass draws the view's levels)
bool tooFine(float F) {
	return RING < FINEST_PIXELS * F * er_low_fine;
}
