//! A substitution map's giant frames levels, those whose cells are past what instancing can draw: each as the faces of
//! its pieces that reach a window round the camera, worked out for the camera and cut to it (the add-on's
//! parts_substitution `add_levels_job()`, `giant_levels_pieces()`, `levels_pieces()` and `giant_faces()`, then
//! parts.exact_build()). For each level: its tiles as the kept levels have them ([`Levels::level`], cut down to the
//! window round the foot if much wider), its pieces laid out round the corner nearest the foot out to the window's reach
//! ([`sub_pieces::lay`]), those within the window of the camera ([`window_rows`]: the camera put in the pieces' own units
//! from that corner, rounded once from exact numbers), and each one's faces worked out for the camera and cut to the
//! window ([`pieces::giant_pieces`]): in float64 where its rounding is well under the drone's height ([`EXACT_SHARE`]),
//! exactly past that ([`giant::ring_level`]: each corner's point in Q(sqrt 5), the camera's offset from it with as many
//! bits as the depth needs). Every face comes out in map units from the camera, split at cubes round it from the view's
//! window up, as a cells map's are ([`mesh_giants`]).

use crate::below::Below;
use crate::centers::centers;
use crate::chart::V3;
use crate::giant::{RingAsked, ring_level};
use crate::keep::{self, FLOAT_N, exact_point_on};
use crate::kept::Kept;
use crate::layout::foot_stretch;
use crate::levels::{Here, Levels, Map, SLACK, TRIM_MIN, under};
use crate::mesh_giants::{GiantShape, Level, window_rows, window_tolerance};
use crate::near;
use crate::numbers::Q5;
use crate::pieces::{Cameras, Faces, Given, giant_pieces, split_shells};
use crate::smooth::{Stop, of_float};
use crate::sub_pieces::{self, Built, NO_CORNERS};
use dashu::integer::IBig;
use dashu::rational::RBig;
use std::collections::BTreeMap;

/// A piece is worked out in float64 where float64 would put it off by less than this share of the drone's height (the
/// add-on's parts.EXACT_SHARE: float64 places a point to about FLOAT_ERROR of its distance from where it's measured from)
pub const EXACT_SHARE: f64 = 1e-7;

/// What a window build is asked: each giant level's window and its cells' size where the drone is (map units: (level,
/// window, size), in the order they're given back), the camera (map units), the drone's height over the surface (map
/// units) and the view's window (map units: the innermost cube faces are split at)
pub struct Ask<'a> {
    pub windows: &'a [(i64, f64, f64)],
    pub camera: V3,
    pub h: f64,
    pub view: f64,
}

/// A kept level cut down to the window round the foot if it's much wider, as a copy of its own (the add-on's
/// SubstitutionLattice.trimmed(): a kept level is never changed, only replaced)
fn trimmed(map: &Map, here: &Here, world: &keep::World, below: &Below, kept: &Kept, foot: V3, window: f64) -> Result<Kept, Stop> {
    let mut tiles = kept.clone();
    let keep = window * SLACK;
    if tiles.tiles.len() > TRIM_MIN && tiles.window > map.overbuilt * keep {
        let seen = if here.levels >= FLOAT_N { Some(centers(map.mesh, map.chart, map.faces, world, &under(below), foot, keep)?) } else { None };
        let none = BTreeMap::new();
        tiles.keep_near(map.rule, map.chart, map.faces, world, seen.as_ref().map_or(&none, |found| &found.seen), keep, foot)?;
    }
    Ok(tiles)
}

/// One group of a level's pieces (rows of its layout, all in float64 or all exact) as the arrays the pieces take: kind,
/// how many corners each stands on, which corners (rows of the lattice), a post's stretch (not a number for a beam) and
/// a beam's ends' scales
struct Group {
    kinds: Vec<i64>,
    counts: Vec<i64>,
    on: Vec<usize>,
    first: Vec<usize>,
    stretch: Vec<f64>,
    scales: Vec<f64>,
}

fn group(built: &Built, giant: &GiantShape, rows: &[usize]) -> Group {
    let (pieces, laid) = (&built.pieces, &built.laid);
    let mut out = Group { kinds: Vec::new(), counts: Vec::new(), on: Vec::new(), first: Vec::new(), stretch: Vec::new(), scales: Vec::new() };
    for &row in rows {
        let stands = laid.piece_rows(row);
        out.kinds.push(pieces.kinds[row] as i64);
        out.counts.push(stands.len() as i64);
        out.first.push(stands[0]);
        if pieces.kinds[row] == 0 {
            out.stretch.push(foot_stretch(&giant.solids, laid.near.slopes[stands[0]]));
            out.scales.extend([0.0, 0.0]);
        } else {
            out.stretch.push(f64::NAN);
            out.scales.extend(laid.edge_scales[row - laid.posts]);
        }
        out.on.extend(stands);
    }
    out
}

