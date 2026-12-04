//! A surface map's giant frames levels, those whose cells are past exact_from drone heights: drawn not as instances but
//! each as the faces of its pieces that reach a window round the camera, worked out exactly and cut to it (the add-on's
//! surface.add_levels() and parts.exact_build()). For each level: which pieces might reach the window ([`level_keys`]:
//! with the window under a share of a cell, those on the corners and sides of the cell the drone is over; else the
//! level laid out in float64 round the vertex nearest the drone, each piece against the camera); then the level's
//! pieces worked out together exactly and cut to its window ([`giant_level`]), their faces split at cubes round the
//! camera from the view's window up so that a face's part near the camera has its corners near it ([`split_shells`]).
//! Every face comes out in map units from the camera.

use crate::below::{Below, World, cell_place, nearest_point_exact};
use crate::chart::{Chart, V3};
use crate::giant::{Asked, FLOAT_ERROR, giant_level};
use crate::layout::Solids;
use crate::mesh::{Key, Mesh, Whole};
use crate::mesh_pieces::{self, Pieces};
use crate::numbers::quotient;
use crate::pieces::{Prism, Shape, split_shells};
use crate::smooth::{Stop, of_float};
use dashu::integer::IBig;
use dashu::rational::RBig;

/// A level's window under this many of its cells: the pieces on the drone's cell's corners and sides (surface.py's)
pub const QUICK_LIMIT: f64 = 0.45;
/// How much a face's Jacobian is taken to bend from where the drone is across the cells laid out (surface.py's)
pub const LOCAL_BEND: f64 = 0.1;

/// The pieces' solids as the giant levels take them (the add-on's parts.Shape): the core's shape (each kind's faces,
/// the piece each is of, its prisms), the lay-out's measures, each kind's reach in plan (a post's from its vertex, a
/// beam's across its edge) and lowest point, how far past its ends a beam reaches, a post's core (the biggest upright
/// cylinder round its vertex inside it: radius, bottom, top), and whether there are posts and beams
pub struct GiantShape {
    pub shape: Shape,
    pub solids: Solids,
    pub plan: [f64; 2],
    pub floor: [f64; 2],
    /// How far any corner of each kind is from where its distance is measured (a post's vertex, a beam's middle)
    pub reach: [f64; 2],
    pub past: f64,
    pub core: Option<(f64, f64, f64)>,
    pub posts: bool,
    pub beams: bool,
}

impl GiantShape {
    /// The map's pieces' (crate::solids)
    pub fn of(pieces: &[crate::solids::Piece]) -> GiantShape {
        let measures = crate::solids::Measures::of(pieces);
        GiantShape {
            shape: crate::solids::shape(pieces, &measures),
            solids: measures.solids(),
            plan: measures.plan,
            floor: measures.floors,
            reach: measures.reach,
            past: measures.past,
            core: measures.core,
            posts: pieces.iter().any(|p| p.kind == 0),
            beams: pieces.iter().any(|p| p.kind == 1),
        }
    }
}

/// A giant level as built for a window: its level, the window's half side (map units), its faces (corners from the
/// camera in map units, three numbers each, how many each face has, the piece each is of), none if nothing of it
/// reaches the window, and its cells' size where the drone was (map units)
#[derive(Debug, Clone)]
pub struct Level {
    pub level: i64,
    pub reach: f64,
    pub faces: Option<(Vec<f64>, Vec<i64>, Vec<i64>)>,
    pub size: f64,
}

/// What a window build takes of the map: its mesh and chart, the world (its levels, k x k a level), the point below
/// the drone, the camera (map units), the drone's height over the surface (map units) and the view's window (map
/// units: the innermost cube faces are split at)
pub struct Here<'a> {
    pub mesh: &'a Mesh,
    pub chart: &'a Chart<'a>,
    pub world: &'a World,
    pub levels: i64,
    pub k: i64,
    pub below: &'a Below,
    pub camera: V3,
    pub h: f64,
    pub view: f64,
}

