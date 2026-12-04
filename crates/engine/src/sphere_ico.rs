//! An icosahedron sphere map's world, its stars and its plan, the CPU side: the add-on's sphere_ico.py (on sphere.py),
//! function for function, as [`crate::sphere_world`] and [`crate::sphere_plan`] are for the cube. Each of the
//! icosahedron's 20 faces carries a triangular lattice that splits 2 x 2 at every level, mapped onto the sphere by the
//! conformal icosahedron chart ([`crate::sphere_chart`]), so its lines run straight across the faces' edges. What
//! draws it (the shader's source, the GPU's buffers) isn't here: the rows are plain arrays for a host to put in its
//! own buffers.
//!
//! Everything else is the cube's: the anchor is a lattice point (a face's three corners and the whole weights on them,
//! summing to N = 2^n, [`canonical`]), moved by [`recenter`], [`dive`] and [`climb`], the sphere's geometry is read
//! from the anchor's normal and kappa = 1 / R ([`surface_offset`], [`height`], [`ray_hit`]), and the fold takes the
//! anchor into 1/120 of the sphere, where its weights are sorted. The fold's rotation or reflection G is in floats
//! (the icosahedron's coordinates are irrational), which is only ever applied to offsets, so it costs nothing exact.
//!
//! The star motif ([`IcoStars`]) is a 12-point rosette's outline at every lattice corner, closing up into a 10-point
//! sun at the icosahedron's 12 corners, and gold bars along the triangles' edges from one rosette's tip to the next.
//! A pixel's place is measured from its nearest lattice corner, exactly, in skew coordinates (I along the face's
//! first edge, J along its second, at 60 degrees).
//!
//! The add-on's surface_offsets() and placed() and its Below read the folded anchor as the cube's (N, a, b), so they
//! have no answer for this layout, and there are none here to match; [`IcoBelow`] is this layout's own, checked
//! against [`nearest_vertex`], which it splits in two.
//!
//! Nothing here panics on bad numbers: where the add-on raises (a view past a float's range, a point with no offset,
//! an anchor that is no lattice point) these return `None`.

use crate::numbers::{float_rational, int_float, ldexp};
use crate::planet::Handoff;
use crate::sphere_chart::{self as chart, Complex, IcoCharts, IcoReference, M3, V3, ICO_FOLD_STEPS, ICO_WALLS, ROOT3_HALF};
use crate::sphere_plan::{
    self as plan, fraction_float, nan_max, py_max, py_min, row32, view_bucket, Frame, Motif, Side, StarDefines, COARSE, FINE_LEVELS,
    FINEST_PIXELS, GPU_NEWTON, GPU_TERMS, MAX_LEVELS, NEWTON_ERROR, RING,
};
use crate::sphere_sierpinski::{words, Color, Gasket, GasketLevel, Uniform};
use crate::sphere_world::{round_half_even, view_power, GUESS_GROWTH, GUESS_SLACK, GUESS_TRIES};
use dashu::base::{BitTest, DivRemEuclid, UnsignedAbs};
use dashu::integer::{IBig, UBig};
use dashu::rational::RBig;
use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::Arc;

pub const LAYOUT: &str = "ico";
/// A level's cells are N / 2^level units (the cube's 2N / 2^level).
pub const LEVEL_SHIFT: i64 = 0;
/// The chart's dxi~ runs along the face's x, y.
pub const CHART_SIGN: i64 = 1;
/// Radians N units span on the sphere: an edge, 63.4 degrees.
pub const UNIT_ANGLE: f64 = 1.1071487177940906;

/// The rosette's points.
pub const ROSETTE_POINTS: i64 = 12;
/// The motif, in units of a level's triangles' side.
pub const ROSETTE_OUTER: f64 = 0.34;
pub const ROSETTE_INNER: f64 = 0.34 * 0.62;
/// The gold bars' half-width across their lattice line in skew units (the coordinate that's constant along it, of
/// which a triangle's height is 1): 0.011 / (sqrt 3 / 2) to 0.1%, dyadic so that Sterbenz's lemma places it exactly.
pub const BAR_SKEW: f64 = 13.0 / 1024.0;
/// Where a bar starts, along its edge from a rosette's middle (dyadic).
pub const BAR_FROM: f64 = 23.0 / 64.0;
/// A level's rows of 4 for the shader (the cube's take 5).
pub const LEVEL_ROWS: usize = crate::sphere_sierpinski::LEVEL_ROWS;
/// Within a corner's own hexagon, only its own lines and rosette show while a tile reaches less than this.
pub const TILE_REACH: f64 = 0.1;

/// The charts a world keeps before it starts over.
const CHARTS_KEPT: usize = 8;

/// An anchor: a face of the icosahedron (its corners' numbers, counterclockwise from the lowest) and the anchor's whole
/// weights on them.
pub type Anchor = ([usize; 3], [IBig; 3]);

/// The icosahedron's charts at a world's anchor, shared with whoever asked for them.
pub type IcoWorldCharts = Arc<IcoCharts>;

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// |v| as numpy's norm: the root of the squares' sum.
fn norm(v: V3) -> f64 {
    dot(v, v).sqrt()
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// G v for a fold's matrix.
fn fold(g: &M3, v: V3) -> V3 {
    [0, 1, 2].map(|i| g[i][0] * v[0] + g[i][1] * v[1] + g[i][2] * v[2])
}

/// G^T v: back from the folded frame.
fn unfold(g: &M3, v: V3) -> V3 {
    [0, 1, 2].map(|i| g[0][i] * v[0] + g[1][i] * v[1] + g[2][i] * v[2])
}

fn transpose(m: &M3) -> M3 {
    [0, 1, 2].map(|i| [0, 1, 2].map(|j| m[j][i]))
}

fn product(a: &M3, b: &M3) -> M3 {
    [0, 1, 2].map(|i| [0, 1, 2].map(|j| a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j]))
}

/// A 3 x 3 matrix's determinant (only its sign is ever asked: a fold that mirrors).
fn determinant(m: &M3) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

/// IEEE's remainder, as Python's math.remainder: x less the multiple of y nearest it, in one rounding (the fused
/// product leaves the difference exact).
fn remainder(x: f64, y: f64) -> f64 {
    let n = (x / y).round_ties_even();
    (-n).mul_add(y, x)
}

/// A whole number's residue mod `modulus` (from 0), small.
fn residue(k: &IBig, modulus: u32) -> i64 {
    let (_, rest) = k.div_rem_euclid(&IBig::from(modulus));
    u64::try_from(rest).map_or(0, |r| r as i64)
}

/// A lattice point as one face and its weights, the same for every way of naming it (a point on an edge or a corner is
/// on two or five faces): the face of lowest corner numbers holding its corners of weight, in the face's own
/// counterclockwise order from its lowest corner. None where the add-on raises: corners no face holds together (or
/// that are none of the 12).
pub fn canonical(vertices: &[usize; 3], weights: &[IBig; 3]) -> Option<Anchor> {
    // The weight of each corner named (a corner named again takes the later weight; a weight of 0 or under is none)
    let mut held: Vec<(usize, IBig)> = Vec::with_capacity(3);
    for (v, w) in vertices.iter().zip(weights) {
        if *w > IBig::ZERO {
            match held.iter_mut().find(|(u, _)| u == v) {
                Some(entry) => entry.1 = w.clone(),
                None => held.push((*v, w.clone())),
            }
        }
    }
    let sorted = |f: &[usize; 3]| {
        let mut s = *f;
        s.sort_unstable();
        s
    };
    let face = chart::ico_geometry().faces.iter().filter(|f| held.iter().all(|(v, _)| f.contains(v))).min_by_key(|f| sorted(f))?;
    let lowest = face.iter().position(|v| v == face.iter().min().unwrap_or(&0))?;
    let face = [face[lowest], face[(lowest + 1) % 3], face[(lowest + 2) % 3]];
    let weight = |v: usize| held.iter().find(|(u, _)| *u == v).map_or(IBig::ZERO, |(_, w)| w.clone());
    Some((face, face.map(weight)))
}

