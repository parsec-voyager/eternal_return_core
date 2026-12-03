//! Conformal charts of the sphere for endless sphere maps, exact at any depth: Rančić, Purser and Mesinger (1996)'s
//! conformal cube, whose lattice runs straight across the cube's edges and pinches at its 8 corners, and the conformal
//! icosahedron. The add-on's sphere_chart.py, function for function.
//!
//! The sphere is symmetric under the cube's 48 rotations and reflections, and so is its lattice (and the pattern
//! drawn on it), so everything is worked out in one fundamental triangle of them, the domain: on face +x, from the
//! face's center to its edge's midpoint to its corner, the directions with x >= y >= z >= 0. Any point of the sphere
//! is folded into it by reflecting it across the domain's three walls (the planes z = 0, y = z and x = y: a face's
//! midline, its diagonal and its edge), and folding never moves two points further apart.
//!
//! In the domain, one series does: Rančić's, around the face's corner. A point P = (N, a, b) on the cube (N units
//! from its center to a face, a and b whole for the lattice's vertices, N >= a >= b >= 0) has
//!
//! ```text
//! z = ((N - a) + i (N - b)) / 2N,  Z = z^4,  W = sum A_k Z^k,  u = e^(i pi/6) (i W)^(1/3),
//! w = (u - RA) / (CB + CC u)  (stereographic, from the face's center),  n = (1 - |w|^2, 2w) / (1 + |w|^2)
//! ```
//!
//! (n's x first, then the face's y + i z). Its real coefficients put the face's edge and diagonal exactly on their
//! walls; the midline is only as good as the coefficients, off by about 3e-16, which deep down would be a seam of
//! 3e-16 N units. So the anchor's distance from each wall is measured from the wall's nearest lattice point, its
//! foot ([`Reference::wall_distances`]): the chart is then, in effect, Rančić's moved by those 3e-16 onto the walls,
//! and folds join exactly.
//!
//! Deep down every difference from the anchor is far smaller than the numbers it's a difference of. So the chart is
//! worked out as differences, each step of it by an identity with no cancellation (the quartic's for z^4, divided
//! differences for the series, the cube root's (a - b) / (a^2 + ab + b^2), the Mobius map's and the stereographic
//! projection's), and every value is scaled by a power of 2 chosen for the anchor and the view ([`Reference`]): its
//! absolute values by the anchor's distance from the corner, which deep in a corner dive is far below 2^-1000, and
//! its differences by the view's size. So the same arithmetic holds from the globe down, in floats, with nothing
//! smaller than about 2^-30 of what's kept.
//!
//! Lattice points are exact whole numbers (`IBig`), exact offsets fractions (`RBig`). Points are given in units
//! (a, b), offsets D as complex numbers D_a + i D_b.
//!
//! The conformal icosahedron's chart ([`IcoReference`]) is the second half: the same arithmetic on its own domain,
//! 1/120 of the sphere.
//!
//! The complex arithmetic is spelled out ([`Complex`]) the way the add-on's numpy does it (a real times a complex as
//! two complex numbers multiplied, Smith's division), so that infinities and NaN come out where the add-on's do and
//! the two agree to rounding everywhere.

use crate::numbers::{ldexp, quotient};
use dashu::base::{BitTest, Signed, UnsignedAbs};
use dashu::integer::IBig;
use dashu::rational::RBig;
use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI};
use std::ops::{Add, Div, Mul, Neg, Sub};
use std::sync::OnceLock;

pub type V3 = [f64; 3];
pub type M3 = [[f64; 3]; 3];

// ----- complex numbers -----

/// A complex number of two floats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Complex {
    pub re: f64,
    pub im: f64,
}

pub const ZERO: Complex = Complex { re: 0.0, im: 0.0 };
pub const ONE: Complex = Complex { re: 1.0, im: 0.0 };
pub const I: Complex = Complex { re: 0.0, im: 1.0 };

impl From<f64> for Complex {
    fn from(x: f64) -> Complex {
        Complex { re: x, im: 0.0 }
    }
}

impl Add for Complex {
    type Output = Complex;
    fn add(self, o: Complex) -> Complex {
        Complex { re: self.re + o.re, im: self.im + o.im }
    }
}

impl Sub for Complex {
    type Output = Complex;
    fn sub(self, o: Complex) -> Complex {
        Complex { re: self.re - o.re, im: self.im - o.im }
    }
}

impl Neg for Complex {
    type Output = Complex;
    fn neg(self) -> Complex {
        Complex { re: -self.re, im: -self.im }
    }
}

impl Mul for Complex {
    type Output = Complex;
    fn mul(self, o: Complex) -> Complex {
        Complex { re: self.re * o.re - self.im * o.im, im: self.re * o.im + self.im * o.re }
    }
}

/// A real times a complex, as two complex numbers multiplied (an infinite real times a 0 is NaN, as the add-on's).
impl Mul<Complex> for f64 {
    type Output = Complex;
    fn mul(self, o: Complex) -> Complex {
        Complex::from(self) * o
    }
}

/// Smith's division, as numpy does it: no overflow on the way for parts up to a float's range.
impl Div for Complex {
    type Output = Complex;
    fn div(self, o: Complex) -> Complex {
        let (re, im) = (o.re.abs(), o.im.abs());
        if re >= im {
            if re == 0.0 && im == 0.0 {
                return Complex { re: self.re / re, im: self.im / re };
            }
            let ratio = o.im / o.re;
            let scale = 1.0 / (o.re + o.im * ratio);
            Complex { re: (self.re + self.im * ratio) * scale, im: (self.im - self.re * ratio) * scale }
        } else {
            let ratio = o.re / o.im;
            let scale = 1.0 / (o.im + o.re * ratio);
            Complex { re: (self.re * ratio + self.im) * scale, im: (self.im * ratio - self.re) * scale }
        }
    }
}

impl Div<f64> for Complex {
    type Output = Complex;
    fn div(self, o: f64) -> Complex {
        self / Complex::from(o)
    }
}

impl Complex {
    pub fn new(re: f64, im: f64) -> Complex {
        Complex { re, im }
    }

    /// |z|, with no overflow or underflow on the way.
    pub fn abs(self) -> f64 {
        self.re.hypot(self.im)
    }

    /// z's angle, from -pi to pi.
    pub fn arg(self) -> f64 {
        self.im.atan2(self.re)
    }

    pub fn conj(self) -> Complex {
        Complex { re: self.re, im: -self.im }
    }

    pub fn is_zero(self) -> bool {
        self.re == 0.0 && self.im == 0.0
    }

    /// z^n for a small whole n, by squaring.
    pub fn powi(self, n: u32) -> Complex {
        let (mut out, mut power, mut mask) = (ONE, self, 1u32);
        while mask != 0 && n >= mask {
            if n & mask != 0 {
                out = out * power;
            }
            mask <<= 1;
            power = power * power;
        }
        out
    }

    /// z^p for a real p > 0, the principal value: 0 for 0.
    pub fn powf(self, p: f64) -> Complex {
        if self.is_zero() {
            return ZERO;
        }
        let (size, angle) = (self.abs().powf(p), self.arg() * p);
        Complex { re: size * angle.cos(), im: size * angle.sin() }
    }

