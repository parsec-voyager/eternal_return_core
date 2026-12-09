//! The 3D frames' pieces laid out on a level's lattice points near a vertex, as the add-on's `parts.LaidOut.lay_out()`
//! lays them out: a vertex piece (a post) on each point within the reach, its size the mean distance to its
//! neighbors, upright on its normal and turned toward its first neighbor, stretched down to the floor where the
//! surface falls away under it; an edge piece (a beam) along each edge between them, its ends stood on their posts'
//! axes at their posts' own scales. What every lattice's frames are made of, a mesh's ([`crate::mesh`]) and a
//! substitution map's ([`crate::near`]): a few thousand pieces a build, each a handful of products.

use crate::chart::V3;
use crate::numbers::numpy_sum;

/// An edge piece's ends' normals are folded back when their mean is shorter than this (174 degrees apart): it's
/// stood rigid on the first one's (the add-on's parts.FOLDED_BACK)
pub const FOLDED_BACK: f64 = 0.05;
/// A vertex piece's foot reaches this much further down than the floor falls away under its edge (parts.FOOT_ROOM)
pub const FOOT_ROOM: f64 = 1.1;

/// What a lay-out can't take: arrays that don't fit, a middle that isn't among the inner points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadLayout(pub String);

/// The pieces' solids as a lay-out needs them (the add-on's parts.Shape): a vertex piece's top and lowest point
/// (heights[0], floor[0]) and how far it reaches in plan (plan[0]), an edge piece's top (heights[1]), and the height
/// edge pieces meet their posts at (meet)
#[derive(Debug, Clone, Copy)]
pub struct Solids {
    pub vertex_top: f64,
    pub vertex_low: f64,
    pub vertex_plan: f64,
    pub edge_top: f64,
    pub meet: f64,
}