/// The faces of a level's pieces `rows` that reach the window, worked out for the camera: first those float64 is enough
/// for, then the rest exactly (the add-on's giant_faces(); [`Faces::corners`] from the camera, map units)
#[allow(clippy::too_many_arguments)]
fn level_faces(
    map: &Map, here: &Here, giant: &GiantShape, built: &Built, tiles: &Kept, floats: &[usize], exact: &[usize], local: V3, camera: &[RBig; 3], ask: &Ask,
    window: f64,
) -> Result<Faces, Stop> {
    let (pieces, laid) = (&built.pieces, &built.laid);
    let near = &laid.near;
    let mut found = Faces::default();
    let bad = |error: crate::pieces::BadPiece| Stop::Bad(error.0);
    let flat = |values: &[V3]| -> Vec<f64> { values.iter().flatten().copied().collect() };
    if !floats.is_empty() {
        let g = group(built, giant, floats);
        let (mut points, mut normals, mut relative) = (Vec::new(), Vec::new(), Vec::new());
        let mut start = 0;
        for (n, &count) in g.counts.iter().enumerate() {
            let first = laid.points[g.first[n]];
            for &r in &g.on[start..start + count as usize] {
                points.push((0..3).map(|k| laid.points[r][k] - first[k]).collect::<Vec<f64>>());
                normals.push(near.normals[r]);
            }
            relative.push([local[0] - first[0], local[1] - first[1], local[2] - first[2]]);
            start += count as usize;
        }
        let points: Vec<f64> = points.concat();
        let given = Given { kind: &g.kinds, counts: &g.counts, points: &points, normals: &flat(&normals), stretch: &g.stretch, scales: &g.scales };
        let faces = giant_pieces(&giant.shape, &given, &Cameras::Float { relative: &flat(&relative), scale: pieces.scale }, window).map_err(bad)?;
        append(&mut found, faces);
    }
    if !exact.is_empty() {
        let g = group(built, giant, exact);
        let d = tiles.d;
        // Enough bits of sqrt 5: a point's a + b sqrt 5 has a and b about LAMBDA^2d (its ring point's coefficients, times
        // LAMBDA^-d's), cancelling to the mesh's size, and the drone is 2^-n h of the mesh's units (h map units, rho about 1)
        let grown = (2.0 * d as f64 * map.rule.log_loop / std::f64::consts::LN_2) as i64;
        let height_bits = (-ask.h.max(1e-300).log2()) as i64;
        let bits = (grown + here.levels + height_bits.max(0) + 128).max(0) as usize;
        let roots: BTreeMap<i64, _> = tiles.roots.iter().map(|(&f, root)| (f, root.tau.clone())).collect();
        let corners: Vec<(i64, [i64; 4])> = g.on.iter().map(|&r| (near.copy_face[r], near.copy_rel[r])).collect();
        let normals = flat(&g.on.iter().map(|&r| near.normals[r]).collect::<Vec<V3>>());
        let asked = RingAsked {
            d,
            roots: &roots,
            kind: &g.kinds,
            counts: &g.counts,
            corners: &corners,
            normals: &normals,
            stretch: &g.stretch,
            scales: &g.scales,
            camera,
            bits,
            window,
            rho: here.world.rho,
            n: &here.world.n,
        };
        append(&mut found, ring_level(map.rule, &map.faces.frames, map.chart, &giant.shape, &asked)?);
    }
    Ok(found)
}

fn append(into: &mut Faces, more: Faces) {
    into.corners.extend(more.corners);
    into.sizes.extend(more.sizes);
    into.index.extend(more.index);
    into.row.extend(more.row);
}

/// The camera (map units) in the mesh's units, exactly: the anchor's point plus its offset (floats, over rho) over N
fn camera_exact(map: &Map, here: &Here, camera: V3) -> Result<[RBig; 3], Stop> {
    let anchor = here.world.anchor_rational(map.chart)?;
    let n = RBig::from(here.world.n.clone());
    let mut out = [RBig::ZERO, RBig::ZERO, RBig::ZERO];
    for k in 0..3 {
        out[k] = &anchor[k] + of_float(camera[k] / here.world.rho)? / &n;
    }
    Ok(out)
}