    /// size e^(i angle).
    fn polar(size: f64, angle: Complex) -> Complex {
        Complex::from(size) * Complex { re: angle.im.cos(), im: angle.im.sin() }
    }
}

// ----- the cube's chart -----

/// Rančić et al. (1996), Table B1: W(Z) = sum A[k] Z^k.
pub const A_RANCIC: [f64; 31] = [
    0.00000000000000, 1.47713062600964, -0.38183510510174, -0.05573058001191, -0.00895883606818,
    -0.00791315785221, -0.00486625437708, -0.00329251751279, -0.00235481488325, -0.00175870527475,
    -0.00135681133278, -0.00107459847699, -0.00086944475948, -0.00071607115121, -0.00059867100093,
    -0.00050699063239, -0.00043415191279, -0.00037541003286, -0.00032741060100, -0.00028773091482,
    -0.00025458777519, -0.00022664642371, -0.00020289261022, -0.00018254510830, -0.00016499474461,
    -0.00014976117168, -0.00013646173946, -0.00012478875823, -0.00011449267279, -0.00010536946150,
    -0.00009725109376,
];
/// sqrt 3 - 1.
pub const RA: f64 = 0.7320508075688772;
pub const CB: Complex = Complex { re: -1.0, im: 1.0 };
/// RA CB / 2.
pub const CC: Complex = Complex { re: -0.3660254037844386, im: 0.3660254037844386 };
/// e^(i pi/6).
pub const I13: Complex = Complex { re: 0.8660254037844387, im: 0.49999999999999994 };
/// The Mobius map's determinant, for its differences (and its inverse's): (u - RA) / (CB + CC u) has
/// ad - bc = CB + CC RA.
pub const MOBIUS_DET: Complex = Complex { re: -1.2679491924311226, im: 1.2679491924311226 };

/// The domain's walls, inward normals (cube axes): the face's midline, its diagonal, its edge. Every mirror of the
/// cube's symmetry is one of these turned by a symmetry, and a point of the domain is on the positive side of all
/// three.
pub const WALLS: M3 = [[0.0, 0.0, 1.0], [0.0, FRAC_1_SQRT_2, -FRAC_1_SQRT_2], [FRAC_1_SQRT_2, -FRAC_1_SQRT_2, 0.0]];
pub const MIDLINE: usize = 0;
pub const DIAGONAL: usize = 1;
pub const EDGE: usize = 2;
/// A wall further than FAR_WALL views from the anchor is never near anything in view: its distance is
/// FAR_WALL_DISTANCE, which fits a float32.
pub const FAR_WALL: f64 = 16777216.0;
pub const FAR_WALL_DISTANCE: f64 = 1.0e30;
/// Folding takes at most 9 reflections (the cube group's longest element), but rounding near a wall can ask for one
/// more.
pub const FOLD_STEPS: usize = 12;
/// The series' terms and Newton steps of an estimate (a view's extent): good to float32's rounding.
pub const ESTIMATE_TERMS: usize = 14;
pub const ESTIMATE_NEWTON: usize = 2;
/// The Newton steps of the chart backward, which reach a float's rounding.
pub const NEWTON: usize = 4;

/// numerator / denominator * 2^exponent as a float, for whole numbers of any size: exact to rounding, 0 below a
/// float's range and infinity past it (never an overflow on the way). NaN for a denominator of 0.
pub fn fraction_float(numerator: &IBig, denominator: &IBig, exponent: i64) -> f64 {
    if exponent >= 0 {
        quotient(&(numerator << exponent as usize), denominator)
    } else {
        quotient(numerator, &(denominator << exponent.unsigned_abs() as usize))
    }
}

/// A fraction times 2^exponent as a float ([`fraction_float`] of its parts).
fn fraction_scaled(value: &RBig, exponent: i64) -> f64 {
    fraction_float(value.numerator(), &IBig::from(value.denominator().clone()), exponent)
}

/// Whether dz~ (views) is past FAR_WALL, for any size of dz~: its length overflows on parts past half a float's
/// range.
pub fn is_far(dz: Complex) -> bool {
    dz.re.abs().max(dz.im.abs()) > FAR_WALL || dz.abs() > FAR_WALL
}