/// A level's pieces as laid out: each vertex piece's size, frame (axes as columns: x, y, z, row-major as numpy has
/// a (3, 3) array) and place (its vertex, moved down its normal where it's stretched to the floor); which of them is
/// the middle's; each edge piece's ends' sizes over its length (edge_scales), frame, place (by its first vertex),
/// length, up (its ends' normals' mean) and top.
#[derive(Debug, Clone)]
pub struct Layout {
    pub sizes: Vec<f64>,
    pub frames: Vec<[f64; 9]>,
    pub places: Vec<V3>,
    pub middle: usize,
    pub edge_scales: Vec<[f64; 2]>,
    pub edge_frames: Vec<[f64; 9]>,
    pub edge_places: Vec<V3>,
    pub edge_lengths: Vec<f64>,
    pub edge_ups: Vec<V3>,
    pub edge_tops: Vec<f64>,
    /// How far each edge piece is bent to follow the floor between its posts (edge_bend()): its middle's lift, in
    /// its own z units (its posts' sizes), the parabola 4 x (1 - x) along it times this
    pub edge_bends: Vec<f64>,
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scaled(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

/// a over k, each coordinate divided (as numpy divides: not times its inverse, which can round the other way)
fn divided(a: V3, k: f64) -> V3 {
    [a[0] / k, a[1] / k, a[2] / k]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm(a: V3) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Axes as the columns of a (3, 3) array, row-major
fn columns(x: V3, y: V3, z: V3) -> [f64; 9] {
    [x[0], y[0], z[0], x[1], y[1], z[1], x[2], y[2], z[2]]
}

/// v made perpendicular to unit axis and unit; where v is along axis, the coordinate axis furthest from it, made so
/// (the add-on's parts.perpendicular())
pub fn perpendicular(v: V3, axis: V3) -> V3 {
    let mut out = sub(v, scaled(axis, dot(v, axis)));
    let mut length = norm(out);
    // (Not more than 1e-9 of v's length: along it; a NaN too)
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    if !(length > 1e-9 * norm(v)) {
        let k = (0..3).fold(0, |best, k| if axis[k].abs() < axis[best].abs() { k } else { best });
        let mut other = [0.0; 3];
        other[k] = 1.0;
        out = sub(other, scaled(axis, dot(other, axis)));
        length = norm(out);
    }
    divided(out, length)
}

/// How much a vertex piece is stretched along its up, about its top, for its foot to reach the floor where the
/// surface falls away under its edge by its plan reach times slope (the add-on's parts.foot_stretch())
pub fn foot_stretch(solids: &Solids, slope: f64) -> f64 {
    let (top, low) = (solids.vertex_top, solids.vertex_low);
    let foot = -solids.vertex_plan * slope * FOOT_ROOM;
    if foot < low && top > low { (top - foot) / (top - low).max(1e-300) } else { 1.0 }
}

/// An edge piece's frame (axes as columns), place and length (the add-on's parts.edge_frames()): the affine map
/// from its own units (x from its first vertex to its second, y across and z up in its ends' posts' sizes) that, at
/// the height meet, stands each of its ends on its post's axis at that post's own scale (scales: each end's post's
/// size over the edge's length)
pub fn edge_frame(start: V3, end: V3, up_start: V3, up_end: V3, meet: f64, scales: [f64; 2]) -> ([f64; 9], V3, f64) {
    let along = sub(end, start);
    let length = norm(along);
    let mean = [up_start[0] + up_end[0], up_start[1] + up_end[1], up_start[2] + up_end[2]];
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    let folded = !(norm(mean) > 2.0 * FOLDED_BACK);
    let (a_start, a_end) = (scaled(up_start, scales[0]), scaled(up_end, scales[1]));
    let (mut turn, mut z) = (sub(a_end, a_start), scaled([a_start[0] + a_end[0], a_start[1] + a_end[1], a_start[2] + a_end[2]], 0.5));
    if folded {
        // Where the surface folds back on itself between the ends: rigid on the first one's
        turn = [0.0; 3];
        z = scaled(perpendicular(up_start, divided(along, length)), scales[0]);
    }
    let x = [along[0] / length + meet * turn[0], along[1] / length + meet * turn[1], along[2] / length + meet * turn[2]];
    let mut y = cross(z, x);
    let mut across = norm(y);
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    if !(across > 1e-9 * norm(z) * norm(x)) {
        // Up along the edge: any way across it
        y = perpendicular(z, divided(x, norm(x)));
        across = 1.0;
    }
    y = scaled(y, 0.5 * (scales[0] + scales[1]) / across);
    let place = sub(start, scaled(turn, 0.5 * meet * length));
    (columns(x, y, z), place, length)
}

/// How far an edge piece must bend, its middle lifted (its own z units: frame's z column times length), to stand as
/// high over the floor all along as at its ends: where the floor bows like a bowl between its posts, a straight
/// piece's middle stood off it, the gap a share of the piece's length (some 8% on a smooth knot's coarsest level: the
/// user's, 8 December 2026, "one of the frames is hovering above the floor"; asked, "bend with the floor"); where it
/// bulges, the middle sank into it. The floor's middle off the chord between the two points, along their normals'
/// mean: a circle's through them with those normals, (n_end - n_start) . (end - start) / 8 (positive where it bulges,
/// as a sphere's, negative in a bowl), the same from any distance (the piece's own shape). None where the floor
/// folds back between the ends.
pub fn edge_bend(start: V3, end: V3, up_start: V3, up_end: V3, frame: &[f64; 9], length: f64) -> f64 {
    let mean = [up_start[0] + up_end[0], up_start[1] + up_end[1], up_start[2] + up_end[2]];
    let z = [frame[2], frame[5], frame[8]];
    let (m, zn) = (norm(mean), norm(z));
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    if !(m > 2.0 * FOLDED_BACK) || !(zn > 0.0) || !(length > 0.0) {
        return 0.0;
    }
    let sag = dot(sub(up_end, up_start), sub(end, start)) / 8.0;
    let bend = sag * dot(mean, z) / (m * zn * zn * length);
    if bend.is_finite() { bend } else { 0.0 }
}

/// The pieces on lattice points (places points, normals normals): a vertex piece on each of inner (rows), its
/// neighbors' rows in neighbors (width a point, -1 for none: the first is its x axis, and a -1 there stands for the
/// last point, as numpy indexes), stretched to the floor by slopes (each point's, see foot_stretch(); none on a
/// sphere); an edge piece along each of edges (pairs of rows, inner ones); middle the row of the vertex they're round
/// (the add-on's parts.LaidOut.lay_out())
#[allow(clippy::too_many_arguments)]
pub fn lay_out(
    points: &[V3],
    normals: &[V3],
    inner: &[usize],
    neighbors: &[i64],
    width: usize,
    edges: &[[usize; 2]],
    middle: usize,
    slopes: Option<&[f64]>,
    solids: &Solids,
) -> Result<Layout, BadLayout> {
    let count = points.len();
    if normals.len() != count || neighbors.len() != count * width || width == 0 || count == 0 {
        return Err(BadLayout(format!("{count} points, {} normals, {} neighbors of {width}", normals.len(), neighbors.len())));
    }
    if slopes.is_some_and(|s| s.len() != count) || inner.iter().chain(edges.iter().flatten()).any(|&r| r >= count) {
        return Err(BadLayout("slopes or rows that don't fit the points".into()));
    }
    let row = |r: i64| -> usize { if r < 0 { (count as i64 + r).max(0) as usize } else { r as usize } };
    let (mut sizes, mut frames, mut places) = (Vec::with_capacity(inner.len()), Vec::with_capacity(inner.len()), Vec::with_capacity(inner.len()));
    let mut size_of = vec![0.0; count];
    for &r in inner {
        let around = &neighbors[r * width..(r + 1) * width];
        // (A missing neighbor counts as 0 at the point it stands in for: numpy's sum over all of them, in its order)
        let gaps: Vec<f64> = around.iter().map(|&nb| if nb >= 0 { norm(sub(points[nb as usize], points[r])) } else { 0.0 }).collect();
        let valid = around.iter().filter(|&&nb| nb >= 0).count();
        let size = numpy_sum(&gaps) / valid.max(1) as f64;
        let up = normals[r];
        let x = perpendicular(sub(points[row(around[0])], points[r]), up);
        frames.push(columns(x, cross(up, x), up));
        places.push(points[r]);
        sizes.push(size);
        size_of[r] = size;
    }
    // Stretched to the floor, if any is (along z about the top: z' = top + (z - top) stretch)
    if let Some(slopes) = slopes {
        let stretches: Vec<f64> = inner.iter().map(|&r| foot_stretch(solids, slopes[r])).collect();
        if stretches.iter().any(|&k| k != 1.0) {
            for (t, &r) in inner.iter().enumerate() {
                let stretch = stretches[t];
                for c in [2, 5, 8] {
                    frames[t][c] *= stretch;
                }
                let (k, up) = ((1.0 - stretch) * solids.vertex_top * sizes[t], normals[r]);
                places[t] = [places[t][0] + k * up[0], places[t][1] + k * up[1], places[t][2] + k * up[2]];
            }
        }
    }
    let middle = inner.iter().position(|&r| r == middle).ok_or_else(|| BadLayout("the middle isn't an inner point".into()))?;
    let mut layout = Layout {
        sizes,
        frames,
        places,
        middle,
        edge_scales: Vec::with_capacity(edges.len()),
        edge_frames: Vec::with_capacity(edges.len()),
        edge_places: Vec::with_capacity(edges.len()),
        edge_lengths: Vec::with_capacity(edges.len()),
        edge_ups: Vec::with_capacity(edges.len()),
        edge_tops: Vec::with_capacity(edges.len()),
        edge_bends: Vec::with_capacity(edges.len()),
    };
    for &[i, j] in edges {
        let length = norm(sub(points[j], points[i]));
        let scales = [size_of[i] / length, size_of[j] / length];
        let (frame, place, length) = edge_frame(points[i], points[j], normals[i], normals[j], solids.meet, scales);
        let mean = [normals[i][0] + normals[j][0], normals[i][1] + normals[j][1], normals[i][2] + normals[j][2]];
        layout.edge_scales.push(scales);
        layout.edge_frames.push(frame);
        layout.edge_places.push(place);
        layout.edge_lengths.push(length);
        layout.edge_ups.push(divided(mean, norm(mean)));
        layout.edge_tops.push(solids.edge_top * 0.5 * (scales[0] + scales[1]));
        layout.edge_bends.push(edge_bend(points[i], points[j], normals[i], normals[j], &frame, length));
    }
    Ok(layout)
}