/// The distance of a point (from a lattice corner, in triangle sides) from the 12-point rosette's outline, and which
/// of its 30-degree sectors it's in (0 or 1, alternating, the first counterclockwise from the face's first edge), as
/// the shader's rosetteDistance(): folded by the rosette's symmetry into 0 to 15 degrees, counting the reflections
/// that change the sector's parity. Tips at multiples of 30 degrees (along the edges and the altitudes).
pub fn rosette_distance(qx: f64, qy: f64) -> (f64, i64) {
    let (mut qx, mut qy) = (qx, qy);
    let mut flips = 0;
    if qx < 0.0 {
        qx = -qx;
        flips += 1;
    }
    if qy < 0.0 {
        qy = -qy;
        flips += 1;
    }
    if qy > qx {
        std::mem::swap(&mut qx, &mut qy);
    }
    let s30 = -0.5 * qx + ROOT3_HALF * qy;
    if s30 > 0.0 {
        (qx, qy, flips) = (qx + s30, qy - 2.0 * ROOT3_HALF * s30, flips + 1);
    }
    let n15 = (-(PI / 12.0).sin(), (PI / 12.0).cos());
    let s15 = n15.0 * qx + n15.1 * qy;
    if s15 > 0.0 {
        (qx, qy) = (qx - 2.0 * s15 * n15.0, qy - 2.0 * s15 * n15.1);
    }
    let (ax, ay) = (ROSETTE_OUTER, 0.0);
    let (bx, by) = (ROSETTE_INNER * (PI / 12.0).cos(), ROSETTE_INNER * (PI / 12.0).sin());
    let (ex, ey) = (bx - ax, by - ay);
    let t = py_min(1.0, py_max(0.0, ((qx - ax) * ex + (qy - ay) * ey) / (ex * ex + ey * ey)));
    ((qx - ax - t * ex).hypot(qy - ay - t * ey), flips % 2)
}

/// The lattice corner nearest a point (I, J) in skew coordinates, by the hexagonal grid's rounding: round all three of
/// I, J and -I - J, and fix the one rounded furthest.
pub fn nearest_corner(i: &RBig, j: &RBig) -> (IBig, IBig) {
    let k = -(i + j);
    let (mut ri, mut rj, rk) = (round_half_even(i), round_half_even(j), round_half_even(&k));
    let error = |rounded: &IBig, value: &RBig| crate::sphere_plan::abs(&(RBig::from(rounded.clone()) - value));
    let (ei, ej, ek) = (error(&ri, i), error(&rj, j), error(&rk, &k));
    if ei > ej && ei > ek {
        ri = -&rj - &rk;
    } else if ej > ek {
        rj = -&ri - &rk;
    }
    (ri, rj)
}

/// To the complex plane of the face's x + i y: where the domain's corner V is from the anchor (i, j), in units.
/// Infinite where a part is past a float's range (the add-on's raises).
fn corner_offset(i: &IBig, j: &IBig) -> Complex {
    Complex::new(-(int_float(i) + int_float(j) / 2.0), -ROOT3_HALF * int_float(j))
}

// ----- the world -----

/// N = 2^n, the anchor A = (face, weights) ([`canonical`]) and rho, the map units to a unit (the lattice's finest
/// whole step): the sphere's radius is rho N. Folded: A_f = (N - i - j, i, j), its weights sorted, on the domain's
/// V, V1 and V2, the face's corners taken there ([`IcoWorld::corners`]) by G.
#[derive(Clone, Debug)]
pub struct IcoWorld {
    pub n: i64,
    pub anchor: Anchor,
    pub rho: f64,
    pub folded: [IBig; 3],
    pub corners: [usize; 3],
    pub g: M3,
    normal: V3,
    /// The charts by the powers of 2 of their views' sizes (the anchor's, the corner's).
    references: HashMap<(i64, i64), IcoWorldCharts>,
}

impl IcoWorld {
    /// None unless n >= 0 and the anchor is a lattice point: corners one face holds, whole weights summing to N.
    pub fn new(n: i64, anchor: &Anchor, rho: f64) -> Option<IcoWorld> {
        if n < 0 {
            return None;
        }
        let anchor = canonical(&anchor.0, &anchor.1)?;
        let sum = &anchor.1[0] + &anchor.1[1] + &anchor.1[2];
        // (a sum with the wrong digits is none of 2^n: no need to make 2^n)
        if sum <= IBig::ZERO || sum.clone().unsigned_abs().bit_len() as i64 != n + 1 || sum != IBig::ONE << n as usize {
            return None;
        }
        if anchor.1.iter().any(|w| *w < IBig::ZERO) {
            return None;
        }
        let (folded, corners, g) = chart::ico_fold_point(anchor.0, &anchor.1)?;
        // n(A), the domain's axes at the anchor's reference, back through the fold
        let normal = unfold(&g, IcoReference::new(n, &folded[1], &folded[2], 1.0)?.n0);
        Some(IcoWorld { n, anchor, rho, folded, corners, g, normal, references: HashMap::new() })
    }

    /// N = 2^n.
    pub fn big_n(&self) -> IBig {
        IBig::ONE << self.n as usize
    }

    /// 1 / R in map units, 0 once it's below any float.
    pub fn kappa(&self) -> f64 {
        if self.n < 1070 { ldexp(1.0 / self.rho, -self.n) } else { 0.0 }
    }

    /// The chart's references at the folded anchor and the domain's corner V, scaled for a view of view_units (and the
    /// corner's for corner_view_units, the view's if none or 0), kept by the powers of 2 of the sizes. None for a view
    /// that is not a number or past a float's range.
    pub fn charts(&mut self, view_units: f64, corner_view_units: Option<f64>) -> Option<IcoWorldCharts> {
        let corner_units = match corner_view_units {
            Some(units) if units != 0.0 => units,
            _ => view_units,
        };
        let key = (view_power(view_units)?, view_power(corner_units)?);
        if let Some(charts) = self.references.get(&key) {
            return Some(charts.clone());
        }
        if self.references.len() > CHARTS_KEPT {
            self.references.clear();
        }
        let charts = Arc::new(IcoCharts::ico(self.n, &self.folded[1], &self.folded[2], ldexp(1.0, key.0), Some(ldexp(1.0, key.1)))?);
        self.references.insert(key, charts.clone());
        Some(charts)
    }

    /// n(A), the sphere's axes.
    pub fn normal(&self) -> V3 {
        self.normal
    }

    /// The world as a map keeps it: the layout's name, n, the face's corners, the weights in hexadecimal.
    pub fn text(&self) -> String {
        let (face, weights) = &self.anchor;
        format!("{LAYOUT} {} {} {} {} {:x} {:x} {:x}", self.n, face[0], face[1], face[2], weights[0], weights[1], weights[2])
    }