/// |v|, with no overflow or underflow on the way.
pub fn length(v: V3) -> f64 {
    v[0].hypot(v[1]).hypot(v[2])
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// log2 of a positive whole number of any size (its floor, and its fraction to a float's digits). NaN for 0 and
/// negative numbers.
pub fn log2_int(n: &IBig) -> f64 {
    if !n.is_positive() {
        return f64::NAN;
    }
    let size = n.unsigned_abs();
    let shift = size.bit_len().saturating_sub(60);
    let top = u64::try_from(size >> shift).unwrap_or(u64::MAX);
    shift as f64 + (top as f64).log2()
}

/// floor(log2 of a view's size), a view of 0 taken as the smallest there is.
fn view_exponent(view_units: f64) -> i64 {
    // max() as Python's: a NaN view is kept (and floors to nothing sensible: its reference is all NaN)
    let size = if 1e-300 > view_units { 1e-300 } else { view_units };
    size.log2().floor() as i64
}

/// The cube point P (three whole numbers, on the cube's surface) folded into the domain, exactly, and the signed
/// permutation G that does it: G P is the folded point, x >= y >= z >= 0. Points on the domain's walls fold either
/// way; the first sorted one is taken.
pub fn fold_point(p: &[IBig; 3]) -> ([IBig; 3], [[i64; 3]; 3]) {
    let absolute: Vec<IBig> = p.iter().map(|c| IBig::from(c.unsigned_abs())).collect();
    let mut order = [0usize, 1, 2];
    // Stable, so equal coordinates keep their order
    order.sort_by(|i, j| absolute[*j].cmp(&absolute[*i]));
    let mut g = [[0i64; 3]; 3];
    for (row, i) in order.iter().enumerate() {
        g[row][*i] = if p[*i] >= IBig::ZERO { 1 } else { -1 };
    }
    (order.map(|i| absolute[i].clone()), g)
}

/// sum series[k] Z^(k-1) over the first `terms` terms: a series over Z, for absolute Z.
fn ratio_of(series: &[f64], z: Complex, terms: usize) -> Complex {
    let mut q = ZERO;
    for k in (1..terms.min(series.len())).rev() {
        q = q * z + Complex::from(series[k]);
    }
    q
}

/// sum k series[k] Z^(k-1): the series' slope.
fn slope_of(series: &[f64], z: Complex, terms: usize) -> Complex {
    let mut dw = ZERO;
    for k in (1..terms.min(series.len())).rev() {
        dw = dw * z + Complex::from(k as f64 * series[k]);
    }
    dw
}

/// W(Z) / Z = sum A_k Z^(k-1), for absolute Z: the scaled series is then W~ = Z~ series_ratio(t Z~) (W = t W~ for
/// Z = t Z~), which holds however small t, and never overflows. `terms`: how many of the series' (31 is all).
pub fn series_ratio(z: Complex, terms: usize) -> Complex {
    ratio_of(&A_RANCIC, z, terms)
}

/// dW/dZ = sum k A_k Z^(k-1), for absolute Z (the same for the scaled series).
pub fn series_slope(z: Complex, terms: usize) -> Complex {
    slope_of(&A_RANCIC, z, terms)
}

/// (W(Z1) - W(Z0)) / (Z1 - Z0) for absolute Z0, Z1 (the same for the scaled series), with no cancellation however
/// close they are: sum A_k times the divided difference of Z^k, sum over j of Z1^j Z0^(k-1-j). `series`: the power
/// series' coefficients, the cube's ([`A_RANCIC`]) or the icosahedron's ([`g_ico`]).
pub fn series_divided(z0: Complex, z1: Complex, terms: usize, series: &[f64]) -> Complex {
    let mut total = ZERO;
    let mut divided = ONE; // Z^k's divided difference, k = 1
    let mut power0 = ONE; // Z0^(k-1)
    for k in 1..terms.min(series.len()) {
        if k > 1 {
            power0 = power0 * z0;
            divided = divided * z1 + power0;
        }
        total = total + Complex::from(series[k]) * divided;
    }
    total
}

/// (z1^4 - z0^4) / (z1 - z0).
pub fn quartic_divided(z0: Complex, z1: Complex) -> Complex {
    (z1 + z0) * (z1 * z1 + z0 * z0)
}

/// z with z^4 = Z in the domain's sector (arg z from 45 to 90 degrees, continued to 22.5 and 112.5 either side, so a
/// point rounded just past a wall stays continuous).
pub fn fourth_root(z: Complex) -> Complex {
    let mut angle = z.arg();
    if !(angle > FRAC_PI_2) {
        angle += 2.0 * PI;
    }
    Complex::polar(z.abs().powf(0.25), Complex::new(0.0, 0.25) * Complex::from(angle))
}

/// dn~ (the domain's axes) for dw~, the stereographic projection's difference at w0 (absolute, s0 = 1 + |w0|^2).
pub fn stereo_difference(w0: Complex, s0: f64, sigma: f64, dw: Complex) -> V3 {
    let size = dw.abs();
    let ds = 2.0 * (w0.conj() * dw).re + sigma * (size * size);
    let s1 = s0 + sigma * ds;
    let dxy = 2.0 * (dw * Complex::from(s0) - w0 * Complex::from(ds)) / (s0 * s1);
    let dx = -2.0 * ds / (s0 * s1);
    [dx, dxy.re, dxy.im]
}

/// dw~ for a difference of directions dn~ from n0 (the stereographic projection backward, as a difference).
fn stereo_inverse(n0: V3, sigma: f64, dn: V3) -> Complex {
    let (dx, dy, dzn) = (dn[1], dn[2], dn[0]);
    let (x0, y0, z0n) = (n0[1], n0[2], n0[0]);
    (Complex::new(dx, dy) * Complex::from(1.0 + z0n) - Complex::new(x0, y0) * Complex::from(dzn))
        / ((1.0 + z0n + sigma * dzn) * (1.0 + z0n))
}

/// The stereographic projection's part of a Jacobian: dw's change per unit of dn~, at n0 + sigma dn.
fn stereo_rows(n0: V3, sigma: f64, dn: V3) -> [Complex; 3] {
    let n1 = [n0[0] + sigma * dn[0], n0[1] + sigma * dn[1], n0[2] + sigma * dn[2]];
    let (xp, yp, zp) = (n1[1], n1[2], n1[0]);
    // dw = ((dX + i dY)(1 + Z) - (X + iY) dZ) / (1 + Z)^2, n's components (x, y, z) = (Z, X, Y)
    let under = (1.0 + zp) * (1.0 + zp);
    [Complex::new(-xp, -yp) / under, Complex::from(1.0 + zp) / under, Complex::new(0.0, 1.0 + zp) / under]
}

fn scaled(v: V3, s: f64) -> V3 {
    [s * v[0], s * v[1], s * v[2]]
}

/// What [`Charts`] asks of a reference, the cube's or the icosahedron's.
pub trait Chart {
    /// N sigma: m = scale * dn~.
    fn scale(&self) -> f64;
    /// How many terms its series has.
    fn terms(&self) -> usize;
    /// The chart backward: the offset D (units) of the domain's point whose direction is n(A) + m / N, and with
    /// `jacobian` dD/dm~ too.
    fn inverse(&self, m: V3, newton: usize, terms: usize, jacobian: bool) -> (Complex, Option<[Complex; 3]>);
    /// m for an offset given as dz~.
    fn forward_scaled(&self, dz: Complex) -> V3;
}

/// The chart at an exact point of the domain, the anchor A = (N, a, b), N = 2^n, with every value scaled for
/// differences of up to about view_units (units) from it (see the module's notes):
///
/// - absolute values at A: z, Z, W and v scaled by eps = 2^e (z = eps z~, Z = eps^4 Z~, W = eps^4 W~,
///   v = eps^(4/3) v~), e the larger of log2 |z| and the view's; w and n as they are
/// - differences: dz = delta dz~ (delta = 2^e_delta, the view's size in z), dZ and dW = delta eps^3 d~, dv, du, dw
///   and dn = sigma d~ (sigma = delta eps^(1/3)), m = N dn = scale d~n
#[derive(Clone, Debug)]
pub struct Reference {
    pub n: i64,
    pub a: IBig,
    pub b: IBig,
    /// N = 2^n.
    pub big_n: IBig,
    pub e_delta: i64,
    pub e: i64,
    pub z0: Complex,
    /// eps^4, 0 deep in a corner.
    pub t: f64,
    /// eps^(4/3).
    pub r: f64,
    /// delta / eps, at most 1.
    pub rho1: f64,
    pub sigma: f64,
    /// N sigma: m = scale * dn~.
    pub scale: f64,
    /// D in units = unit_scale * dz~ (dz = -D / 2N).
    pub unit_scale: f64,
    pub big_z0: Complex,
    pub w0_series: Complex,
    pub v0: Complex,
    pub u0: Complex,
    pub w0: Complex,
    pub s0: f64,
    pub n0: V3,
}

impl Reference {
    /// None unless N >= a >= b >= 0 (the anchor in the domain) and n >= 0.
    pub fn new(n: i64, a: &IBig, b: &IBig, view_units: f64) -> Option<Reference> {
        if n < 0 {
            return None;
        }
        let big_n = IBig::ONE << n as usize;
        if !(big_n >= *a && a >= b && *b >= IBig::ZERO) {
            return None;
        }
        // e_delta: the view's size in z, a power of 2
        let e_delta = view_exponent(view_units) - 1 - n;
        // e: A's distance from the corner, |z| = |(N - a) + i (N - b)| / 2N, or the view's, whichever is bigger
        let far = &big_n - b;
        let e_anchor = if far.is_positive() { log2_int(&far) - 1.0 - n as f64 } else { f64::NEG_INFINITY };
        let e = e_anchor.max(e_delta as f64).floor() as i64;
        let two_n = &big_n << 1;
        let z0 = Complex::new(fraction_float(&(&big_n - a), &two_n, -e), fraction_float(&far, &two_n, -e));
        let t = ldexp(1.0, 4 * e);
        let r = 2f64.powf(4.0 * e as f64 / 3.0);
        let big_z0 = z0.powi(4);
        let w0_series = big_z0 * series_ratio(t * big_z0, A_RANCIC.len());
        let v0 = (I * w0_series).powf(1.0 / 3.0);
        let u0 = I13 * v0;
        let w0 = (r * u0 - Complex::from(RA)) / (CB + CC * Complex::from(r) * u0);
        let size = w0.abs();
        let s0 = 1.0 + size * size;
        Some(Reference {
            n,
            a: a.clone(),
            b: b.clone(),
            big_n,
            e_delta,
            e,
            z0,
            t,
            r,
            rho1: ldexp(1.0, e_delta - e),
            sigma: 2f64.powf(e_delta as f64 + e as f64 / 3.0),
            scale: 2f64.powf((n + e_delta) as f64 + e as f64 / 3.0),
            unit_scale: -ldexp(1.0, e_delta + 1 + n),
            big_z0,
            w0_series,
            v0,
            u0,
            w0,
            s0,
            n0: [(2.0 - s0) / s0, 2.0 * w0.re / s0, 2.0 * w0.im / s0],
        })
    }

    // ----- forward: an offset D (units) from A to m = N (n(A + D) - n(A)) -----

    /// m = N (n(A + D) - n(A)) (cube axes) for an offset D (units, along a + i b), with no cancellation, for points
    /// A + D in the domain (or just past its walls).
    pub fn forward_difference(&self, d: Complex) -> V3 {
        self.forward_scaled(d / self.unit_scale)
    }

    /// dz~ for an exact offset (da, db) in units, of any size.
    pub fn dz_of(&self, da: &RBig, db: &RBig) -> Complex {
        let exponent = -(self.e_delta + 1 + self.n);
        Complex::new(fraction_scaled(&-da, exponent), fraction_scaled(&-db, exponent))
    }

    /// [`Reference::forward_difference`] for offsets given as dz~ (D / unit_scale).
    pub fn forward_scaled(&self, dz: Complex) -> V3 {
        // Each stage's value at the point straight from the last's (z1^4, not Z0 + dZ): near the corner, where
        // they're small, a sum of the anchor's and the difference would keep only the digits of the anchor's
        let z1 = self.z0 + self.rho1 * dz;
        let d_big_z = dz * quartic_divided(self.z0, z1);
        let big_z1 = z1.powi(4);
        let d_w = d_big_z * series_divided(self.t * self.big_z0, self.t * big_z1, A_RANCIC.len(), &A_RANCIC);
        let w1_series = big_z1 * series_ratio(self.t * big_z1, A_RANCIC.len());
        let v1 = (I * w1_series).powf(1.0 / 3.0);
        // 0 / 0 only for no offset at the corner itself
        let squares = v1 * v1 + v1 * self.v0 + self.v0 * self.v0;
        let dv = if squares.is_zero() { ZERO } else { I * d_w / squares };
        let du = I13 * dv;
        let u1 = I13 * v1;
        let turn = CC * Complex::from(self.r);
        let dw = MOBIUS_DET * du / ((CB + turn * u1) * (CB + turn * self.u0));
        scaled(self.stereo_difference(dw), self.scale)
    }

    /// dn~ (cube axes) for dw~.
    pub fn stereo_difference(&self, dw: Complex) -> V3 {
        stereo_difference(self.w0, self.s0, self.sigma, dw)
    }

    // ----- inverse: m to D, as the GPU does it per pixel -----

    /// The offset D (units) from A of the domain's point whose direction is n(A) + m / N, m in cube axes. Fewer
    /// terms of the series and Newton steps for estimates (a view's extent): [`ESTIMATE_TERMS`] and
    /// [`ESTIMATE_NEWTON`] are good to float32's rounding; [`NEWTON`] and all 31 terms to a float's.
    pub fn inverse_difference(&self, m: V3, newton: usize, terms: usize) -> Complex {
        self.inverse(m, newton, terms, false).0
    }

    /// [`Reference::inverse_difference`], and dD/dm~ as three complex numbers (D's change per unit of m / scale).
    pub fn inverse_jacobian(&self, m: V3, newton: usize, terms: usize) -> (Complex, [Complex; 3]) {
        let (d, rows) = self.inverse(m, newton, terms, true);
        (d, rows.unwrap_or([ZERO; 3]))
    }

    // ----- the walls -----

    /// N times the distance of n(A) from each of the domain's walls ([`WALLS`]), each measured from the wall's foot
    /// nearest A along the face, so the chart meets the walls exactly (see the module's notes): never negative. A
    /// wall more than FAR_WALL views away is FAR_WALL_DISTANCE: nothing in view is near it.
    pub fn wall_distances(&self) -> V3 {
        let half = RBig::from_parts(IBig::ONE, 2u8.into());
        let zero = RBig::ZERO;
        let across = RBig::from(&self.b - &self.a) * &half;
        let feet = [
            (MIDLINE, zero.clone(), RBig::from(-&self.b)),
            (DIAGONAL, across.clone(), -across),
            (EDGE, RBig::from(&self.big_n - &self.a), zero),
        ];
        wall_distances(self, &feet, &WALLS, |da, db| self.dz_of(da, db))
    }
}

/// A reference's distances from its walls, each from its foot (an exact offset from the anchor).
fn wall_distances<R: Chart>(
    reference: &R,
    feet: &[(usize, RBig, RBig); 3],
    normals: &M3,
    dz_of: impl Fn(&RBig, &RBig) -> Complex,
) -> V3 {
    let mut out = [0.0; 3];
    for (wall, da, db) in feet {
        if da.is_zero() && db.is_zero() {
            continue;
        }
        let dz = dz_of(da, db);
        out[*wall] = if is_far(dz) {
            FAR_WALL_DISTANCE
        } else {
            // max() as Python's: 0 for a NaN
            let s = -dot(reference.forward_scaled(dz), normals[*wall]);
            if s > 0.0 { s } else { 0.0 }
        };
    }
    out
}

impl Chart for Reference {
    fn scale(&self) -> f64 {
        self.scale
    }

    fn terms(&self) -> usize {
        A_RANCIC.len()
    }

    fn forward_scaled(&self, dz: Complex) -> V3 {
        Reference::forward_scaled(self, dz)
    }

    fn inverse(&self, m: V3, newton: usize, terms: usize, jacobian: bool) -> (Complex, Option<[Complex; 3]>) {
        let dn = [m[0] / self.scale, m[1] / self.scale, m[2] / self.scale];
        let dw = stereo_inverse(self.n0, self.sigma, dn);
        let w1 = self.w0 + self.sigma * dw;
        let du = MOBIUS_DET * dw / ((ONE - CC * w1) * (ONE - CC * self.w0));
        let dv = du / I13;
        let v1 = self.v0 + self.rho1 * dv;
        let d_w = Complex::new(-0.0, -1.0) * dv * (v1 * v1 + v1 * self.v0 + self.v0 * self.v0);
        // The series backward: Newton on dZ dW/dZ(Z0, Z0 + dZ) = dW
        let start = self.t * self.big_z0;
        let mut d_big_z = d_w / series_slope(start, terms);
        for _ in 0..newton {
            let big_z1 = self.big_z0 + self.rho1 * d_big_z;
            d_big_z = d_big_z
                - (d_big_z * series_divided(start, self.t * big_z1, terms, &A_RANCIC) - d_w)
                    / series_slope(self.t * big_z1, terms);
        }
        let big_z1 = self.big_z0 + self.rho1 * d_big_z;
        let z1 = fourth_root(big_z1);
        let q = quartic_divided(self.z0, z1);
        let dz = if q.abs() > 0.0 { d_big_z / q } else { (z1 - self.z0) / self.rho1 };
        let d = self.unit_scale * dz;
        if !jacobian {
            return (d, None);
        }
        // dD/dn~ at the point: the chain's complex derivatives, then the stereographic projection's
        // At the cube's corner itself (z = 0) the stretch is infinite: infinity, not a NaN
        let z1 = if z1.is_zero() { Complex::from(1e-300) } else { z1 };
        let one = ONE - CC * w1;
        let chain = Complex::from(self.unit_scale) / (4.0 * (z1 * z1 * z1) * series_slope(self.t * big_z1, terms))
            * (Complex::new(-0.0, -3.0) * v1 * v1)
            / I13
            * MOBIUS_DET
            / (one * one);
        (d, Some(stereo_rows(self.n0, self.sigma, dn).map(|row| chain * row)))
    }
}

/// The two references a view needs: the anchor's, and the domain's corner's (the cube's corner, N, N, N), where the
/// chart is singular: next to it z^4 and the cube root squeeze offsets, and a point there measured from an anchor
/// further away loses most of its digits on the way back (taking z = Z^(1/4) of a Z that is a difference). Measured
/// from the corner instead, it's exact (z0 = 0). So every point closer to the corner than half its distance from the
/// anchor uses the corner's reference ([`Charts::choose`]); m_corner is the corner's offset from the anchor.
///
/// The icosahedron's ([`IcoCharts`]) are the same with its references: the anchor's and V's, the domain's corner
/// (0, 0).
#[derive(Clone, Debug)]
pub struct Charts<R> {
    pub anchor: R,
    pub corner: R,
    pub m_corner: V3,
}

pub type IcoCharts = Charts<IcoReference>;

/// A corner's view: the view's own unless another is given (0 is none given, as the add-on's).
fn corner_view(view_units: f64, corner_view_units: Option<f64>) -> f64 {
    match corner_view_units {
        Some(units) if units != 0.0 => units,
        _ => view_units,
    }
}

impl Charts<Reference> {
    /// The cube's charts for the anchor (N = 2^n, a, b). None for an anchor outside the domain.
    pub fn cube(n: i64, a: &IBig, b: &IBig, view_units: f64, corner_view_units: Option<f64>) -> Option<Self> {
        let anchor = Reference::new(n, a, b, view_units)?;
        let big_n = anchor.big_n.clone();
        let corner = Reference::new(n, &big_n, &big_n, corner_view(view_units, corner_view_units))?;
        let m_corner = if *a == big_n && *b == big_n {
            [0.0; 3]
        } else {
            let dz = anchor.dz_of(&RBig::from(&big_n - a), &RBig::from(&big_n - b));
            if is_far(dz) { [FAR_WALL_DISTANCE; 3] } else { anchor.forward_scaled(dz) }
        };
        Some(Charts { anchor, corner, m_corner })
    }
}

impl<R: Chart> Charts<R> {
    /// Which reference a folded offset uses: true for the corner. Lengths by hypot, not squared: views past 2^512
    /// units square past a float's range, and infinity < infinity would never choose the corner.
    pub fn choose(&self, mf: V3) -> bool {
        let from_corner = [mf[0] - self.m_corner[0], mf[1] - self.m_corner[1], mf[2] - self.m_corner[2]];
        length(from_corner) < 0.5 * length(mf)
    }

    /// The reference a point uses, the offset to measure it from and the steps and terms to take.
    fn pick(&self, mf: V3, estimate: bool) -> (bool, &R, V3, usize, usize) {
        let corner = self.choose(mf);
        let (reference, offset) = if corner { (&self.corner, self.m_corner) } else { (&self.anchor, [0.0; 3]) };
        let m = [mf[0] - offset[0], mf[1] - offset[1], mf[2] - offset[2]];
        let (newton, terms) = if estimate { (ESTIMATE_NEWTON, ESTIMATE_TERMS) } else { (NEWTON, reference.terms()) };
        (corner, reference, m, newton, terms)
    }

    /// The chart backward through whichever reference the point uses: D from that reference, and whether that is
    /// the corner. estimate: with fewer terms and steps.
    pub fn inverse(&self, mf: V3, estimate: bool) -> (Complex, bool) {
        let (corner, reference, m, newton, terms) = self.pick(mf, estimate);
        (reference.inverse(m, newton, terms, false).0, corner)
    }

    /// [`Charts::inverse`] with dD/dm~, m~ scaled as the anchor's whichever reference is used.
    pub fn inverse_jacobian(&self, mf: V3, estimate: bool) -> (Complex, [Complex; 3], bool) {
        let (corner, reference, m, newton, terms) = self.pick(mf, estimate);
        let (d, rows) = reference.inverse(m, newton, terms, true);
        // A corner's reference scaled for a far smaller view than its points' (a first guess) can have underflowed
        // to a scale of 0: its points' D are infinite too
        let factor = if reference.scale() != 0.0 { self.anchor.scale() / reference.scale() } else { f64::INFINITY };
        (d, rows.unwrap_or([ZERO; 3]).map(|row| row * Complex::from(factor)), corner)
    }
}

/// Folds a point, given by its offset m (cube axes, N n - N n(A)) from the anchor A in the domain, into the domain,
/// by reflecting it across the wall it's furthest on the wrong side of until it's on none's (walls_s: A's distances
/// from them, N times; normals: the walls', the cube's or the icosahedron's), as the GPU does it. Returns the folded
/// offset and the point's reflection (folded = R point, about the sphere's center).
///
/// Any wall a point is past is a step of its fold, but a point on a wall's plane can be rounded a fraction of a
/// float's step past it, where its reflection rounds back to itself: taking the walls in order, it would never get
/// to the ones it's really past. So the furthest first, and a point its reflection doesn't move is on its walls, to
/// rounding.
pub fn fold_offsets(m: V3, walls_s: V3, steps: usize, normals: &M3) -> (V3, M3) {
    let mut at = m;
    let mut r: M3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..steps {
        // The wall it's furthest past (a NaN counts as the furthest, as numpy's argmin has it)
        let d = [0, 1, 2].map(|w| walls_s[w] + dot(at, normals[w]));
        let mut k = 0;
        for w in 0..3 {
            if d[w].is_nan() {
                k = w;
                break;
            }
            if d[w] < d[k] {
                k = w;
            }
        }
        let nu = normals[k];
        // minimum() as numpy's: a NaN stays one
        let twice = 2.0 * d[k];
        let step = if twice.is_nan() || twice < 0.0 { twice } else { 0.0 };
        let folded = [at[0] - step * nu[0], at[1] - step * nu[1], at[2] - step * nu[2]];
        if !(d[k] < 0.0 && folded != at) {
            break;
        }
        at = folded;
        let mut reflected = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                let reflect = |c: usize| (if i == c { 1.0 } else { 0.0 }) - 2.0 * nu[i] * nu[c];
                reflected[i][j] = reflect(0) * r[0][j] + reflect(1) * r[1][j] + reflect(2) * r[2][j];
            }
        }
        r = reflected;
    }
    (at, r)
}

