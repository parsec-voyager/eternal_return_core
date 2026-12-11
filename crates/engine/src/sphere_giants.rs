//! The cube sphere map's giant frames levels, those whose cells are past exact_from drone heights: drawn not as instances
//! but each as the faces of its pieces that reach a window round the camera, worked out and cut to it (the add-on's
//! parts_sphere.add_levels(), parts.exact_piece() and parts.exact_build()). For each level, finest first: where the drone
//! is in the level's cells (from the exact anchor and the point below: [`sphere_pieces::cell_place`]), against how far
//! each kind of piece reaches and how far the chart is from a similarity there ([`sphere_pieces::distortion`]), says
//! the level has nothing in the window, or is deep inside one of its vertex pieces (and so of that vertex's at every
//! coarser level: those aren't looked at again), or has to be looked at: its pieces round the vertex nearest the drone
//! laid out and placed in floats ([`sphere_pieces::build`]), each one's solids against the camera. Those within the
//! window are worked out again, in floats where float64's rounding of their place is well under the drone's height,
//! else exactly: from the lattice points placed with as many digits as the depth needs ([`crate::sphere_exact`]),
//! the piece's frame, the camera in its units and its faces cut to the window all in decimal arithmetic that is
//! Python's to the last digit, then every corner in floats from the camera in map units.
//!
//! The faces come out as a mesh map's giant levels' do ([`mesh_giants::Level`]: corners from the camera, how many a
//! face has, the piece of the shape it is of), a level's pieces joined in the order they're found, split at the cubes
//! from the view's window up ([`pieces::split_shells`]).

// (`!(a < b)` is not `a >= b` for a number that isn't one, and the Python this follows says the first)
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use crate::chart::V3;
use crate::mesh::Key;
use crate::mesh_giants::{GiantShape, Level, QUICK_LIMIT, piece_distance, window_tolerance};
use crate::mesh_pieces;
use crate::numbers::ldexp;
use crate::pieces::{self, BadPiece, Camera, Number, Stands, Shape, inverse, window_faces};
use crate::smooth::Stop;
use crate::sphere_exact::{D3, Decimal, Digits};
use crate::sphere_pieces::{self as sp, Cube, DISTORTION_LIMIT, LazyPlacer, Pieces, SAG};
use crate::sphere_plan::Below;
use crate::sphere_world::World;
use dashu::rational::RBig;
use std::cell::Cell;
use std::cmp::Ordering;

/// A piece is worked out in floats while float64's rounding of its place is under this share of the drone's height
/// (the add-on's parts.EXACT_SHARE)
pub const EXACT_SHARE: f64 = 1e-7;
/// An edge piece's ends' normals are folded back when their mean is shorter than this (parts.FOLDED_BACK)
const FOLDED_BACK: f64 = crate::layout::FOLDED_BACK;

// ----- decimal numbers as a piece is cut in -----

thread_local! {
    /// The precision decimals are worked out at here (Python's decimal context)
    static DIGITS: Cell<usize> = const { Cell::new(28) };
}

/// A precision set for a scope (Python's `with decimal.localcontext(prec=digits)`): put back as it was when dropped
pub(crate) struct Context(usize);

impl Context {
    pub(crate) fn set(digits: usize) -> Context {
        Context(DIGITS.with(|d| d.replace(digits)))
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        DIGITS.with(|d| d.set(self.0));
    }
}

pub(crate) fn digits() -> Digits {
    Digits(DIGITS.with(Cell::get))
}

/// A decimal as the pieces' cut takes numbers (parts.cut_to_window() and window_faces() in Decimals): every operation at
/// the precision [`Context`] set
#[derive(Clone)]
pub(crate) struct Dec(Decimal);