    /// The world a text holds. None for what isn't an icosahedron world's text (the cube's has no layout's name) or
    /// isn't a world.
    pub fn from_text(text: &str, rho: f64) -> Option<IcoWorld> {
        let mut words = text.split_whitespace();
        if words.next()? != LAYOUT {
            return None;
        }
        let n: i64 = words.next()?.parse().ok()?;
        let face = [words.next()?.parse().ok()?, words.next()?.parse().ok()?, words.next()?.parse().ok()?];
        let mut weight = || IBig::from_str_radix(words.next()?, 16).ok();
        let weights = [weight()?, weight()?, weight()?];
        if words.next().is_some() {
            return None;
        }
        IcoWorld::new(n, &(face, weights), rho)
    }

    /// A level's cell, in units.
    pub fn cell(&self, level: usize) -> RBig {
        RBig::from(self.big_n()) / RBig::from(IBig::ONE << level)
    }

    /// From the folded anchor to the domain's corner V, where the corner's reference is, in units (the face's
    /// x + i y). Infinite where a part is past a float's range (the add-on's raises).
    pub fn to_corner(&self) -> Complex {
        corner_offset(&self.folded[1], &self.folded[2])
    }

    /// The anchor after a dive loop by 2^k.
    pub fn dived_anchor(&self, k: usize) -> Anchor {
        (self.anchor.0, [0, 1, 2].map(|i| &self.anchor.1[i] << k))
    }

    /// An anchor on the 2^k times coarser lattice after a climb loop by 2^k (rounded down where it isn't on it).
    pub fn climbed_anchor(anchor: &Anchor, k: usize) -> Anchor {
        let step = IBig::ONE << k;
        (anchor.0, [0, 1, 2].map(|i| (&anchor.1[i]).div_rem_euclid(&step).0))
    }

    /// The folded anchor's place at a level, in its triangles (N / 2^level units) along the skew axes: the triangles'
    /// side, and each axis's cell index and place in it, 0 <= r < 1. (The gasket's, the same cells.)
    pub fn level_cell(&self, level: usize) -> Option<(RBig, [(IBig, RBig); 2])> {
        Gasket::level_cell(self.n, &self.folded[1], &self.folded[2], i64::try_from(level).ok()?)
    }
}

// ----- the sphere's geometry, in map coordinates (the sphere's axes, map units, the anchor's point at the origin) -----

/// N (n(p) - n(A)) for a map point p: n(p) the direction of p from the sphere's center, so for a point on the sphere,
/// its offset from the anchor, in units of 1 / N (map units / rho for small ones). Without cancellation however big R
/// is: with q = kappa p, n(p) = (q + n_A) / L, L = |q + n_A|, and 1 - L = -(2 q.n_A + |q|^2) / (1 + L).
pub fn surface_offset(world: &IcoWorld, p: V3) -> V3 {
    let (normal, k) = (world.normal, world.kappa());
    let pn = dot(p, normal);
    let over = 2.0 * pn + k * dot(p, p);
    // maximum() as numpy's: a NaN stays one
    let inside = 1.0 + k * over;
    let l = (if inside < 0.0 { 0.0 } else { inside }).sqrt();
    let lift = over / (1.0 + l);
    [0, 1, 2].map(|i| (p[i] - lift * normal[i]) / (world.rho * l))
}

/// How far a map point is above the sphere (negative inside), without cancellation:
/// |p + R n_A| - R = (2 p.n_A + kappa |p|^2) / (1 + L).
pub fn height(world: &IcoWorld, p: V3) -> f64 {
    let k = world.kappa();
    let s = 2.0 * dot(p, world.normal) + k * dot(p, p);
    let inside = 1.0 + k * s;
    s / (1.0 + (if inside < 0.0 { 0.0 } else { inside }).sqrt())
}

/// The unit direction from a map point toward the sphere's center.
pub fn down(world: &IcoWorld, p: V3) -> V3 {
    let k = world.kappa();
    let v = [0, 1, 2].map(|i| k * p[i] + world.normal[i]);
    let size = norm(v);
    v.map(|c| -c / size)
}

/// The nearest t > 0 where the ray c + t r (map coordinates) meets the sphere, or infinity. The quadratic scaled by
/// kappa, which can be 0, the nearer root as q / (-b + sqrt(b^2 - a q)), which doesn't cancel.
pub fn ray_hit(world: &IcoWorld, c: V3, r: V3) -> f64 {
    let (normal, k) = (world.normal, world.kappa());
    let a = k * dot(r, r);
    let b = k * dot(r, c) + dot(r, normal);
    let q = k * dot(c, c) + 2.0 * dot(c, normal);
    let disc = b * b - a * q;
    if !(disc >= 0.0 && b < 0.0 && q > 0.0) {
        return f64::INFINITY;
    }
    let t = q / (-b + disc.sqrt());
    if t > 0.0 { t } else { f64::INFINITY }
}

/// What [`inverse_from_guess`] finds: the charts it settled on, and for each point its offset folded into the domain,
/// the fold's reflection, D (from the reference `corner` says) and, if asked for, dD/dm~.
#[derive(Clone, Debug)]
pub struct IcoFound {
    pub charts: IcoWorldCharts,
    pub folded: Vec<V3>,
    pub reflections: Vec<M3>,
    pub d: Vec<Complex>,
    pub jacobians: Option<Vec<[Complex; 3]>>,
    pub corner: Vec<bool>,
}

fn is_finite(z: Complex) -> bool {
    z.re.is_finite() && z.im.is_finite()
}

/// Map offsets m (N times, the sphere's axes) folded into the domain and taken back to D through the charts scaled
/// for a view of guess units, grown until every D is finite (the cube's rule, [`crate::sphere_world::GUESS_GROWTH`]: a
/// point near a corner V is a power of N, here N^(1/6), further from V in units than in m). None for a guess no charts
/// can be made for.
pub fn inverse_from_guess(world: &mut IcoWorld, m: &[V3], guess: f64, jacobian: bool, estimate: bool) -> Option<IcoFound> {
    let g = world.g;
    let mut attempt = |view_units: f64, corner_view_units: Option<f64>| -> Option<IcoFound> {
        let charts = world.charts(view_units, corner_view_units)?;
        let walls = charts.anchor.wall_distances();
        let mut found = IcoFound {
            charts: charts.clone(),
            folded: Vec::with_capacity(m.len()),
            reflections: Vec::with_capacity(m.len()),
            d: Vec::with_capacity(m.len()),
            jacobians: jacobian.then(Vec::new),
            corner: Vec::with_capacity(m.len()),
        };
        for point in m {
            let (mf, r) = chart::fold_offsets(fold(&g, *point), walls, ICO_FOLD_STEPS, &ICO_WALLS);
            let (d, corner) = match &mut found.jacobians {
                Some(rows) => {
                    let (d, j, corner) = charts.inverse_jacobian(mf, estimate);
                    rows.push(j);
                    (d, corner)
                }
                None => charts.inverse(mf, estimate),
            };
            found.folded.push(mf);
            found.reflections.push(r);
            found.d.push(d);
            found.corner.push(corner);
        }
        Some(found)
    };
    let mut guess = guess;
    let mut found = attempt(guess, None)?;
    for _ in 1..GUESS_TRIES {
        if found.d.iter().all(|d| is_finite(*d)) {
            break;
        }
        guess *= GUESS_GROWTH;
        // (a guess grown past a float's range has no charts: what the last one found stands)
        match attempt(guess, None) {
            Some(next) => found = next,
            None => return Some(found),
        }
    }
    if found.d.iter().all(|d| is_finite(*d)) {
        // The view found, the anchor's and the corner's
        let mut extent = 1e-300f64;
        let mut corner_extent: Option<f64> = None;
        let to_corner = if found.corner.contains(&true) { corner_offset(&found.charts.anchor.a, &found.charts.anchor.b) } else { chart::ZERO };
        for (d, corner) in found.d.iter().zip(&found.corner) {
            let from_anchor = if *corner { *d + to_corner } else { *d };
            if from_anchor.abs() > extent {
                extent = from_anchor.abs();
            }
            if *corner && !(corner_extent.unwrap_or(f64::NEG_INFINITY) >= d.abs()) {
                corner_extent = Some(d.abs());
            }
        }
        let most = match corner_extent {
            Some(units) if units > extent => units,
            _ => extent,
        };
        if most > guess * GUESS_SLACK {
            if let Some(refit) = attempt(extent, corner_extent) {
                found = refit;
            }
        }
    }
    Some(found)
}