// ----- the icosahedron's chart -----
//
// The conformal icosahedron: 20 equilateral faces, each mapped onto its spherical triangle keeping every angle. The
// sphere and its lattice are symmetric under the icosahedron's 120 rotations and reflections, so the domain is 1/120
// of it: on one face, from a corner V (an icosahedron vertex) to the middle of its edge to the next corner V1, to the
// face's center. In the face's plane (side 1, V at 0, V1 at 1, the third corner V2 at e^(i pi/3)) that's
// 0 <= arg xi <= 30 degrees, Re xi <= 1/2; a lattice point (i + j e^(i pi/3)) / N, i and j whole, is in it when
// N - i - j >= i >= j >= 0: its weights on V, V1 and V2, sorted. Around V, one series:
//
//     T = xi^6,  G = sum g_k T^k = T H(T)^5,  w = G^(1/5)  (stereographic, from V),  n = (1 - |w|^2, 2w) / (1 + |w|^2)
//
// (n's x along V, then the face's y + i z, y toward V1), H a per-corner series (w = xi^(6/5) H(xi^6)). Its real
// coefficients put the edge (arg xi = 0) and the altitude through V (30 degrees, arg w = 36) exactly on their walls;
// the third, the edge's perpendicular bisector (Re xi = 1/2, where V1's series takes over), only as well as the
// series was fitted (neighboring corners' series agree to 1e-12), so its distance is measured from its foot too. The
// same cancellation-free differences as the cube's: sextic and quintic divided differences for xi^6 and the fifth
// root, the series' divided differences, the stereographic projection's; no Mobius map, the projection is centered
// on V already.

