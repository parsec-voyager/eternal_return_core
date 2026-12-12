//! Exact numbers, and their way back to floats.
//!
//! A map that never ends is flown at scales no float can hold a place at: deep in a dive, a tile a few units from
//! the map's origin is written with whole numbers of thousands of bits that all but cancel. So the engine keeps
//! places exactly and only rounds at the end, once, correctly:
//!
//! - [`quotient`], [`int_float`]: a ratio of whole numbers of any size as the nearest float.
//! - [`sqrt_quotient`], [`float_sqrt`]: `(p + q sqrt d) / den` as a float good to its last bits, however nearly
//!   `p` and `q sqrt d` cancel.
//! - [`Ring`]: the cyclotomic integers Z[zeta], zeta = e^(2 pi i / N), for N = 8 (Ammann-Beenker) and N = 10
//!   (Penrose, girih): every vertex of an N-fold tiling with unit edges is one, at every level.
//! - [`Q5`]: Q(sqrt 5), the coordinates of N = 10's points, and the golden ratio's powers ([`q_phi`],
//!   [`phi_power_float`]).
//! - [`ExactPoint`]: a point of a mesh's lattice, whole numbers over a whole number.
//!
//! Whole numbers are [`dashu`]'s (`IBig`, `UBig`), fractions its `RBig` (always in lowest terms).

use dashu::base::{BitTest, DivRem, Gcd, Sign, SquareRoot, UnsignedAbs};
use dashu::integer::{IBig, UBig};
use dashu::rational::RBig;

// ----- to floats -----

/// `(mantissa + a bit more if sticky) * 2^exponent` as the nearest float, ties to even: infinity past a float's
/// range, and down through the subnormals to 0 under it. `mantissa` must have a couple of bits more than a float's
/// 53 when `sticky` is set (something was cut off below it), so that the cut is below the rounding.
fn rounded(negative: bool, mantissa: u64, sticky: bool, exponent: i64) -> f64 {
    let signed = |x: f64| if negative { -x } else { x };
    if mantissa == 0 {
        return signed(0.0);
    }
    let length = 64 - mantissa.leading_zeros() as i64;
    // Its top bit's power of 2, and how many bits a float keeps there (fewer among the subnormals)
    let mut top = length - 1 + exponent;
    if top > 1023 {
        return signed(f64::INFINITY);
    }
    let keep = if top >= -1022 { 53 } else { 53 - (-1022 - top) };
    if keep < 0 {
        return signed(0.0);
    }
    let drop = length - keep;
    let mut kept = if drop <= 0 {
        mantissa << -drop
    } else if drop >= 64 {
        0
    } else {
        mantissa >> drop
    };
    if drop > 0 {
        let (rest, half) = if drop >= 64 {
            (mantissa, 1u128 << (drop.min(127) - 1))
        } else {
            (mantissa & ((1u64 << drop) - 1), 1u128 << (drop - 1))
        };
        let rest = rest as u128;
        if rest > half || (rest == half && (sticky || kept & 1 == 1)) {
            kept += 1;
        }
    }
    if top >= -1022 {
        if kept == 1 << 53 {
            // Rounded up into the next power of 2
            kept >>= 1;
            top += 1;
            if top > 1023 {
                return signed(f64::INFINITY);
            }
        }
        signed(f64::from_bits(((top + 1023) as u64) << 52 | (kept & ((1 << 52) - 1))))
    } else {
        // A subnormal is its bits times 2^-1074 (and one that rounds up to 2^52 is the smallest normal, the same way)
        signed(f64::from_bits(kept))
    }
}

/// The power of two a whole number is (its exponent), or None: a lattice point's denominator on faces that split 2 x 2,
/// which sums, differences and quotients then take by shifts (the general way's division and products of numbers as
/// long as the dive is deep were most of the headset's frame in fast dives, 12 December 2026)
fn two_power(x: &IBig) -> Option<usize> {
    let zeros = x.trailing_zeros()?;
    (x.sign() == Sign::Positive && zeros + 1 == x.bit_len()).then_some(zeros)
}

