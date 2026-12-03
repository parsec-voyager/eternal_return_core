// A sphere map's floor (sphere.gdshaderinc's, which says how it goes: the add-on's sphere shader's main pass), drawn
// by a quad over the whole view: each pixel's ray meets the sphere or the pixel is left to the sky, and its depth is
// the sphere's there (the add-on's write_depth), so frames and the HUD order against it and the screen's fog
// (fog.gdshader, from the depth) covers it as it does a mesh. The headset's fog is its own, as every material's
// (fog.gdshaderinc), in place of the add-on's fogged(); the Earth's air (the add-on's tiles3d.FOG_SOURCE) isn't here.
// The quad: any mesh whose vertices' x and y span -1 to 1 (a QuadMesh of size 2), never culled (a custom AABB or
// extra_cull_margin), on a node whose place doesn't matter.
shader_type spatial;
render_mode unshaded, cull_disabled, depth_draw_always, fog_disabled, shadows_disabled;

#include "res://sphere.gdshaderinc"
#include "res://fog.gdshaderinc"

// The tile pass's picture (sphere_tiles.gdshader, uTiles.zw tiles), read only if uTiles says there is one
uniform sampler2D tileMask : filter_nearest, repeat_disable;

// The depth the sphere is drawn at under 3D tiles, behind everything (uMotif.z): the add-on's BEHIND_DEPTH, 0.9999995
// of the way to the far plane, with Godot's depth, which runs from 1 at the near plane to 0 at the far
const float BEHIND_DEPTH = 0.0000005;

varying vec2 ndc;

void vertex() {
	// The whole view, whatever the camera
	ndc = VERTEX.xy;
	POSITION = vec4(VERTEX.xy, 1.0, 1.0);
}

void fragment() {
	// The pixel's ray, in map coordinates
	mat3 view_rays = er_view_rays(INV_PROJECTION_MATRIX, EYE_OFFSET);
	ErView view = er_view(view_rays, INV_VIEW_MATRIX, EYE_OFFSET, VIEWPORT_SIZE);
	vec3 dir;
	float t;
	if (!rayHit(view, ndc, dir, t)) {
		discard;
	}
	// Where it meets the sphere, in view space (from the middle between the eyes, as VERTEX is), and its depth
	vec3 at = EYE_OFFSET + t * (view_rays * vec3(ndc, 1.0));
	vec4 clip = PROJECTION_MATRIX * vec4(at, 1.0);
	float depth = clip.z / clip.w;
	if (depth < 0.0) {
		discard;
	}
	// Under 3D tiles, behind everything: the sphere only fills where no tile is drawn yet
	DEPTH = uMotif.z > 0.5 ? min(depth, BEHIND_DEPTH) : depth;

	vec3 m, dm1, dm2, nn;
	surfaceOffset(view, dir, t, m, dm1, dm2, nn);
	// The levels the pixel's tile may have lines of (tileMain()), if there's a tile pass
	bool every = uTiles.z < 0.5;
	vec3 mask = vec3(0.0);
	if (!every) {
		ivec2 tile = ivec2(floor((ndc * 0.5 + 0.5) * uTiles.xy / TILE));
		mask = texelFetch(tileMask, clamp(tile, ivec2(0), ivec2(uTiles.zw) - 1), 0).rgb;
	}
	vec3 color = floorColor(m, dm1, dm2, nn, mask, every);
	// The headset's fog (the screen's is drawn over the view from this depth): each channel's light times its share
	// left, plus the air, as the screen's
	if (er_fog_in_materials && er_fog_distance > 0.0) {
		ErFog fog = er_fog_at(at, INV_VIEW_MATRIX);
		color = color * fog.left + fog.air;
	}
	ALBEDO = color;
}