/// H, fitted so neighboring corners' series agree where their regions meet (to 1.4e-14). Its last terms are below a
/// float's reach at |T| <= 1/27.
pub const H_ICO: [f64; 14] = [
    0.6530242508183581, -0.024372523536082654, -0.004759875203873396, -0.001913890601164128,
    -0.0010145893538036496, -0.0006179704191403955, -0.0003530049290494886, -0.0001814755761356314,
    -0.00010859168717732942, -6.210438351560339e-05, -3.327736134211878e-05, -1.6367576441270294e-05,
    -7.143253484342688e-06, -2.627109594875171e-06,
];
/// How many terms of G = T H(T)^5 are kept.
pub const G_ICO_TERMS: usize = 16;
/// An edge, as an angle at the center: atan 2.
pub const ICO_SIDE: f64 = 1.1071487177940906;
/// The altitude through V, in the w plane: 36 degrees.
pub const ICO_ALTITUDE: f64 = 0.6283185307179586;
/// sqrt 3 / 2.
pub const ROOT3_HALF: f64 = 0.8660254037844386;
/// The domain's walls, inward normals (map axes, the domain's frame): the edge V V1 (z = 0), the altitude through V
/// (sin and -cos of 36 degrees), the edge's perpendicular bisector (the plane between V and V1: sin and -cos of half
/// a side).
pub const ICO_WALLS: M3 =
    [[0.0, 0.0, 1.0], [0.0, 0.5877852522924731, -0.8090169943749475], [0.5257311121191337, -0.8506508083520399, 0.0]];