/// `a / b` as the nearest float (ties to even), whatever the sizes: infinity past a float's range, 0 under it. NaN
/// for `b` = 0.
pub fn quotient(a: &IBig, b: &IBig) -> f64 {
    if b.is_zero() {
        return f64::NAN;
    }
    let negative = (a.sign() == Sign::Negative) != (b.sign() == Sign::Negative);
    if a.is_zero() {
        return if negative { -0.0 } else { 0.0 };
    }
    let (top, bottom) = (a.unsigned_abs(), b.unsigned_abs());
    // The quotient to 55 or 56 bits, and whether anything is left under them
    let shift = 55 + bottom.bit_len() as i64 - top.bit_len() as i64;
    if let Some(power) = two_power(b) {
        // (over a power of two, as a flat map's lattice points are: the same whole and rest by shifts)
        let by = shift - power as i64;
        let (whole, rest) = if by >= 0 {
            (top << by as usize, false)
        } else {
            let under = (-by) as usize;
            (&top >> under, top.trailing_zeros().is_some_and(|zeros| zeros < under))
        };
        return rounded(negative, u64::try_from(whole).unwrap_or(u64::MAX), rest, -shift);
    }
    let (whole, rest) = if shift >= 0 {
        (top << shift as usize).div_rem(&bottom)
    } else {
        top.div_rem(&(bottom << (-shift) as usize))
    };
    rounded(negative, u64::try_from(whole).unwrap_or(u64::MAX), !rest.is_zero(), -shift)
}

/// A finite float as the exact rational it is (Python's Fraction(x)); None for an infinity or NaN.
pub fn float_rational(x: f64) -> Option<RBig> {
    if !x.is_finite() {
        return None;
    }
    let bits = x.to_bits();
    let (exponent, fraction) = (((bits >> 52) & 0x7ff) as i64, bits & ((1u64 << 52) - 1));
    let (mantissa, power) = if exponent == 0 { (fraction, -1074) } else { (fraction | (1u64 << 52), exponent - 1075) };
    let whole = if bits >> 63 == 1 { -IBig::from(mantissa) } else { IBig::from(mantissa) };
    Some(if power >= 0 { RBig::from(whole << power as usize) } else { RBig::from_parts(whole, UBig::ONE << power.unsigned_abs() as usize) })
}

/// A whole number of any size as the nearest float, infinity past a float's range.
pub fn int_float(value: &IBig) -> f64 {
    quotient(value, &IBig::ONE)
}

/// `x * 2^n`, rounded once (ties to even) where it lands among the subnormals; infinity past a float's range.
pub fn ldexp(x: f64, n: i64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    let bits = x.abs().to_bits();
    let (mantissa, exponent) = if bits >> 52 == 0 {
        (bits, -1074) // a subnormal: its bits times 2^-1074
    } else {
        (bits & ((1 << 52) - 1) | 1 << 52, (bits >> 52) as i64 - 1075)
    };
    rounded(x < 0.0, mantissa, false, exponent.saturating_add(n))
}

/// A float as a ratio in lowest terms, `(numerator, the power of 2 under it)`: None for infinity and NaN.
pub fn integer_ratio(value: f64) -> Option<(IBig, usize)> {
    if !value.is_finite() {
        return None;
    }
    if value == 0.0 {
        return Some((IBig::ZERO, 0));
    }
    let bits = value.abs().to_bits();
    let (mut mantissa, mut exponent) = if bits >> 52 == 0 {
        (bits, -1074)
    } else {
        (bits & ((1 << 52) - 1) | 1 << 52, (bits >> 52) as i64 - 1075)
    };
    let spare = (mantissa.trailing_zeros() as i64).min((-exponent).max(0));
    mantissa >>= spare;
    exponent += spare;
    let whole = IBig::from(mantissa) << exponent.max(0) as usize;
    Some((if value < 0.0 { -whole } else { whole }, (-exponent).max(0) as usize))
}