/// A Jacobian's least and most stretch (surface.stretches()), or None where it's degenerate
fn stretches(a: V3, b: V3) -> Option<(f64, f64)> {
    let dot = |x: V3, y: V3| x[0] * y[0] + x[1] * y[1] + x[2] * y[2];
    let (aa, ab, bb) = (dot(a, a), dot(a, b), dot(b, b));
    let (mean, gap) = ((aa + bb) / 2.0, ((aa - bb) / 2.0).hypot(ab));
    (mean - gap > 0.0 && (mean + gap).is_finite()).then(|| ((mean - gap).sqrt(), (mean + gap).sqrt()))
}

/// How many cells round a vertex a giant level's pieces are laid out for a window and pieces reaching reach cells
/// (surface.laid_out())
fn laid_out(reach: f64) -> f64 {
    (1.5 + 1.25 * reach + 1.0).min(64.0).ceil()
}

/// The cell of a face of k sides' lattice of M cells across that (u, v) (cells, exactly) is in, with how far (u, v) is
/// from each of its corners and sides in cells of its parameters, or None off the face's cells (surface.cell_at())
#[allow(clippy::type_complexity)]
fn cell_at(
    k: usize,
    u: &RBig,
    v: &RBig,
    m: &IBig,
) -> Option<(Vec<((IBig, IBig), f64)>, Vec<((IBig, IBig), (IBig, IBig), f64)>)> {
    let last = m - IBig::ONE;
    let clamp = |x: IBig| x.max(IBig::ZERO).min(last.clone());
    let (i0, j0) = (clamp(u.floor()), clamp(v.floor()));
    let gap = |x: &RBig, at: &IBig| {
        let d = x - RBig::from(at.clone());
        quotient(d.numerator(), &IBig::from(d.denominator().clone()))
    };
    let (fa, fb) = (gap(u, &i0), gap(v, &j0));
    if !((0.0..=1.0).contains(&fa) && (0.0..=1.0).contains(&fb)) {
        return None;
    }
    let at = |x: i64, y: i64| (&i0 + IBig::from(x), &j0 + IBig::from(y));
    if k == 4 {
        let corners = [(0, 0), (0, 1), (1, 0), (1, 1)].map(|(x, y)| (at(x, y), (fa - x as f64).hypot(fb - y as f64)));
        let sides = vec![
            (at(0, 0), at(1, 0), fb),
            (at(1, 0), at(1, 1), 1.0 - fa),
            (at(0, 1), at(1, 1), 1.0 - fb),
            (at(0, 0), at(0, 1), fa),
        ];
        return Some((corners.to_vec(), sides));
    }
    // A triangle's: pointing out from (I0, J0), or back, past its diagonal (none past the long side)
    let root2 = 2f64.sqrt();
    if fa + fb <= 1.0 || &i0 + &j0 + IBig::from(2) > *m {
        if &i0 + &j0 + IBig::ONE > *m || fa + fb > 1.0 + 1e-9 {
            return None;
        }
        let (a, b, c) = (at(0, 0), at(1, 0), at(0, 1));
        let corners =
            vec![(a.clone(), fa.hypot(fb)), (b.clone(), (fa - 1.0).hypot(fb)), (c.clone(), fa.hypot(fb - 1.0))];
        let sides = vec![(a.clone(), b.clone(), fb), (b, c.clone(), (1.0 - fa - fb) / root2), (c, a, fa)];
        return Some((corners, sides));
    }
    let (a, b, c) = (at(1, 0), at(1, 1), at(0, 1));
    let corners = vec![
        (a.clone(), (fa - 1.0).hypot(fb)),
        (b.clone(), (fa - 1.0).hypot(fb - 1.0)),
        (c.clone(), fa.hypot(fb - 1.0)),
    ];
    let sides = vec![(a.clone(), b.clone(), 1.0 - fa), (b, c.clone(), 1.0 - fb), (c, a, (fa + fb - 1.0) / root2)];
    Some((corners, sides))
}