pub const ICO_EDGE: usize = 0;
pub const ICO_ALTITUDE_WALL: usize = 1;
pub const ICO_BISECTOR: usize = 2;
/// The icosahedral group's longest element takes 15 reflections.
pub const ICO_FOLD_STEPS: usize = 18;

/// A sum of floats as Python's sum() has it (Neumaier's compensated sum), so the series' coefficients come out as
/// the add-on's to the last bit.
fn python_sum(values: impl Iterator<Item = f64>) -> f64 {
    let (mut total, mut carry, mut first) = (0.0f64, 0.0f64, true);
    for x in values {
        if first {
            (total, first) = (x, false);
            continue;
        }
        let t = total + x;
        carry += if total.abs() >= x.abs() { (total - t) + x } else { (x - t) + total };
        total = t;
    }
    if carry != 0.0 && carry.is_finite() { total + carry } else { total }
}

/// G = T H(T)^5's coefficients, g[0] = 0, up to T^(terms - 1).
pub fn series_fifth_power(h: &[f64], terms: usize) -> Vec<f64> {
    if terms == 0 || h.is_empty() {
        return vec![0.0];
    }
    let mut power = vec![0.0; terms];
    power[0] = 1.0;
    for _ in 0..5 {
        power = (0..terms).map(|k| python_sum((0..=k.min(h.len() - 1)).map(|m| power[k - m] * h[m]))).collect();
    }
    let mut out = vec![0.0];
    out.extend_from_slice(&power[..terms - 1]);
    out
}

/// G's coefficients ([`series_fifth_power`] of [`H_ICO`], [`G_ICO_TERMS`] of them), worked out once.
pub fn g_ico() -> &'static [f64] {
    static G: OnceLock<Vec<f64>> = OnceLock::new();
    G.get_or_init(|| series_fifth_power(&H_ICO, G_ICO_TERMS))
}

/// G(T) / T.
pub fn ico_series_ratio(t: Complex, terms: usize) -> Complex {
    ratio_of(g_ico(), t, terms)
}

/// dG/dT.
pub fn ico_series_slope(t: Complex, terms: usize) -> Complex {
    slope_of(g_ico(), t, terms)
}

/// (G(T1) - G(T0)) / (T1 - T0), with no cancellation however close they are.
pub fn ico_series_divided(t0: Complex, t1: Complex, terms: usize) -> Complex {
    series_divided(t0, t1, terms, g_ico())
}

/// (x1^p - x0^p) / (x1 - x0) = sum x1^j x0^(p-1-j): no cancellation while x0 and x1 are within 360 / p degrees.
pub fn power_divided(x0: Complex, x1: Complex, p: u32) -> Complex {
    let mut total = ZERO;
    for j in 0..p {
        total = total * x1 + x0.powi(j);
    }
    total
}

/// x with x^p = Z, arg Z taken in (-90, 270] degrees (the domain's Z lie between 0 and 180), so a point rounded just
/// past a wall stays continuous.
pub fn sector_root(z: Complex, p: u32) -> Complex {
    let mut angle = z.arg();
    if !(angle > -FRAC_PI_2) {
        angle += 2.0 * PI;
    }
    Complex::polar(z.abs().powf(1.0 / p as f64), I * Complex::from(angle) / p as f64)
}

/// The icosahedron's chart at an exact point of the domain, the anchor (i, j) on the lattice of N = 2^n (its weights
/// on V1 and V2), scaled as [`Reference`] is: absolute values by eps = 2^e, the larger of the anchor's distance from
/// V and the view's (xi = eps xi~, T and G = eps^6 ~, w = eps^(6/5) w~), differences by delta = 2^e_delta, the
/// view's size in xi (dxi = delta dxi~, dT and dG = delta eps^5 ~, dw and dn = sigma ~ with
/// sigma = delta eps^(1/5)), m = N dn = scale dn~. Offsets D in units: N dxi, along the face's x + i y (a lattice
/// step along i is 1, along j e^(i pi/3)).
#[derive(Clone, Debug)]
pub struct IcoReference {
    pub n: i64,
    /// The anchor's weights on V1 and V2 (i and j).
    pub a: IBig,
    pub b: IBig,
    /// N = 2^n.
    pub big_n: IBig,
    pub e_delta: i64,
    pub e: i64,
    pub xi0: Complex,
    /// eps^6, 0 deep at V.
    pub t: f64,
    /// eps^(6/5).
    pub r: f64,
    /// delta / eps, at most 1.
    pub rho1: f64,
    pub sigma: f64,
    pub scale: f64,
    pub unit_scale: f64,
    pub t0: Complex,
    pub g0: Complex,
    /// w~ at the anchor.
    pub w0t: Complex,
    pub w0: Complex,
    pub s0: f64,
    pub n0: V3,
}

