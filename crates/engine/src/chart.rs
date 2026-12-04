//! Charts: the shape a mesh's faces stand for, as the engine's lattices see it.
//!
//! Everything the engine asks of a map's shape is asked of its chart: a face's points, in floats and exactly, how a
//! level's points step from one placed exactly, its normals and corners, and how much it stretches and bends.
//!
//! - [`Bilinear`]: each face a bilinear patch through its corners (a triangle, the plane through its three).
//! - [`Chart`]: either that or a smooth limit surface ([`crate::smooth::Smooth`]), for the calls that work a level's
//!   points out on whichever the map has.

use crate::numbers::{ExactPoint, Q5, int_float, integer_ratio, quotient};
use crate::smooth::{COARSE_DEPTH, Smooth, Stop};
use dashu::integer::IBig;
use dashu::rational::RBig;

pub type V3 = [f64; 3];

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn times(k: f64, a: V3) -> V3 {
    [k * a[0], k * a[1], k * a[2]]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// A step of 1 in u or v moves a face's point by its Jacobian's columns: their singular values are bounded over a
/// face from a grid of this many points a side.
pub const SIGMA_GRID: usize = 9;
/// The most steps the nearest point on a twisted patch is looked for in.
pub const NEWTON_STEPS: usize = 12;

/// Why a mesh can't be charted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadMesh(pub String);

/// A face's point nearest a place: where it is, where it would be on the face's whole patch, and which sides that
/// one is past.
#[derive(Debug, Clone, PartialEq)]
pub struct Nearest {
    /// The nearest point within the face, as an offset in level steps from the lattice point asked from
    pub d: [f64; 2],
    /// The nearest on the face's whole patch (or plane), the same way
    pub free: [f64; 2],
    /// The sides `free` is past, the furthest first (a quad: 0 v low, 1 u high, 2 v high, 3 u low; a triangle: 0 v
    /// low, 1 the long side, 2 u low)
    pub past: Vec<usize>,
    /// The nearest point's place from the lattice point, in the mesh's units times the level's cells across
    pub place: V3,
}

/// The shape of a mesh with flat or twisted faces: each a bilinear patch through its corners,
/// `P0 + u eu + v ev + u v w`, with `P0` its corner 0, `eu` and `ev` its sides from there (to its corners 1 and
/// last) and the twist `w = P0 - P1 + P2 - P3` (0 for a triangle). In floats, and exactly: every coordinate is a
/// whole number over `2^e` (the mesh's own floats as they are).
#[derive(Debug, Clone, PartialEq)]
pub struct Bilinear {
    pub sides: Vec<u8>,
    pub p0: Vec<V3>,
    pub eu: Vec<V3>,
    pub ev: Vec<V3>,
    pub w: Vec<V3>,
    /// A ball round each face: its corners' mean and the furthest corner's distance. A patch lies in its corners'
    /// hull, so no point of it is nearer a place than that place's distance to the middle less the radius.
    pub middle: Vec<V3>,
    pub radius: Vec<f64>,
    /// How far a step of a face's parameters moves its point, at least and at most
    pub sigma_lo: Vec<f64>,
    pub sigma_hi: Vec<f64>,
    pub e: usize,
    /// Each face's P0, eu, ev and twist as whole numbers over 2^e
    exact: Vec<[[IBig; 3]; 4]>,
}

impl Bilinear {
    /// The chart of a mesh: its vertices' places, and each face's corners in its loop's order (3 or 4 of them).
    pub fn new(positions: &[V3], faces: &[Vec<usize>]) -> Result<Bilinear, BadMesh> {
        for (f, corners) in faces.iter().enumerate() {
            if corners.len() != 3 && corners.len() != 4 {
                return Err(BadMesh(format!("face {f} has {} corners (3 or 4)", corners.len())));
            }
            if let Some(&bad) = corners.iter().find(|&&c| c >= positions.len()) {
                return Err(BadMesh(format!("face {f} names vertex {bad} of {}", positions.len())));
            }
        }
        // Exactly: every coordinate over the same power of 2
        let mut ratios = Vec::with_capacity(positions.len());
        for (k, p) in positions.iter().enumerate() {
            let mut one = Vec::with_capacity(3);
            for &c in p {
                one.push(integer_ratio(c).ok_or_else(|| BadMesh(format!("vertex {k} isn't a place: {p:?}")))?);
            }
            ratios.push(one);
        }
        let e = ratios.iter().flatten().map(|(_, under)| *under).max().unwrap_or(0);
        let whole: Vec<[IBig; 3]> = ratios
            .iter()
            .map(|one| [0, 1, 2].map(|k| &one[k].0 << (e - one[k].1)))
            .collect();

        let n = faces.len();
        let mut chart = Bilinear {
            sides: Vec::with_capacity(n),
            p0: Vec::with_capacity(n),
            eu: Vec::with_capacity(n),
            ev: Vec::with_capacity(n),
            w: Vec::with_capacity(n),
            middle: Vec::with_capacity(n),
            radius: Vec::with_capacity(n),
            sigma_lo: Vec::with_capacity(n),
            sigma_hi: Vec::with_capacity(n),
            e,
            exact: Vec::with_capacity(n),
        };
        for corners in faces {
            let quad = corners.len() == 4;
            let last_index = corners[corners.len() - 1];
            let (first, second, third, last) =
                (positions[corners[0]], positions[corners[1]], positions[corners[2]], positions[last_index]);
            let w = if quad { sub(add(sub(first, second), third), last) } else { [0.0; 3] };
            let middle = if quad {
                times(0.25, add(add(add(first, second), third), last))
            } else {
                let sum = add(add(first, second), third);
                [sum[0] / 3.0, sum[1] / 3.0, sum[2] / 3.0]
            };
            let radius = [first, second, third, last].iter().map(|&c| norm(sub(c, middle))).fold(0.0, f64::max);
            chart.sides.push(corners.len() as u8);
            chart.p0.push(first);
            chart.eu.push(sub(second, first));
            chart.ev.push(sub(last, first));
            chart.w.push(w);
            chart.middle.push(middle);
            chart.radius.push(radius);

            let (p0, p1, p2, pl) = (&whole[corners[0]], &whole[corners[1]], &whole[corners[2]], &whole[last_index]);
            let twist = if quad {
                [0, 1, 2].map(|k| &p0[k] - &p1[k] + &p2[k] - &pl[k])
            } else {
                [IBig::ZERO, IBig::ZERO, IBig::ZERO]
            };
            chart.exact.push([p0.clone(), [0, 1, 2].map(|k| &p1[k] - &p0[k]), [0, 1, 2].map(|k| &pl[k] - &p0[k]), twist]);
        }
        // The Jacobian's singular values on a grid over each face, give or take what it can change between the
        // grid's points (by |w| times the way to the nearest: Weyl's inequality). A triangle's is the same all over.
        let step = 1.0 / (SIGMA_GRID - 1) as f64;
        for f in 0..n {
            let (mut least, mut most) = (f64::INFINITY, f64::NEG_INFINITY);
            for i in 0..SIGMA_GRID {
                for j in 0..SIGMA_GRID {
                    let (ju, jv) = chart.jacobian(f, i as f64 * step, j as f64 * step);
                    // A 3 x 2 matrix's singular values, from its Gram matrix's eigenvalues
                    let (a, b, c) = (dot(ju, ju), dot(ju, jv), dot(jv, jv));
                    let half = (a - c) / 2.0;
                    let (mean, gap) = ((a + c) / 2.0, (half * half + b * b).sqrt());
                    least = least.min((mean - gap).max(0.0).sqrt());
                    most = most.max((mean + gap).sqrt());
                }
            }
            let slack = norm(chart.w[f]) * 0.5f64.sqrt() / (SIGMA_GRID - 1) as f64;
            chart.sigma_lo.push((least - slack).max(0.0));
            chart.sigma_hi.push(most + slack);
        }
        Ok(chart)
    }

    pub fn len(&self) -> usize {
        self.sides.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sides.is_empty()
    }

    // ----- in floats -----

    /// Face `f`'s point at (u, v).
    pub fn point(&self, f: usize, u: f64, v: f64) -> V3 {
        add(add(add(self.p0[f], times(u, self.eu[f])), times(v, self.ev[f])), times(u * v, self.w[f]))
    }

    /// The columns of face `f`'s Jacobian at (u, v): how a step of u, and of v, moves the point.
    pub fn jacobian(&self, f: usize, u: f64, v: f64) -> (V3, V3) {
        (add(self.eu[f], times(v, self.w[f])), add(self.ev[f], times(u, self.w[f])))
    }

    /// Face `f`'s second derivatives (d2/du2, d2/du dv, d2/dv2): a bilinear patch's are none but its twist, the
    /// same all over it.
    pub fn hessian(&self, f: usize) -> (V3, V3, V3) {
        ([0.0; 3], self.w[f], [0.0; 3])
    }

    /// Face `f`'s unit normal at (u, v).
    pub fn normal(&self, f: usize, u: f64, v: f64) -> V3 {
        let (ju, jv) = self.jacobian(f, u, v);
        let n = cross(ju, jv);
        let length = norm(n);
        let length = if length > 0.0 { length } else { 1e-300 };
        [n[0] / length, n[1] / length, n[2] / length]
    }

    /// Face `f`'s patch about its point (I, J) of a level of M cells across: (a, b, w), so its point
    /// (I + i, J + j) is `i a + j b + i j w / M` from there (the mesh's units times M), exactly for a bilinear
    /// patch: the Jacobian's columns there in the level's cells, and the twist.
    pub fn frame(&self, f: usize, i: &IBig, j: &IBig, m: &IBig) -> (V3, V3, V3) {
        let w = self.w[f];
        (add(self.eu[f], times(quotient(j, m), w)), add(self.ev[f], times(quotient(i, m), w)), w)
    }

    /// Face `f`'s point (I + gi, J + gj) of a level of M cells across (gi, gj: small offsets) from its point
    /// (I, J), in the mesh's units times M. I, J and M can be any size.
    pub fn grid_offset(&self, f: usize, i: &IBig, j: &IBig, m: &IBig, gi: f64, gj: f64) -> V3 {
        let (a, b, w) = self.frame(f, i, j, m);
        let inv_m = quotient(&IBig::ONE, m);
        add(add(times(gi, a), times(gj, b)), times(gi * gj * inv_m, w))
    }

    /// Face `f`'s point at (ur + small du, vr + small dv) from its point at (ur, vr), over small. Exact for a
    /// bilinear patch: `du eu + dv ev + (ur dv + vr du + small du dv) w`.
    pub fn step(&self, f: usize, ur: f64, vr: f64, du: f64, dv: f64, small: f64) -> V3 {
        let twist = ur * dv + vr * du + small * du * dv;
        add(add(times(du, self.eu[f]), times(dv, self.ev[f])), times(twist, self.w[f]))
    }

    /// Face `f`'s corner points in its loop's order, a triangle's last twice.
    pub fn corners(&self, f: usize) -> [V3; 4] {
        let (p0, eu, ev, w) = (self.p0[f], self.eu[f], self.ev[f], self.w[f]);
        if self.sides[f] == 4 {
            [p0, add(p0, eu), add(add(add(p0, eu), ev), w), add(p0, ev)]
        } else {
            [p0, add(p0, eu), add(p0, ev), add(p0, ev)]
        }
    }

    /// Face `f`'s size: the geometric mean of its sides' lengths at its corner 0.
    pub fn edge_size(&self, f: usize) -> f64 {
        (norm(self.eu[f]) * norm(self.ev[f])).sqrt()
    }

    /// How much face `f`'s patch bends at most (its mixed second derivative's length).
    pub fn twist_norm(&self, f: usize) -> f64 {
        norm(self.w[f])
    }

    /// Face `f`'s point nearest `r` (the mesh's units times N, from its point (I, J) of level N).
    pub fn nearest(&self, f: usize, i: &IBig, j: &IBig, n: &IBig, r: V3) -> Nearest {
        let (a, b, w) = self.frame(f, i, j, n);
        let inv_n = quotient(&IBig::ONE, n);
        let (d, free, past) = if self.sides[f] == 4 {
            let limits = [-int_float(i), int_float(&(n - i)), -int_float(j), int_float(&(n - j))];
            nearest_in_face(a, b, w, inv_n, r, limits)
        } else {
            nearest_in_triangle(a, b, r, -int_float(i), -int_float(j), int_float(&(n - i - j)))
        };
        let place = add(add(times(d[0], a), times(d[1], b)), times(d[0] * d[1] * inv_n, w));
        Nearest { d, free, past, place }
    }

    // ----- exactly -----

    /// Face `f`'s point (I, J) of a level of M cells across, exactly:
    /// `(I M eu + J M ev + I J w + M^2 P0) / (M^2 2^e)`.
    pub fn exact_point(&self, f: usize, i: &IBig, j: &IBig, m: &IBig) -> ExactPoint {
        let [p0, eu, ev, w] = &self.exact[f];
        let (mm, im, jm, ij) = (m * m, i * m, j * m, i * j);
        let x = (0..3).map(|k| &mm * &p0[k] + &im * &eu[k] + &jm * &ev[k] + &ij * &w[k]).collect();
        ExactPoint { x, d: mm << self.e }
    }

    /// Face `f`'s point at (u, v) given in Q(sqrt 5), exactly, in the mesh's units.
    pub fn point_q5(&self, f: usize, u: &Q5, v: &Q5) -> [Q5; 3] {
        let [p0, eu, ev, tw] = &self.exact[f];
        let uv = u.mul(v);
        let scale = RBig::from_parts(IBig::ONE, dashu::integer::UBig::ONE << self.e);
        [0, 1, 2].map(|k| {
            let whole = |x: &IBig| RBig::from(x.clone());
            Q5::new(whole(&p0[k]), RBig::ZERO)
                .add(&u.scale(&whole(&eu[k])))
                .add(&v.scale(&whole(&ev[k])).add(&uv.scale(&whole(&tw[k]))))
                .scale(&scale)
        })
    }
}

/// The least-squares answer to `x0 a + x1 b = r` (a 3 x 2 system), the shortest one where a and b don't span a
/// plane.
pub(crate) fn least_squares(a: V3, b: V3, r: V3) -> [f64; 2] {
    let (g11, g12, g22) = (dot(a, a), dot(a, b), dot(b, b));
    let (c1, c2) = (dot(a, r), dot(b, r));
    let det = g11 * g22 - g12 * g12;
    // Well apart from parallel: the normal equations. (Singular values under 3 eps of the biggest count as none.)
    let cut = 3.0 * f64::EPSILON;
    let (mean, gap) = ((g11 + g22) / 2.0, (((g11 - g22) / 2.0).powi(2) + g12 * g12).sqrt());
    let (big, small) = (mean + gap, (mean - gap).max(0.0));
    if big <= 0.0 {
        return [0.0, 0.0];
    }
    if small.sqrt() > cut * big.sqrt() && det > 0.0 {
        return [(g22 * c1 - g12 * c2) / det, (g11 * c2 - g12 * c1) / det];
    }
    // One direction only: along the Gram matrix's leading eigenvector
    let v = if g12.abs() > 0.0 { [big - g22, g12] } else if g11 >= g22 { [1.0, 0.0] } else { [0.0, 1.0] };
    let length = (v[0] * v[0] + v[1] * v[1]).sqrt();
    let v = [v[0] / length, v[1] / length];
    let along = (v[0] * c1 + v[1] * c2) / big;
    [along * v[0], along * v[1]]
}

/// On the plane `d0 a + d1 b`, how fast `d0 + d1` changes per unit across the plane: the length of its gradient.
fn plane_slope(a: V3, b: V3) -> f64 {
    // The pseudo-inverse's transpose times (1, 1): [a b] (G^-1 (1, 1))
    let (g11, g12, g22) = (dot(a, a), dot(a, b), dot(b, b));
    let det = g11 * g22 - g12 * g12;
    if det <= 0.0 {
        return 0.0;
    }
    let (y0, y1) = ((g22 - g12) / det, (g11 - g12) / det);
    norm(add(times(y0, a), times(y1, b)))
}

/// The best of a face's sides' nearest points to `r`: each side as (its point at t = 0, its direction, t's range,
/// (d0, d1) at t). A side 2^1000 units off overflows: not it.
fn best_on_sides(sides: &[Option<(V3, V3, f64, f64, [f64; 2], [f64; 2])>], place: impl Fn([f64; 2]) -> V3, r: V3) -> Option<[f64; 2]> {
    let (mut best, mut best_square) = (None, f64::INFINITY);
    for side in sides.iter().flatten() {
        let &(origin, direction, low, high, at0, per_t) = side;
        let mut t = dot(sub(r, origin), direction) / dot(direction, direction).max(1e-300);
        t = t.max(low).min(high);
        if !t.is_finite() {
            continue;
        }
        let candidate = [at0[0] + per_t[0] * t, at0[1] + per_t[1] * t];
        let off = sub(place(candidate), r);
        let square = dot(off, off);
        if square.is_finite() && square < best_square {
            (best, best_square) = (Some(candidate), square);
        }
    }
    best
}

/// The sides a point is past, the furthest first.
fn past_order(past: &[f64]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..past.len()).filter(|&s| past[s] > 0.0).collect();
    order.sort_by(|&x, &y| past[y].partial_cmp(&past[x]).unwrap_or(std::cmp::Ordering::Equal));
    order
}