impl Number for Dec {
    fn of(x: f64) -> Result<Dec, BadPiece> {
        let d = Decimal::of_float(x);
        if d.nan { Err(BadPiece("a number that isn't one".into())) } else { Ok(Dec(d)) }
    }
    fn float(&self) -> f64 {
        self.0.float()
    }
    fn plus(&self, other: &Dec) -> Dec {
        Dec(digits().add(&self.0, &other.0))
    }
    fn less(&self, other: &Dec) -> Dec {
        Dec(digits().sub(&self.0, &other.0))
    }
    fn times(&self, other: &Dec) -> Dec {
        Dec(digits().mul(&self.0, &other.0))
    }
    fn over(&self, other: &Dec) -> Dec {
        Dec(digits().div(&self.0, &other.0))
    }
    fn at_most(&self, other: &Dec) -> bool {
        matches!(self.0.compare(&other.0), Some(Ordering::Less | Ordering::Equal))
    }
    const FLOATS: bool = false;
}

fn sub(k: Digits, u: &D3, v: &D3) -> D3 {
    [0, 1, 2].map(|i| k.sub(&u[i], &v[i]))
}

fn add(k: Digits, u: &D3, v: &D3) -> D3 {
    [0, 1, 2].map(|i| k.add(&u[i], &v[i]))
}

fn scale(k: Digits, u: &D3, s: &Decimal) -> D3 {
    [0, 1, 2].map(|i| k.mul(&u[i], s))
}

fn dot(k: Digits, u: &D3, v: &D3) -> Decimal {
    k.add(&k.add(&k.mul(&u[0], &v[0]), &k.mul(&u[1], &v[1])), &k.mul(&u[2], &v[2]))
}

fn cross(k: Digits, u: &D3, v: &D3) -> D3 {
    [
        k.sub(&k.mul(&u[1], &v[2]), &k.mul(&u[2], &v[1])),
        k.sub(&k.mul(&u[2], &v[0]), &k.mul(&u[0], &v[2])),
        k.sub(&k.mul(&u[0], &v[1]), &k.mul(&u[1], &v[0])),
    ]
}

fn greater(a: &Decimal, b: &Decimal) -> bool {
    a.compare(b) == Some(Ordering::Greater)
}

fn unit(k: Digits, u: &D3) -> D3 {
    scale(k, u, &k.div(&Decimal::small(1), &k.sqrt(&dot(k, u, u))))
}

/// `v` made perpendicular to the unit `axis` and unit, in decimals (parts._perpendicular()); where `v` is along `axis`,
/// the coordinate axis furthest from it, made so
fn perpendicular(k: Digits, v: &D3, axis: &D3) -> D3 {
    let mut out = sub(k, v, &scale(k, axis, &dot(k, v, axis)));
    if !greater(&k.sqrt(&dot(k, &out, &out)), &k.mul(&Decimal::of_float(1e-9), &k.sqrt(&dot(k, v, v)))) {
        // The axis along which `axis` is least, the first of equals (Python's min() by absolute value)
        let magnitude = |d: &Decimal| if d.compare(&Decimal::ZERO) == Some(Ordering::Less) { d.neg() } else { d.clone() };
        let least = (0..3).fold(0, |best, i| if magnitude(&axis[i]).compare(&magnitude(&axis[best])) == Some(Ordering::Less) { i } else { best });
        let other = [0, 1, 2].map(|i| Decimal::small(i64::from(i == least)));
        out = sub(k, &other, &scale(k, axis, &dot(k, &other, axis)));
    }
    unit(k, &out)
}

