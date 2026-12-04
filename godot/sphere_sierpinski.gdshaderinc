// What both Sierpinski motifs share (the add-on's sphere_sierpinski.py: defines(), their shader's constants, each the
// add-on's repr() as its make_shader() puts them in its source; the engine's sphere_sierpinski::defines(), the same
// numbers): how a level comes in as its cells grow on screen, its outlines' width, and the outlines' color. Included
// first by each layout's Sierpinski motif (sphere_carpet.gdshaderinc, sphere_gasket.gdshaderinc).
//
// The levels are layered as the stars' are: each is drawn over the coarser ones, coming in as its cells grow from
// SHOW_FROM to SHOW_FULL of the view's pixels across (showLevel()), so zooming in brings smaller shapes in on top of
// bigger ones; the outlines stay about a pixel wide at every level (OUTLINE of a cell, held between OUTLINE_MIN and
// OUTLINE_MAX of the view's pixels: outlineWidth() and the gasket's own), so a coarse level's don't swell into bands.
// The view's pixels: a lower resolution pass's are bigger (er_low_fine, sphere_head.gdshaderinc), and its levels come
// in and its outlines thin as the view's would, as the stars' lines do (the add-on's shader has none: there the
// footprint is the view's own).

const float SHOW_FROM = 4.0;
const float SHOW_FULL = 10.0;
const float OUTLINE = 0.025;
// OUTLINE in the gasket's skew coordinates, of which a triangle's height is 1
const float OUTLINE_SKEW = 0.02886751345948129;
const float OUTLINE_MIN = 0.4;
const float OUTLINE_MAX = 1.0;
const vec3 INK = vec3(0.004391442037410293, 0.00350925934958123, 0.015364215276055693);
