// A planet under a sphere map's motif (the add-on's planet.py: PLANET_SOURCE), what floorColor() starts from where the
// map has one (uPlanet.x, the plan's on_planet; else uBase): per pixel, the pyramid's level whose texels are about a
// pixel across (by the pixel's footprint in longitude and latitude, the bigger, so nothing shimmers), blended with the
// next finer one by how far between them it is (trilinear), each sampled bilinearly from its tile, a tile's border
// texel meeting its neighbor's. A tile that isn't loaded falls back to a coarser one; level 0 is always loaded. Past
// the finest level the texels just grow, and the motif's levels come in over them (the plan starts them at the
// handoff). Included by sphere_main.gdshaderinc (every floor's shader and tile pass: the tile pass reads none of it).
//
// The tiles: ErSphere's (crates/godot/src/planet.rs), which loads the ones the view needs. The rows
// (sphere_head.gdshaderinc) and samplers:
//   uPlanet      1 where the sphere's surface is the planet, n (N = 2^n units), log2 of level 0's texels per radian
//                plus the level bias, the finest level
//   uPlanetGrid  level 0's tile columns and rows, the tile size T, the atlas's slots
//   planetAtlas  the tiles, a layer a slot, each T + 2 texels square (its T x T and a texel of its neighbors' all
//                round), sRGB, rows from the south
//   planetPages  the page table: PAGE x PAGE entries a level, the levels' squares one above the other, a tile's at its
//                (column, row) mod PAGE: (slot, column, row, 1) if it's in, checked against the tile wanted
//
// Where it parts from the add-on's: the atlas is a texture array, a tile a layer (Godot updates a texture a layer at a
// time), so a slot is a layer to fetch, not a square of one texture; and its tests' debug colors are left out.

const int PAGE = 64;
const float POLE_GUARD = 0.05;

uniform sampler2DArray planetAtlas : filter_nearest, repeat_disable;
uniform sampler2D planetPages : filter_nearest, repeat_disable;

vec3 srgbToLinear(vec3 c) {
	return mix(c / 12.92, pow((c + 0.055) / 1.055, vec3(2.4)), step(0.04045, c));
}

// The planet's color at level-0 texel coordinates uv0 (from longitude -180 and the south pole) from level k's tile
// there, if it's loaded (the page table's): bilinear, the tile's border texel meeting its neighbor's
bool planetLevel(int k, vec2 uv0, out vec3 color) {
	color = vec3(0.0);
	float T = uPlanetGrid.z;
	vec2 uv = uv0 * exp2(float(k));
	vec2 tile = floor(uv / T);
	vec2 local = uv - tile * T;
	int columns = int(uPlanetGrid.x + 0.5) << k;
	int rows = int(uPlanetGrid.y + 0.5) << k;
	int c = int(tile.x) % columns;
	if (c < 0) {
		c += columns;
	}
	int r = int(tile.y);
	// At the north pole itself uv is the top edge, the last row's top
	if (r >= rows) {
		local.y += T * float(r - (rows - 1));
		r = rows - 1;
	}
	if (r < 0) {
		local.y = 0.0;
		r = 0;
	}
	vec4 page = texelFetch(planetPages, ivec2(c % PAGE, r % PAGE + PAGE * k), 0);
	if (page.w < 0.5 || int(page.y + 0.5) != c || int(page.z + 0.5) != r) {
		return false;
	}
	int slot = int(page.x + 0.5);
	int size = int(T + 0.5) + 2;
	// The tile's own texel p is its stored texel p + 1 (the border), and texel centers are at + 0.5
	vec2 q = clamp(local + 0.5, vec2(0.0), vec2(T + 1.0));
	vec2 q0 = floor(q);
	vec2 f = q - q0;
	ivec2 i0 = ivec2(q0);
	ivec2 i1 = min(i0 + 1, ivec2(size - 1));
	vec3 c00 = srgbToLinear(texelFetch(planetAtlas, ivec3(i0, slot), 0).rgb);
	vec3 c10 = srgbToLinear(texelFetch(planetAtlas, ivec3(i1.x, i0.y, slot), 0).rgb);
	vec3 c01 = srgbToLinear(texelFetch(planetAtlas, ivec3(i0.x, i1.y, slot), 0).rgb);
	vec3 c11 = srgbToLinear(texelFetch(planetAtlas, ivec3(i1, slot), 0).rgb);
	color = mix(mix(c00, c10, f.x), mix(c01, c11, f.x), f.y);
	return true;
}

// The level whose texels are a pixel across (minus the bias), fractional: from the pixel's steps dm1, dm2 (units, so
// radians times N), their longitude and latitude, the bigger
float planetLevelAt(vec3 nn, vec3 dm1, vec3 dm2) {
	float rxy = max(length(nn.xy), POLE_GUARD);
	float lon1 = (nn.x * dm1.y - nn.y * dm1.x) / (rxy * rxy), lon2 = (nn.x * dm2.y - nn.y * dm2.x) / (rxy * rxy);
	// Along the meridian, the step's part across the equator's plane over cos(lat)
	float lat1 = (dm1.z - nn.z * dot(nn, dm1)) / rxy, lat2 = (dm2.z - nn.z * dot(nn, dm2)) / rxy;
	float F = max(max(abs(lon1), abs(lon2)), max(abs(lat1), abs(lat2)));
	return uPlanet.y - log2(max(F, 1.0e-30)) - uPlanet.z;
}

// The planet under the pixel at the sphere's normal nn, its steps dm1, dm2 (surfaceOffset()'s)
vec3 planetColor(vec3 nn, vec3 dm1, vec3 dm2) {
	float lon = atan(nn.y, nn.x);
	float lat = atan(nn.z, length(nn.xy));
	float tau = uPlanetGrid.x * uPlanetGrid.z / (2.0 * PI);
	vec2 uv0 = vec2(lon + PI, lat + HALF_PI) * tau;
	float finest = uPlanet.w;
	float level = clamp(planetLevelAt(nn, dm1, dm2), 0.0, finest);
	int k0 = int(floor(level));
	float f = level - float(k0);
	vec3 color;
	int k = k0;
	while (k > 0 && !planetLevel(k, uv0, color)) {
		k--;
	}
	if (k == 0) {
		planetLevel(0, uv0, color);
	}
	vec3 finer;
	bool blended = k == k0 && f > 0.0 && float(k0) < finest && planetLevel(k0 + 1, uv0, finer);
	if (blended) {
		color = mix(color, finer, f);
	}
	return color;
}
