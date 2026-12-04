//! A cube sphere map's world and what's placed on it, the CPU side: the add-on's sphere.py, its World and the
//! functions round it (the surface under a point, rays, the nearest lattice point, the anchor's moves, points of the
//! cube placed on the sphere), function for function. What draws the sphere (its plan, levels and shader) and the
//! flight's glue aren't here.
//!
//! A world is N = 2^n, an anchor A (three whole numbers, a point of the cube's surface, |A|_max = N) and rho, the
//! map units to a unit (the lattice's finest whole step): the sphere's radius is rho N. Map coordinates are the
//! cube's axes in map units from the anchor's point on the sphere, so the numbers near the drone stay small however
//! big the sphere is, and nothing here subtracts two numbers of the radius' size: the surface's offset, the height
//! and a ray's hit are each worked out from kappa = 1 / R (0 once it's below any float) by an identity with no
//! cancellation, and offsets along the surface go through the chart's references at the anchor
//! ([`crate::sphere_chart`]).
//!
//! The anchor moves with the drone: [`recenter`] to the lattice point below it, [`dive`] and [`climb`] when the map
//! loops (the unit halves or doubles, the anchor's numbers with it). Each move makes the world anew, as the
//! add-on's does.
//!
//! The add-on's functions take arrays of points; these take one point (or a list where the points share a decision:
//! [`inverse_from_guess`]'s view fits them all).

use crate::numbers::{float_rational, int_float, ldexp};
use crate::sphere_chart::{self as chart, Charts, Complex, Reference, M3, V3};
use crate::sphere_exact::Placer;
use dashu::base::{BitTest, DivRemEuclid, UnsignedAbs};
use dashu::integer::IBig;
use dashu::rational::RBig;
use std::collections::HashMap;
use std::sync::Arc;

pub const LAYOUT: &str = "cube";
/// A level's cells are 2N / 2^level units.
pub const LEVEL_SHIFT: i64 = 1;
/// The chart's dz~ runs against the in-face axes (from the face's corner).
pub const CHART_SIGN: i64 = -1;
/// Radians N units span on the sphere at a face's middle (a face: 2N, 90 degrees).
pub const UNIT_ANGLE: f64 = std::f64::consts::FRAC_PI_4;

/// The charts a world keeps before it starts over.
const CHARTS_KEPT: usize = 8;

/// The cube's charts at a world's anchor, shared with whoever asked for them.
pub type WorldCharts = Arc<Charts<Reference>>;

/// N = 2^n, the anchor A and rho. The anchor folded into the chart's domain is A_f = G A (G a signed permutation):
/// (N, a, b).
#[derive(Clone, Debug)]
pub struct World {
    pub n: i64,
    pub anchor: [IBig; 3],
    pub rho: f64,
    pub folded: [IBig; 3],
    pub g: [[i64; 3]; 3],
    normal: V3,
    /// The charts by the powers of 2 of their views' sizes (the anchor's, the corner's).
    references: HashMap<(i64, i64), WorldCharts>,
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// |v| as numpy's norm: the root of the squares' sum.
fn norm(v: V3) -> f64 {
    dot(v, v).sqrt()
}

/// G v for a fold's matrix.
fn fold(g: &[[i64; 3]; 3], v: V3) -> V3 {
    [0, 1, 2].map(|i| g[i][0] as f64 * v[0] + g[i][1] as f64 * v[1] + g[i][2] as f64 * v[2])
}

/// G^T v: back from the folded frame.
fn unfold(g: &[[i64; 3]; 3], v: V3) -> V3 {
    [0, 1, 2].map(|i| g[0][i] as f64 * v[0] + g[1][i] as f64 * v[1] + g[2][i] as f64 * v[2])
}

/// The power of 2 at or under a view's size, a view of 0 taken as the smallest there is. None where the add-on's
/// raises: a NaN view, or one past a float's range.
pub(crate) fn view_power(units: f64) -> Option<i64> {
    let size = if 1e-300 > units { 1e-300 } else { units };
    let power = size.log2().floor();
    if power.is_finite() && power < 1024.0 { Some(power as i64) } else { None }
}

impl World {
    /// None unless n >= 0 and the anchor is on the cube's surface (|A|_max = N).
    pub fn new(n: i64, anchor: [IBig; 3], rho: f64) -> Option<World> {
        if n < 0 {
            return None;
        }
        let big_n = IBig::ONE << n as usize;
        let size = |c: &IBig| IBig::from(c.unsigned_abs());
        if anchor.iter().map(size).max() != Some(big_n) {
            return None;
        }
        let (folded, g) = chart::fold_point(&anchor);
        // n(A), cube axes: the anchor's reference's at a view of a unit, back through the fold
        let normal = unfold(&g, Reference::new(n, &folded[1], &folded[2], 1.0)?.n0);
        Some(World { n, anchor, rho, folded, g, normal, references: HashMap::new() })
    }