/// In a face whose points from a base are `X(d) = d0 a + d1 b + d0 d1 w inv_n` (d in level steps), within
/// `limits` (u low, u high, v low, v high: any of them infinite), the d of its point nearest `r`: (d, the d nearest
/// r on the face's whole patch, which sides that one is past).
///
/// Newton's steps: Gauss-Newton converges by the height over the patch's curvature radius a step, slowly on a
/// curved quad with the drone high over it, so a twisted patch's steps take its one second derivative against the
/// residual too, while that keeps the step a descent.
pub fn nearest_in_face(a: V3, b: V3, w: V3, inv_n: f64, r: V3, limits: [f64; 4]) -> ([f64; 2], [f64; 2], Vec<usize>) {
    let tw = times(inv_n, w);
    let (mut d0, mut d1) = (0.0f64, 0.0f64);
    for _ in 0..NEWTON_STEPS {
        let u = add(a, times(d1, tw));
        let v = add(b, times(d0, tw));
        let dd = d0 * d1;
        let e = [0, 1, 2].map(|k| d0 * a[k] + d1 * b[k] + dd * tw[k] - r[k]);
        let (g11, g12, g22) = (dot(u, u), dot(u, v), dot(v, v));
        let (c1, c2) = (dot(u, e), dot(v, e));
        let twist = dot(e, tw);
        let h12 = g12 + twist;
        let det = g11 * g22 - h12 * h12;
        let (s0, s1) = if twist.abs() > 1e-12 * (g11 + g22) && g11 > 0.0 && det > 0.0 {
            (-(g22 * c1 - h12 * c2) / det, -(g11 * c2 - h12 * c1) / det)
        } else {
            let det = g11 * g22 - g12 * g12;
            if det > 1e-24 * (g11 + g22) * (g11 + g22) {
                (-(g22 * c1 - g12 * c2) / det, -(g11 * c2 - g12 * c1) / det)
            } else {
                let s = least_squares(u, v, [-e[0], -e[1], -e[2]]);
                (s[0], s[1])
            }
        };
        d0 += s0;
        d1 += s1;
        if !(s0.abs() > 1e-15 * (1.0 + d0.abs()) || s1.abs() > 1e-15 * (1.0 + d1.abs())) {
            break;
        }
    }
    let d = [d0, d1];
    let [lo_u, hi_u, lo_v, hi_v] = limits;
    // How far past each side, in units along the surface
    let past = [(lo_v - d1) * norm(b), (d0 - hi_u) * norm(a), (d1 - hi_v) * norm(b), (lo_u - d0) * norm(a)];
    let order = past_order(&past);
    if order.is_empty() {
        return (d, d, order);
    }
    let side = |s: usize| {
        let fixed = [lo_v, hi_u, hi_v, lo_u][s];
        if !fixed.is_finite() {
            return None;
        }
        Some(if s % 2 == 0 {
            (times(fixed, b), add(a, times(fixed, tw)), lo_u, hi_u, [0.0, fixed], [1.0, 0.0])
        } else {
            (times(fixed, a), add(b, times(fixed, tw)), lo_v, hi_v, [fixed, 0.0], [0.0, 1.0])
        })
    };
    let sides = [side(0), side(1), side(2), side(3)];
    let place = |c: [f64; 2]| add(add(times(c[0], a), times(c[1], b)), times(c[0] * c[1], tw));
    (best_on_sides(&sides, place, r).unwrap_or(d), d, order)
}