// ----- moving the anchor -----

/// The lattice point of steps of `step` units nearest an offset (di, dj) in lattice steps from base (i, j), kept in
/// the domain (N - i - j >= i >= j >= 0: a point on a wall is on both sides). None for an offset that is no number.
fn lattice_round(base: [&IBig; 2], (di, dj): (f64, f64), step: &IBig, big_n: &IBig) -> Option<(IBig, IBig)> {
    let step_fraction = RBig::from(step.clone());
    let along = |base: &IBig, d: f64| Some((RBig::from(base.clone()) + float_rational(d)?) / &step_fraction);
    let (ci, cj) = nearest_corner(&along(base[0], di)?, &along(base[1], dj)?);
    let (pi, pj) = (ci * step, cj * step);
    let pj = pj.max(IBig::ZERO);
    let pi = pi.max(pj.clone());
    if IBig::from(2) * &pi + &pj > *big_n {
        let twice = IBig::from(2) * step;
        let pi = step * (big_n - &pj).div_rem_euclid(&twice).0;
        return Some((pi.clone(), pj.min(pi)));
    }
    Some((pi, pj))
}

/// The lattice point (its weights multiples of step) nearest the point of the sphere below map point p, and its
/// offset from the anchor's point (map units), exactly: the point below p folded into the domain, its offset there
/// rounded to the lattice, and back through the same fold, an isometry, so the offset is the folded one's difference
/// from the point below p, unfolded (no cancellation). None where the add-on raises: a point whose place in the chart
/// isn't finite, a step that isn't positive.
pub fn nearest_vertex(world: &mut IcoWorld, p: V3, step: &IBig) -> Option<(Anchor, V3)> {
    if *step <= IBig::ZERO {
        return None;
    }
    let m = surface_offset(world, p);
    let size = norm(m) * 4.0;
    let found = inverse_from_guess(world, &[m], if size > 1.0 { size } else { 1.0 }, false, false)?;
    let (reference, d, corner) = (&found.charts.anchor, found.d[0], found.corner[0]);
    let big_n = world.big_n();
    let (i, j) = (&world.folded[1], &world.folded[2]);
    let zero = IBig::ZERO;
    let base = if corner { [&zero, &zero] } else { [i, j] };
    let (pi, pj) = lattice_round(base, IcoReference::lattice_offset(d), step, &big_n)?;
    let m_new = reference.forward_scaled(reference.dz_of(&RBig::from(&pi - i), &RBig::from(&pj - j)));
    // (R G)^T: from the folded point's frame back to the sphere's
    let back = transpose(&product(&found.reflections[0], &world.g));
    let anchor = lattice_anchor(&back, &big_n, &pi, &pj)?;
    let mf = found.folded[0];
    let moved = fold(&back, [m_new[0] - mf[0], m_new[1] - mf[1], m_new[2] - mf[2]]);
    let offset = [0, 1, 2].map(|k| world.rho * (m[k] + moved[k]));
    Some((anchor, offset))
}

/// The anchor of the folded lattice point (N - pi - pj, pi, pj), through the way back `back` from the folded frame:
/// the icosahedron corners it lands near, by number.
fn lattice_anchor(back: &M3, big_n: &IBig, pi: &IBig, pj: &IBig) -> Option<Anchor> {
    let vertices = &chart::ico_geometry().vertices;
    let corners = [0, 1, 2].map(|k| chart::ico_vertex(fold(back, vertices[k])));
    canonical(&corners, &[big_n - pi - pj, pi.clone(), pj.clone()])
}

/// The point of the sphere below a map point, folded into the chart's domain: where it is there, from the folded
/// anchor or the corner (exact base, float offset), and the fold's way back. [`IcoBelow::lattice_point`] rounds it to
/// any level's lattice: one inverse of the chart for all of them ([`nearest_vertex`]'s, split in two).
#[derive(Clone, Debug)]
pub struct IcoBelow {
    /// The offset from the base, in units along the face's x + i y.
    pub d: Complex,
    pub big_n: IBig,
    /// The base the offset is from: the domain's corner V (0, 0) or the folded anchor (i, j).
    pub base: [IBig; 2],
    /// The fold's way back, (R G)^T.
    pub back: M3,
}

impl IcoBelow {
    /// The point below `p` (map coordinates). None where no charts can be made for it.
    pub fn new(world: &mut IcoWorld, p: V3) -> Option<IcoBelow> {
        let m = surface_offset(world, p);
        let size = norm(m) * 4.0;
        let found = inverse_from_guess(world, &[m], if size > 1.0 { size } else { 1.0 }, false, false)?;
        let base = if *found.corner.first()? { [IBig::ZERO, IBig::ZERO] } else { [world.folded[1].clone(), world.folded[2].clone()] };
        let back = transpose(&product(found.reflections.first()?, &world.g));
        Some(IcoBelow { d: *found.d.first()?, big_n: world.big_n(), base, back })
    }

    /// The anchor of the lattice of `step` units (a whole number) nearest it, exactly. None for a step under 1 or an
    /// offset that is no number.
    pub fn lattice_point(&self, step: &IBig) -> Option<Anchor> {
        if *step <= IBig::ZERO {
            return None;
        }
        let (pi, pj) = lattice_round([&self.base[0], &self.base[1]], IcoReference::lattice_offset(self.d), step, &self.big_n)?;
        lattice_anchor(&self.back, &self.big_n, &pi, &pj)
    }
}

/// If the lattice point nearest the point below map point p isn't the anchor and p is more than reach units from the
/// anchor's point (along the surface, roughly), moves the anchor there. Returns the move of the map's origin (map
/// units: the drone moves by minus it), or None.
pub fn recenter(world: &mut IcoWorld, p: V3, reach: f64) -> Option<V3> {
    if norm(surface_offset(world, p)) < reach {
        return None;
    }
    let (anchor, offset) = nearest_vertex(world, p, &IBig::ONE)?;
    if anchor == world.anchor {
        return None;
    }
    *world = IcoWorld::new(world.n, &anchor, world.rho)?;
    Some(offset)
}