    /// N = 2^n.
    pub fn big_n(&self) -> IBig {
        IBig::ONE << self.n as usize
    }

    /// 1 / R in map units, 0 once it's below any float.
    pub fn kappa(&self) -> f64 {
        if self.n < 1070 { ldexp(1.0 / self.rho, -self.n) } else { 0.0 }
    }

    /// The chart's references at the folded anchor and the domain's corner, scaled for a view of view_units (and
    /// the corner's for corner_view_units, the view's if none or 0), kept by the powers of 2 of the sizes. None for
    /// a view that is not a number or past a float's range.
    pub fn charts(&mut self, view_units: f64, corner_view_units: Option<f64>) -> Option<WorldCharts> {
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
        let charts = Arc::new(Charts::cube(self.n, &self.folded[1], &self.folded[2], ldexp(1.0, key.0), Some(ldexp(1.0, key.1)))?);
        self.references.insert(key, charts.clone());
        Some(charts)
    }

    /// n(A), cube axes.
    pub fn normal(&self) -> V3 {
        self.normal
    }

    /// The world as a map keeps it: n, then the anchor's numbers in hexadecimal.
    pub fn text(&self) -> String {
        format!("{} {:x} {:x} {:x}", self.n, self.anchor[0], self.anchor[1], self.anchor[2])
    }

    /// The world a text holds. None for what isn't a cube world's text (the icosahedron's starts with its
    /// layout's name) or isn't a world.
    pub fn from_text(text: &str, rho: f64) -> Option<World> {
        let mut words = text.split_whitespace();
        let n: i64 = words.next()?.parse().ok()?;
        let mut number = || IBig::from_str_radix(words.next()?, 16).ok();
        let anchor = [number()?, number()?, number()?];
        if words.next().is_some() {
            return None;
        }
        World::new(n, anchor, rho)
    }

    /// A level's cell, in units.
    pub fn cell(&self, level: usize) -> RBig {
        RBig::from(self.big_n() << 1) / RBig::from(IBig::ONE << level)
    }

    /// From the folded anchor to the domain's corner (the cube's corner, where the corner's reference is), in
    /// units along a + i b. Infinite where a part is past a float's range (the add-on's raises).
    pub fn to_corner(&self) -> Complex {
        let big_n = self.big_n();
        Complex::new(int_float(&(&big_n - &self.folded[1])), int_float(&(&big_n - &self.folded[2])))
    }

    /// The anchor after a dive loop by 2^k.
    pub fn dived_anchor(&self, k: usize) -> [IBig; 3] {
        [0, 1, 2].map(|i| &self.anchor[i] << k)
    }

    /// An anchor on the 2^k times coarser lattice after a climb loop by 2^k (rounded down where it isn't on it).
    pub fn climbed_anchor(anchor: &[IBig; 3], k: usize) -> [IBig; 3] {
        let step = IBig::ONE << k;
        [0, 1, 2].map(|i| (&anchor[i]).div_rem_euclid(&step).0)
    }