/// A piece's place, size and axes (columns) from the lattice points it stands on and their normals, in decimals
/// (parts.piece_axes() with Decimals): [`pieces::piece_axes`]'s, at the precision, with no stretch (a sphere has no
/// folds); a beam's ends at their posts' scales
fn piece_axes(kind: usize, points: &[D3], normals: &[D3], meet: &Decimal, scales: Option<[Decimal; 2]>) -> Result<(D3, Decimal, [D3; 3]), BadPiece> {
    let k = digits();
    if points.len() < 2 || normals.len() != points.len() {
        return Err(BadPiece("a piece on fewer than two points, or without their normals".into()));
    }
    let p = &points[0];
    if kind == 0 {
        let gaps: Vec<D3> = points[1..].iter().map(|q| sub(k, q, p)).collect();
        let mut total = Decimal::ZERO;
        for g in &gaps {
            total = k.add(&total, &k.sqrt(&dot(k, g, g)));
        }
        let size = k.div(&total, &Decimal::small(gaps.len() as i64));
        let z = normals[0].clone();
        let x = perpendicular(k, &gaps[0], &z);
        let y = cross(k, &z, &x);
        return Ok((p.clone(), size, [x, y, z]));
    }
    let Some([s0, s1]) = scales else { return Err(BadPiece("an edge piece without its ends' scales".into())) };
    let along = sub(k, &points[1], p);
    let size = k.sqrt(&dot(k, &along, &along));
    let sum_n = add(k, &normals[0], &normals[1]);
    let (a0, a1) = (scale(k, &normals[0], &s0), scale(k, &normals[1], &s1));
    let mut turn = sub(k, &a1, &a0);
    let two = Decimal::small(2);
    let mut z = scale(k, &add(k, &a0, &a1), &k.div(&Decimal::small(1), &two));
    if !greater(&k.sqrt(&dot(k, &sum_n, &sum_n)), &Decimal::of_float(2.0 * FOLDED_BACK)) {
        turn = scale(k, &turn, &Decimal::ZERO);
        let toward = scale(k, &along, &k.div(&Decimal::small(1), &size));
        z = scale(k, &perpendicular(k, &normals[0], &toward), &s0);
    }
    let x = add(k, &scale(k, &along, &k.div(&Decimal::small(1), &size)), &scale(k, &turn, meet));
    let mut y = cross(k, &z, &x);
    let bound = k.mul(&k.mul(&Decimal::of_float(1e-9), &k.sqrt(&dot(k, &z, &z))), &k.sqrt(&dot(k, &x, &x)));
    y = if !greater(&k.sqrt(&dot(k, &y, &y)), &bound) { perpendicular(k, &z, &unit(k, &x)) } else { unit(k, &y) };
    y = scale(k, &y, &k.div(&k.add(&s0, &s1), &two));
    let place = sub(k, p, &scale(k, &turn, &k.div(&k.mul(meet, &size), &two)));
    Ok((place, size, [x, y, z]))
}

// ----- one piece worked out for the window -----

/// A piece's faces: each one's corners in a row (from the camera, map units), how many it has, the piece of the shape
/// it is of
#[derive(Debug, Clone, Default)]
pub struct Faces {
    pub corners: Vec<f64>,
    pub sizes: Vec<i64>,
    pub index: Vec<i64>,
}

/// A piece of a giant level picked for the window: the level, its kind (0 a post, 1 a beam), the keys of the lattice
/// points it stands on (a post's vertex then its neighbors, a beam's two ends), whether it was worked out exactly (else
/// in floats), and its faces if any reaches the window
#[derive(Debug, Clone)]
pub struct Piece {
    pub level: i64,
    pub kind: u8,
    pub keys: Vec<Key>,
    pub exact: bool,
    pub faces: Option<Faces>,
}

pub(crate) fn faces_of(found: Vec<(Vec<V3>, i64)>) -> Option<Faces> {
    if found.is_empty() {
        return None;
    }
    let mut out = Faces::default();
    for (corners, index) in found {
        out.sizes.push(corners.len() as i64);
        out.index.push(index);
        out.corners.extend(corners.into_iter().flatten());
    }
    Some(out)
}

