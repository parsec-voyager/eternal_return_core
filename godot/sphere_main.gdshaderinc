// What every layout's floor is drawn by (the add-on's sphere.py: SHADER_MAIN's functions): a pixel's ray to the sphere
// (rayHit()), its point measured from the anchor (surfaceOffset()), folded into the chart's domain and taken through the
// layout's chart (chartOf(): the layout's walls, inverseDifference() and foldInfo()), then the motif's levels painted
// over the base, coarse to fine (floorColor(): the motif's levelAt(), tooFine() and paintAt()); and the tile pass
// (tileMain(): the motif's tileClear()). Included by every floor's shader after its layout's include and its motif's,
// before its pass (sphere_head.gdshaderinc says in which order, and lists the shaders).
//
// What differs from the add-on's, and why:
// - A pixel's ray is the view's own (ErView, er_view()), not uRayMatrix's: the headset draws two eyes in one pass, each
//   with its own projection, so the rays' matrix is worked out in the shader from Godot's per-eye matrices and
//   uMapFromWorld (the add-on's to_map()'s inverse, which it multiplied into uRayMatrix). rayHit() and surfaceOffset()
//   take the view; uPixelSize is the view's too.
// - The add-on's main() is the pass's fragment() (sphere_pass.gdshaderinc): its painting, from the chart to the
//   sunlight, is floorColor() here. tileMain() returns its bits instead of writing them, tileHas() reads them.
// - The tile pass is drawn by a canvas (sphere_tile_pass.gdshaderinc), which has no camera: tileMain() is given the
//   tile it draws (its texel's place in the picture, not its clip coordinates) and the view to work it out in
//   (er_tile_view(): the host's rows for each of the main pass's eyes), and its bits are 12 levels a channel, 48 in
//   all, not 16 in each of three: its picture is half floats (a SubViewport's HDR picture), which keep whole numbers
//   only to 2048. The main pass finds its pixel's tile by where the point the pixel sees is in that view (tileOf()),
//   not by its own clip coordinates: the pixel's own tile on a screen, and still the right one in a headset whose head
//   turned a little after the host looked.
// - tileMain() spreads a tile's footprints by the layout's FOLD_SPREAD too: a fold across one of the icosahedron's
//   walls turns a pixel's steps by 60 degrees, more than SPREAD allows for (the cube's folds don't).
// - Under the motif, a planet's image where the map has one (sphere_planet.gdshaderinc's planetColor(), the add-on's
//   PLANET source, which its shader compiles only into the passes that paint: here every pass has it, and a map
//   without a planet never calls it).

#include "res://sphere_planet.gdshaderinc"

// ----- SHADER_MAIN -----

// A view's rays in map coordinates: a pixel at clip coordinates at looks along rays * vec3(at, 1) (the add-on's
// uRayMatrix) from camera (uCamera's place, moved to the eye drawn), a pixel's step being pixel in clip coordinates
// (uPixelSize)
struct ErView {
	mat3 rays;
	vec3 camera;
	vec2 pixel;
	// The eye's place from uCamera's (map units): 0 on a screen
	vec3 eye;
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
	er_v.eye = from_view * eye_offset;
	er_v.camera = uCamera.xyz + er_v.eye;
	er_v.pixel = 2.0 / viewport_size;
	return er_v;
}

// The view the tile pass works out the tiles of the main pass's view eye (VIEW_INDEX: 0 on a screen) in, the host's
// rows for it (er_tile_rows), its pixels the main pass's (uTiles.xy)
ErView er_tile_view(int eye) {
	int base = TILE_ROWS * clamp(eye, 0, TILE_VIEWS - 1);
	vec4 r0 = er_tile_rows[base];
	vec4 r1 = er_tile_rows[base + 1];
	vec4 r2 = er_tile_rows[base + 2];
	ErView er_v;
	er_v.rays = mat3(r0.xyz, r1.xyz, r2.xyz);
	er_v.eye = vec3(r0.w, r1.w, r2.w);
	er_v.camera = uCamera.xyz + er_v.eye;
	er_v.pixel = 2.0 / uTiles.xy;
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
// corner where the chart's stretch grows without bound) every level is walked. Bits: 12 levels in each of r, g, b and
// a, as whole numbers to 4095 (sphere_tile_pass.gdshaderinc says how its picture keeps them; the add-on's had 16 in
// each of r, g and b, in RGBA32F). view: the one the tiles are worked out in, its pixel the main pass's
// (er_tile_view()); tile: which one, from the view's bottom left (the main pass's clip coordinates at -1, -1).
vec4 tileMain(ErView view, vec2 tile) {
	vec2 size = uTiles.xy;
	vec2 at = ((tile + 0.5) * TILE) / size * 2.0 - 1.0;
	vec4 every = vec4(4095.0);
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
		return every;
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
			return every;
		}
		stretch = max(stretch, max(length(dm1j) / length(dm1), length(dm2j) / length(dm2)));
	}
	if (stretch > 1.5) {
		return every;
	}
	vec2 g1, g2;
	bool useCorner;
	vec4 info;
	vec3 mf;
	vec2 dz = chartOf(m, dm1, dm2, g1, g2, useCorner, info, mf);
	float reach = (0.5 * TILE) * (length(dm1) + length(dm2)) * stretch;
	vec3 toCorner = mf - uCornerOffset.xyz;
	if (dot(toCorner, toCorner) < 16.0 * reach * reach) {
		return every;
	}
	float spread = SPREAD * stretch;
	// A footprint's spread: a pixel across a wall from the middle has its steps turned by the fold, its footprint along
	// the cells' axes up to FOLD_SPREAD more or less (the layout's: the place's spread r takes both axes already)
	float footprintSpread = spread * FOLD_SPREAD;
	vec4 bits = vec4(0.0);
	int levels = int(uBase.w);
	for (int i = 0; i < levels; i++) {
		Level L = levelAt(i, useCorner);
		float kappa = useCorner ? L.t0.y : L.t0.x;
		vec2 d = kappa * dz;
		float Fx = abs(kappa) * (abs(g1.x) + abs(g2.x));
		float Fy = abs(kappa) * (abs(g1.y) + abs(g2.y));
		// Every pixel of the tile is past its finest level (the main pass's break)
		if (tooFine(max(Fx, Fy) / footprintSpread)) {
			break;
		}
		float r = (0.5 * TILE) * (Fx + Fy) * spread;
		if (!tileClear(L, d, max(Fx, Fy) * footprintSpread, r, useCorner)) {
			// (a shifted 1, not exp2(): exact on every GPU)
			float bit = float(1 << (i % 12));
			if (i < 12) { bits.x += bit; }
			else if (i < 24) { bits.y += bit; }
			else if (i < 36) { bits.z += bit; }
			else { bits.w += bit; }
		}
	}
	return bits;
}