/// A dive loop by 2^k: the unit halves k times; everything in map units doubles, the sphere's radius too.
pub fn dive(world: &mut IcoWorld, k: usize) {
    if let Some(dived) = IcoWorld::new(world.n + k as i64, &world.dived_anchor(k), world.rho) {
        *world = dived;
    }
}

pub fn can_climb(world: &IcoWorld, k: usize) -> bool {
    world.n >= k as i64
}

/// A climb loop by 2^k: first the anchor moves to the nearest point of the 2^k times coarser lattice below map point
/// p, then the unit doubles k times. Returns the move of the map's origin before the loop (map units, at the old
/// scale: the drone moves by minus it first), or None for a world that can't climb that far (it stays as it is).
pub fn climb(world: &mut IcoWorld, k: usize, p: V3) -> Option<V3> {
    if !can_climb(world, k) {
        return None;
    }
    let (anchor, offset) = nearest_vertex(world, p, &(IBig::ONE << k))?;
    *world = IcoWorld::new(world.n - k as i64, &IcoWorld::climbed_anchor(&anchor, k), world.rho)?;
    Some(offset)
}

// ----- the star motif -----

/// What the GPU needs of a level: the anchor's place in its triangles as three float32 words each for I, J, I + J,
/// I + J / 2, J + I / 2 and (J - I) / 2 (the bars' sides and ends), its cell's indices mod 4 and 2^level's (the
/// colors), how many cells it is from V, and the level's cells (units; none measured from V).
#[derive(Clone, Debug, PartialEq)]
pub struct IcoLevel {
    pub words: [f32; 18],
    pub modulo: [i64; 3],
    pub to_corner: f64,
    pub cell: Option<RBig>,
}

/// 2^level mod 4 where it isn't 0 (levels 0 and 1).
fn top_residue(level: usize) -> i64 {
    if level < 2 { (1i64 << level) % 4 } else { 0 }
}

/// What the shader needs of a level (see [`IcoLevel`]). None for a level no cells can be made for.
pub fn level_data_exact(world: &IcoWorld, level: usize) -> Option<IcoLevel> {
    let (c, [(ki, ri), (kj, rj)]) = world.level_cell(level)?;
    let half = RBig::from_parts(IBig::ONE, UBig::from(2u8));
    let values = [ri.clone(), rj.clone(), &ri + &rj, &ri + &rj * &half, &rj + &ri * &half, (&rj - &ri) * &half];
    let mut out = [0.0f32; 18];
    for (k, r) in values.iter().enumerate() {
        out[3 * k..3 * k + 3].copy_from_slice(&words(r));
    }
    let sum = &ki + &kj;
    let to_corner = if sum < IBig::from(1u32 << 20) { int_float(&(sum + IBig::from(2))) } else { 1e9 };
    Some(IcoLevel { words: out, modulo: [residue(&ki, 4), residue(&kj, 4), top_residue(level)], to_corner, cell: Some(c) })
}

/// [`level_data_exact`] measured from V, a corner of every level.
pub fn corner_level_data(level: usize) -> IcoLevel {
    IcoLevel { words: [0.0; 18], modulo: [0, 0, top_residue(level)], to_corner: 0.0, cell: None }
}

/// [`uniform_exact`] for the view's extent rounded up to a power of 2 (bigger is safe: a level one color over a bigger
/// square is one color over a smaller one). None for an extent that is no number, or past a float's range.
pub fn uniform(world: &IcoWorld, level: usize, extent: f64) -> Option<Uniform> {
    uniform_exact(world, level, view_bucket(extent)?)
}

/// Whether a level is one color over the view, every offset up to `extent` units from the folded anchor: Mixed if an
/// edge of a piece may pass through it, else the color (sRGB) covering it, or Uncut for none. The bars from the exact
/// offsets from the nearest corner; the rosette in float64, with a margin far above its rounding. A rosette only
/// colors the view when the view stays clear of the domain's walls, which turn the colors. None for an extent that is
/// no number.
pub fn uniform_exact(world: &IcoWorld, level: usize, extent: f64) -> Option<Uniform> {
    let (c, [(ki, ri), (kj, rj)]) = world.level_cell(level)?;
    let e = float_rational(extent)? / &c;
    if e >= RBig::from_parts(IBig::ONE, UBig::from(8u8)) {
        return Some(Uniform::Mixed);
    }
    let colors = plan::palette();
    let two = RBig::from(2);
    let (pi, pj) = nearest_corner(&ri, &rj);
    let (di, dj) = (&ri - RBig::from(pi.clone()), &rj - RBig::from(pj.clone()));
    // The view's reach in skew units
    let reach = &e + &e;
    let skew = plan::dyadic(BAR_SKEW);
    let from = plan::dyadic(BAR_FROM);
    let mut pieces: Vec<(Side, Color)> = Vec::with_capacity(4);
    for (across, along) in [(dj.clone(), &di + &dj / &two), (di.clone(), &dj + &di / &two), (&di + &dj, (&dj - &di) / &two)] {
        let across = plan::abs(&across) - &skew;
        let past = &from - plan::abs(&along);
        let band = plan::interval_side(&(&across - &reach), &(&across + &reach));
        let span = plan::interval_side(&(&past - &reach), &(&past + &reach));
        let at = if band == Side::Outside || span == Side::Outside {
            Side::Outside
        } else if band == Side::Inside && span == Side::Inside {
            Side::Inside
        } else {
            Side::Partly
        };
        pieces.push((at, colors.gold));
    }
    let (qx, qy) = (fraction_float(&(&di + &dj / &two)), ROOT3_HALF * fraction_float(&dj));
    let (dist, sector) = rosette_distance(qx, qy);
    let margin = fraction_float(&e) + 1e-12;
    let h = RING / 2.0;
    let rosette = if dist - h > margin {
        Side::Outside
    } else if dist + margin < h {
        Side::Inside
    } else {
        Side::Partly
    };
    let mut color = [0.0; 3];
    if rosette == Side::Inside {
        // One sector throughout, and clear of the domain's walls
        let angle = qy.atan2(qx);
        let to_ray = remainder(angle, PI / 6.0).abs() * qx.hypot(qy);
        let (big_n, i, j) = (world.big_n(), &world.folded[1], &world.folded[2]);
        // In fractions: deep down, the anchor's whole numbers have no floats
        let to_wall = (plan::dyadic(ROOT3_HALF) * RBig::from(j.clone()))
            .min(RBig::from(i - j) / &two)
            .min(RBig::from(&big_n - IBig::from(2) * i - j) / &two)
            / &c;
        if to_ray <= margin || to_wall <= plan::dyadic(fraction_float(&e) * 1.01 + 1e-12) {
            return Some(Uniform::Mixed);
        }
        let labels = world.corners;
        let (m1, m2) = (&ki + &pi, &kj + &pj);
        let m0 = (IBig::ONE << level) - &m1 - &m2;
        let parity = residue(&(IBig::from(labels[0]) * m0 + IBig::from(labels[1]) * m1 + IBig::from(labels[2]) * m2), 4) as usize;
        let flip = i64::from(determinant(&world.g) < 0.0);
        color = if (sector ^ flip) == 0 { colors.square[parity] } else { colors.tip[parity] };
    }
    pieces.push((rosette, color));
    if pieces.iter().any(|(at, _)| *at == Side::Partly) {
        return Some(Uniform::Mixed);
    }
    Some(pieces.iter().find(|(at, _)| *at == Side::Inside).map_or(Uniform::Uncut, |(_, color)| Uniform::Color(*color)))
}