/// `(p + q sqrt d) / den` as a float, to within 2^-bits of its own size, however big `p` and `q` are and however
/// nearly they cancel; infinity past a float's range.
///
/// `p` and `q` are taken times 2^shift and `sqrt(d) q 2^shift` rounded down (off by under 1), so the sum is good to
/// within 2^-bits of itself once it's over 2^(bits + 2). The shift that always does it is `2 max(|p|, |q|)` bits
/// more (`p + q sqrt d` is at least about `1 / (2 sqrt d max(|p|, |q|))` when not 0), but that's only needed when
/// they all but cancel: a small shift is tried first, since with the big one always, deep planes' exact places
/// (thousands of bits) spent half their first settle in the integer square root.
pub fn sqrt_quotient(p: &IBig, q: &IBig, d: u32, den: &IBig, bits: usize) -> f64 {
    let worst = bits + 2 * p.bit_len().max(q.bit_len()) + 6;
    let mut shift = (bits + 8).min(worst);
    loop {
        let square = (IBig::from(d) * q * q).unsigned_abs() << (2 * shift);
        let root = IBig::from(square.sqrt());
        let num = (p << shift) + if q.sign() == Sign::Negative { -root } else { root };
        if shift >= worst || num.bit_len() > bits + 2 {
            return quotient(&num, &(den << shift));
        }
        shift = (4 * shift).min(worst);
    }
}

/// `a + b sqrt d` for fractions, as [`sqrt_quotient`] gives it.
pub fn float_sqrt(a: &RBig, b: &RBig, d: u32, bits: usize) -> f64 {
    let (a_den, b_den) = (IBig::from(a.denominator().clone()), IBig::from(b.denominator().clone()));
    sqrt_quotient(&(a.numerator() * &b_den), &(b.numerator() * &a_den), d, &(&a_den * &b_den), bits)
}

/// `k^e` as a float, for a whole number `k` and any `e`: infinity past a float's range, 0 under it. The platform's
/// own power function (not always the nearest float: it's off by one in the last place for about one power of 3
/// in a thousand), which is what the engine has always measured its levels with.
pub fn power(k: u32, e: i64) -> f64 {
    (k as f64).powf(e as f64)
}

/// log `x` to base `k`: a power of 2's exactly, for `k` = 2.
pub fn log_k(x: f64, k: u32) -> f64 {
    x.log2() / (k as f64).log2()
}

// ----- Z[zeta] -----

/// A cyclotomic integer `a0 + a1 zeta + a2 zeta^2 + a3 zeta^3`.
pub type Element = [IBig; 4];

/// The ring Z[zeta], zeta = e^(2 pi i / N), for N = 8 or 10. Both have degree 4, so four whole numbers do:
/// zeta^4 is -1 for N = 8 and `-1 + zeta - zeta^2 + zeta^3` for N = 10.
///
/// Scaling by the ring's loop factor (1 + sqrt 2 for N = 8, the golden ratio for N = 10: units of the ring) is
/// exact either way, and so are turns by 360 / N degrees and mirroring.
///
/// A point's x is `a + b sqrt d` (d = 2 or 5) and its y that times `stretch` (1 for N = 8; sin 36 degrees for
/// N = 10, which isn't in Q(sqrt 5)).
#[derive(Debug, Clone, PartialEq)]
pub struct Ring {
    pub n: u32,
    pub d: u32,
    pub sqrt_d: f64,
    pub stretch: f64,
    /// zeta^4 in the basis
    fourth: [i8; 4],
    /// Each basis power's x and y over 4: `4 x = sum a_i (xp_i + xq_i sqrt d)`, and y / stretch likewise
    xp: [i8; 4],
    xq: [i8; 4],
    yp: [i8; 4],
    yq: [i8; 4],
}

fn zero() -> Element {
    [IBig::ZERO, IBig::ZERO, IBig::ZERO, IBig::ZERO]
}

fn one() -> Element {
    [IBig::ONE, IBig::ZERO, IBig::ZERO, IBig::ZERO]
}

impl Ring {
    /// The ring for N = 8 or 10; None for any other N.
    pub fn new(n: u32) -> Option<Ring> {
        match n {
            8 => Some(Ring {
                n,
                d: 2,
                sqrt_d: 2f64.sqrt(),
                stretch: 1.0,
                fourth: [-1, 0, 0, 0],
                xp: [4, 0, 0, 0],
                xq: [0, 2, 0, -2],
                yp: [0, 0, 4, 0],
                yq: [0, 2, 0, 2],
            }),
            10 => Some(Ring {
                n,
                d: 5,
                sqrt_d: 5f64.sqrt(),
                stretch: ((5.0 - 5f64.sqrt()) / 8.0).sqrt(), // sin 36
                fourth: [-1, 1, -1, 1],
                xp: [4, 1, -1, 1],
                xq: [0, 1, 1, -1],
                yp: [0, 4, 2, 2], // sin 72 = sin 36 phi
                yq: [0, 0, 2, 2],
            }),
            _ => None,
        }
    }

