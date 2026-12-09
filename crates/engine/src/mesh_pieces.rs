//! A surface map's 3D frames level, built round one of its lattice points, for a host that has no Python (the add-on's
//! surface.MeshPieces, MeshLocalPieces and parts.LaidOut.lay_out() in one call): the lattice point nearest the point
//! below the drone ([`lattice_point`]), the level's lattice near it ([`Mesh::near`]), the pieces laid out on it
//! ([`lay_out`]: a post on each inner point, a beam or arch on each edge between them), and the point's place in the map,
//! exactly from the world's anchor. Each piece comes out in the level's own units (the mesh's times M) from the point
//! built round, so a host draws a level as instances placed by one transform, whatever the map's depth.

use crate::below::{Below, World, cell_place, nearest_point_exact};
use crate::chart::{Bilinear, Chart, V3};
use crate::layout::{BadLayout, Solids, lay_out};
use crate::mesh::{Mesh, Whole};
use crate::smooth::Stop;
use dashu::integer::IBig;

/// A whole level's radius (cells) for [`Mesh::near`]: past any mesh's own extent, so every point of the level is in
/// (a whole level is a few thousand points at most: the add-on's LevelLattice); its face grids stop at the faces' sides
pub(crate) const WHOLE_RADIUS: f64 = 1e9;

/// A level's pieces: posts first (kind 0), then beams (kind 1), each a place, up, size, frame (axes as columns, times
/// nothing: the size is apart; row-major), how high it reaches (its top, in its sizes) and the point its distance is
/// measured from, all in the level's own units from the lattice point built round; that point in the map (origin, map
/// units of the world it was built in) and map units an own unit (scale); and the point's own frame (place, up and
/// cell: the post on it's).
#[derive(Debug, Clone)]
pub struct Pieces {
    pub level: i64,
    pub radius: f64,
    pub origin: V3,
    pub scale: f64,
    pub places: Vec<V3>,
    pub ups: Vec<V3>,
    pub sizes: Vec<f64>,
    pub frames: Vec<[f64; 9]>,
    pub kinds: Vec<u8>,
    pub tops: Vec<f64>,
    /// Each piece's bend to follow the floor (layout::edge_bend(): a beam's middle lifted, its own z units; 0 for a
    /// post), as many as the pieces or none (none bent)
    pub bends: Vec<f64>,
    pub distance_points: Vec<V3>,
    pub center: (V3, V3, f64),
}

/// The point of a level's lattice nearest the point below (the add-on's Below.lattice_point()): its face, (I, J) and
/// M (the level's cells across a face, k^level), in a world of so many levels, k x k a level
pub fn lattice_point(mesh: &Mesh, below: &Below, levels: i64, k: i64, level: i64) -> Option<(usize, IBig, IBig, IBig)> {
    if level < 0 {
        return None;
    }
    let m = IBig::from(k).pow(level as usize);
    let (u, v) = cell_place(levels, k, (&below.base.0, &below.base.1), below.d, level)?;
    let (i, j) = nearest_point_exact(mesh.sides(below.face), &u, &v, &m);
    Some((below.face, i, j, m))
}

/// A level-n cell's size at face f's point (I, J) of the world's level (the point below's base, or the anchor), in map
/// units (the add-on's surface.level_cell()): the geometric mean of the face's Jacobian's columns there; zero or not
/// finite where a face folds flat
pub fn level_cell(chart: &Bilinear, world: &World, f: usize, i: &IBig, j: &IBig) -> f64 {
    let (a, b, _w) = chart.frame(f, i, j, &world.n);
    let norm = |v: V3| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    world.rho * (norm(a) * norm(b)).sqrt()
}

/// Whether a level of M cells across is kept whole (the add-on's surface.is_whole()): built whole once, it stays as
/// the drone moves
pub fn is_whole(mesh: &Mesh, m: &IBig, global_points: f64) -> bool {
    let m = crate::numbers::int_float(m);
    mesh.len() as f64 * m * m <= global_points
}

/// Level `level`'s pieces round its lattice point (face, I, J of M across: [`lattice_point`]) out to radius cells
/// (infinite: the whole level), in a world of so many levels, k x k a level; posts if `posts`, beams if `beams`, laid
/// out for the solids. A level kept whole ([`is_whole`]) is given its whole lattice ([`Mesh::whole`], made once) and its
/// points are picked from it, as the add-on's are, every island and every point within reach in a straight line;
/// another's are found by walking the faces from the point.
#[allow(clippy::too_many_arguments)]
pub fn build(
    mesh: &Mesh,
    chart: &Chart,
    world: &World,
    levels: i64,
    k: i64,
    level: i64,
    center: &(usize, IBig, IBig, IBig),
    radius: f64,
    solids: &Solids,
    posts: bool,
    beams: bool,
    whole: Option<&Whole>,
) -> Result<Pieces, Stop> {
    laid(mesh, chart, world, levels, k, level, center, radius, solids, posts, beams, whole).map(|(pieces, _)| pieces)
}