/// A piece worked out in floats from its lattice points on the sphere and their normals in the pieces' own units
/// (`local`: the camera there, `scale` map units to one of them): its faces if any reaches the window (map units)
#[allow(clippy::too_many_arguments)]
pub(crate) fn float_faces(
    kind: usize,
    points: &[V3],
    normals: &[V3],
    scales: Option<[f64; 2]>,
    local: V3,
    scale: f64,
    window: f64,
    shape: &Shape,
) -> Result<Option<Faces>, Stop> {
    let stands = Stands { kind, points, normals, stretch: None, scales };
    let camera = Camera::Float { relative: local, scale };
    let built = pieces::giant_piece(shape, &stands, &camera, window).map_err(|e| Stop::Bad(e.0))?;
    Ok(built.and_then(|b| faces_of(b.faces)))
}

/// A piece worked out exactly (parts.exact_piece() with a placer): its lattice points placed with `digits` digits in
/// the placer's frame (`points`, `normals`), the camera in the piece's own units and its faces cut to the window all
/// in decimals, every corner then in floats from the camera in map units. A placer that works in a frame of its own
/// gives its `turn` (from the map's axes, floats, irrational: so only the camera, near the anchor, and the faces, a
/// window across, are turned, never the far points); a turn that mirrors mirrors the frame's y = z x x too, which is
/// put right so the faces aren't the piece's mirror image.
#[allow(clippy::too_many_arguments)]
pub(crate) fn exact_faces(
    kind: usize,
    points: &[D3],
    normals: &[D3],
    scales: Option<[f64; 2]>,
    camera: V3,
    window: f64,
    shape: &Shape,
    digits_used: usize,
    turn: Option<&[V3; 3]>,
) -> Result<Option<Faces>, Stop> {
    let _context = Context::set(digits_used);
    let k = digits();
    let bad = |e: BadPiece| Stop::Bad(e.0);
    let meet = Decimal::of_float(shape.meet);
    let scales = scales.map(|[a, b]| [Decimal::of_float(a), Decimal::of_float(b)]);
    let (place, size, mut axes) = piece_axes(kind, points, normals, &meet, scales).map_err(bad)?;
    let seen = match turn {
        Some(t) => [0, 1, 2].map(|r| t[r][0] * camera[0] + t[r][1] * camera[1] + t[r][2] * camera[2]),
        None => camera,
    };
    if let Some(t) = turn {
        let det = t[0][0] * (t[1][1] * t[2][2] - t[1][2] * t[2][1]) - t[0][1] * (t[1][0] * t[2][2] - t[1][2] * t[2][0])
            + t[0][2] * (t[1][0] * t[2][1] - t[1][1] * t[2][0]);
        if det < 0.0 {
            axes[1] = axes[1].clone().map(|c| c.neg());
        }
    }
    let rows = [0, 1, 2].map(|i| [Dec(axes[0][i].clone()), Dec(axes[1][i].clone()), Dec(axes[2][i].clone())]);
    let back = inverse::<Dec>(&rows);
    let relative = [0, 1, 2].map(|c| Dec(k.sub(&Decimal::of_float(seen[c]), &place[c])));
    let size = Dec(size);
    let u = [0, 1, 2].map(|c| {
        let row = &back[c];
        row[0].times(&relative[0]).plus(&row[1].times(&relative[1])).plus(&row[2].times(&relative[2])).over(&size)
    });
    let half = Dec(Decimal::of_float(window)).over(&size);
    // Each face from the piece's axes (as floats) to the map's (or the placer's frame, then turned back)
    let frame = [0, 1, 2].map(|i| [axes[0][i].float(), axes[1][i].float(), axes[2][i].float()]);
    // An edge piece bent as the instanced ones are (pieces::Shape::bend): its bend from its ends' gap and normals in
    // floats (0 where they aren't numbers: past a float's range the piece is straight)
    let bend = if shape.bend.is_some() && kind == 1 && points.len() >= 2 {
        let gap = [0, 1, 2].map(|c| k.sub(&points[1][c], &points[0][c]).float());
        let ups = [0, 1].map(|e| [0, 1, 2].map(|c| normals[e][c].float()));
        let stands = Stands { kind, points: &[[0.0; 3], gap], normals: &ups, stretch: None, scales: None };
        let bend = pieces::piece_bend(shape, &stands, &frame, size.0.float());
        if gap.iter().chain(ups.iter().flatten()).all(|x| x.is_finite()) { bend } else { 0.0 }
    } else {
        0.0
    };
    let bent_kind;
    let piece_kind = if let (Some(how), true) = (shape.bend, bend != 0.0) {
        bent_kind = pieces::bent(&shape.kinds[kind], bend, how);
        &bent_kind
    } else {
        &shape.kinds[kind]
    };
    let found = window_faces::<Dec>(piece_kind, &u, &half, &size).map_err(bad)?;
    let faces = found
        .into_iter()
        .map(|(corners, index)| {
            let corners = corners
                .iter()
                .map(|p| {
                    let v = [0, 1, 2].map(|i| p[0] * frame[i][0] + p[1] * frame[i][1] + p[2] * frame[i][2]);
                    match turn {
                        Some(t) => [0, 1, 2].map(|c| v[0] * t[0][c] + v[1] * t[1][c] + v[2] * t[2][c]),
                        None => v,
                    }
                })
                .collect::<Vec<V3>>();
            (corners, index)
        })
        .collect();
    Ok(faces_of(faces))
}