    pub fn add(&self, a: &Element, b: &Element) -> Element {
        [&a[0] + &b[0], &a[1] + &b[1], &a[2] + &b[2], &a[3] + &b[3]]
    }

    pub fn sub(&self, a: &Element, b: &Element) -> Element {
        [&a[0] - &b[0], &a[1] - &b[1], &a[2] - &b[2], &a[3] - &b[3]]
    }

    pub fn neg(&self, a: &Element) -> Element {
        [-&a[0], -&a[1], -&a[2], -&a[3]]
    }

    pub fn scale(&self, a: &Element, k: &IBig) -> Element {
        [&a[0] * k, &a[1] * k, &a[2] * k, &a[3] * k]
    }

    pub fn times_zeta(&self, a: &Element) -> Element {
        let f = self.fourth.map(IBig::from);
        [&a[3] * &f[0], &a[0] + &a[3] * &f[1], &a[1] + &a[3] * &f[2], &a[2] + &a[3] * &f[3]]
    }

    /// `a` times zeta^k: turned k * 360 / N degrees counterclockwise.
    pub fn rot(&self, a: &Element, k: i64) -> Element {
        let half = (self.n / 2) as i64;
        let mut k = k.rem_euclid(self.n as i64);
        let mut turned = a.clone();
        if k >= half {
            // zeta^(N/2) = -1
            turned = self.neg(&turned);
            k -= half;
        }
        for _ in 0..k {
            turned = self.times_zeta(&turned);
        }
        turned
    }

    /// zeta^k.
    pub fn power(&self, k: i64) -> Element {
        self.rot(&one(), k)
    }

    pub fn mul(&self, a: &Element, b: &Element) -> Element {
        let mut product = zero();
        for (i, factor) in a.iter().enumerate() {
            if !factor.is_zero() {
                product = self.add(&product, &self.scale(&self.rot(b, i as i64), factor));
            }
        }
        product
    }

    /// The mirror image across the x axis (the complex conjugate): zeta -> 1 / zeta.
    pub fn conj(&self, a: &Element) -> Element {
        let inverse_zeta = self.power(self.n as i64 - 1);
        let (mut result, mut power) = (zero(), one());
        for factor in a {
            if !factor.is_zero() {
                result = self.add(&result, &self.scale(&power, factor));
            }
            power = self.mul(&power, &inverse_zeta);
        }
        result
    }

    /// `a`'s x and y over 4, as whole numbers `(p, q)` each: `4 x = p + q sqrt d`, `4 y = (p + q sqrt d) stretch`.
    pub fn xy_parts(&self, a: &Element) -> ((IBig, IBig), (IBig, IBig)) {
        let dot = |weights: &[i8; 4]| {
            &a[0] * IBig::from(weights[0]) + &a[1] * IBig::from(weights[1]) + &a[2] * IBig::from(weights[2])
                + &a[3] * IBig::from(weights[3])
        };
        ((dot(&self.xp), dot(&self.xq)), (dot(&self.yp), dot(&self.yq)))
    }

    /// `a`'s coordinates as floats good to their last bits, whatever its coefficients.
    pub fn xy_float(&self, a: &Element) -> (f64, f64) {
        let ((px, qx), (py, qy)) = self.xy_parts(a);
        let four = IBig::from(4);
        (sqrt_quotient(&px, &qx, self.d, &four, 64), sqrt_quotient(&py, &qy, self.d, &four, 64) * self.stretch)
    }

    /// `a`'s coordinates in plain float arithmetic, for coefficients under about 2^50.
    pub fn xy_small(&self, a: &Element) -> (f64, f64) {
        let ((px, qx), (py, qy)) = self.xy_parts(a);
        let four = IBig::from(4);
        let part = |v: &IBig| quotient(v, &four);
        (part(&px) + part(&qx) * self.sqrt_d, (part(&py) + part(&qy) * self.sqrt_d) * self.stretch)
    }