/// The camera's offset from a lattice point (face f's (I, J) of M across) in the level's own units, exactly worked out
/// and rounded once (MeshPieces.camera()): the camera in map units over rho, from the anchor's point
fn camera_from(here: &Here, f: usize, i: &IBig, j: &IBig, m: &IBig) -> Result<V3, Stop> {
    let anchor = here.world.anchor_rational(here.chart)?;
    let point = World::point_rational(here.chart, f, i, j, m)?;
    let n = RBig::from(here.world.n.clone());
    let mut out = [0.0; 3];
    for k in 0..3 {
        let gap = (&anchor[k] + of_float(here.camera[k] / here.world.rho)? / &n - &point[k]) * RBig::from(m.clone());
        out[k] = quotient(gap.numerator(), &IBig::from(gap.denominator().clone()));
    }
    Ok(out)
}

/// How far float64's rounding could take a piece's distance from the camera, in the level's own units: a piece's place
/// and size and the camera local (all from the vertex laid out round), FLOAT_ERROR of how far each is (parts.window_rows())
pub(crate) fn window_tolerance(place: V3, size: f64, local: V3) -> f64 {
    let norm = |v: V3| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    FLOAT_ERROR * (norm(place) + size + norm(local))
}

/// How far the camera (local: the level's own units from the point laid out round) is outside a laid-out piece (kind,
/// frame, size and place in the same units), negative inside: in the piece's own units, through its frame's inverse (a
/// beam's needn't be a rotation), against its kind's solids, times its size; infinite for a frame that is singular
#[allow(clippy::neg_cmp_op_on_partial_ord)]
pub(crate) fn piece_distance(shape: &Shape, kind: u8, f: [f64; 9], size: f64, place: V3, local: V3) -> f64 {
    let d = [local[0] - place[0], local[1] - place[1], local[2] - place[2]];
    let det = f[0] * (f[4] * f[8] - f[5] * f[7]) - f[1] * (f[3] * f[8] - f[5] * f[6]) + f[2] * (f[3] * f[7] - f[4] * f[6]);
    if !(det.abs() > 1e-12) {
        return f64::INFINITY;
    }
    let solve = |col: usize| {
        let mut g = f;
        for r in 0..3 {
            g[3 * r + col] = d[r];
        }
        (g[0] * (g[4] * g[8] - g[5] * g[7]) - g[1] * (g[3] * g[8] - g[5] * g[6]) + g[2] * (g[3] * g[7] - g[4] * g[6])) / det / size
    };
    let x = [solve(0), solve(1), solve(2)];
    shape.kinds[kind as usize].prisms.iter().map(|p: &Prism| p.distance(x)).fold(f64::INFINITY, f64::min) * size
}

/// Which of a level's laid-out pieces are within window (map units) of the camera (parts.window_rows()): the camera
/// local (the level's own units from the point laid out round) against each piece's solids, in its own units
pub(crate) fn window_rows(shape: &Shape, pieces: &Pieces, local: V3, window: f64) -> Vec<usize> {
    let mut rows = Vec::new();
    for (n, &kind) in pieces.kinds.iter().enumerate() {
        let (f, size, place) = (pieces.frames[n], pieces.sizes[n], pieces.places[n]);
        let distance = piece_distance(shape, kind, f, size, place, local);
        let tolerance = window_tolerance(place, size, local);
        if distance.abs() <= window / pieces.scale + tolerance {
            rows.push(n);
        }
    }
    rows
}