/// In a triangle whose points from a base are `X(d) = d0 a + d1 b`, where `d0 >= lo_u`, `d1 >= lo_v` and
/// `d0 + d1 <= room` (any of them infinite), the d of its point nearest `r`, like [`nearest_in_face`].
pub fn nearest_in_triangle(a: V3, b: V3, r: V3, lo_u: f64, lo_v: f64, room: f64) -> ([f64; 2], [f64; 2], Vec<usize>) {
    let d = least_squares(a, b, r);
    // Across the long side, d0 + d1 changes by the length of its gradient on the face's plane per unit
    let slope = plane_slope(a, b);
    let past = [(lo_v - d[1]) * norm(b), (d[0] + d[1] - room) / slope.max(1e-300), (lo_u - d[0]) * norm(a)];
    let order = past_order(&past);
    if order.is_empty() {
        return (d, d, order);
    }
    let finite = |x: f64, side| if x.is_finite() { Some(side) } else { None };
    let sides = [
        finite(lo_v, (times(lo_v, b), a, lo_u, room - lo_v, [0.0, lo_v], [1.0, 0.0])),
        finite(room, (times(room, b), sub(a, b), lo_u, room - lo_v, [0.0, room], [1.0, -1.0])),
        finite(lo_u, (times(lo_u, a), b, lo_v, room - lo_u, [lo_u, 0.0], [0.0, 1.0])),
    ];
    let place = |c: [f64; 2]| add(times(c[0], a), times(c[1], b));
    (best_on_sides(&sides, place, r).unwrap_or(d), d, order)
}

