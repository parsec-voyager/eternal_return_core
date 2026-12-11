//! The 3D parts' giant pieces: a level's piece too big to be an instance (its cells thousands of drone heights
//! across), worked out for the camera and cut to a window round it.
//!
//! A piece is its kind's solids (a [`Shape`]: a vertex piece's post, an edge piece's beam or arch, in the piece's
//! own units) stood on a lattice's points: its place, size and axes from the points and the surface's normals there
//! ([`piece_axes`]). [`giant_piece`] takes the camera into the piece's own units, in floats where they hold it, or
//! exactly ([`Camera::Exact`]: a level a hundred loops up is past a float's range in the drone's units, and the
//! camera's place in it is all that's left of its digits), and cuts the piece's faces to a cube round it: each
//! face's corners then from the camera, in map units and the map's axes.
//!
//! A window far wider than the view (a level built ahead of a climb) has its faces split at cubes round the camera,
//! each four times the last ([`split_shells`]): a mesh's corners are float32 from the window's middle, good to a
//! 2^-24th of how far they are, so a face passing the camera with its corners a thousand views away would stand off
//! by a share of the drone's height. Split, the part of it near the camera has its corners near.

// (`!(a > b)` is not `a <= b` for a number that isn't one, and the Python this follows says the first)
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use crate::chart::V3;
use crate::numbers::{integer_ratio, quotient};
use dashu::integer::IBig;
use dashu::rational::RBig;

/// Why a piece can't be built: its arrays don't fit, or a number that isn't one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadPiece(pub String);

fn bad<T>(message: impl Into<String>) -> Result<T, BadPiece> {
    Err(BadPiece(message.into()))
}

/// A piece's solid in its own units: its polygon in two axes (`a`, `b`), extruded along the third (`k`) from `low` to
/// `high`.
#[derive(Debug, Clone)]
pub struct Prism {
    pub a: usize,
    pub b: usize,
    pub k: usize,
    pub polygon: Vec<[f64; 2]>,
    pub low: f64,
    pub high: f64,
}

/// A kind's solids: each face's corners (its own units), the piece each face is of (for its color), and the prisms
/// the camera's distance is measured from.
#[derive(Debug, Clone, Default)]
pub struct Kind {
    pub faces: Vec<Vec<V3>>,
    pub index: Vec<i64>,
    pub prisms: Vec<Prism>,
}

/// The pieces' solids by kind (0: a vertex piece's, 1: an edge piece's), the height at which edge pieces meet the
/// vertex pieces at their ends (`meet`), and the vertex pieces' height (`top`: what a stretched one stretches about).
#[derive(Debug, Clone, Default)]
pub struct Shape {
    pub kinds: [Kind; 2],
    pub meet: f64,
    pub top: f64,
    /// How an edge piece is bent to follow the floor between its posts, as the host's instanced pieces are
    /// ([`crate::layout::edge_bend`]): its middle lifted by its bend, its faces cut at its middle first as the
    /// instanced beam's mesh is. A host's, on a map whose floor bends (not a flat chart's); None: straight (the
    /// parity vectors' pieces, the add-on's before it bent its own).
    pub bend: Option<Bend>,
}

/// How a bent edge piece's lift goes along it (x from post to post, 0 to 1; 1 at its middle): what the host's
/// instanced pieces can do, so a level looks the same drawn either way (a giant beam that didn't bend as the
/// instanced one jumped off the floor and back with each hand-over: the user's flight of 10 December 2026).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Bend {
    /// The parabola 4 x (1 - x) at every corner: a host whose shader lifts its instanced meshes' corners (Godot)
    Curve,
    /// Each half straight, 1 - |2 x - 1|: a host that can only place its instances, and draws a bent piece as its
    /// two halves, each sheared (Blender's Instance on Points). Off the parabola by a quarter of the bend at most.
    Halves,
}

impl Bend {
    pub fn lift(self, x: f64) -> f64 {
        match self {
            Bend::Curve => 4.0 * x * (1.0 - x),
            Bend::Halves => 1.0 - (2.0 * x - 1.0).abs(),
        }
    }
}

/// What a piece stands on: its kind, the lattice points (a vertex piece's vertex then its neighbors, an edge piece's
/// two ends) as offsets from the first in the level's own units, the surface's unit normals there, a vertex piece's
/// stretch and an edge piece's ends' scales.
pub struct Stands<'a> {
    pub kind: usize,
    pub points: &'a [V3],
    pub normals: &'a [V3],
    pub stretch: Option<f64>,
    pub scales: Option<[f64; 2]>,
}

/// Where the camera is from the piece's first point: in the level's own units, floats, with a level unit in map
/// units (`scale`); or exactly, in the mesh's units, with the level's unit in them (`unit`) and the map's units to
/// the mesh's (`rho` times `n`).
pub enum Camera {
    Float { relative: V3, scale: f64 },
    Exact { relative: [RBig; 3], unit: RBig, rho: f64, n: IBig },
}

/// A piece as built: its frame (rows: the map's axes; columns: the piece's), a unit of it in map units, the camera
/// in its own units, how far the camera is outside it (map units, negative inside), and its faces in the window,
/// each one's corners from the camera in map units with the piece it's of.
#[derive(Debug, Clone)]
pub struct Built {
    pub frame: [[f64; 3]; 3],
    pub size: f64,
    pub u: V3,
    pub distance: f64,
    pub faces: Vec<(Vec<V3>, i64)>,
}

