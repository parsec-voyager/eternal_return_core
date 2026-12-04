// A cube sphere map's floor, per pixel, up to its motif: the add-on's sphere shader (its sphere.py: SHADER_HEAD,
// CUBE_CHART_SOURCE and SHADER_HELPERS) in Godot's shading language, function for function under the add-on's names,
// for the cube's chart. A pixel's ray meets the sphere (rayHit()), its point is measured from the anchor scaled by N
// (surfaceOffset()), folded into the chart's domain and turned into an offset from the folded anchor, or from the
// cube's corner when nearer it (chartOf(), inverseDifference(): Rancic's conformal cube backward, every step a
// difference with no cancellation, in float32), then every level's motif is painted over the coarser ones' from that
// offset in the level's cells (the motif's levelAt() and paintAt()).
//
// A floor's shader includes this, then its motif's include (sphere_cube_stars.gdshaderinc, the stars: CubeStars;
// sphere_carpet.gdshaderinc, the binary carpet), then sphere_main.gdshaderinc and its pass (sphere_head.gdshaderinc
// lists the shaders). What every layout shares is included here in the add-on's order: sphere_head.gdshaderinc (the
// uniforms, which it lists, the shared defines and SHADER_HEAD) and sphere_helpers.gdshaderinc (SHADER_HELPERS);
// sphere_ico.gdshaderinc is the icosahedron's layout.
//
// The planet's image under the motif (planet.py's planetColor()) is sphere_planet.gdshaderinc's, which
// sphere_main.gdshaderinc includes for both layouts. Left out: the lower resolution pass scaled up (COMPOSITE) and the
// Earth's air (tiles3d.FOG_SOURCE's fogged(): the pass's fog is fog.gdshaderinc's).
//
// The cube's rows of the uniforms (a level's rows are its motif's: its include says what they hold):
//   uRefA0..4, uRefC0..4  reference_rows() of a Reference: (z0.re, z0.im, Z0.re, Z0.im), (v0.re, v0.im, w0.re, w0.im),
//                         (n0.x, n0.y, n0.z, s0), (t, r, rho1, sigma), (scale, the Newton steps, 0, 0)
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