/// The shader's chart and fold numbers for this layout (the add-on's chart_defines()).
#[derive(Clone, Debug, PartialEq)]
pub struct ChartDefines {
    /// G's coefficients from the first (the shader's SERIES_TABLE).
    pub series_table: Vec<f64>,
    /// G's terms, the table's length with the 0th.
    pub terms: usize,
    /// The domain's walls' normals.
    pub walls: M3,
    pub fold_steps: usize,
    pub root3_half: f64,
    pub inv_root3: f64,
}

pub fn chart_defines() -> ChartDefines {
    let g = chart::g_ico();
    ChartDefines {
        series_table: g[1..].to_vec(),
        terms: g.len(),
        walls: ICO_WALLS,
        fold_steps: ICO_FOLD_STEPS,
        root3_half: ROOT3_HALF,
        inv_root3: 1.0 / 3f64.sqrt(),
    }
}

/// The star motif's own numbers for the shader (the add-on's star_defines() of both layouts' stars and this one's).
#[derive(Clone, Debug, PartialEq)]
pub struct IcoStarDefines {
    /// Both layouts' stars' (the cube's too: the shader defines them all).
    pub shared: StarDefines,
    pub rosette_outer: f64,
    pub rosette_inner: f64,
    pub bar_skew: f64,
    pub bar_from: f64,
    pub n15: [f64; 2],
    pub inner15: [f64; 2],
    /// The domain's corners V, V1, V2 in its frame.
    pub v_domain: [V3; 3],
    pub tile_reach: f64,
}

/// The icosahedron's star motif, as a motif for the plan and the shader: its name and layout, the coarsest level with
/// anything on it, the color under every level, the most cells a pixel spans at the finest level drawn, and the
/// functions below.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IcoStars;

impl IcoStars {
    pub const NAME: &'static str = "stars";
    pub const LAYOUT: &'static str = LAYOUT;
    pub const FIRST_LEVEL: i64 = 0;
    pub const FINEST_FOOTPRINT: f64 = RING / FINEST_PIXELS;

    /// The color under every level, sRGB.
    pub fn base() -> Color {
        plan::palette().floor
    }

    pub fn level_data_exact(world: &IcoWorld, level: usize) -> Option<IcoLevel> {
        level_data_exact(world, level)
    }

    pub fn corner_level_data(level: usize) -> IcoLevel {
        corner_level_data(level)
    }

    /// A level's LEVEL_ROWS rows of 4 for the shader's levelAt(): kappa from the anchor and from the corner, 2^level
    /// mod 4 and how many cells from V; the words; then the last two words and the cell's indices mod 4. (Whether the
    /// level is drawn in plain float32 is the cube's row; here nothing is.)
    pub fn level_rows(data: &IcoLevel, kappa_anchor: f64, kappa_corner: f64, _fine: bool) -> [[f64; 4]; LEVEL_ROWS] {
        let w = |i: usize| f64::from(data.words[i]);
        let row = |at: usize| [w(at), w(at + 1), w(at + 2), w(at + 3)];
        [
            [kappa_anchor, kappa_corner, data.modulo[2] as f64, data.to_corner],
            row(0),
            row(4),
            row(8),
            row(12),
            [w(16), w(17), data.modulo[0] as f64, data.modulo[1] as f64],
        ]
    }

    pub fn uniform_exact(world: &IcoWorld, level: usize, extent: f64) -> Option<Uniform> {
        uniform_exact(world, level, extent)
    }

    /// What the shader's count of a pixel's cut-outs starts from below a level that covers the view: the stars cut
    /// nothing out.
    pub fn cuts(_world: &IcoWorld, _level: usize) -> u8 {
        0
    }

    pub fn defines() -> IcoStarDefines {
        let vertices = &chart::ico_geometry().vertices;
        IcoStarDefines {
            shared: plan::defines(),
            rosette_outer: ROSETTE_OUTER,
            rosette_inner: ROSETTE_INNER,
            bar_skew: BAR_SKEW,
            bar_from: BAR_FROM,
            n15: [-(PI / 12.0).sin(), (PI / 12.0).cos()],
            inner15: [ROSETTE_INNER * (PI / 12.0).cos(), ROSETTE_INNER * (PI / 12.0).sin()],
            v_domain: [vertices[0], vertices[1], vertices[2]],
            tile_reach: TILE_REACH,
        }
    }
}

impl Motif<IcoWorld> for IcoStars {
    type Level = IcoLevel;

    fn name() -> &'static str {
        IcoStars::NAME
    }

    fn first_level() -> i64 {
        IcoStars::FIRST_LEVEL
    }

    fn finest_footprint() -> f64 {
        IcoStars::FINEST_FOOTPRINT
    }

    fn base() -> Color {
        plan::palette().floor
    }

    fn level_data(world: &IcoWorld, level: usize) -> Option<IcoLevel> {
        level_data_exact(world, level)
    }

    fn corner_level_data(level: usize) -> Option<IcoLevel> {
        Some(corner_level_data(level))
    }

    fn level_rows(data: &IcoLevel, kappa_anchor: f64, kappa_corner: f64, fine: bool) -> Vec<[f64; 4]> {
        IcoStars::level_rows(data, kappa_anchor, kappa_corner, fine).to_vec()
    }

    /// (the stars count no cut-outs: no offset)
    fn uniform(world: &IcoWorld, level: usize, extent: f64, _cuts_offset: u8) -> Option<Uniform> {
        uniform(world, level, extent)
    }

    /// The stars cut nothing out.
    fn cuts(_world: &IcoWorld, _level: usize) -> Option<u8> {
        Some(0)
    }
}

/// The icosahedron's Sierpinski globe ([`crate::sphere_sierpinski`]'s) at the folded anchor (N - i - j, i, j).
impl Motif<IcoWorld> for Gasket {
    type Level = GasketLevel;

    fn name() -> &'static str {
        Gasket::NAME
    }

    fn first_level() -> i64 {
        Gasket::FIRST_LEVEL
    }

    fn finest_footprint() -> f64 {
        Gasket::FINEST_FOOTPRINT
    }

    fn base() -> Color {
        Gasket::BASE
    }

    fn level_data(world: &IcoWorld, level: usize) -> Option<GasketLevel> {
        Gasket::level_data(world.n, &world.folded[1], &world.folded[2], i64::try_from(level).ok()?)
    }

    fn corner_level_data(level: usize) -> Option<GasketLevel> {
        Some(Gasket::corner_level_data(i64::try_from(level).ok()?))
    }

    fn level_rows(data: &GasketLevel, kappa_anchor: f64, kappa_corner: f64, _fine: bool) -> Vec<[f64; 4]> {
        Gasket::level_rows(data, kappa_anchor, kappa_corner).to_vec()
    }

    /// (the gasket counts no cut-outs: no offset)
    fn uniform(world: &IcoWorld, level: usize, extent: f64, _cuts_offset: u8) -> Option<Uniform> {
        let extent = float_rational(view_bucket(extent)?)?;
        Gasket::uniform(world.n, &world.folded[1], &world.folded[2], i64::try_from(level).ok()?, &extent)
    }

    /// The gasket counts no cut-outs: a cut-out's brightness is its triangle's orientation.
    fn cuts(world: &IcoWorld, level: usize) -> Option<u8> {
        Some(Gasket::cuts(world.n, &world.folded[1], &world.folded[2], i64::try_from(level).ok()?))
    }
}