/// The lattice a level's pieces were laid out on ([`build`]): its points (their keys: Near::key()), its inner points'
/// rows in order (the posts', in turn) and the edges' rows (the beams'), for what each piece stands on
pub struct Laid {
    pub near: crate::mesh::Near,
    pub inner: Vec<usize>,
    pub edges: Vec<[usize; 2]>,
    pub posts: usize,
}

impl Laid {
    /// The lattice rows piece row stands on (parts.LaidOut.piece_rows()): a post's point then its neighbors, a beam's
    /// two ends
    pub fn piece_rows(&self, row: usize) -> Vec<usize> {
        if row < self.posts {
            let r = self.inner[row];
            let width = self.near.width;
            let around =
                self.near.neighbors[r * width..(r + 1) * width].iter().filter(|&&n| n >= 0).map(|&n| n as usize);
            std::iter::once(r).chain(around).collect()
        } else {
            self.edges[row - self.posts].to_vec()
        }
    }
}

/// [`build`], with the lattice it laid the pieces out on
#[allow(clippy::too_many_arguments)]
pub fn laid(
    mesh: &Mesh,
    chart: &Chart,
    world: &World,
    levels: i64,
    k: i64,
    level: i64,
    center: &(usize, IBig, IBig, IBig),
    radius: f64,
    solids: &Solids,
    posts: bool,
    beams: bool,
    whole: Option<&Whole>,
) -> Result<(Pieces, Laid), Stop> {
    let (f, i, j, m) = center;
    let key = mesh.key(*f, i, j, m);
    let reach = if radius.is_finite() { radius } else { WHOLE_RADIUS };
    let near = match whole {
        Some(whole) => whole.near(mesh, chart, m, &key, reach)?,
        None => mesh.near(chart, m, &key, reach)?,
    };
    let inner: Vec<usize> = near.inner.iter().enumerate().filter(|(_, inside)| **inside).map(|(r, _)| r).collect();
    let edges: Vec<[usize; 2]> = near.edges.iter().map(|e| [e[0].max(0) as usize, e[1].max(0) as usize]).collect();
    let slopes = posts.then_some(&near.slopes[..]);
    let laid = lay_out(
        &near.places,
        &near.normals,
        &inner,
        &near.neighbors,
        near.width,
        &edges,
        near.center_row,
        slopes,
        solids,
    )
    .map_err(|BadLayout(why)| Stop::Bad(why))?;
    let mut out = Pieces {
        level,
        radius,
        origin: world.offset_at(chart, *f, i, j, m)?.map(|x| world.rho * x),
        scale: world.rho * (k as f64).powf((levels - level) as f64),
        places: Vec::new(),
        ups: Vec::new(),
        sizes: Vec::new(),
        frames: Vec::new(),
        kinds: Vec::new(),
        tops: Vec::new(),
        bends: Vec::new(),
        distance_points: Vec::new(),
        center: (near.places[inner[laid.middle]], near.normals[inner[laid.middle]], laid.sizes[laid.middle]),
    };
    if posts {
        for (n, &r) in inner.iter().enumerate() {
            out.places.push(laid.places[n]);
            out.ups.push(near.normals[r]);
            out.sizes.push(laid.sizes[n]);
            out.frames.push(laid.frames[n]);
            out.kinds.push(0);
            out.tops.push(solids.vertex_top);
            out.bends.push(0.0);
            out.distance_points.push(near.places[r]);
        }
    }
    if beams {
        for (n, e) in edges.iter().enumerate() {
            let (a, b) = (near.places[e[0]], near.places[e[1]]);
            out.places.push(laid.edge_places[n]);
            out.ups.push(laid.edge_ups[n]);
            out.sizes.push(laid.edge_lengths[n]);
            out.frames.push(laid.edge_frames[n]);
            out.kinds.push(1);
            out.tops.push(laid.edge_tops[n]);
            // (only where the floor curves between lattice points: a smooth chart's; a flat-faced mesh's floor is
            // flat between its creases, and a post on a crease has the two faces' normals' mean, which bent beams
            // where nothing bows)
            out.bends.push(if chart.flat() { 0.0 } else { laid.edge_bends[n] });
            out.distance_points.push([0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1]), 0.5 * (a[2] + b[2])]);
        }
    }
    let laid =
        Laid { near, inner, edges, posts: if posts { out.kinds.iter().filter(|&&k| k == 0).count() } else { 0 } };
    Ok((out, laid))
}
