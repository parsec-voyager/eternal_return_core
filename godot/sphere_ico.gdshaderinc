// An icosahedron sphere map's floor, per pixel, up to its motif: the add-on's sphere shader for its second layout
// (sphere.py's fragment_source() for an icosahedron motif: SHADER_HEAD, sphere_ico.CHART_SOURCE and SHADER_HELPERS) in
// Godot's shading language, function for function under the add-on's names, for the conformal icosahedron's chart. A
// pixel's ray meets the sphere and its point is measured from the anchor scaled by N as on the cube
// (sphere_main.gdshaderinc), folded into 1/120 of the sphere (the domain between WALL0..2, where the anchor's weights
// are sorted) and turned into an offset from the folded anchor, or from the domain's corner V (an icosahedron corner)
// when nearer it, along the face's x and y (inverseDifference(): the chart backward, w = stereographic, G(T) = w^5,
// T = xi^6, every step a difference with no cancellation, in float32). Every level's motif is painted over the coarser
// ones' from that offset in the level's triangles (the motif's levelAt() and paintAt()).
//
// A floor's shader includes this, then its motif's include (sphere_ico_stars.gdshaderinc, the stars: IcoStars;
// sphere_gasket.gdshaderinc, the Sierpinski globe), then sphere_main.gdshaderinc and its pass (sphere_head.gdshaderinc
// lists the shaders). What every layout shares is included here in the add-on's order: sphere_head.gdshaderinc (the
// uniforms, which it lists, the shared defines and SHADER_HEAD) and sphere_helpers.gdshaderinc (SHADER_HELPERS);
// sphere.gdshaderinc is the cube's layout.
//
// The defines (sphere_ico.chart_defines(), the engine's sphere_ico::chart_defines(), the same numbers bit for bit) are
// written here as constants, each the add-on's repr(), as its make_shader() puts them in its source. The planet's
// image under the motif is sphere_planet.gdshaderinc's, as on the cube.
//
// Where the add-on's GLSL had to change for Godot's language (everything else is token for token):
// - the series' table a constant array (SERIES, as the cube's), not SERIES_TABLE's chain of ifs
// - the defines constants
//
// The icosahedron's rows of the uniforms (a level's rows are its motif's: its include says what they hold):
//   uRefA0..4, uRefC0..4  reference_rows() of an IcoReference: (xi~.re, xi~.im, T~.re, T~.im), (w~.re, w~.im, w.re,
//                         w.im), (n0.x, n0.y, n0.z, s0), (t, r, rho1, sigma), (scale, the Newton steps, 0, 0)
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