// ----- the plan -----

/// The fewest Newton steps the GPU's inverse of the chart's series needs for the folded offsets `mf` (the view's
/// samples, measured from `reference`; as [`plan::newton_steps`]).
pub fn newton_steps(reference: &IcoReference, mf: &[V3]) -> usize {
    if mf.is_empty() {
        return GPU_NEWTON;
    }
    let best: Vec<Complex> = mf.iter().map(|m| reference.inverse_difference(*m, GPU_NEWTON + 3, GPU_TERMS)).collect();
    let size = nan_max(best.iter().map(|d| d.abs()));
    if !size.is_finite() || size == 0.0 {
        return GPU_NEWTON;
    }
    for steps in 0..GPU_NEWTON {
        let off = nan_max(mf.iter().zip(&best).map(|(m, b)| (reference.inverse_difference(*m, steps, GPU_TERMS) - *b).abs()));
        if off <= NEWTON_ERROR * size {
            return steps;
        }
    }
    GPU_NEWTON
}

/// What a frame draws of a motif on the icosahedron (the stars unless said), from the drone camera's place (as
/// [`plan::Plan`]): the chart's reference at the folded anchor, scaled for the view; the walls' distances; the levels
/// drawn per pixel, coarse to fine, each with its level data; the color under them (the motif's base, or the color of
/// a coarser level covering the view) and the shader's count of cut-outs to start from. Over a planet
/// ([`IcoPlan::with_planet`]) from its handoff level, as the cube's.
#[derive(Clone, Debug)]
pub struct IcoPlan<M: Motif<IcoWorld> = IcoStars> {
    pub n: i64,
    pub rho: f64,
    pub kappa: f64,
    pub fold: M3,
    pub normal: V3,
    /// How far over the sphere the camera is.
    pub height: f64,
    /// The chart's references at the folded anchor and V, scaled for the view.
    pub charts: IcoWorldCharts,
    /// The Newton steps of the anchor's and the corner's inverses.
    pub newton: (usize, usize),
    /// The domain's walls' distances from the anchor ([`IcoReference::wall_distances`]).
    pub walls: V3,
    /// The view's extent from the anchor, in units.
    pub extent: f64,
    pub finest: i64,
    /// Levels from here up are drawn with the pixel's place in its cell in plain float32 (the cube's: kept for a host
    /// that treats both alike).
    pub fine_from: i64,
    /// The coarsest level the plan walks: the motif's first, or over a planet its handoff level.
    pub first: i64,
    /// The color under the levels drawn, sRGB.
    pub base: Color,
    /// The count of cut-outs above the levels drawn, mod 2 (neither motif here counts any: 0).
    pub base_cuts: i64,
    /// Whether the planet is under the levels drawn (none of its motif's levels covers the view); false without one.
    pub on_planet: bool,
    /// The levels drawn, coarse to fine.
    pub levels: Vec<usize>,
    pub data: Vec<M::Level>,
    pub corner_data: Vec<M::Level>,
}

impl IcoPlan<IcoStars> {
    /// The stars' plan for a camera at map point `camera` (pixel_angle: radians a pixel spans; clip_end: how far the
    /// view reaches). None where the add-on raises: a view that is no number or is past a float's range, no finest
    /// level.
    pub fn new(world: &mut IcoWorld, camera: V3, pixel_angle: f64, clip_end: f64) -> Option<IcoPlan> {
        Self::with_motif(world, camera, pixel_angle, clip_end)
    }
}

impl<M: Motif<IcoWorld>> IcoPlan<M> {
    /// The plan of the motif M for a camera at map point `camera` (as [`IcoPlan::new`]).
    pub fn with_motif(world: &mut IcoWorld, camera: V3, pixel_angle: f64, clip_end: f64) -> Option<IcoPlan<M>> {
        Self::with_planet(world, camera, pixel_angle, clip_end, None)
    }

    /// The plan of the motif M over a planet if there's one (the add-on's Plan with its planet and handoff), else as
    /// [`IcoPlan::with_motif`].
    pub fn with_planet(world: &mut IcoWorld, camera: V3, pixel_angle: f64, clip_end: f64, planet: Option<&Handoff>) -> Option<IcoPlan<M>> {
        let normal = world.normal();
        let above_sphere = height(world, camera);
        let radius = if world.n < 1000 { ldexp(world.rho, world.n) } else { f64::INFINITY };
        // How far the view reaches over the sphere: to the horizon or the clip end
        let above = py_max(above_sphere, 0.0);
        let horizon = if radius.is_finite() { (above * (2.0 * radius + above)).sqrt() } else { f64::INFINITY };
        let reach = py_max(above_sphere, py_min(horizon, clip_end));
        // Sample the view around the point below the camera, out to its reach: offsets in units, and units per map unit
        let toward = down(world, camera);
        let below = [0, 1, 2].map(|i| camera[i] + above_sphere * toward[i]);
        let mut e1 = cross(normal, if normal[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] });
        let length = norm(e1);
        e1 = e1.map(|x| x / length);
        let e2 = cross(normal, e1);
        let radii: Vec<f64> = (0..20).map(|k| reach * ldexp(1.0, -2 * k)).filter(|r| *r > above_sphere * 1e-2).collect();
        let step = 2.0 * PI / 6.0;
        let ring: Vec<V3> = (0..6)
            .map(|i| {
                let angle = i as f64 * step;
                [0, 1, 2].map(|k| angle.cos() * e1[k] + angle.sin() * e2[k])
            })
            .collect();
        let mut points = vec![below];
        for r in &radii {
            for direction in &ring {
                points.push([0, 1, 2].map(|k| below[k] + r * direction[k]));
            }
        }
        let m: Vec<V3> = points.iter().map(|p| surface_offset(world, *p)).collect();
        let guess = py_max(1e-300, nan_max(m.iter().map(|v| norm(*v))));
        let found = inverse_from_guess(world, &m, guess, true, true)?;
        let jacobians = found.jacobians.as_ref()?;
        let sample_scale = found.charts.anchor.scale;
        // The view's extent from the anchor (corner points measured from V, so moved by the anchor's offset from it),
        // and the part near V from V
        let any_corner = found.corner.contains(&true);
        let to_corner = if any_corner { world.to_corner() } else { Complex::new(0.0, 0.0) };
        let from_anchor = found.d.iter().zip(&found.corner).map(|(d, corner)| if *corner { *d + to_corner } else { *d });
        let corner_extent = any_corner.then(|| nan_max(found.d.iter().zip(&found.corner).filter(|(_, c)| **c).map(|(d, _)| d.abs())) * 1.25 + 1e-300);
        let extent = nan_max(from_anchor.map(|d| d.abs())) * 1.25 + 1e-300;
        let charts = world.charts(extent, corner_extent)?;
        let anchor_samples: Vec<V3> = found.folded.iter().zip(&found.corner).filter(|(_, c)| !**c).map(|(mf, _)| *mf).collect();
        let corner_samples: Vec<V3> = found
            .folded
            .iter()
            .zip(&found.corner)
            .filter(|(_, c)| **c)
            .map(|(mf, _)| [0, 1, 2].map(|i| mf[i] - charts.m_corner[i]))
            .collect();
        let newton = (newton_steps(&charts.anchor, &anchor_samples), if any_corner { newton_steps(&charts.corner, &corner_samples) } else { GPU_NEWTON });
        let walls = charts.anchor.wall_distances();
        // The finest level: the least footprint in units, a pixel's angle times the distance, times units per map unit
        // there (the chart's stretch: dD = J dm / scale, and dm = dmap / rho near the point). At V itself the chart's
        // stretch is infinite (cells pinch to nothing): no sample there.
        let mut least: Option<f64> = None;
        for (point, jacobian) in points.iter().zip(jacobians) {
            let distance = norm([0, 1, 2].map(|i| point[i] - camera[i]));
            let stretch = norm(jacobian.map(|z| z.abs())) / (sample_scale * world.rho) / std::f64::consts::SQRT_2;
            let footprint = pixel_angle * distance * stretch;
            if footprint.is_finite() && footprint > 0.0 && least.map_or(true, |l| footprint < l) {
                least = Some(footprint);
            }
        }
        let first_level = M::first_level();
        let finest = match least {
            Some(footprint) => {
                let level = world.n as f64 + LEVEL_SHIFT as f64 + (M::finest_footprint() / footprint).log2();
                if !level.is_finite() {
                    return None;
                }
                level.floor() as i64
            }
            None => world.n + LEVEL_SHIFT,
        }
        .max(first_level);
        let fine_from = finest - FINE_LEVELS;
        // Over a planet, from the handoff, the cut-outs above it not counted
        let (first, offset) = plan::planet_start::<IcoWorld, M>(world, LEVEL_SHIFT, UNIT_ANGLE, planet)?;
        // Coarse to fine: walk up from the finest until a level covers the view
        let (mut base, mut base_cuts, mut per_pixel, mut on_planet) = (M::base(), 0i64, Vec::new(), planet.is_some());
        let covers = plan::dyadic(COARSE) * float_rational(extent)?;
        let mut level = finest;
        while level >= first {
            let l = level as usize;
            if world.cell(l) >= covers {
                match M::uniform(world, l, extent, offset)? {
                    Uniform::Mixed => per_pixel.push(l),
                    Uniform::Uncut => {}
                    Uniform::Color(color) => {
                        base = color;
                        base_cuts = (i64::from(M::cuts(world, l)?) - i64::from(offset)).rem_euclid(2);
                        on_planet = false;
                        break;
                    }
                }
            } else {
                per_pixel.push(l);
            }
            if per_pixel.len() >= MAX_LEVELS {
                break;
            }
            level -= 1;
        }
        per_pixel.reverse();
        let data = per_pixel.iter().map(|l| M::level_data(world, *l)).collect::<Option<Vec<_>>>()?;
        let corner_data = per_pixel.iter().map(|l| M::corner_level_data(*l)).collect::<Option<Vec<_>>>()?;
        Some(IcoPlan {
            n: world.n,
            rho: world.rho,
            kappa: world.kappa(),
            fold: world.g,
            normal,
            height: above_sphere,
            charts,
            newton,
            walls,
            extent,
            finest,
            fine_from,
            first,
            base,
            base_cuts,
            on_planet,
            levels: per_pixel,
            data,
            corner_data,
        })
    }
}