/// The shape the tiles are on: a mesh's flat or twisted faces, or its smooth limit surface. A smooth chart's
/// irregular faces' trees are given as they're asked for, so its answer may be [`Stop::Need`] first: given what it
/// names, the same question is asked again.
pub enum Chart<'a> {
    Flat(&'a Bilinear),
    Smooth(&'a Smooth),
}

impl Chart<'_> {
    pub fn flat(&self) -> bool {
        matches!(self, Chart::Flat(_))
    }

    /// How many faces the chart has.
    pub fn len(&self) -> usize {
        match self {
            Chart::Flat(chart) => chart.len(),
            Chart::Smooth(chart) => chart.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Tiles' points (their faces' roots at `ur`, `vr`) `per` steps (du, dv) each of `small` from their roots,
    /// over `small`: three numbers a point. `unit`: the world's unit in the faces' parameters (see
    /// [`Smooth::step`]).
    #[allow(clippy::too_many_arguments)]
    pub fn steps(
        &self, face: &[i64], ur: &[f64], vr: &[f64], du: &[f64], dv: &[f64], per: usize, small: f64, unit: Option<f64>,
    ) -> Result<Vec<f64>, Stop> {
        match self {
            Chart::Smooth(chart) => chart.step(face, ur, vr, du, dv, per, small, unit),
            Chart::Flat(chart) => {
                let mut out = Vec::with_capacity(du.len() * 3);
                for t in 0..face.len() {
                    for q in t * per..(t + 1) * per {
                        out.extend_from_slice(&chart.step(face[t] as usize, ur[t], vr[t], du[q], dv[q], small));
                    }
                }
                Ok(out)
            }
        }
    }

    /// Faces' first and second derivatives at (u, v): d/du, d/dv, d2/du2, d2/du dv, d2/dv2, three numbers a point
    /// each.
    pub fn derivatives(&self, face: &[i64], u: &[f64], v: &[f64]) -> Result<Vec<Vec<f64>>, Stop> {
        match self {
            Chart::Smooth(chart) => chart.evaluate(face, u, v, &[(1, 0), (0, 1), (2, 0), (1, 1), (0, 2)], None),
            Chart::Flat(chart) => {
                let mut out: Vec<Vec<f64>> = (0..5).map(|_| Vec::with_capacity(face.len() * 3)).collect();
                for t in 0..face.len() {
                    let (ju, jv) = chart.jacobian(face[t] as usize, u[t], v[t]);
                    let (uu, uv, vv) = chart.hessian(face[t] as usize);
                    for (k, vector) in [ju, jv, uu, uv, vv].iter().enumerate() {
                        out[k].extend_from_slice(vector);
                    }
                }
                Ok(out)
            }
        }
    }

    /// Faces' points at float (u, v) (a smooth chart's walked down its irregular faces' trees as far as
    /// [`COARSE_DEPTH`], as the host's own points are).
    pub fn points(&self, face: &[i64], u: &[f64], v: &[f64]) -> Result<Vec<V3>, Stop> {
        match self {
            Chart::Flat(chart) => Ok((0..face.len()).map(|t| chart.point(face[t] as usize, u[t], v[t])).collect()),
            Chart::Smooth(chart) => {
                let found = chart.evaluate(face, u, v, &[(0, 0)], Some(COARSE_DEPTH))?;
                Ok(found[0].chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect())
            }
        }
    }

    /// Face f's unit normal at (u, v), a point at a time (the add-on's chart.normal(): a smooth chart's
    /// [`crate::smooth::Smooth::normal`], NORMAL_DEPTH down with its corner walk; a flat one's as in normals())
    pub fn normal(&self, f: usize, u: f64, v: f64) -> Result<V3, Stop> {
        match self {
            Chart::Flat(_) => Ok(self.normals(&[f as i64], &[u], &[v])?[0]),
            Chart::Smooth(chart) => chart.normal(f, u, v),
        }
    }

    /// Faces' normals at (u, v) as the host takes them (a smooth chart's moved off its extraordinary corners first:
    /// [`Smooth::off_corner`]), unit length (a cross product of 0 left at 0).
    pub fn normals(&self, face: &[i64], u: &[f64], v: &[f64]) -> Result<Vec<V3>, Stop> {
        let unit = |n: V3| {
            let length = norm(n).max(1e-300);
            [n[0] / length, n[1] / length, n[2] / length]
        };
        match self {
            Chart::Flat(chart) => Ok((0..face.len()).map(|t| {
                let (ju, jv) = chart.jacobian(face[t] as usize, u[t], v[t]);
                unit(cross(ju, jv))
            }).collect()),
            Chart::Smooth(chart) => {
                let (mut us, mut vs) = (Vec::with_capacity(face.len()), Vec::with_capacity(face.len()));
                for t in 0..face.len() {
                    let (a, b) = chart.off_corner(face[t] as usize, u[t], v[t]);
                    us.push(a);
                    vs.push(b);
                }
                let found = chart.evaluate(face, &us, &vs, &[(1, 0), (0, 1)], Some(COARSE_DEPTH))?;
                Ok((0..face.len()).map(|t| {
                    let ju = [found[0][3 * t], found[0][3 * t + 1], found[0][3 * t + 2]];
                    let jv = [found[1][3 * t], found[1][3 * t + 1], found[1][3 * t + 2]];
                    unit(cross(ju, jv))
                }).collect())
            }
        }
    }

    /// Face `f`'s size: the geometric mean of its sides' lengths at its corner 0, as chords between the chart's points at
    /// the face's corners: a flat chart's are the mesh's own ([`Bilinear::edge_size`]), a smooth chart's its limit
    /// surface's points at them (each worked out exactly and rounded once, as the add-on's
    /// `SubdivisionChart.edge_sizes()` has them), which are not the mesh's vertices: a smooth Suzanne's faces are some
    /// 2e-4 smaller. A level's cells are sized by it (`sub_pieces::cell_size`).
    pub fn edge_size(&self, f: usize) -> Result<f64, Stop> {
        match self {
            Chart::Flat(chart) => Ok(chart.edge_size(f)),
            Chart::Smooth(chart) => {
                if f >= chart.len() {
                    return Err(Stop::Bad(format!("face {f} of {}", chart.len())));
                }
                let corners = chart.kinds[f].corners();
                let at = |(u, v): (f64, f64)| -> Result<V3, Stop> {
                    let point = chart.exact_point(f, &RBig::from(u as i64), &RBig::from(v as i64))?;
                    Ok(point.map(|c| quotient(c.numerator(), &IBig::from(c.denominator().clone()))))
                };
                // (a triangle's last corner twice, as a quad's fourth is its fourth)
                let (p0, p1, p3) = (at(corners[0])?, at(corners[1])?, at(corners[corners.len() - 1])?);
                Ok((norm(sub(p1, p0)) * norm(sub(p3, p0))).sqrt())
            }
        }
    }

    /// Face f's point at exact (u, v) in Q(sqrt 5), exactly.
    pub fn point_q5(&self, f: usize, u: &Q5, v: &Q5) -> Result<[Q5; 3], Stop> {
        match self {
            Chart::Flat(chart) => Ok(chart.point_q5(f, u, v)),
            Chart::Smooth(chart) => chart.exact_point(f, u, v),
        }
    }
}
