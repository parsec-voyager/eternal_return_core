// A sphere map's tile pass, whatever its layout and motif (sphere_main.gdshaderinc's tileMain(): the add-on's shader
// with MASK): for each tile of TILE x TILE pixels of the main pass, which levels the main pass has to walk there. Drawn
// by a canvas item over the whole of a SubViewport of its own, one texel a tile, each of the main pass's eyes' tiles
// side by side (uTiles.zw tiles an eye, the screen's one or the headset's left eye's first), before the main pass reads
// it (sphere_pass.gdshaderinc's tileOf()). A tile shader (sphere_tiles.gdshader, the cube's stars';
// sphere_head.gdshaderinc lists them all) includes its layout's include, its motif's and sphere_main.gdshaderinc, then
// this.
//
// The picture: a SubViewport's HDR picture (use_hdr_2d), half floats a channel on every renderer that has it (Forward+
// and Mobile), written as is (blend_disabled; a canvas item's color isn't tone mapped, nor converted). A half float
// keeps every whole number from -2048 to 2048 exactly, so each channel holds 12 levels' bits, its whole number b (0 to
// 4095) written as b - 2048: 48 levels in r, g, b and a, all MAX_LEVELS (tileWords() reads them back).
//
// The tile drawn is the texel's own place in the picture (FRAGCOORD), and the main pass fetches that same texel
// (texelFetch()), so which way a renderer's rows run doesn't matter; the tile's pixels' rays are those of the view the
// host worked out for that eye (er_tile_view()): a canvas has no camera of its own.

void fragment() {
	ivec2 texel = ivec2(FRAGCOORD.xy);
	int across = max(int(uTiles.z + 0.5), 1);
	int eye = min(texel.x / across, TILE_VIEWS - 1);
	vec4 bits = tileMain(er_tile_view(eye), vec2(float(texel.x - eye * across), float(texel.y)));
	COLOR = bits - 2048.0;
}