/// An edge piece's ends' normals are folded back when their mean is shorter than this (174 degrees apart).
const FOLDED_BACK: f64 = 0.05;
/// A face is cut in floats if its corners are no further from the camera than this many times the window's half side
/// (else exactly).
const FLOAT_CUT_REACH: f64 = 1048576.0;

fn sub(u: V3, v: V3) -> V3 {
    [u[0] - v[0], u[1] - v[1], u[2] - v[2]]
}

fn add(u: V3, v: V3) -> V3 {
    [u[0] + v[0], u[1] + v[1], u[2] + v[2]]
}

fn scale(u: V3, s: f64) -> V3 {
    [u[0] * s, u[1] * s, u[2] * s]
}

fn dot(u: V3, v: V3) -> f64 {
    u[0] * v[0] + u[1] * v[1] + u[2] * v[2]
}

fn cross(u: V3, v: V3) -> V3 {
    [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]
}

fn length(u: V3) -> f64 {
    dot(u, u).sqrt()
}

fn unit(u: V3) -> V3 {
    scale(u, 1.0 / length(u))
}

/// `v` made perpendicular to the unit `axis` and unit; where `v` is along `axis`, the coordinate axis furthest from
/// it, made so.
fn perpendicular(v: V3, axis: V3) -> V3 {
    let mut out = sub(v, scale(axis, dot(v, axis)));
    if !(length(out) > 1e-9 * length(v)) {
        let mut k = 0;
        for i in 1..3 {
            if axis[i].abs() < axis[k].abs() {
                k = i;
            }
        }
        let mut other = [0.0; 3];
        other[k] = 1.0;
        out = sub(other, scale(axis, dot(other, axis)));
    }
    unit(out)
}

/// A piece's place, size and axes (its frame's columns) from what it stands on, as the instanced pieces are laid out:
/// a vertex piece upright on its vertex's normal, x toward its first neighbor, stretched about `top` if it's
/// stretched; an edge piece from one end to the other, its ends on their vertex pieces' axes at `meet`.
pub fn piece_axes(stands: &Stands, meet: f64, top: f64) -> Result<(V3, f64, [V3; 3]), BadPiece> {
    let (points, normals) = (stands.points, stands.normals);
    if points.len() < 2 || normals.len() != points.len() {
        return bad("a piece on fewer than two points, or without their normals");
    }
    let p = points[0];
    if stands.kind == 0 {
        let gaps: Vec<V3> = points[1..].iter().map(|&q| sub(q, p)).collect();
        let size = gaps.iter().fold(0.0, |sum, &g| sum + length(g)) / gaps.len() as f64;
        let z = normals[0];
        let x = perpendicular(gaps[0], z);
        return Ok(match stands.stretch {
            Some(stretch) if stretch != 1.0 => (add(p, scale(z, (1.0 - stretch) * top * size)), size, [x, cross(z, x), scale(z, stretch)]),
            _ => (p, size, [x, cross(z, x), z]),
        });
    }
    let Some([s0, s1]) = stands.scales else { return bad("an edge piece without its ends' scales") };
    let along = sub(points[1], p);
    let size = length(along);
    let sum_n = add(normals[0], normals[1]);
    let (a0, a1) = (scale(normals[0], s0), scale(normals[1], s1));
    let mut turn = sub(a1, a0);
    let mut z = scale(add(a0, a1), 1.0 / 2.0);
    if !(length(sum_n) > 2.0 * FOLDED_BACK) {
        turn = scale(turn, 0.0);
        z = scale(perpendicular(normals[0], scale(along, 1.0 / size)), s0);
    }
    let x = add(scale(along, 1.0 / size), scale(turn, meet));
    let mut y = cross(z, x);
    y = if !(length(y) > 1e-9 * length(z) * length(x)) { perpendicular(z, unit(x)) } else { unit(y) };
    y = scale(y, (s0 + s1) / 2.0);
    Ok((sub(p, scale(turn, meet * size / 2.0)), size, [x, y, z]))
}

/// The numbers a piece is cut in: floats, or fractions (exactly).
pub trait Number: Clone {
    fn of(x: f64) -> Result<Self, BadPiece>;
    fn float(&self) -> f64;
    fn plus(&self, other: &Self) -> Self;
    fn less(&self, other: &Self) -> Self;
    fn times(&self, other: &Self) -> Self;
    fn over(&self, other: &Self) -> Self;
    fn at_most(&self, other: &Self) -> bool;
    /// Whether it's floats: a face wholly inside the window is then taken as it is.
    const FLOATS: bool;
}

impl Number for f64 {
    fn of(x: f64) -> Result<f64, BadPiece> {
        Ok(x)
    }
    fn float(&self) -> f64 {
        *self
    }
    fn plus(&self, other: &f64) -> f64 {
        self + other
    }
    fn less(&self, other: &f64) -> f64 {
        self - other
    }
    fn times(&self, other: &f64) -> f64 {
        self * other
    }
    fn over(&self, other: &f64) -> f64 {
        self / other
    }
    fn at_most(&self, other: &f64) -> bool {
        self <= other
    }
    const FLOATS: bool = true;
}