impl IcoReference {
    /// None unless N - i - j >= i >= j >= 0 (the anchor in the domain) and n >= 0.
    pub fn new(n: i64, i: &IBig, j: &IBig, view_units: f64) -> Option<IcoReference> {
        if n < 0 {
            return None;
        }
        let big_n = IBig::ONE << n as usize;
        if !(&big_n - i - j >= *i && i >= j && *j >= IBig::ZERO) {
            return None;
        }
        let e_delta = view_exponent(view_units) - n;
        // |xi| >= i / N (the weights are sorted, so i is the bigger), and at most 2 i / N
        let e_anchor = if i.is_positive() { log2_int(i) - n as f64 } else { f64::NEG_INFINITY };
        let e = e_anchor.max(e_delta as f64).floor() as i64;
        let xi0 = Self::xi_of(&RBig::from(i.clone()), &RBig::from(j.clone()), -e - n);
        let t = if 6 * e > -1074 { ldexp(1.0, 6 * e) } else { 0.0 };
        let r = 2f64.powf(6.0 * e as f64 / 5.0);
        let t0 = xi0.powi(6);
        let g0 = t0 * ico_series_ratio(t * t0, G_ICO_TERMS);
        let w0t = sector_root(g0, 5);
        let w0 = r * w0t;
        let size = w0.abs();
        let s0 = 1.0 + size * size;
        Some(IcoReference {
            n,
            a: i.clone(),
            b: j.clone(),
            big_n,
            e_delta,
            e,
            xi0,
            t,
            r,
            rho1: ldexp(1.0, e_delta - e),
            sigma: 2f64.powf(e_delta as f64 + e as f64 / 5.0),
            scale: 2f64.powf((n + e_delta) as f64 + e as f64 / 5.0),
            unit_scale: ldexp(1.0, e_delta + n),
            t0,
            g0,
            w0t,
            w0,
            s0,
            n0: [(2.0 - s0) / s0, 2.0 * w0.re / s0, 2.0 * w0.im / s0],
        })
    }

    /// (di + dj e^(i pi/3)) * 2^exponent as a complex float, for exact numbers of any size.
    pub fn xi_of(di: &RBig, dj: &RBig, exponent: i64) -> Complex {
        let x = di + dj * RBig::from_parts(IBig::ONE, 2u8.into());
        Complex::new(fraction_scaled(&x, exponent), ROOT3_HALF * fraction_scaled(dj, exponent))
    }

    /// dxi~ for an exact lattice offset (di, dj) of any size.
    pub fn dz_of(&self, di: &RBig, dj: &RBig) -> Complex {
        Self::xi_of(di, dj, -(self.e_delta + self.n))
    }

    /// D (units, the face's x + i y) as lattice steps (di, dj): floats.
    pub fn lattice_offset(d: Complex) -> (f64, f64) {
        let dj = d.im / ROOT3_HALF;
        (d.re - dj / 2.0, dj)
    }

    /// m = N (n(A + D) - n(A)) (the domain's axes) for an offset D (units), with no cancellation.
    pub fn forward_difference(&self, d: Complex) -> V3 {
        self.forward_scaled(d / self.unit_scale)
    }

    /// [`IcoReference::forward_difference`] for offsets given as dxi~ (D / unit_scale).
    pub fn forward_scaled(&self, dxi: Complex) -> V3 {
        let xi1 = self.xi0 + self.rho1 * dxi;
        let d_t = dxi * power_divided(self.xi0, xi1, 6);
        let t1 = xi1.powi(6);
        let d_g = d_t * ico_series_divided(self.t * self.t0, self.t * t1, G_ICO_TERMS);
        let g1 = t1 * ico_series_ratio(self.t * t1, G_ICO_TERMS);
        let w1 = sector_root(g1, 5);
        // 0 / 0 only for no offset at V itself
        let sums = power_divided(self.w0t, w1, 5);
        let dw = if sums.is_zero() { ZERO } else { d_g / sums };
        scaled(stereo_difference(self.w0, self.s0, self.sigma, dw), self.scale)
    }

    /// The offset D (units) from the anchor of the domain's point whose direction is n(A) + m / N (as
    /// [`Reference::inverse_difference`]).
    pub fn inverse_difference(&self, m: V3, newton: usize, terms: usize) -> Complex {
        self.inverse(m, newton, terms, false).0
    }

    /// [`IcoReference::inverse_difference`], and dD/dm~.
    pub fn inverse_jacobian(&self, m: V3, newton: usize, terms: usize) -> (Complex, [Complex; 3]) {
        let (d, rows) = self.inverse(m, newton, terms, true);
        (d, rows.unwrap_or([ZERO; 3]))
    }

    /// As [`Reference::wall_distances`]: N times n(A)'s distance from each wall ([`ICO_WALLS`]), from the wall's
    /// foot nearest A.
    pub fn wall_distances(&self) -> V3 {
        let half = RBig::from_parts(IBig::ONE, 2u8.into());
        let zero = RBig::ZERO;
        let across = RBig::from(&self.b - &self.a) * &half;
        let feet = [
            (ICO_EDGE, zero.clone(), RBig::from(-&self.b)),
            (ICO_ALTITUDE_WALL, across.clone(), -across),
            (ICO_BISECTOR, RBig::from(&self.big_n - &self.b) * &half - RBig::from(self.a.clone()), zero),
        ];
        wall_distances(self, &feet, &ICO_WALLS, |di, dj| self.dz_of(di, dj))
    }
}

impl Chart for IcoReference {
    fn scale(&self) -> f64 {
        self.scale
    }

    fn terms(&self) -> usize {
        G_ICO_TERMS
    }

    fn forward_scaled(&self, dz: Complex) -> V3 {
        IcoReference::forward_scaled(self, dz)
    }

    fn inverse(&self, m: V3, newton: usize, terms: usize, jacobian: bool) -> (Complex, Option<[Complex; 3]>) {
        let dn = [m[0] / self.scale, m[1] / self.scale, m[2] / self.scale];
        let dw = stereo_inverse(self.n0, self.sigma, dn);
        let w1 = self.w0t + self.rho1 * dw;
        let d_g = dw * power_divided(self.w0t, w1, 5);
        let start = self.t * self.t0;
        let mut d_t = d_g / ico_series_slope(start, terms);
        for _ in 0..newton {
            let t1 = self.t0 + self.rho1 * d_t;
            d_t = d_t - (d_t * ico_series_divided(start, self.t * t1, terms) - d_g) / ico_series_slope(self.t * t1, terms);
        }
        let t1 = self.t0 + self.rho1 * d_t;
        let xi1 = sector_root(t1, 6);
        let q = power_divided(self.xi0, xi1, 6);
        let dxi = if q.abs() > 0.0 { d_t / q } else { (xi1 - self.xi0) / self.rho1 };
        let d = self.unit_scale * dxi;
        if !jacobian {
            return (d, None);
        }
        let xi1 = if xi1.is_zero() { Complex::from(1e-300) } else { xi1 };
        let chain = (self.unit_scale * 5.0) * w1.powi(4) / (6.0 * xi1.powi(5) * ico_series_slope(self.t * t1, terms));
        (d, Some(stereo_rows(self.n0, self.sigma, dn).map(|row| chain * row)))
    }
}