// ----- the uniform buffers' rows -----

/// A chart reference's values for the shader, five rows of 4, and the Newton steps its inverse takes (xi~, T~ and w~
/// where the cube's have z~, Z~ and v~).
pub fn reference_rows(reference: &IcoReference, newton: usize) -> [[f64; 4]; 5] {
    let r = reference;
    [
        [r.xi0.re, r.xi0.im, r.t0.re, r.t0.im],
        [r.w0t.re, r.w0t.im, r.w0.re, r.w0.im],
        [r.n0[0], r.n0[1], r.n0[2], r.s0],
        [r.t, r.r, r.rho1, r.sigma],
        [r.scale, newton as f64, 0.0, 0.0],
    ]
}

/// The fold matrix as the shader's mat4 (GLSL keeps matrices by columns), as the add-on puts it in the buffer's
/// fourth matrix.
pub fn fold_matrix(fold: &M3) -> [f32; 16] {
    let mut out = [0.0f32; 16];
    out[15] = 1.0;
    for (r, row) in fold.iter().enumerate() {
        for (c, x) in row.iter().enumerate() {
            out[4 * c + r] = *x as f32;
        }
    }
    out
}

/// The sphere buffer's rows for a frame, 26 of 4 in [`plan::SPHERE_ROWS`]' order, as float32 (clamped to fit): the
/// planet's rows are as without a planet (a host drawing one puts [`crate::planet::planet_rows`] in their place).
pub fn sphere_rows<M: Motif<IcoWorld>>(plan: &IcoPlan<M>, frame: &Frame) -> Vec<[f32; 4]> {
    let c = |v: V3| [plan::clamp32(v[0]), plan::clamp32(v[1]), plan::clamp32(v[2]), 0.0];
    let base = crate::sphere_sierpinski::srgb_to_linear(plan.base);
    let mut rows: Vec<[f64; 4]> = vec![
        [frame.camera[0], frame.camera[1], frame.camera[2], plan.kappa],
        [plan.normal[0], plan.normal[1], plan.normal[2], plan.rho],
        c(plan.walls),
        c(plan.charts.m_corner),
    ];
    rows.extend(reference_rows(&plan.charts.anchor, plan.newton.0));
    rows.extend(reference_rows(&plan.charts.corner, plan.newton.1));
    rows.push([base[0], base[1], base[2], plan.levels.len() as f64]);
    rows.extend(frame.fog);
    rows.push([frame.sun_direction[0], frame.sun_direction[1], frame.sun_direction[2], 0.0]);
    rows.push([frame.pixel_size[0], frame.pixel_size[1], 0.0, 0.0]);
    rows.push(frame.tiles);
    rows.push([plan.base_cuts as f64, 1.0, if frame.behind { 1.0 } else { 0.0 }, 0.0]);
    rows.push([0.0; 4]);
    rows.push([1.0; 4]);
    rows.into_iter().map(row32).collect()
}

/// The level buffer's rows of the levels drawn, LEVEL_ROWS of 4 a level, as float32 (the add-on's buffer pads to
/// MAX_LEVELS levels with zeros): first kappa, the reference's dxi~ to the level's cells, from the anchor and from V,
/// then the motif's. None for a level whose kappa is past a float's range (the add-on raises).
pub fn level_buffer<M: Motif<IcoWorld>>(plan: &IcoPlan<M>) -> Option<Vec<[f32; 4]>> {
    let (anchor, corner) = (&plan.charts.anchor, &plan.charts.corner);
    let mut out = Vec::with_capacity(plan.levels.len() * LEVEL_ROWS);
    for (level, data) in plan.levels.iter().zip(&plan.data) {
        let kappa = |reference: &IcoReference| {
            let k = ldexp(1.0, reference.e_delta + *level as i64);
            k.is_finite().then(|| CHART_SIGN as f64 * k)
        };
        let rows = M::level_rows(data, kappa(anchor)?, kappa(corner)?, *level as i64 >= plan.fine_from);
        for k in 0..LEVEL_ROWS {
            out.push(row32(rows.get(k).copied().unwrap_or([0.0; 4])));
        }
    }
    Some(out)
}