impl Number for RBig {
    fn of(x: f64) -> Result<RBig, BadPiece> {
        let (top, shift) = integer_ratio(x).ok_or_else(|| BadPiece("a number that isn't one".into()))?;
        Ok(RBig::from(top) / RBig::from(IBig::ONE << shift))
    }
    fn float(&self) -> f64 {
        quotient(self.numerator(), &IBig::from(self.denominator().clone()))
    }
    fn plus(&self, other: &RBig) -> RBig {
        self + other
    }
    fn less(&self, other: &RBig) -> RBig {
        self - other
    }
    fn times(&self, other: &RBig) -> RBig {
        self * other
    }
    fn over(&self, other: &RBig) -> RBig {
        self / other
    }
    fn at_most(&self, other: &RBig) -> bool {
        self <= other
    }
    const FLOATS: bool = false;
}

/// A 3 x 3 matrix's inverse (rows), by its adjugate: with fractions, exactly.
pub(crate) fn inverse<N: Number>(m: &[[N; 3]; 3]) -> [[N; 3]; 3] {
    let [[a, b, c], [d, e, f], [g, h, i]] = m;
    let (ca, cb, cc) = (e.times(i).less(&f.times(h)), f.times(g).less(&d.times(i)), d.times(h).less(&e.times(g)));
    let det = a.times(&ca).plus(&b.times(&cb)).plus(&c.times(&cc));
    [
        [ca.over(&det), c.times(h).less(&b.times(i)).over(&det), b.times(f).less(&c.times(e)).over(&det)],
        [cb.over(&det), a.times(i).less(&c.times(g)).over(&det), c.times(d).less(&a.times(f)).over(&det)],
        [cc.over(&det), b.times(g).less(&a.times(h)).over(&det), a.times(e).less(&b.times(d)).over(&det)],
    ]
}

/// A convex polygon cut to the cube from -half to half on every axis (Sutherland and Hodgman's), in its corners' own
/// numbers.
fn cut_to_window<N: Number>(mut polygon: Vec<[N; 3]>, half: &N) -> Result<Vec<[N; 3]>, BadPiece> {
    let minus = N::of(-1.0)?;
    for axis in 0..3 {
        for positive in [true, false] {
            if polygon.is_empty() {
                return Ok(polygon);
            }
            let signed = |x: &N| if positive { x.clone() } else { minus.times(x) };
            let edge = signed(half);
            let mut out = Vec::with_capacity(polygon.len() + 1);
            let mut previous = polygon[polygon.len() - 1].clone();
            let mut previous_in = signed(&previous[axis]).at_most(half);
            for corner in &polygon {
                let corner_in = signed(&corner[axis]).at_most(half);
                if corner_in != previous_in {
                    let t = edge.less(&previous[axis]).over(&corner[axis].less(&previous[axis]));
                    out.push([0, 1, 2].map(|k| previous[k].plus(&corner[k].less(&previous[k]).times(&t))));
                }
                if corner_in {
                    out.push(corner.clone());
                }
                previous = corner.clone();
                previous_in = corner_in;
            }
            polygon = out;
        }
    }
    Ok(polygon)
}