// The tile of the tile pass's picture a main pass's pixel is in, found by where the point it sees (its view's ray dir,
// t along it: rayHit()'s) is in the view the tile pass worked out its eye's tiles in (er_tile_view(eye)): on a screen
// that view is the one drawn, so it's the pixel's own tile; in a headset whose head turned a little after the host
// looked (the view drawn is the headset's latest), the tile whose square holds the point, whose bits are as good for it.
// The texel (the eye's tiles are side by side, the left eye's first), or false where there's no tile pass, the point is
// in none of its tiles, or its pixels aren't this pass's (viewport_size, uTiles.xy): every level is walked there.
bool tileOf(ErView view, int eye, vec3 dir, float t, vec2 viewport_size, out ivec2 texel) {
	texel = ivec2(0);
	if (uTiles.z < 0.5 || any(greaterThan(abs(viewport_size - uTiles.xy), vec2(0.5)))) {
		return false;
	}
	ErView tiles = er_tile_view(eye);
	int base = TILE_ROWS * clamp(eye, 0, TILE_VIEWS - 1);
	mat3 back = mat3(er_tile_rows[base + 3].xyz, er_tile_rows[base + 4].xyz, er_tile_rows[base + 5].xyz);
	// The point from the tiles' eye (the eyes' places apart first, both small), then back to clip coordinates
	vec3 q = back * ((view.eye - tiles.eye) + t * dir);
	if (!(q.z > 0.0)) {
		return false;
	}
	vec2 tile = floor((q.xy / q.z * 0.5 + 0.5) * uTiles.xy / TILE);
	if (any(lessThan(tile, vec2(0.0))) || any(greaterThanEqual(tile, uTiles.zw))) {
		return false;
	}
	texel = ivec2(tile) + ivec2(clamp(eye, 0, TILE_VIEWS - 1) * int(uTiles.z + 0.5), 0);
	return true;
}

// A tile's bits from its texel of the tile pass's picture (each channel's whole number b as b - 2048: see
// sphere_tile_pass.gdshaderinc)
uvec4 tileWords(vec4 texel) {
	return uvec4(clamp(texel + 2048.5, vec4(0.0), vec4(4095.5)));
}

// Whether a tile's bits (tileWords()) have level i
bool tileHas(uvec4 words, int i) {
	uint word = i < 12 ? words.x : i < 24 ? words.y : i < 36 ? words.z : words.w;
	return ((word >> uint(i % 12)) & 1u) != 0u;
}

// The floor's color at a pixel the view's ray hit (the add-on's main(), from its surfaceOffset() to its sunlight):
// every level the tile pass left it (words: its tile's bits, see tileHas(); every: no tile pass, every level walked)
// painted over uBase, or over the planet where it's under the levels drawn (uPlanet.x), coarse to fine, then a little
// sunlight, so the globe reads as round. m, dm1, dm2 and nn are surfaceOffset()'s. The planet's level is the view's
// pixel's (the lower resolution pass's pixel's steps times er_low_fine): the tiles loaded are the view's.
vec3 floorColor(vec3 m, vec3 dm1, vec3 dm2, vec3 nn, uvec4 words, bool every) {
	vec2 g1, g2;
	bool useCorner;
	vec4 info;
	vec3 mf;
	vec2 dz = chartOf(m, dm1, dm2, g1, g2, useCorner, info, mf);
	vec3 color = uPlanet.x > 0.5 ? planetColor(nn, dm1 * er_low_fine, dm2 * er_low_fine) : uBase.rgb;
	// The times the pixel's been cut out above the levels drawn (a Sierpinski motif's count, Plan.base_cuts): a level
	// the tile pass leaves out cuts out none of its pixels
	float cuts = uMotif.x;
	int levels = int(uBase.w);
	for (int i = 0; i < levels; i++) {
		if (!every && !tileHas(words, i)) {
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