    /// k if `a` is exactly zeta^k.
    pub fn unit_index(&self, a: &Element) -> Option<u32> {
        let (x, y) = self.xy_small(a);
        let turn = 2.0 * std::f64::consts::PI / self.n as f64;
        let nearest = (y.atan2(x) / turn).round_ties_even();
        if !nearest.is_finite() {
            return None;
        }
        let k = (nearest as i64).rem_euclid(self.n as i64);
        (self.power(k) == *a).then_some(k as u32)
    }
}

// ----- Q(sqrt 5) -----

/// `a + b sqrt 5`, exactly.
#[derive(Debug, Clone, PartialEq)]
pub struct Q5 {
    pub a: RBig,
    pub b: RBig,
}

impl Q5 {
    pub fn new(a: RBig, b: RBig) -> Q5 {
        Q5 { a, b }
    }

    pub fn one() -> Q5 {
        Q5 { a: RBig::ONE, b: RBig::ZERO }
    }

    /// The golden ratio, `(1 + sqrt 5) / 2`.
    pub fn phi() -> Q5 {
        let half = RBig::from_parts(IBig::ONE, UBig::from(2u8));
        Q5 { a: half.clone(), b: half }
    }

    /// `1 / phi = (sqrt 5 - 1) / 2`.
    pub fn phi_inverse() -> Q5 {
        let half = RBig::from_parts(IBig::ONE, UBig::from(2u8));
        Q5 { a: -half.clone(), b: half }
    }

    pub fn add(&self, y: &Q5) -> Q5 {
        Q5 { a: &self.a + &y.a, b: &self.b + &y.b }
    }

    pub fn sub(&self, y: &Q5) -> Q5 {
        Q5 { a: &self.a - &y.a, b: &self.b - &y.b }
    }

    pub fn mul(&self, y: &Q5) -> Q5 {
        let five = RBig::from(5);
        Q5 { a: &self.a * &y.a + &five * &self.b * &y.b, b: &self.a * &y.b + &self.b * &y.a }
    }

    pub fn scale(&self, k: &RBig) -> Q5 {
        Q5 { a: &self.a * k, b: &self.b * k }
    }

    /// `self / y`: times y's conjugate over its norm. None for `y` = 0.
    pub fn div(&self, y: &Q5) -> Option<Q5> {
        let five = RBig::from(5);
        let norm = &y.a * &y.a - &five * &y.b * &y.b;
        if norm == RBig::ZERO {
            return None;
        }
        Some(Q5 {
            a: (&self.a * &y.a - &five * &self.b * &y.b) / &norm,
            b: (&self.b * &y.a - &self.a * &y.b) / &norm,
        })
    }

    /// As a float good to its last bits ([`float_sqrt`]).
    pub fn float(&self) -> f64 {
        float_sqrt(&self.a, &self.b, 5, 64)
    }

    /// As a fraction, sqrt 5 taken to `bits` bits (rounded down).
    pub fn fraction(&self, bits: usize) -> RBig {
        let root = RBig::from_parts(IBig::from((UBig::from(5u8) << (2 * bits)).sqrt()), UBig::ONE << bits);
        &self.a + &self.b * root
    }
}

/// phi^d exactly, d of either sign.
pub fn q_phi(d: i64) -> Q5 {
    let mut factor = if d >= 0 { Q5::phi() } else { Q5::phi_inverse() };
    let (mut result, mut left) = (Q5::one(), d.unsigned_abs());
    while left > 0 {
        if left & 1 == 1 {
            result = result.mul(&factor);
        }
        factor = factor.mul(&factor);
        left >>= 1;
    }
    result
}

/// `2^shift phi^-d` as a float accurate to its last bit, however big `d` (of either sign) and `shift` are (each
/// alone overflows past 1000 or so): `phi^|d| = (L + F sqrt 5) / 2`, Lucas and Fibonacci numbers, in whole numbers.
/// Past a float's range, infinity (an endless plane's level 0 is 2^3082 map units a tile) or 0.
pub fn phi_power_float(d: i64, shift: i64) -> f64 {
    let (mantissa, exponent) = PHI_POWERS.with(|kept| {
        let k = d.unsigned_abs();
        if let Some(&found) = kept.borrow().get(&k) {
            return found;
        }
        let found = phi_power_parts(k);
        let mut kept = kept.borrow_mut();
        if kept.len() >= 1 << 14 {
            kept.clear();
        }
        kept.insert(k, found);
        found
    });
    if d >= 0 { ldexp(1.0 / mantissa, shift - exponent) } else { ldexp(mantissa, shift + exponent) }
}