/// A giant level's piece (row of its pieces) worked out for the window (map units, a cube round the camera), as the
/// add-on's parts.exact_piece(): in floats from the pieces' own units (`local`: the camera there) without `exact`, or
/// with the placer's digits, the piece's lattice points placed exactly from the map's anchor and the camera in its own
/// units worked out in decimals, its faces cut in them. None if no face reaches the window.
#[allow(clippy::too_many_arguments)]
pub fn exact_piece(
    cube: &Cube,
    world: &World,
    pieces: &Pieces,
    row: usize,
    camera: V3,
    local: V3,
    window: f64,
    shape: &Shape,
    placer: Option<&mut LazyPlacer>,
) -> Result<Option<Faces>, Stop> {
    let kind = pieces.built.kinds[row] as usize;
    let rows = pieces.piece_rows(row);
    let scales = (kind == 1).then(|| pieces.edge_scales[row - pieces.laid.posts]);
    match placer {
        None => {
            let points: Vec<V3> = rows.iter().map(|&r| pieces.points[r]).collect();
            let normals: Vec<V3> = rows.iter().map(|&r| pieces.normals[r]).collect();
            float_faces(kind, &points, &normals, scales, local, pieces.scale(), window, shape)
        }
        Some(placer) => {
            let (points, normals) = pieces.exact_placed(cube, world, placer, &rows)?;
            exact_faces(kind, &points, &normals, scales, camera, window, shape, placer.digits, None)
        }
    }
}

// ----- the levels -----

/// Which of a level's laid-out pieces are within the window (map units) of the camera, there `local` in their own
/// units, float64's rounding of their point's place `rounding` (parts.window_rows()): (rows, each piece's distance
/// outside it in its own units, negative inside, and how far float64's rounding could take that)
pub(crate) fn window_rows(giant: &GiantShape, b: &mesh_pieces::Pieces, scale: f64, local: V3, rounding: f64, window: f64) -> (Vec<usize>, Vec<f64>, Vec<f64>) {
    let (mut rows, mut distances, mut tolerances) = (Vec::new(), Vec::with_capacity(b.kinds.len()), Vec::with_capacity(b.kinds.len()));
    for (n, &kind) in b.kinds.iter().enumerate() {
        let distance = piece_distance(&giant.shape, kind, b.frames[n], b.sizes[n], b.places[n], local);
        let tolerance = window_tolerance(b.places[n], b.sizes[n], local) + rounding;
        if distance.abs() <= window / scale + tolerance {
            rows.push(n);
        }
        distances.push(distance);
        tolerances.push(tolerance);
    }
    (rows, distances, tolerances)
}