/// A kind's faces cut to the window, a cube 2 `half` of the piece's own units across round the camera (`u`, in its
/// units): each one's corners from the camera in map units (`size` map units a piece unit), with the piece it's of.
/// Every face against the window in floats first: those wholly outside it left out, and with floats, those wholly
/// inside it taken as they are; a face within FLOAT_CUT_REACH of the window's size cut in floats from the camera
/// (the camera's place less its float, so the corners from it are as good as floats get); only a face reaching far
/// past it cut in the numbers themselves. The corners are scaled to map units before they're floats: a giant
/// piece's own units can be far past a float's range, the window's corners never.
pub(crate) fn window_faces<N: Number>(kind: &Kind, u: &[N; 3], half: &N, size: &N) -> Result<Vec<(Vec<V3>, i64)>, BadPiece> {
    let u_float = [u[0].float(), u[1].float(), u[2].float()];
    let half_float = half.float();
    let size_float = size.float();
    let slack = 4e-16 * (1.0 + u_float.iter().fold(0.0f64, |most, x| most.max(x.abs())));
    let u_rest: Option<V3> = if N::FLOATS {
        None
    } else {
        let mut rest = [0.0; 3];
        for k in 0..3 {
            rest[k] = u[k].less(&N::of(u_float[k])?).float();
        }
        Some(rest)
    };
    let mut out = Vec::new();
    for (face, &index) in kind.faces.iter().zip(&kind.index) {
        let near: Vec<V3> = face.iter().map(|corner| sub(*corner, u_float)).collect();
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in &near {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        if (0..3).any(|k| lo[k] > half_float + slack || hi[k] < -half_float - slack) {
            continue;
        }
        let inside = (0..3).map(|k| hi[k].max(-lo[k])).fold(f64::NEG_INFINITY, f64::max) < half_float - slack;
        if N::FLOATS && inside {
            out.push((near.iter().map(|p| scale(*p, size_float)).collect(), index));
            continue;
        }
        if let Some(rest) = u_rest {
            if 0.0 < half_float && size_float < f64::INFINITY {
                let near_float: Vec<V3> = near.iter().map(|p| sub(*p, rest)).collect();
                let reach = near_float.iter().flatten().fold(0.0f64, |most, x| most.max(x.abs()));
                if reach <= FLOAT_CUT_REACH * half_float {
                    let cut = cut_to_window::<f64>(near_float, &half_float)?;
                    if cut.len() >= 3 {
                        out.push((cut.iter().map(|p| scale(*p, size_float)).collect(), index));
                    }
                    continue;
                }
            }
        }
        let mut exact = Vec::with_capacity(face.len());
        for corner in face {
            exact.push([N::of(corner[0])?.less(&u[0]), N::of(corner[1])?.less(&u[1]), N::of(corner[2])?.less(&u[2])]);
        }
        let cut = cut_to_window(exact, half)?;
        if cut.len() >= 3 {
            out.push((cut.iter().map(|p| [p[0].times(size).float(), p[1].times(size).float(), p[2].times(size).float()]).collect(), index));
        }
    }
    Ok(out)
}

/// How much wider each cube a window's faces are split at is than the one inside it.
const SHELL_STEP: f64 = 4.0;

/// A convex polygon cut in two by the plane `sign` x[`axis`] = `side`: the part within it (`sign` x <= `side`) and the
/// part past it.
fn split(polygon: &[V3], axis: usize, sign: f64, side: f64) -> (Vec<V3>, Vec<V3>) {
    let (mut within, mut past) = (Vec::with_capacity(polygon.len() + 1), Vec::with_capacity(polygon.len() + 1));
    let mut previous = polygon[polygon.len() - 1];
    let mut previous_in = sign * previous[axis] <= side;
    for &corner in polygon {
        let corner_in = sign * corner[axis] <= side;
        if corner_in != previous_in {
            let t = (sign * side - previous[axis]) / (corner[axis] - previous[axis]);
            let mut crossing = [0, 1, 2].map(|k| previous[k] + (corner[k] - previous[k]) * t);
            // (On the plane itself, to the last bit: both parts' corner there is the one number)
            crossing[axis] = sign * side;
            within.push(crossing);
            past.push(crossing);
        }
        if corner_in { within.push(corner) } else { past.push(corner) }
        previous = corner;
        previous_in = corner_in;
    }
    (within, past)
}

/// A convex polygon (corners from the camera) split at the cubes of half side `fine`, 4 `fine`, 16 `fine`... round
/// the camera, those under `window` that it reaches past: its part in the innermost cube, and its parts between each
/// cube and the next, each convex (a cube's six sides taken one after the other, what's past each a part).
fn shells(polygon: Vec<V3>, fine: f64, window: f64, out: &mut Vec<Vec<V3>>) {
    if polygon.len() < 3 {
        return;
    }
    let reach = polygon.iter().flatten().fold(0.0f64, |most, x| most.max(x.abs()));
    let mut sides = Vec::new();
    let mut side = fine;
    while side > 0.0 && side < window && side < reach {
        sides.push(side);
        side *= SHELL_STEP;
    }
    let mut rest = polygon;
    for &side in sides.iter().rev() {
        for axis in 0..3 {
            for sign in [1.0, -1.0] {
                let (within, past) = split(&rest, axis, sign, side);
                if past.len() >= 3 {
                    out.push(past);
                }
                rest = within;
                if rest.len() < 3 {
                    return;
                }
            }
        }
    }
    out.push(rest);
}

impl Prism {
    /// How far a point (the piece's own units) is outside it, negative inside: its distance from the outline in the
    /// polygon's plane and from its extent along the third axis, the bigger of the two.
    pub fn distance(&self, p: V3) -> f64 {
        let (x, y, w) = (p[self.a], p[self.b], p[self.k]);
        let mut best: Option<f64> = None;
        let mut inside = false;
        let count = self.polygon.len();
        for i in 0..count {
            let ([ax, ay], [bx, by]) = (self.polygon[i], self.polygon[(i + 1) % count]);
            let (ex, ey) = (bx - ax, by - ay);
            let (px, py) = (x - ax, y - ay);
            let t = ((px * ex + py * ey) / (ex * ex + ey * ey)).clamp(0.0, 1.0);
            let (dx, dy) = (px - t * ex, py - t * ey);
            let square = dx * dx + dy * dy;
            if best.is_none_or(|least| square < least) {
                best = Some(square);
            }
            if (ay > y) != (by > y) && x < ax + (y - ay) * ex / ey {
                inside = !inside;
            }
        }
        let across = best.unwrap_or(f64::INFINITY).sqrt();
        let mut most = if inside { -across } else { across };
        for other in [self.low - w, w - self.high] {
            if other > most {
                most = other;
            }
        }
        most
    }
}

/// An edge piece's bend where the shape's pieces bend ([`Shape::bend`]: 0 for a vertex piece, a straight shape, or
/// an edge whose floor doesn't bow), from what it stands on and its frame (rows: the map's axes) and length
pub fn piece_bend(shape: &Shape, stands: &Stands, frame: &[[f64; 3]; 3], size: f64) -> f64 {
    if shape.bend.is_none() || stands.kind != 1 || stands.points.len() < 2 || stands.normals.len() < 2 {
        return 0.0;
    }
    let rows = [frame[0][0], frame[0][1], frame[0][2], frame[1][0], frame[1][1], frame[1][2], frame[2][0], frame[2][1], frame[2][2]];
    crate::layout::edge_bend(stands.points[0], stands.points[1], stands.normals[0], stands.normals[1], &rows, size)
}

/// A kind's faces bent (see [`Shape::bend`]): each face across the piece's middle (x = 1 / 2) cut there, then every
/// corner lifted by bend times how's lift at its x, as the host's instanced pieces are. A face stays flat: its
/// corners are at two x's, or it lies across the bend's axis. The prisms, the camera's distance's, as they were
/// ([`unbent`] takes the camera to them).
pub fn bent(kind: &Kind, bend: f64, how: Bend) -> Kind {
    let (mut faces, mut index) = (Vec::with_capacity(2 * kind.faces.len()), Vec::with_capacity(2 * kind.faces.len()));
    for (face, &of) in kind.faces.iter().zip(&kind.index) {
        let (first, second) = if face.iter().any(|p| p[0] < 0.5) && face.iter().any(|p| p[0] > 0.5) {
            split(face, 0, 1.0, 0.5)
        } else {
            (face.clone(), Vec::new())
        };
        for part in [first, second] {
            if part.len() >= 3 {
                faces.push(part.iter().map(|p| [p[0], p[1], p[2] + bend * how.lift(p[0])]).collect());
                index.push(of);
            }
        }
    }
    Kind { faces, index, prisms: kind.prisms.clone() }
}

/// A point of a bent piece's own units where it would be in the straight piece's
pub fn unbent(p: V3, bend: f64, how: Bend) -> V3 {
    [p[0], p[1], p[2] - bend * how.lift(p[0])]
}

/// A giant level's piece worked out for the window (a cube of `window` map units' half side round the camera, in the
/// piece's axes): None if none of its faces reaches it.
pub fn giant_piece(shape: &Shape, stands: &Stands, camera: &Camera, window: f64) -> Result<Option<Built>, BadPiece> {
    if stands.kind > 1 {
        return bad("a piece of a kind there isn't");
    }
    let (place, size, axes) = piece_axes(stands, shape.meet, shape.top)?;
    let frame = [0, 1, 2].map(|i| [axes[0][i], axes[1][i], axes[2][i]]);
    let bend = piece_bend(shape, stands, &frame, size);
    let bent_kind;
    let kind = if let (Some(how), true) = (shape.bend, bend != 0.0) {
        bent_kind = bent(&shape.kinds[stands.kind], bend, how);
        &bent_kind
    } else {
        &shape.kinds[stands.kind]
    };
    let (u_float, faces, size_map) = match camera {
        Camera::Float { relative, scale: unit } => {
            let relative = sub(*relative, place);
            let size_map = size * unit;
            let back = inverse::<f64>(&frame);
            let u = [0, 1, 2].map(|c| (0.0 + back[c][0] * relative[0] + back[c][1] * relative[1] + back[c][2] * relative[2]) / size);
            (u, window_faces::<f64>(kind, &u, &(window / size_map), &size_map)?, size_map)
        }
        Camera::Exact { relative, unit, rho, n } => {
            // The camera in the piece's own units, exactly: frame^-1 (camera - place) / size. Its exact inverse, not
            // its transpose (an edge piece's frame isn't a rotation, and a vertex piece's of floats is orthonormal
            // only to a float's step)
            let mut from = Vec::with_capacity(3);
            for k in 0..3 {
                from.push(relative[k].over(unit).less(&RBig::of(place[k])?));
            }
            let size_map = RBig::of(size)?.times(unit).times(&RBig::of(*rho)?).times(&RBig::from(n.clone()));
            let mut rows = Vec::with_capacity(3);
            for row in &frame {
                rows.push([RBig::of(row[0])?, RBig::of(row[1])?, RBig::of(row[2])?]);
            }
            let rows: [[RBig; 3]; 3] = rows.try_into().map_err(|_| BadPiece("a frame that isn't three rows".into()))?;
            let back = inverse::<RBig>(&rows);
            let exact_size = RBig::of(size)?;
            let u = [0, 1, 2].map(|c| back[c][0].times(&from[0]).plus(&back[c][1].times(&from[1])).plus(&back[c][2].times(&from[2])).over(&exact_size));
            let half = RBig::of(window)?.over(&size_map);
            let faces = window_faces::<RBig>(kind, &u, &half, &size_map)?;
            ([u[0].float(), u[1].float(), u[2].float()], faces, size_map.float())
        }
    };
    if faces.is_empty() {
        return Ok(None);
    }
    let mut distance = f64::INFINITY;
    let u_straight = shape.bend.map_or(u_float, |how| unbent(u_float, bend, how));
    for prism in &kind.prisms {
        let far = prism.distance(u_straight);
        if far < distance {
            distance = far;
        }
    }
    // Each face from the piece's axes to the map's
    let faces = faces
        .into_iter()
        .map(|(corners, index)| (corners.iter().map(|p| [0, 1, 2].map(|i| p[0] * frame[i][0] + p[1] * frame[i][1] + p[2] * frame[i][2])).collect(), index))
        .collect();
    Ok(Some(Built { frame, size: size_map, u: u_float, distance: distance * size_map, faces }))
}

/// Pieces to work out together, a level's: each one's kind, how many lattice points it stands on, those points and
/// normals in a row (three numbers each), a vertex piece's stretch (not a number: none) and an edge piece's ends'
/// scales (two a piece).
pub struct Given<'a> {
    pub kind: &'a [i64],
    pub counts: &'a [i64],
    pub points: &'a [f64],
    pub normals: &'a [f64],
    pub stretch: &'a [f64],
    pub scales: &'a [f64],
}