thread_local! {
    /// phi^k as phi_power_parts() has it, by k, each thread's own: a tick asks the same powers many times over (the
    /// frames every level's from the coarsest to the finest wanted, twice), and deep down each is big numbers'
    /// work, k digits long (a tick grew with the dive's depth)
    static PHI_POWERS: std::cell::RefCell<std::collections::HashMap<u64, (f64, i64)>> = Default::default();
}

/// phi^k as a mantissa in [0.5, 1) and a power of 2: phi^k = mantissa 2^exponent, the mantissa to its last bit
fn phi_power_parts(k: u64) -> (f64, i64) {
    // 2 phi^k = a + b sqrt 5, from 2 phi = 1 + sqrt 5 squared as we go
    let (mut a, mut b) = (UBig::from(2u8), UBig::ZERO);
    let (mut x, mut y) = (UBig::ONE, UBig::ONE);
    let five = UBig::from(5u8);
    let mut k = k;
    while k > 0 {
        if k & 1 == 1 {
            (a, b) = ((&a * &x + &five * &b * &y) >> 1, (&a * &y + &b * &x) >> 1);
        }
        (x, y) = ((&x * &x + &five * &y * &y) >> 1, &x * &y);
        k >>= 1;
    }
    // 2 phi^k = a + b sqrt 5 > 0, as a mantissa in [0.5, 1) and a power of 2
    let shift_bits = 64 + 2 * a.bit_len().max(b.bit_len());
    let big = (a << shift_bits) + (&five * &b * &b << (2 * shift_bits)).sqrt();
    let e = big.bit_len();
    let top = u64::try_from(big >> e.saturating_sub(64)).unwrap_or(u64::MAX);
    let mantissa = top as f64 / 2f64.powi(e.min(64) as i32);
    let exponent = e as i64 - shift_bits as i64 - 1;
    (mantissa, exponent)
}

/// Z[zeta_10] coefficients in Z[phi]: `Im(z) / sin 36` as `p + q phi`.
pub fn ring_im(z: &Element) -> (IBig, IBig) {
    (z[1].clone(), &z[2] + &z[3])
}

/// `2 Re(z)` as `p + q phi` (phi = 1 + zeta^2 - zeta^3, so no halves).
pub fn ring_re2(z: &Element) -> (IBig, IBig) {
    (IBig::from(2) * &z[0] - &z[2] + &z[3], &z[1] + &z[2] - &z[3])
}

// ----- exact points -----

/// A point with exact coordinates: whole numbers over one whole number (a lattice point of a mesh: its `M^2 2^E`).
#[derive(Debug, Clone, PartialEq)]
pub struct ExactPoint {
    pub x: Vec<IBig>,
    pub d: IBig,
}

impl ExactPoint {
    fn combined(&self, b: &ExactPoint, minus: bool) -> ExactPoint {
        let pair = |x: IBig, y: IBig| if minus { x - y } else { x + y };
        if self.d == b.d {
            let x = self.x.iter().zip(&b.x).map(|(x, y)| pair(x.clone(), y.clone())).collect();
            return ExactPoint { x, d: self.d.clone() };
        }
        // Over their denominators' least common multiple (two powers of two's: the bigger, by shifts)
        if let (Some(p), Some(q)) = (two_power(&self.d), two_power(&b.d)) {
            let (sa, sb) = (q.saturating_sub(p), p.saturating_sub(q));
            let x = self.x.iter().zip(&b.x).map(|(x, y)| pair(x << sa, y << sb)).collect();
            return ExactPoint { x, d: &self.d << sa };
        }
        let g = IBig::from((&self.d).gcd(&b.d));
        let (sa, sb) = (&b.d / &g, &self.d / &g);
        let x = self.x.iter().zip(&b.x).map(|(x, y)| pair(x * &sa, y * &sb)).collect();
        ExactPoint { x, d: &self.d * &sa }
    }