/// The camera in a level's own units from the corner its pieces are laid out round, both exactly, rounded once (the
/// add-on's SubstitutionPieces.camera())
fn camera_from_corner(map: &Map, tiles: &Kept, corner: (i64, [i64; 4]), camera: &[RBig; 3]) -> Result<V3, Stop> {
    let (f, rel) = corner;
    let root = tiles.roots.get(&f).ok_or_else(|| Stop::Bad(format!("no root for face {f}")))?;
    let z = map.rule.ring.add(&root.tau, &rel.map(IBig::from));
    let at = exact_point_on(map.rule, map.chart, &map.faces.frames, tiles.d, f, &z)?;
    let grow = map.rule.q_grow(tiles.d);
    Ok([0, 1, 2].map(|k| Q5::new(&camera[k] - &at[k].a, -at[k].b.clone()).mul(&grow).float()))
}

/// A giant level as built: its faces ([`Level`]), how many of its pieces reach the window, and how many of those were
/// worked out in float64 (the rest exactly)
#[derive(Debug, Clone)]
pub struct Giant {
    pub level: Level,
    pub reaching: usize,
    pub floats: usize,
}

/// The giant levels' pieces for the camera, one [`Giant`] a window asked (in their order): `faces` None where nothing of
/// the level reaches its window, or the level has no corner near the foot (the add-on leaves it out too). `below` is the
/// point below the drone; first the kept levels are cut to hold the windows round its foot (the add-on's
/// kept_levels() in the tick), then each level's pieces are made as above. On a smooth chart any call may stop at what
/// the chart needs given: the call is made again.
pub fn build(map: &Map, lattice: &near::Mesh, levels: &Levels, here: &Here, below: &Below, giant: &GiantShape, ask: &Ask) -> Result<Vec<Giant>, Stop> {
    let mut out = Vec::with_capacity(ask.windows.len());
    if ask.windows.is_empty() {
        return Ok(out);
    }
    let world = keep::World::of(here.world, map.chart, here.levels)?;
    let foot = below.foot.map(|x| x * here.world.rho);
    let view = ask.windows.iter().map(|w| w.1).fold(f64::INFINITY, f64::min);
    let finest = ask.windows.iter().map(|w| w.0).max().unwrap_or(0);
    let need = |d: i64| ask.windows.iter().find(|w| w.0 == d).map_or(view, |w| w.1);
    levels.kept_levels(map, here, below, finest, foot, &need, None)?;
    let camera = camera_exact(map, here, ask.camera)?;
    let reach_cells = giant.plan[0].max(giant.plan[1]).max(giant.past).max(giant.reach[0].max(giant.reach[1]));
    for &(d, window, cell) in ask.windows {
        let mut made = Giant { level: Level { level: d, reach: window, faces: None, size: cell }, reaching: 0, floats: 0 };
        let kept = levels.level(map, here, d)?.ok_or_else(|| Stop::Bad(format!("level {d} isn't kept")))?;
        let mut tiles = trimmed(map, here, &world, below, &kept, foot, window)?;
        let radius = (1.5 + 1.25 * window / cell + reach_cells).ceil();
        let built = match sub_pieces::lay(map, lattice, &world, &mut tiles, foot, radius, &giant.solids, giant.posts, giant.beams) {
            Ok(built) => built,
            Err(Stop::Bad(why)) if why.starts_with(NO_CORNERS) => {
                out.push(made);
                continue;
            }
            Err(other) => return Err(other),
        };
        let local = camera_from_corner(map, &tiles, built.corner, &camera)?;
        let rows = window_rows(&giant.shape, &built.pieces, local, window);
        let (mut floats, mut exact) = (Vec::new(), Vec::new());
        for &row in &rows {
            let p = &built.pieces;
            let tolerance = window_tolerance(p.places[row], p.sizes[row], local);
            if tolerance * p.scale < EXACT_SHARE * ask.h { floats.push(row) } else { exact.push(row) }
        }
        made.reaching = rows.len();
        made.floats = floats.len();
        let found = level_faces(map, here, giant, &built, &tiles, &floats, &exact, local, &camera, ask, window)?;
        if !found.sizes.is_empty() {
            // Split at the cubes from the view's window up, so a face's part near the camera has its corners near
            made.level.faces = Some(if ask.view < window {
                let (corners, sizes, of) = split_shells(&found.corners, &found.sizes, ask.view, window).map_err(|e| Stop::Bad(e.0))?;
                let index = of.iter().map(|&o| found.index[o as usize]).collect();
                (corners, sizes, index)
            } else {
                (found.corners, found.sizes, found.index)
            });
        }
        out.push(made);
    }
    Ok(out)
}