/// The pieces of a giant level that might reach its window (map units) round the camera, each its kind and the keys it
/// stands on (a post's vertex then its neighbors, a beam's two ends, the smaller first), in the order the add-on finds
/// them (surface.add_levels()); stretch is the drone's face's Jacobian's least and most stretch under it, whole the
/// level's whole lattice if it's kept whole
pub fn level_keys(
    here: &Here,
    giant: &GiantShape,
    level: i64,
    window: f64,
    stretch: Option<(f64, f64)>,
    whole: Option<&Whole>,
) -> Result<Vec<(i64, Vec<Key>)>, Stop> {
    let (mesh, world, below) = (here.mesh, here.world, here.below);
    let f = below.face;
    let (lo, hi) = (mesh.sigma_lo(f), mesh.sigma_hi(f));
    let spread = if lo > 0.0 { hi / lo } else { f64::INFINITY };
    let m = IBig::from(here.k).pow(level.max(0) as usize);
    let per_cell =
        if lo > 0.0 { (here.k as f64).powf((level - here.levels) as f64) / (world.rho * lo) } else { f64::INFINITY };
    let (w, hh) = (window * per_cell, here.h * per_cell);
    let furthest = giant.plan[0].max(giant.plan[1]).max(giant.past);
    let reach = w + furthest * spread;
    let (u, v) = cell_place(here.levels, here.k, (&below.base.0, &below.base.1), below.d, level)
        .ok_or_else(|| Stop::Bad("the point below's place isn't finite".into()))?;
    let mut found: Vec<(i64, Vec<Key>)> = Vec::new();
    let mut add = |kind: i64, keys: Vec<Key>| {
        if !found.iter().any(|(k, x)| *k == kind && *x == keys) {
            found.push((kind, keys));
        }
    };
    let sorted = |a: Key, b: Key| if b < a { vec![b, a] } else { vec![a, b] };
    let cell = if reach <= QUICK_LIMIT { cell_at(mesh.sides(f), &u, &v, &m) } else { None };
    if let Some((corners, sides)) = cell {
        // Edge pieces start above the floor (an arch's springing): a drone lower than that by the window, none (not
        // "<=": a NaN height keeps them, as the add-on's "not >")
        #[allow(clippy::neg_cmp_op_on_partial_ord)]
        let edges = giant.beams && !(giant.floor[1] > hh + w);
        for ((i, j), d) in corners {
            if d > reach {
                continue;
            }
            let key = mesh.key(f, &i, &j, &m);
            let deep = giant
                .core
                .is_some_and(|(radius, bottom, top)| d * spread + w < radius && bottom + w < 0.0 && hh + w < top);
            let around: Vec<Key> = mesh.neighbors(&key, &m).into_iter().map(|(nb, ..)| nb).collect();
            if giant.posts && !deep {
                add(0, std::iter::once(key.clone()).chain(around.iter().cloned()).collect());
            }
            if edges {
                for nb in &around {
                    add(1, sorted(key.clone(), nb.clone()));
                }
            }
        }
        if edges {
            for ((i0, j0), (i1, j1), d) in sides {
                if d <= w + giant.plan[1] * spread {
                    add(1, sorted(mesh.key(f, &i0, &j0, &m), mesh.key(f, &i1, &j1, &m)));
                }
            }
        }
        return Ok(found);
    }
    // The window a fair share of a cell (or the point below off its face's cells): every piece near the vertex nearest
    // it, laid out in float64 (first as far as the Jacobian where the drone is says the window reaches, and as far as
    // the face's bounds say only if a piece in the window is by the edge of that), against the camera
    let (i, j) = nearest_point_exact(mesh.sides(f), &u, &v, &m);
    let center = (f, i, j, m);
    let radius = laid_out(reach);
    let nearer = match stretch {
        Some((least, most)) => {
            let (lo, hi) = (least * (1.0 - LOCAL_BEND), most * (1.0 + LOCAL_BEND));
            laid_out(
                window * (here.k as f64).powf((level - here.levels) as f64) / (world.rho * lo) + furthest * hi / lo,
            )
        }
        None => radius,
    };
    let local = camera_from(here, center.0, &center.1, &center.2, &center.3)?;
    let lay = |cells: f64| {
        mesh_pieces::laid(
            mesh,
            here.chart,
            world,
            here.levels,
            here.k,
            level,
            &center,
            cells,
            &giant.solids,
            giant.posts,
            giant.beams,
            whole,
        )
    };
    let mut chosen = None;
    if nearer < radius {
        let (pieces, laid) = lay(nearer)?;
        let rows = window_rows(&giant.shape, &pieces, local, window);
        if !reaches_edge(&pieces, &laid, &rows, nearer) {
            chosen = Some((pieces, laid, rows));
        }
    }
    let (pieces, laid, rows) = match chosen {
        Some(found) => found,
        None => {
            let (pieces, laid) = lay(radius)?;
            let rows = window_rows(&giant.shape, &pieces, local, window);
            (pieces, laid, rows)
        }
    };
    for row in rows {
        let mut keys: Vec<Key> = laid.piece_rows(row).into_iter().map(|r| laid.near.key(r)).collect();
        let kind = pieces.kinds[row] as i64;
        if kind == 1 {
            keys.sort();
        }
        add(kind, keys);
    }
    Ok(found)
}