/// add_levels() measures its reference cell from a level this many finer at a time where the reference itself has no
/// size in floats
const FINER: i64 = 512;

/// The giant levels' pieces each within its window of the camera (levels: each level with its window, map units, in
/// order of level: coarsest first), the pieces found finest level first, as the add-on's add_levels(): see the module.
/// `camera` is the map point, `q` the same lifted for the point below (the camera itself without tiles), `h` the
/// drone's height over the sphere in map units.
#[allow(clippy::too_many_arguments)]
pub fn add_levels(
    cube: &Cube,
    world: &mut World,
    camera: V3,
    q: V3,
    h: f64,
    levels: &[(i64, f64)],
    giant: &GiantShape,
    placer: &mut LazyPlacer,
) -> Result<Vec<Piece>, Stop> {
    let mut found = Vec::new();
    let Some(&(finest, _)) = levels.last() else { return Ok(found) };
    let below = Below::new(world, q).ok_or_else(|| Stop::Bad("no point below the drone".into()))?;
    let to_corner = sp::to_corner(world, &below);
    // Cells next to the drone, from the finest instanced level's: twice as big every level up
    let reference = finest + 1;
    // (a reference a float's range coarser than the map's units has no size in floats: asked alone, the coarsest levels
    // of a dive past 2^1024 have theirs. Measured then from a level a float holds, FINER levels finer at a time, the
    // doublings counted)
    let deepest = world.n + FINER;
    let (c_reference, finer) = (0..)
        .map(|step| step * FINER)
        .take_while(|finer| reference + finer <= deepest)
        .find_map(|finer| Some((sp::cell_sizes(world, &[reference + finer])?[0], finer)))
        .ok_or_else(|| {
            Stop::Bad(format!("a cell that can't be measured: level {reference}'s, in the world {}", world.text()))
        })?;
    let (has_vertex, has_edge) = (giant.posts, giant.beams);
    let (reach_v, reach_e) = (giant.plan[0], giant.plan[1]);
    let core = giant.core;
    // The vertex (a world point) the drone is deep inside the piece of
    let mut nested: Option<[RBig; 3]> = None;
    for &(level, window) in levels.iter().rev() {
        let cell = world.cell(level as usize);
        let k = reference + finer - level;
        let rho = ldexp(window / c_reference, -k);
        let hc = ldexp(h / c_reference, -k);
        let eps = sp::distortion(world.n, level, to_corner);
        let mut on_nested = nested.as_ref().is_some_and(|p| sp::on_level(world, p, &cell));
        let uncertain = eps > DISTORTION_LIMIT;
        let (corners, side) = sp::cell_place(world, &below, &cell, level).ok_or_else(|| Stop::Bad("the point below isn't finite".into()))?;
        let mut corners = corners.to_vec();
        let mut check = false;
        if has_vertex && !on_nested {
            if uncertain || rho + reach_v > QUICK_LIMIT {
                check = true;
            } else {
                let deep = core.is_some_and(|(radius, bottom, top)| {
                    corners[0] < radius * (1.0 - eps) - rho - eps && bottom + rho + eps + SAG < 0.0 && hc * (1.0 + eps) + rho + eps < top
                });
                if deep {
                    nested = below.lattice_point(&cell);
                    on_nested = true;
                    corners.remove(0);
                }
                check = corners.iter().any(|&d| d < (reach_v + rho) * (1.0 + eps) + eps);
            }
        }
        if has_edge && !check {
            if giant.floor[1] * (1.0 - eps) - eps > hc * (1.0 + eps) + rho {
                // (an edge piece starts above the floor: the drone is lower than that by the window)
            } else if uncertain || rho + reach_e > QUICK_LIMIT {
                check = true;
            } else {
                check = side < (reach_e + rho) * (1.0 + eps) + eps;
            }
        }
        if !check {
            continue;
        }
        let point = below.lattice_point(&cell).ok_or_else(|| Stop::Bad("no lattice point below".into()))?;
        let center = cube.key_of(&point, &cell, level).ok_or_else(|| Stop::Bad("a lattice point off the cube".into()))?;
        // The drone is within half a cell of the center on each axis; a vertex piece in reach is within its plan reach
        // and the window of it, an edge piece's edge within that, past the edge's ends, of a cell next to it
        let radius = (1.5 + 1.25 * rho + reach_v.max(reach_e).max(giant.past)).ceil();
        let pieces = sp::build(cube, world, level, &center, radius, &giant.solids, giant.posts, giant.beams, placer)?;
        // In the pieces' own units (their level's world), which stay floats however deep
        let (local, rounding) = pieces.camera(world, camera, placer)?;
        let scale = pieces.scale();
        let (rows, distances, tolerance) = window_rows(giant, &pieces.built, scale, local, rounding, window);
        for &row in &rows {
            // float64 is enough while its rounding is well under the drone's height
            let exact = !(tolerance[row] * scale < EXACT_SHARE * h);
            let faces = exact_piece(cube, world, &pieces, row, camera, local, window, &giant.shape, exact.then_some(&mut *placer))?;
            found.push(Piece {
                level,
                kind: pieces.built.kinds[row],
                keys: pieces.piece_rows(row).into_iter().map(|r| pieces.key(r)).collect(),
                exact,
                faces,
            });
        }
        if let Some(here) = pieces.middle_piece {
            if !on_nested && core.is_some() && distances[here] < -(window / scale + tolerance[here]) {
                nested = Some(point);
            }
        }
    }
    Ok(found)
}

