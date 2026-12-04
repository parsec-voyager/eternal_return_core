// A sphere map's floor's main pass, whatever its layout and motif (the add-on's sphere shader's main(),
// sphere_main.gdshaderinc's floorColor()), drawn by a quad over the whole view: each pixel's ray meets the sphere or the
// pixel is left to the sky,
// and its depth is the sphere's there (the add-on's write_depth), so frames and the HUD order against it and the
// screen's fog (fog.gdshader, from the depth) covers it as it does a mesh. The headset's fog is its own, as every
// material's (fog.gdshaderinc), in place of the add-on's fogged(); the Earth's air (the add-on's tiles3d.FOG_SOURCE)
// isn't here. The quad: any mesh whose vertices' x and y span -1 to 1 (a QuadMesh of size 2), never culled (a custom
// AABB or extra_cull_margin), on a node whose place doesn't matter. A floor's shader (sphere.gdshader, the cube's
// stars'; sphere_head.gdshaderinc lists them all) includes its layout's include, its motif's and
// sphere_main.gdshaderinc, then this.
//
// The lower resolution pass (ErSphere's, as the Mandelbrot floor's): the same shader on a quad in a SubViewport of its
// own, at a share of the view's pixels, seen by a camera where the view's is (a headset's: between its eyes, through
// a lens wide enough for both), its picture the floor's color before the headset's fog (the view's levels, their thin
// lines as faint as the view's: sphere_head.gdshaderinc's er_low_fine), its alpha 1 where its rays met the sphere and 0
// where they didn't. The main pass then still meets the sphere itself at every pixel (one ray, cheap),
// so its depth and its fog are its own, and takes the color from where the low pass's camera saw that same point
// (lowColor()): not from where the pixel is on the screen, so one picture serves both eyes and a head that turned a
// little since. Where the picture has nothing for the point (outside it, or next to a texel past the sphere's limb)
// the pixel is drawn here, every level walked.

#include "res://fog.gdshaderinc"

// The tile pass's picture (sphere_tile_pass.gdshaderinc: uTiles.zw tiles for each eye, side by side), read only if
// uTiles says there is one
uniform sampler2D tileMask : filter_nearest, repeat_disable;

// The depth the sphere is drawn at under 3D tiles, behind everything (uMotif.z): the add-on's BEHIND_DEPTH, 0.9999995
// of the way to the far plane, with Godot's depth, which runs from 1 at the near plane to 0 at the far
const float BEHIND_DEPTH = 0.0000005;

// The lower resolution pass: er_low_mode 0, none (every pixel drawn here); 1, this pass takes its colors from the low
// pass's picture er_low where it has them (lowColor()); 2, this is the low pass (no headset fog: the main pass's own)
uniform int er_low_mode = 0;
uniform sampler2D er_low : filter_linear, repeat_disable;
// The low pass's camera: a world point's offset from its place er_low_eye to its clip space (its projection times its
// view's turn alone: the offset is taken first, between two places near each other, so float32 keeps it however far
// both are from the world's origin)
uniform mat4 er_low_from_eye;
uniform vec3 er_low_eye;

varying vec2 ndc;

// The low pass's color for the point the pixel's ray meets the sphere at (at: view space, from the middle between the
// eyes; inv_view: the fragment's INV_VIEW_MATRIX), where the low pass's camera saw it, filtered between its texels;
// false where this pass doesn't read it, the point is outside its picture or within half a texel of its edge, or a
// texel next to it is past the sphere's limb (its alpha 0, which the filter mixes in): the pixel is drawn here then.
// Near the limb a point may be just out of the low camera's sight, seen from a headset's eye beside it, and take the
// sphere's color in front of it: a hairline, the eyes being so near each other.
bool lowColor(vec3 at, mat4 inv_view, out vec3 color) {
	color = vec3(0.0);
	if (er_low_mode != 1) {
		return false;
	}
	vec4 clip = er_low_from_eye * vec4(mat3(inv_view) * at + (inv_view[3].xyz - er_low_eye), 1.0);
	if (!(clip.w > 0.0)) {
		return false;
	}
	// (a picture's rows run down, clip space's up)
	vec2 uv = vec2(clip.x, -clip.y) / clip.w * 0.5 + 0.5;
	vec2 margin = 0.5 / vec2(textureSize(er_low, 0));
	if (any(lessThan(uv, margin)) || any(greaterThan(uv, 1.0 - margin))) {
		return false;
	}
	vec4 low = textureLod(er_low, uv, 0.0);
	color = low.rgb;
	return low.a > 0.999;
}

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

	// The low pass's color for the point, or the pixel's own
	vec3 color;
	if (!lowColor(at, INV_VIEW_MATRIX, color)) {
		vec3 m, dm1, dm2, nn;
		surfaceOffset(view, dir, t, m, dm1, dm2, nn);
		// The levels the pixel's tile may have lines of (tileMain()), if there's a tile pass, the pixel is in one of its
		// tiles (tileOf()) and its picture is as big as uTiles says (a frame it was resized for is drawn without it)
		ivec2 texel;
		bool every = !tileOf(view, VIEW_INDEX, dir, t, VIEWPORT_SIZE, texel);
		uvec4 words = uvec4(0u);
		if (!every) {
			ivec2 size = textureSize(tileMask, 0);
			every = texel.x >= size.x || size.y != int(uTiles.w + 0.5);
			if (!every) {
				words = tileWords(texelFetch(tileMask, texel, 0));
			}
		}
		color = floorColor(m, dm1, dm2, nn, words, every);
	}
	// The headset's fog (the screen's is drawn over the view from this depth): each channel's light times its share
	// left, plus the air, as the screen's; not on the low pass's picture, whose colors get the fog where they're shown
	if (er_low_mode != 2 && er_fog_in_materials && er_fog_distance > 0.0) {
		ErFog fog = er_fog_at(at, INV_VIEW_MATRIX);
		color = color * fog.left + fog.air;
	}
	ALBEDO = color;
}