    pub fn sub(&self, b: &ExactPoint) -> ExactPoint {
        self.combined(b, true)
    }

    pub fn add(&self, b: &ExactPoint) -> ExactPoint {
        self.combined(b, false)
    }

    /// The point times `scale` (a whole number: a map's units in the mesh's), as floats, each correctly rounded.
    pub fn float(&self, scale: &IBig) -> Vec<f64> {
        if let Some(power) = two_power(scale) {
            return self.x.iter().map(|v| quotient(&(v << power), &self.d)).collect();
        }
        self.x.iter().map(|v| quotient(&(v * scale), &self.d)).collect()
    }

    /// Floats over `scale`, exactly. None if one of them is infinity or NaN.
    pub fn of(values: &[f64], scale: &IBig) -> Option<ExactPoint> {
        let ratios: Option<Vec<(IBig, usize)>> = values.iter().map(|&v| integer_ratio(v)).collect();
        let ratios = ratios?;
        let k = ratios.iter().map(|(_, under)| *under).max().unwrap_or(0);
        let x = ratios.into_iter().map(|(num, under)| num << (k - under)).collect();
        Some(ExactPoint { x, d: scale << k })
    }
}

/// A sum of floats in the order numpy's sum takes them (its pairwise summation): left to right under 8 of them;
/// from 8 on, eight running sums over blocks of 8, added in pairs, then the rest one by one; past 128, the two halves
/// (the first a multiple of 8) each so, then added. So a mean or a total worked out here is numpy's to the last bit
/// (a vertex's mean distance to its neighbors, for a vertex of 8 or more: left to right was a bit off now and then).
pub fn numpy_sum(values: &[f64]) -> f64 {
    let n = values.len();
    if n < 8 {
        return values.iter().fold(0.0, |total, &x| total + x);
    }
    if n <= 128 {
        let mut r = [0.0; 8];
        r.copy_from_slice(&values[..8]);
        let blocks = n - n % 8;
        for block in values[8..blocks].chunks_exact(8) {
            for (sum, &x) in r.iter_mut().zip(block) {
                *sum += x;
            }
        }
        let mut total = ((r[0] + r[1]) + (r[2] + r[3])) + ((r[4] + r[5]) + (r[6] + r[7]));
        for &x in &values[blocks..] {
            total += x;
        }
        return total;
    }
    let half = n / 2 - (n / 2) % 8;
    numpy_sum(&values[..half]) + numpy_sum(&values[half..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn over_a_power_of_two_the_shifts_give_what_the_general_way_does() {
        // The same rationals over a power of two (the shifts) and over three times it (the general way's division
        // and products): the same floats to the bit
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let three = IBig::from(3);
        let thrice = |e: &ExactPoint| ExactPoint { x: e.x.iter().map(|v| v * &three).collect(), d: &e.d * &three };
        let bits_of = |v: Vec<f64>| v.iter().map(|f| f.to_bits()).collect::<Vec<_>>();
        for _ in 0..2000 {
            let bits = (next() % 1400) as usize;
            let mut a = IBig::from(next()) << bits;
            a += IBig::from(next());
            if next() % 2 == 0 {
                a = -a;
            }
            let power = (next() % 1500) as usize;
            let b = IBig::ONE << power;
            assert_eq!(quotient(&a, &b).to_bits(), quotient(&(&a * &three), &(&b * &three)).to_bits(), "{a} / 2^{power}");
            let p = ExactPoint { x: vec![a.clone(), -&a, IBig::from(next())], d: b.clone() };
            let q = ExactPoint {
                x: vec![IBig::from(next()) << bits, a.clone(), IBig::ONE],
                d: IBig::ONE << ((next() % 1500) as usize),
            };
            let scale = IBig::ONE << ((next() % 1200) as usize);
            let shifted = p.sub(&q);
            // (the difference the general way, over three times the powers of two)
            assert_eq!(bits_of(shifted.float(&scale)), bits_of(thrice(&p).sub(&thrice(&q)).float(&scale)));
            // (and its floats: a third of it times three times the scale)
            let third = ExactPoint { x: shifted.x.clone(), d: &shifted.d * &three };
            assert_eq!(bits_of(shifted.float(&scale)), bits_of(third.float(&(&scale * &three))));
        }
    }
}