    /// The world's exact placer at digits digits ([`crate::sphere_exact`]).
    pub fn placer(&self, digits: usize) -> Option<Placer> {
        Placer::new(self.n, &self.folded[1], &self.folded[2], self.g, self.rho, digits)
    }
}

// ----- the sphere's geometry, in map coordinates (cube axes, map units, the anchor's point at the origin) -----

/// N (n(p) - n(A)) for a map point p: n(p) the direction of p from the sphere's center, so for a point on the
/// sphere, its offset from the anchor, in units of 1 / N (map units / rho for small ones). Without cancellation
/// however big R is: with q = kappa p, n(p) = (q + n_A) / L, L = |q + n_A|, and
/// 1 - L = -(2 q.n_A + |q|^2) / (1 + L).
pub fn surface_offset(world: &World, p: V3) -> V3 {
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
pub fn height(world: &World, p: V3) -> f64 {
    let k = world.kappa();
    let s = 2.0 * dot(p, world.normal) + k * dot(p, p);
    let inside = 1.0 + k * s;
    s / (1.0 + (if inside < 0.0 { 0.0 } else { inside }).sqrt())
}

/// The unit direction from a map point toward the sphere's center.
pub fn down(world: &World, p: V3) -> V3 {
    let k = world.kappa();
    let v = [0, 1, 2].map(|i| k * p[i] + world.normal[i]);
    let size = norm(v);
    v.map(|c| -c / size)
}

/// The nearest t > 0 where the ray c + t r (map coordinates) meets the sphere, or infinity. The quadratic scaled by
/// kappa, which can be 0: kappa |r|^2 t^2 + 2 (kappa r.c + r.n_A) t + (kappa |c|^2 + 2 c.n_A) = 0, the nearer root
/// as q / (-b + sqrt(b^2 - a q)), which doesn't cancel.
pub fn ray_hit(world: &World, c: V3, r: V3) -> f64 {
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

// A view's size in units is guessed from its points' m (N times their directions' offsets), which is about right
// where the chart's stretch is about 1. Near the domain's corner, though, a point's offset in units grows past its m
// by a power of N (the cube's by N^(1/4)), so there the guess is too small by up to that much, and deep enough (past
// 2^1000) the chart scaled for it overflows. Then the guess grows GUESS_GROWTH times, up to GUESS_TRIES times, until
// the offsets come out finite. A view found more than GUESS_SLACK times past the charts' scale has them refit to it:
// the inverse copes with a view up to 2^200 past its scale, but the chart's forward direction (z^4, a move's offset)
// overflows past 2^256, and in the shallows a corner's guess is short by up to 2^(n / 4).
pub const GUESS_GROWTH: f64 = 18446744073709551616.0;
pub const GUESS_TRIES: usize = 48;
pub const GUESS_SLACK: f64 = 18446744073709551616.0;

/// What [`inverse_from_guess`] finds: the charts it settled on, and for each point its offset folded into the
/// domain, the fold's reflection, D (from the reference `corner` says) and, if asked for, dD/dm~.
#[derive(Clone, Debug)]
pub struct Found {
    pub charts: WorldCharts,
    pub folded: Vec<V3>,
    pub reflections: Vec<M3>,
    pub d: Vec<Complex>,
    pub jacobians: Option<Vec<[Complex; 3]>>,
    pub corner: Vec<bool>,
}

fn is_finite(z: Complex) -> bool {
    z.re.is_finite() && z.im.is_finite()
}

/// Map offsets m (N times, the map's cube axes) folded into the domain and taken back to D through the charts
/// scaled for a view of guess units, grown until every D is finite. None for a guess no charts can be made for.
pub fn inverse_from_guess(world: &mut World, m: &[V3], guess: f64, jacobian: bool, estimate: bool) -> Option<Found> {
    let g = world.g;
    let mut attempt = |view_units: f64, corner_view_units: Option<f64>| -> Option<Found> {
        let charts = world.charts(view_units, corner_view_units)?;
        let walls = charts.anchor.wall_distances();
        let mut found = Found {
            charts: charts.clone(),
            folded: Vec::with_capacity(m.len()),
            reflections: Vec::with_capacity(m.len()),
            d: Vec::with_capacity(m.len()),
            jacobians: jacobian.then(Vec::new),
            corner: Vec::with_capacity(m.len()),
        };
        for point in m {
            let (mf, r) = chart::fold_offsets(fold(&g, *point), walls, chart::FOLD_STEPS, &chart::WALLS);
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
        let to_corner = if found.corner.contains(&true) { world_to_corner(&found.charts) } else { chart::ZERO };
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

/// [`World::to_corner`] from a world's charts (which keep its anchor).
fn world_to_corner(charts: &Charts<Reference>) -> Complex {
    let anchor = &charts.anchor;
    Complex::new(int_float(&(&anchor.big_n - &anchor.a)), int_float(&(&anchor.big_n - &anchor.b)))
}

// ----- moving the anchor -----

/// A fold's reflection matrix (floats from the chart's fold_offsets()) as the exact signed permutation it is.
pub fn fold_matrix_exact(r: &M3) -> [[i64; 3]; 3] {
    r.map(|row| row.map(|x| x.round_ties_even() as i64))
}

/// A fraction rounded to the nearest whole number, halves to the even one (Python's round()).
pub(crate) fn round_half_even(x: &RBig) -> IBig {
    let denominator = IBig::from(x.denominator().clone());
    let (whole, rest) = x.numerator().div_rem_euclid(&denominator);
    let twice = IBig::from(rest) << 1;
    let up = twice > denominator || (twice == denominator && (&whole).unsigned_abs().bit(0));
    if up { whole + IBig::ONE } else { whole }
}

/// The lattice point (a multiple of step in every coordinate) nearest the point of the sphere below map point p,
/// and its offset from the anchor's point (map units, cube axes), exactly: the point below p folded into the
/// domain, its offset there rounded to the lattice, and back through the same fold, an isometry, so the offset is
/// the folded one's difference from the point below p, unfolded (no cancellation). None where the add-on's raises:
/// a point whose place in the chart isn't finite, a step that isn't positive.
pub fn nearest_vertex(world: &mut World, p: V3, step: &IBig) -> Option<([IBig; 3], V3)> {
    if *step <= IBig::ZERO {
        return None;
    }
    let m = surface_offset(world, p);
    let size = norm(m) * 4.0;
    let found = inverse_from_guess(world, &[m], if size > 1.0 { size } else { 1.0 }, false, false)?;
    let (reference, d, corner) = (&found.charts.anchor, found.d[0], found.corner[0]);
    let big_n = world.big_n();
    let (a, b) = (&world.folded[1], &world.folded[2]);
    let (base_a, base_b) = if corner { (&big_n, &big_n) } else { (a, b) };
    let step_fraction = RBig::from(step.clone());
    let rounded = |base: &IBig, part: f64| -> Option<IBig> {
        Some(step * round_half_even(&((RBig::from(base.clone()) + float_rational(part)?) / &step_fraction)))
    };
    // In the domain: N >= Pa >= Pb >= 0 (a lattice point on a wall is on both sides)
    let pa = rounded(base_a, d.re)?.min(big_n.clone()).max(IBig::ZERO);
    let pb = rounded(base_b, d.im)?.min(pa.clone()).max(IBig::ZERO);
    let m_new = reference.forward_scaled(reference.dz_of(&RBig::from(&pa - a), &RBig::from(&pb - b)));
    // (R G)^T: from the folded point's frame back to the map's
    let reflection = fold_matrix_exact(&found.reflections[0]);
    let turn = |i: usize, j: usize| (0..3).map(|k| reflection[j][k] * world.g[k][i]).sum::<i64>();
    let point = [big_n, pa, pb];
    let anchor = [0, 1, 2].map(|i| (0..3).map(|j| IBig::from(turn(i, j)) * &point[j]).sum::<IBig>());
    let mf = found.folded[0];
    let step_f = [m_new[0] - mf[0], m_new[1] - mf[1], m_new[2] - mf[2]];
    let offset = [0, 1, 2].map(|i| {
        world.rho * (m[i] + (turn(i, 0) as f64 * step_f[0] + turn(i, 1) as f64 * step_f[1] + turn(i, 2) as f64 * step_f[2]))
    });
    Some((anchor, offset))
}

/// If the lattice point nearest the point below map point p isn't the anchor and p is more than reach units from
/// the anchor's point (along the surface, roughly), moves the anchor there. Returns the move of the map's origin
/// (map units: the drone moves by minus it), or None.
pub fn recenter(world: &mut World, p: V3, reach: f64) -> Option<V3> {
    if norm(surface_offset(world, p)) < reach {
        return None;
    }
    let (anchor, offset) = nearest_vertex(world, p, &IBig::ONE)?;
    if anchor == world.anchor {
        return None;
    }
    *world = World::new(world.n, anchor, world.rho)?;
    Some(offset)
}

/// A dive loop by 2^k: the unit halves k times; everything in map units doubles, the sphere's radius too.
pub fn dive(world: &mut World, k: usize) {
    if let Some(dived) = World::new(world.n + k as i64, world.dived_anchor(k), world.rho) {
        *world = dived;
    }
}

pub fn can_climb(world: &World, k: usize) -> bool {
    world.n >= k as i64
}

/// A climb loop by 2^k: first the anchor moves to the nearest point of the 2^k times coarser lattice below map
/// point p, then the unit doubles k times. Returns the move of the map's origin before the loop (map units, at
/// the old scale: the drone moves by minus it first), or None for a world that can't climb that far (it stays as
/// it is).
pub fn climb(world: &mut World, k: usize, p: V3) -> Option<V3> {
    if !can_climb(world, k) {
        return None;
    }
    let (anchor, offset) = nearest_vertex(world, p, &(IBig::ONE << k))?;
    *world = World::new(world.n - k as i64, World::climbed_anchor(&anchor, k), world.rho)?;
    Some(offset)
}

// ----- points of the cube placed on the sphere, exactly: the forward direction, for what's built on it -----

/// N (n(A + d) - n(A)) (cube axes) for points A + d of the cube's surface, d their offsets from the anchor in
/// units along the cube's axes, as floats (exact for the lattice's points near the anchor: they're dyadic, with few
/// bits), within about view_units of it. The forward direction of what the GPU does per pixel, with no cancellation
/// at any depth:
/// - each point, in the anchor's folded frame, is folded into the chart's domain by reflecting it across the
///   domain's walls (exactly: on the cube, a reflection is a sign change or a swap of coordinates), noting which
///   walls in turn
/// - its offset from the folded anchor there goes through the chart (from the anchor, or from the cube's corner if
///   it's nearer that)
/// - and back through the same reflections on the sphere: a reflection s of the point's offset m from the anchor
///   is s m - 2 d nu, d the anchor's distance from the wall and nu its normal, so a chain of them is S m + c, c
///   summed from the walls' distances, never from N n(A) itself
///
/// None for a view no charts can be made for.
pub fn surface_offsets(world: &mut World, deltas: &[V3], view_units: f64) -> Option<Vec<V3>> {
    let charts = world.charts(view_units, None)?;
    let big_n = world.big_n();
    let (a, b) = (&world.folded[1], &world.folded[2]);
    let s = charts.anchor.wall_distances();
    // The folded anchor's distances from the domain's walls, on the cube: z = 0, y = z, x = y. A wall too far from
    // the view for anything in it to cross is infinitely far, so the folds never take it, and never add its
    // stand-in distance on the way back
    let from_walls = [b.clone(), a - b, &big_n - a];
    let w = [0, 1, 2].map(|k| if s[k] == chart::FAR_WALL_DISTANCE { f64::INFINITY } else { int_float(&from_walls[k]) });
    let to_corner = Complex::new(int_float(&(&big_n - a)), int_float(&(&big_n - b)));
    let mut out = Vec::with_capacity(deltas.len());
    for delta in deltas {
        let mut d = fold(&world.g, *delta);
        let mut walls = Vec::new();
        for _ in 0..chart::FOLD_STEPS {
            // How far the point is inside each wall (negative: past it), and the wall it's furthest past: a point
            // on a wall (a cube edge is on two walls' planes) can be rounded a fraction of a float's step past it,
            // and reflected it rounds back to itself, so taking the walls in order it would never get to the ones
            // it's really past (any wall it's past is a step of its fold, so the order changes nothing else)
            let inside = [d[2] + w[0], d[1] - d[2] + w[1], d[0] - d[1] + w[2]];
            // (a NaN counts as the furthest, as numpy's argmin has it)
            let mut wall = 0;
            for k in 0..3 {
                if inside[k].is_nan() {
                    wall = k;
                    break;
                }
                if inside[k] < inside[wall] {
                    wall = k;
                }
            }
            let folded = match wall {
                0 => [d[0], d[1], -2.0 * w[0] - d[2]],
                1 => [d[0], d[2] - w[1], d[1] + w[1]],
                _ => [d[1] - w[2], d[0] + w[2], d[2]],
            };
            // A point its reflection doesn't move is on its walls, to rounding: folded
            if !(inside[wall] < 0.0 && folded != d) {
                break;
            }
            d = folded;
            walls.push(wall);
        }
        // Folded, the point is on the face +x: its offset in the domain, along a + i b
        let at = Complex::new(d[1], d[2]);
        let mut m = if (at - to_corner).abs() < 0.5 * at.abs() {
            let from_corner = charts.corner.forward_difference(at - to_corner);
            [0, 1, 2].map(|i| charts.m_corner[i] + from_corner[i])
        } else {
            charts.anchor.forward_difference(at)
        };
        // Back through the point's reflections, first ones last:
        // m' = s_1 ... s_k m + sum_j s_1 ... s_(j-1) (-2 d_j nu_j)
        if !walls.is_empty() {
            let mut turn: M3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
            let mut shift = [0.0; 3];
            for wall in walls {
                let nu = chart::WALLS[wall];
                for i in 0..3 {
                    shift[i] += dot(turn[i], nu.map(|c| -2.0 * s[wall] * c));
                }
                turn = turn.map(|row| {
                    let along = dot(row, nu);
                    [0, 1, 2].map(|j| row[j] - 2.0 * along * nu[j])
                });
            }
            m = [0, 1, 2].map(|i| dot(turn[i], m) + shift[i]);
        }
        out.push(unfold(&world.g, m));
    }
    Some(out)
}

/// Points A + d of the cube's surface (see [`surface_offsets`]) on the sphere, in map coordinates from the map's
/// origin (R lift over the anchor's point), and the sphere's unit normals there: (points, normals).
pub fn placed(world: &mut World, deltas: &[V3], view_units: f64, lift: f64) -> Option<(Vec<V3>, Vec<V3>)> {
    let ms = surface_offsets(world, deltas, view_units)?;
    let normal = world.normal;
    // R lift, infinite past a float's range (the add-on's raises there)
    let raised = if lift != 0.0 { ldexp(lift * world.rho, world.n) } else { 0.0 };
    let mut points = Vec::with_capacity(ms.len());
    let mut normals = Vec::with_capacity(ms.len());
    for m in ms {
        let n = if world.n < 1070 { [0, 1, 2].map(|i| normal[i] + ldexp(m[i], -world.n)) } else { normal };
        let size = norm(n);
        normals.push(n.map(|c| c / size));
        points.push(if lift != 0.0 {
            [0, 1, 2].map(|i| world.rho * m[i] - raised * normal[i])
        } else {
            m.map(|c| world.rho * c)
        });
    }
    Some((points, normals))
}