impl Charts<IcoReference> {
    /// The icosahedron's charts for the anchor (N = 2^n, i, j). None for an anchor outside the domain.
    pub fn ico(n: i64, i: &IBig, j: &IBig, view_units: f64, corner_view_units: Option<f64>) -> Option<Self> {
        let anchor = IcoReference::new(n, i, j, view_units)?;
        let corner = IcoReference::new(n, &IBig::ZERO, &IBig::ZERO, corner_view(view_units, corner_view_units))?;
        let m_corner = if i.is_zero() && j.is_zero() {
            [0.0; 3]
        } else {
            let dz = anchor.dz_of(&RBig::from(-i), &RBig::from(-j));
            if is_far(dz) { [FAR_WALL_DISTANCE; 3] } else { anchor.forward_scaled(dz) }
        };
        Some(Charts { anchor, corner, m_corner })
    }
}

/// The icosahedron in the domain's frame.
#[derive(Clone, Debug)]
pub struct IcoGeometry {
    /// Its 12 vertices: V = (1, 0, 0) first, V1 in the xy plane second, V2 third (the domain's face).
    pub vertices: [V3; 12],
    /// Its 20 faces: vertex triples, counterclockwise seen from outside.
    pub faces: [[usize; 3]; 20],
}

/// The icosahedron in the domain's frame, every vertex reached from V by the walls' reflections (worked out once).
pub fn ico_geometry() -> &'static IcoGeometry {
    static GEOMETRY: OnceLock<IcoGeometry> = OnceLock::new();
    GEOMETRY.get_or_init(|| {
        let reflect = |v: V3, nu: V3| {
            let s = 2.0 * dot(v, nu);
            [v[0] - s * nu[0], v[1] - s * nu[1], v[2] - s * nu[2]]
        };
        let apart = |u: V3, f: V3| ((u[0] - f[0]).powi(2) + (u[1] - f[1]).powi(2) + (u[2] - f[2]).powi(2)).sqrt();
        let v0 = [1.0, 0.0, 0.0];
        let v1 = [ICO_SIDE.cos(), ICO_SIDE.sin(), 0.0];
        let mut found = vec![v0, v1];
        let mut frontier = vec![v0, v1];
        // 12 vertices at most: a frontier that still grows past them is not an icosahedron's (never, with these walls)
        while !frontier.is_empty() && found.len() <= 12 {
            let mut new = Vec::new();
            for v in &frontier {
                for nu in ICO_WALLS {
                    let u = reflect(*v, nu);
                    if found.iter().all(|f| apart(u, *f) > 1e-9) {
                        found.push(u);
                        new.push(u);
                    }
                }
            }
            frontier = new;
        }
        found.resize(12, [f64::NAN; 3]);
        let near = 1.0 / 5f64.sqrt();
        let third = (0..12)
            .find(|k| {
                (dot(found[*k], v0) - near).abs() < 1e-9 && (dot(found[*k], v1) - near).abs() < 1e-9 && found[*k][2] > 0.0
            })
            .unwrap_or(2);
        let mut order = vec![0, 1, third];
        order.extend((2..12).filter(|k| *k != third));
        let mut vertices = [[0.0; 3]; 12];
        for (to, from) in order.iter().enumerate() {
            vertices[to] = found[*from];
        }
        let mut faces = [[0usize; 3]; 20];
        let mut count = 0;
        for a in 0..12 {
            for b in a + 1..12 {
                for c in b + 1..12 {
                    let (p, q, r) = (vertices[a], vertices[b], vertices[c]);
                    if dot(p, q).min(dot(q, r)).min(dot(p, r)) > 0.4 && count < 20 {
                        let (u, v) = ([q[0] - p[0], q[1] - p[1], q[2] - p[2]], [r[0] - p[0], r[1] - p[1], r[2] - p[2]]);
                        let normal = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                        faces[count] = if dot(normal, p) > 0.0 { [a, b, c] } else { [a, c, b] };
                        count += 1;
                    }
                }
            }
        }
        IcoGeometry { vertices, faces }
    })
}

/// The icosahedron vertex nearest a direction (a NaN's is the first vertex it makes a NaN with, as numpy's argmax).
pub fn ico_vertex(direction: V3) -> usize {
    let vertices = &ico_geometry().vertices;
    let mut best = 0;
    for k in 0..12 {
        let (d, most) = (dot(vertices[k], direction), dot(vertices[best], direction));
        if d.is_nan() {
            return k;
        }
        if d > most {
            best = k;
        }
    }
    best
}

fn transpose(m: &M3) -> M3 {
    [0, 1, 2].map(|i| [0, 1, 2].map(|j| m[j][i]))
}

fn product(a: &M3, b: &M3) -> M3 {
    [0, 1, 2].map(|i| [0, 1, 2].map(|j| a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j]))
}

/// A 3 x 3 matrix's inverse, by its cofactors (infinities and NaN for a singular one).
fn inverse(m: &M3) -> M3 {
    let cofactor = |i: usize, j: usize| {
        let (i1, i2, j1, j2) = ((i + 1) % 3, (i + 2) % 3, (j + 1) % 3, (j + 2) % 3);
        m[i1][j1] * m[i2][j2] - m[i1][j2] * m[i2][j1]
    };
    let det = m[0][0] * cofactor(0, 0) + m[0][1] * cofactor(0, 1) + m[0][2] * cofactor(0, 2);
    [0, 1, 2].map(|i| [0, 1, 2].map(|j| cofactor(j, i) / det))
}

/// A lattice point of a face (its three vertices and their weights, whole numbers summing to N) folded into the
/// domain: the weights sorted (N - i - j >= i >= j), the point's corners in that order, and the rotation or
/// reflection G taking them to the domain's V, V1, V2 (G point = folded point). Ties keep the lower vertex first.
/// None for a vertex that isn't one of the 12.
pub fn ico_fold_point(vertices: [usize; 3], weights: &[IBig; 3]) -> Option<([IBig; 3], [usize; 3], M3)> {
    let all = &ico_geometry().vertices;
    if vertices.iter().any(|v| *v >= 12) {
        return None;
    }
    let mut order = [0usize, 1, 2];
    order.sort_by(|p, q| weights[*q].cmp(&weights[*p]).then(vertices[*p].cmp(&vertices[*q])));
    let corners = order.map(|k| vertices[k]);
    // The corners, and the domain's, as columns
    let source = transpose(&corners.map(|c| all[c]));
    let target = transpose(&[all[0], all[1], all[2]]);
    let mut g = product(&target, &inverse(&source));
    // Orthogonal to rounding: polish it (the nearest orthogonal matrix, by Newton's steps of its polar part, which
    // from so near one are there in two)
    for _ in 0..3 {
        let back = transpose(&inverse(&g));
        g = [0, 1, 2].map(|i| [0, 1, 2].map(|j| 0.5 * (g[i][j] + back[i][j])));
    }
    Some((order.map(|k| weights[k].clone()), corners, g))
}