/// Where the camera is from each piece's first point ([`Camera`], a piece each): all in floats, all exactly, or each
/// piece's as it's given (some in floats, some exactly).
pub enum Cameras<'a> {
    Float { relative: &'a [f64], scale: f64 },
    Exact { relative: &'a [[RBig; 3]], unit: &'a RBig, rho: f64, n: &'a IBig },
    Each(&'a [Camera]),
}

/// Pieces' faces in a row: their corners (three numbers each, from the camera, map units), how many each face has,
/// the piece of the shape each is of (for its color) and the piece among those given.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Faces {
    pub corners: Vec<f64>,
    pub sizes: Vec<i64>,
    pub index: Vec<i64>,
    pub row: Vec<i64>,
}

/// [`giant_piece`] of every piece given, their faces in a row.
pub fn giant_pieces(shape: &Shape, given: &Given, cameras: &Cameras, window: f64) -> Result<Faces, BadPiece> {
    let count = given.kind.len();
    let fits = given.counts.len() == count && given.stretch.len() == count && given.scales.len() == 2 * count && given.points.len() == given.normals.len();
    let cameras_fit = match cameras {
        Cameras::Float { relative, .. } => relative.len() == 3 * count,
        Cameras::Exact { relative, .. } => relative.len() == count,
        Cameras::Each(each) => each.len() == count,
    };
    if !fits || !cameras_fit {
        return bad("pieces whose arrays don't fit each other");
    }
    let triples = |values: &[f64]| -> Vec<V3> { values.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect() };
    let (points, normals) = (triples(given.points), triples(given.normals));
    let mut out = Faces::default();
    let mut start = 0;
    for row in 0..count {
        let on = usize::try_from(given.counts[row]).map_err(|_| BadPiece("a piece on fewer points than none".into()))?;
        if start + on > points.len() || !(0..=1).contains(&given.kind[row]) {
            return bad("a piece on points there aren't, or of a kind there isn't");
        }
        let kind = given.kind[row] as usize;
        let stands = Stands {
            kind,
            points: &points[start..start + on],
            normals: &normals[start..start + on],
            stretch: if kind == 0 && !given.stretch[row].is_nan() { Some(given.stretch[row]) } else { None },
            scales: if kind == 1 { Some([given.scales[2 * row], given.scales[2 * row + 1]]) } else { None },
        };
        start += on;
        let made;
        let camera = match cameras {
            Cameras::Float { relative, scale } => {
                made = Camera::Float { relative: [relative[3 * row], relative[3 * row + 1], relative[3 * row + 2]], scale: *scale };
                &made
            }
            Cameras::Exact { relative, unit, rho, n } => {
                made = Camera::Exact { relative: relative[row].clone(), unit: (*unit).clone(), rho: *rho, n: (*n).clone() };
                &made
            }
            Cameras::Each(each) => &each[row],
        };
        if let Some(built) = giant_piece(shape, &stands, camera, window)? {
            for (corners, index) in built.faces {
                out.sizes.push(corners.len() as i64);
                out.index.push(index);
                out.row.push(row as i64);
                out.corners.extend(corners.into_iter().flatten());
            }
        }
    }
    Ok(out)
}

/// [`split_shells`]'s parts: their corners, how many each has, and the face each is of.
pub type Split = (Vec<f64>, Vec<i64>, Vec<i64>);

/// Faces in a row (corners from the camera, three numbers each, and how many each has) split at the cubes of half
/// side `fine`, 4 `fine`, 16 `fine`... under `window` round the camera ([`shells`]): their parts' corners and sizes,
/// and the face each part is of.
pub fn split_shells(corners: &[f64], sizes: &[i64], fine: f64, window: f64) -> Result<Split, BadPiece> {
    let total: i64 = sizes.iter().sum();
    if sizes.iter().any(|&n| n < 0) || corners.len() as i64 != 3 * total {
        return bad("faces whose corners and sizes don't fit each other");
    }
    let (mut out, mut out_sizes, mut of) = (Vec::with_capacity(corners.len()), Vec::with_capacity(sizes.len()), Vec::with_capacity(sizes.len()));
    let (mut start, mut parts) = (0, Vec::new());
    for (face, &n) in sizes.iter().enumerate() {
        let polygon: Vec<V3> = corners[3 * start..3 * (start + n as usize)].chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
        start += n as usize;
        shells(polygon, fine, window, &mut parts);
        for part in parts.drain(..) {
            out_sizes.push(part.len() as i64);
            of.push(face as i64);
            out.extend(part.into_iter().flatten());
        }
    }
    Ok((out, out_sizes, of))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A unit cube post on a vertex: its four sides and its two caps as squares.
    fn post() -> Shape {
        let square = |z: f64| vec![[-0.5, -0.5, z], [0.5, -0.5, z], [0.5, 0.5, z], [-0.5, 0.5, z]];
        let side = |a: [f64; 2], b: [f64; 2]| vec![[a[0], a[1], 0.0], [b[0], b[1], 0.0], [b[0], b[1], 1.0], [a[0], a[1], 1.0]];
        let c = [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]];
        let faces = vec![side(c[0], c[1]), side(c[1], c[2]), side(c[2], c[3]), side(c[3], c[0]), square(0.0), square(1.0)];
        let prism = Prism { a: 0, b: 1, k: 2, polygon: c.to_vec(), low: 0.0, high: 1.0 };
        Shape { kinds: [Kind { index: vec![7; faces.len()], faces, prisms: vec![prism] }, Kind::default()], meet: 0.0, top: 1.0, bend: None }
    }

    /// A beam's giant piece bent as the instanced one is (Shape::bend): over a floor that bows like a bowl between
    /// its posts (their normals leaning toward each other) every corner is the straight beam's lifted by
    /// bend 4 x (1 - x), its faces cut at its middle, and the ends stay where they were. Straight, a coarse beam
    /// stood off the floor by its bend wherever its level was drawn giant (the smooth knot, 10 December 2026).
    #[test]
    fn a_giant_beam_bends_as_the_instanced_one() {
        let quad = |c: [V3; 4]| c.to_vec();
        let (y, z) = (0.1, 0.2);
        let faces = vec![
            quad([[0.0, -y, 0.0], [1.0, -y, 0.0], [1.0, -y, z], [0.0, -y, z]]),
            quad([[0.0, y, 0.0], [1.0, y, 0.0], [1.0, y, z], [0.0, y, z]]),
            quad([[0.0, -y, 0.0], [1.0, -y, 0.0], [1.0, y, 0.0], [0.0, y, 0.0]]),
            quad([[0.0, -y, z], [1.0, -y, z], [1.0, y, z], [0.0, y, z]]),
            quad([[0.0, -y, 0.0], [0.0, y, 0.0], [0.0, y, z], [0.0, -y, z]]),
        ];
        let beam = Kind { index: vec![3; faces.len()], faces, prisms: Vec::new() };
        let mut shape = Shape { kinds: [Kind::default(), beam], meet: 0.0, top: 1.0, bend: Some(Bend::Curve) };
        let lean = 0.3f64;
        let (points, normals) = ([[0.0; 3], [8.0, 0.0, 0.0]], [[lean.sin(), 0.0, lean.cos()], [-lean.sin(), 0.0, lean.cos()]]);
        let stands = Stands { kind: 1, points: &points, normals: &normals, stretch: None, scales: Some([0.25, 0.25]) };
        let camera = Camera::Float { relative: [4.0, 0.0, 3.0], scale: 10.0 };
        let bent_piece = giant_piece(&shape, &stands, &camera, 1000.0).unwrap().unwrap();
        // (a box's corners are at its ends and its middle, where the two ways of bending lift alike)
        shape.bend = Some(Bend::Halves);
        assert_eq!(giant_piece(&shape, &stands, &camera, 1000.0).unwrap().unwrap().faces, bent_piece.faces);
        shape.bend = None;
        let straight = giant_piece(&shape, &stands, &camera, 1000.0).unwrap().unwrap();
        let bend = piece_bend(&Shape { bend: Some(Bend::Curve), ..shape.clone() }, &stands, &bent_piece.frame, 8.0);
        assert!(bend < -0.01, "a bowl's bend lowers the middle: {bend}");
        assert_eq!(bent_piece.frame, straight.frame);
        // Each corner back in the piece's own units (from the camera there), unbent, is a corner of the straight box
        let back = inverse::<f64>(&bent_piece.frame);
        let local = |p: &V3| -> V3 {
            [0, 1, 2].map(|c| (back[c][0] * p[0] + back[c][1] * p[1] + back[c][2] * p[2]) / bent_piece.size + bent_piece.u[c])
        };
        let (mut middle, mut ends) = (0, 0);
        for (corners, index) in &bent_piece.faces {
            assert_eq!(*index, 3);
            for p in corners {
                let q = unbent(local(p), bend, Bend::Curve);
                assert!([0.0, 0.5, 1.0].iter().any(|x| (q[0] - x).abs() < 1e-12), "a corner at x {}", q[0]);
                assert!((q[1].abs() - y).abs() < 1e-12 && [0.0, z].iter().any(|h| (q[2] - h).abs() < 1e-12), "a corner off the box: {q:?}");
                middle += usize::from((q[0] - 0.5).abs() < 1e-12);
                ends += usize::from((q[0] - 0.5).abs() > 0.4);
            }
        }
        // (the four long faces each cut in two: eight corners at the middle a pair of halves, the end cap whole)
        assert_eq!(bent_piece.faces.len(), straight.faces.len() + 4);
        assert!(middle >= 16 && ends >= 16, "{middle} corners at the middle, {ends} at the ends");
    }

    fn stands<'a>(points: &'a [V3], normals: &'a [V3]) -> Stands<'a> {
        Stands { kind: 0, points, normals, stretch: None, scales: None }
    }

    #[test]
    fn a_post_seen_from_beside_it_in_floats_and_exactly() {
        // On a vertex with neighbors 2 level units along x and y, its normal z: 2 units a side. The camera 3 level
        // units along x from it, 1 up, a level unit 10 map units: 10 from its side, in the middle of its height
        let (points, normals) = ([[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 2.0, 0.0]], [[0.0, 0.0, 1.0]; 3]);
        let shape = post();
        let float = giant_piece(&shape, &stands(&points, &normals), &Camera::Float { relative: [2.0, 0.0, 1.0], scale: 10.0 }, 1000.0).unwrap().unwrap();
        assert_eq!((float.size, float.u, float.distance), (20.0, [1.0, 0.0, 0.5], 10.0));
        assert_eq!(float.faces.len(), 6);
        // Its side toward the camera: at x = -10 from it, 20 across and 20 high, half below the camera
        let (toward, index) = &float.faces[1];
        assert_eq!(*index, 7);
        assert_eq!(toward, &vec![[-10.0, -10.0, -10.0], [-10.0, 10.0, -10.0], [-10.0, 10.0, 10.0], [-10.0, -10.0, 10.0]]);
        // The same exactly: a level unit a tenth of the mesh's, the mesh's a hundred map units (rho n)
        let tenth = |x: i64| RBig::from(IBig::from(x)) / RBig::from(IBig::from(10));
        let exact = Camera::Exact { relative: [tenth(2), tenth(0), tenth(1)], unit: tenth(1), rho: 1.0, n: IBig::from(100) };
        let exact = giant_piece(&shape, &stands(&points, &normals), &exact, 1000.0).unwrap().unwrap();
        assert_eq!((exact.size, exact.u, exact.distance), (20.0, [1.0, 0.0, 0.5], 10.0));
        assert_eq!(exact.faces[1].0, float.faces[1].0);
    }

    #[test]
    fn a_window_cuts_the_faces_it_crosses_and_drops_the_rest() {
        let (points, normals) = ([[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 2.0, 0.0]], [[0.0, 0.0, 1.0]; 3]);
        // A window of 12 map units' half side: the near side is cut to 12 up and down, the far side is out of it
        let built = giant_piece(&post(), &stands(&points, &normals), &Camera::Float { relative: [2.0, 0.0, 1.0], scale: 10.0 }, 12.0).unwrap().unwrap();
        let near = built.faces.iter().find(|(corners, _)| corners.iter().all(|p| p[0] == -10.0)).unwrap();
        assert!(near.0.iter().all(|p| p[1].abs() <= 10.0 && p[2].abs() <= 10.0));
        assert!(built.faces.iter().all(|(corners, _)| corners.iter().all(|p| p.iter().all(|x| x.abs() <= 12.0))));
        assert!(!built.faces.iter().any(|(corners, _)| corners.iter().all(|p| p[0] == -30.0)));
        // Nothing in reach: no piece
        assert!(giant_piece(&post(), &stands(&points, &normals), &Camera::Float { relative: [2.0, 0.0, 1.0], scale: 10.0 }, 5.0).unwrap().is_none());
    }

    fn area(polygon: &[V3]) -> f64 {
        let mut sum = [0.0; 3];
        for k in 1..polygon.len() - 1 {
            sum = add(sum, cross(sub(polygon[k], polygon[0]), sub(polygon[k + 1], polygon[0])));
        }
        length(sum) / 2.0
    }

    #[test]
    fn shells_split_a_face_without_losing_any_of_it() {
        let (points, normals) = ([[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 2.0, 0.0]], [[0.0, 0.0, 1.0]; 3]);
        // The batch: one post's faces in a row
        let given = Given { kind: &[0], counts: &[3], points: &[0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 2.0, 0.0], normals: &[0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0], stretch: &[f64::NAN], scales: &[0.0, 0.0] };
        let whole = giant_pieces(&post(), &given, &Cameras::Float { relative: &[2.0, 0.0, 1.0], scale: 10.0 }, 1000.0).unwrap();
        let one = giant_piece(&post(), &stands(&points, &normals), &Camera::Float { relative: [2.0, 0.0, 1.0], scale: 10.0 }, 1000.0).unwrap().unwrap();
        assert_eq!(whole.sizes.len(), one.faces.len());
        assert!(whole.index.iter().all(|&i| i == 7) && whole.row.iter().all(|&r| r == 0));
        // Cubes of 2.5, 10 and 40: the side toward the camera (10 from it, reaching 10 up, down and to each side)
        // has parts in the last two
        let (corners, sizes, of) = split_shells(&whole.corners, &whole.sizes, 2.5, 1000.0).unwrap();
        assert!(sizes.len() > whole.sizes.len() && of.len() == sizes.len());
        let faces = |corners: &[f64], sizes: &[i64]| -> Vec<Vec<V3>> {
            let mut start = 0;
            sizes.iter().map(|&n| {
                let face = corners[3 * start..3 * (start + n as usize)].chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
                start += n as usize;
                face
            }).collect()
        };
        let (before, after) = (faces(&whole.corners, &whole.sizes), faces(&corners, &sizes));
        // No area lost, face by face
        for (face, polygon) in before.iter().enumerate() {
            let parts: f64 = after.iter().zip(&of).filter(|&(_, &o)| o == face as i64).map(|(part, _)| area(part)).sum();
            assert!((parts - area(polygon)).abs() < 1e-9 * area(polygon));
        }
        // Every part within one cube and outside the one inside it
        for part in &after {
            let middle = scale(part.iter().fold([0.0; 3], |sum, p| add(sum, *p)), 1.0 / part.len() as f64);
            let reach = part.iter().flatten().fold(0.0f64, |most, x| most.max(x.abs()));
            let cube = [2.5, 10.0, 40.0].into_iter().find(|side| reach <= side * (1.0 + 1e-12)).unwrap();
            assert!(cube == 2.5 || middle.iter().any(|x| x.abs() > cube / 4.0 * (1.0 - 1e-12)));
        }
        // Nothing to split: the faces as they were
        let (same, same_sizes, same_of) = split_shells(&whole.corners, &whole.sizes, 1000.0, 1000.0).unwrap();
        assert_eq!((same, same_sizes), (whole.corners.clone(), whole.sizes.clone()));
        assert_eq!(same_of, (0..whole.sizes.len() as i64).collect::<Vec<_>>());
    }
}