/// Whether any of rows, pieces laid out round a vertex out to radius cells, is within a cell and a half of the edge of
/// what's laid out (its lattice's inner points): the window may go on past them (surface.reaches_edge())
fn reaches_edge(pieces: &Pieces, laid: &mesh_pieces::Laid, rows: &[usize], radius: f64) -> bool {
    if rows.is_empty() {
        return false;
    }
    let norm = |v: V3| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let edge = laid.inner.iter().map(|&r| norm(laid.near.places[r])).fold(f64::NEG_INFINITY, f64::max);
    if laid.inner.is_empty() {
        return true;
    }
    let out = rows.iter().map(|&r| norm(pieces.places[r]) + pieces.sizes[r]).fold(f64::NEG_INFINITY, f64::max);
    out > edge - 1.5 * edge / radius.max(1.0)
}

/// The least and most stretch of the drone's face's Jacobian under it (at its place in the mesh's own parameters:
/// surface.face_stretch()), None where it's degenerate (or on a smooth chart, for now)
pub fn stretch_under(here: &Here) -> Option<(f64, f64)> {
    let below = here.below;
    match (here.chart, cell_place(here.levels, here.k, (&below.base.0, &below.base.1), below.d, 0)) {
        (Chart::Flat(flat), Some((u, v))) => {
            let float = |x: &RBig| quotient(x.numerator(), &IBig::from(x.denominator().clone()));
            let (a, b) = flat.jacobian(below.face, float(&u), float(&v));
            stretches(a, b)
        }
        _ => None,
    }
}

/// Giant levels built for the camera, each in its window ((level, window, cells' size): map units), as the add-on's
/// add_levels() and exact_build() build them: wholes gives a level's whole lattice if it's kept whole
pub fn build(
    here: &Here,
    giant: &GiantShape,
    windows: &[(i64, f64, f64)],
    wholes: &dyn Fn(i64) -> Option<std::sync::Arc<Whole>>,
) -> Result<Vec<Level>, Stop> {
    let stretch = stretch_under(here);
    let foot = Solids { edge_top: 0.0, meet: 0.0, ..giant.solids };
    let mut out = Vec::with_capacity(windows.len());
    for &(level, window, size) in windows.iter().rev() {
        let whole = wholes(level);
        let pieces = level_keys(here, giant, level, window, stretch, whole.as_deref())?;
        let mut faces = None;
        if !pieces.is_empty() {
            let m = IBig::from(here.k).pow(level.max(0) as usize);
            let camera = here.camera.map(|x| x / here.world.rho);
            let asked = Asked { m: &m, pieces: &pieces, camera, foot: &foot, window, float_within: 0.0 };
            let found = giant_level(here.mesh, here.chart, here.world, &giant.shape, &asked)?;
            if !found.sizes.is_empty() {
                // Split at the cubes from the view's window up, so a face's part near the camera has its corners near
                faces = Some(if here.view < window {
                    let (corners, sizes, of) =
                        split_shells(&found.corners, &found.sizes, here.view, window).map_err(|e| Stop::Bad(e.0))?;
                    let index = of.iter().map(|&o| found.index[o as usize]).collect();
                    (corners, sizes, index)
                } else {
                    (found.corners, found.sizes, found.index)
                });
            }
        }
        out.push(Level { level, reach: window, faces, size });
    }
    out.reverse();
    Ok(out)
}
