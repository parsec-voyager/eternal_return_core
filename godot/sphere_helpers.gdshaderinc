// What every motif paints with (the add-on's sphere.py: SHADER_HELPERS): a line's cover of a pixel, a pixel's cell and
// its exact place from a line. Included by a layout's include after its chart (sphere_head.gdshaderinc says in which
// order); the stars' own helpers (STAR_HELPERS) are sphere_stars.gdshaderinc.

// ----- SHADER_HELPERS -----

float clip01(float x) { return clamp(x, 0.0, 1.0); }

// A band's cover of a pixel of footprint F: its share of the footprint, times its width over the footprint, so a line
// thinner than a pixel fades (as the view's pixel would see it: er_low_fine, 1 but in the lower resolution pass)
float band(float loEdge, float hiEdge, float F, float halfWidth) {
	F = max(F, 1.0e-30);
	return clip01((min(0.5 * F, loEdge) + min(0.5 * F, hiEdge)) / F) * clip01(2.0 * halfWidth / (F * er_low_fine));
}

// band() and spanCover() for F already kept from 0, and its reciprocal
float bandScaled(float loEdge, float hiEdge, float F, float invF, float halfWidth) {
	return clip01((min(0.5 * F, loEdge) + min(0.5 * F, hiEdge)) * invF) * clip01(2.0 * halfWidth * invF / er_low_fine);
}

float spanScaled(float low, float high, float F, float invF) {
	return clip01((min(0.5 * F, low) + min(0.5 * F, high)) * invF);
}

float spanCover(float low, float high, float F) {
	F = max(F, 1.0e-30);
	return clip01((min(0.5 * F, low) + min(0.5 * F, high)) / F);
}

// cellOffset() and lineAt() take hi - (k + f), exact, through OPAQUE_ONE (a uniform 1) before adding the pixel's
// offset d: a compiler with fast math (Metal's) is free to make (hi - (k + f)) + d into (hi + d) - (k + f), which rounds
// d to hi's precision (2^-24 of a cell). On a coarse level whose line crosses a view a few millionths of a cell wide,
// that smears the line over a hundred pixels.

// The pixel's cell from the reference's (an integer), exactly near the cells' edges
float cellOffset(vec3 w, float d) {
	float k = floor(w.x + d + w.y + w.z);
	float x0 = ((((w.x - k) * OPAQUE_ONE) + d) + w.y) + w.z;
	if (x0 < 0.0) { k -= 1.0; }
	else if (x0 >= 1.0) { k += 1.0; }
	return k;
}

// The pixel's own cell's coordinate minus a line's f: hi - (k + f) is exact for f with few bits, then the rest
float lineAt(vec3 w, float k, float f, float d) {
	return ((((w.x - (k + f)) * OPAQUE_ONE) + d) + w.y) + w.z;
}