/// Giant levels built for the camera, each in its window (`levels`: (level, window, the level's cells' size where the
/// drone is) in map units, coarsest first: the add-on's parts.level_windows()), as its add_levels() and exact_build()
/// build them ([`levels_of`] the pieces [`add_levels`] finds)
#[allow(clippy::too_many_arguments)]
pub fn build(
    cube: &Cube,
    world: &mut World,
    camera: V3,
    q: V3,
    h: f64,
    view: f64,
    levels: &[(i64, f64, f64)],
    giant: &GiantShape,
    placer: &mut LazyPlacer,
) -> Result<Vec<Level>, Stop> {
    let windows: Vec<(i64, f64)> = levels.iter().map(|&(level, window, _)| (level, window)).collect();
    levels_of(&add_levels(cube, world, camera, q, h, &windows, giant, placer)?, levels, view)
}

/// The pieces found ([`add_levels`]) as each level's faces (the add-on's exact_build()): a level's pieces' faces joined
/// in the order found, those in `view`'s window up split at cubes round the camera so a face's part near it has its
/// corners near ([`pieces::split_shells`])
pub fn levels_of(found: &[Piece], levels: &[(i64, f64, f64)], view: f64) -> Result<Vec<Level>, Stop> {
    let mut out = Vec::with_capacity(levels.len());
    for &(level, window, size) in levels {
        let mut joined = Faces::default();
        for piece in found.iter().filter(|p| p.level == level) {
            if let Some(f) = &piece.faces {
                joined.corners.extend_from_slice(&f.corners);
                joined.sizes.extend_from_slice(&f.sizes);
                joined.index.extend_from_slice(&f.index);
            }
        }
        let faces = if joined.sizes.is_empty() {
            None
        } else if view < window {
            let (corners, sizes, of) = pieces::split_shells(&joined.corners, &joined.sizes, view, window).map_err(|e| Stop::Bad(e.0))?;
            let index = of.iter().map(|&o| joined.index[o as usize]).collect();
            Some((corners, sizes, index))
        } else {
            Some((joined.corners, joined.sizes, joined.index))
        };
        out.push(Level { level, reach: window, faces, size });
    }
    Ok(out)
}
