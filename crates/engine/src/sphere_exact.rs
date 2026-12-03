//! Points of the cube placed on the sphere with as many digits as a depth needs, for what has to be exact far past
//! a float: the pieces of a giant level next to the drone. The add-on's sphere_exact.py, function for function.
//!
//! A world's float placement puts a point from the anchor without cancellation, so it's exact to about 1e-15 of the
//! point's distance from the anchor. That's plenty for anything near the anchor, but a giant level's pillar has its
//! wall right by the drone and its vertex, from which it's placed, far away: diving at the foot of a pillar a
//! trillion times the drone's height, floats put its wall a thousandth of the drone's height off, and every loop
//! deeper eight times more. Here the same chart ([`crate::sphere_chart`]'s series, its float constants taken
//! exactly) is worked out in decimal numbers at a precision that grows with the depth ([`digits_for`]), and the
//! folds each measured from the anchor's distance from the wall's foot (the series misses the midline wall by about
//! 3e-16, which deep down is far more than a drone, and measured that way the folds join exactly). So
//! [`Placer::offsets`] is the float placement with more digits, and agrees with it to a float's rounding.
//!
//! The add-on works these out with Python's decimal module, and a piece's place must come out the same whichever
//! host builds it, so the arithmetic here is Python's to the last digit ([`Digits`]): every sum, product, quotient
//! and square root is the exact one rounded once, half to even, to the precision's digits. It's written on whole
//! numbers rather than on dashu's decimal floats, which round another way: their sums can keep a digit more than
//! the precision, and their square root never ends on a root that is an exact tie at the precision.
//!
//! Slow next to floats (a point takes hundreds of long multiplications), so it's only for a few points: a placer
//! keeps the directions it has worked out by point.

use crate::numbers::{integer_ratio, int_float, quotient};
use crate::sphere_chart::{self as chart, Complex};
use dashu::base::{BitTest, DivRem, SquareRootRem, UnsignedAbs};
use dashu::integer::{IBig, UBig};
use dashu::rational::RBig;
use std::cmp::Ordering;
use std::collections::HashMap;

/// The digits a world needs: enough for N times a difference of directions to be exact to well under the drone's
/// height, the chart's corner (where the cube root's differences lose digits) included.
pub const DIGITS_BASE: f64 = 30.0;
pub const DIGITS_PER_BIT: f64 = 0.302 * 1.4;
/// Digits come in steps of this many, so a world's values stay usable over a few loops.
pub const DIGITS_STEP: f64 = 16.0;

/// The precision of Python's decimal context where nothing sets one: the add-on's offsets() takes the walls' normals
/// (the square root of 1/2) for its reflections before it enters the placer's own context, and nothing that calls
/// it sets another, so its reflections' shifts are worked out with normals of 28 digits whatever the placer's
/// precision. A point across a wall from the anchor is so placed only to 28 digits of the anchor's distance from
/// that wall; kept the same here ([`Placer::fold_normals`]), so the two hosts place every piece alike.
pub const AMBIENT_DIGITS: usize = 28;

/// The directions a placer keeps before it starts over.
const DIRECTIONS_KEPT: usize = 4096;

/// The precision for a world N = 2^n with the drone h_units units above the sphere.
pub fn digits_for(n: i64, h_units: f64) -> usize {
    // max() as Python's: a NaN height is kept, and counts for no digits below
    let height = if 1e-300 > h_units { 1e-300 } else { h_units };
    let deep = -height.log10();
    let digits = DIGITS_BASE + DIGITS_PER_BIT * n as f64 + if deep > 0.0 { deep } else { 0.0 };
    ((digits / DIGITS_STEP).ceil() * DIGITS_STEP) as usize
}

// ----- decimal numbers -----

/// A decimal number of any size: digits times 10^exponent (the digits may end in zeros: only its value counts). Or
/// not a number, what an undefined step gives (a division by 0, a negative number's square root, an infinite
/// float) and every step after it: where Python's raises.
#[derive(Clone, Debug)]
pub struct Decimal {
    pub digits: IBig,
    pub exponent: i64,
    pub nan: bool,
}

fn ten_power(k: usize) -> UBig {
    UBig::from(10u8).pow(k)
}

/// How many decimal digits a whole number has, 0 for 0.
fn digit_count(x: &IBig) -> usize {
    if x.is_zero() { 0 } else { x.unsigned_abs().ilog(&UBig::from(10u8)) + 1 }
}

fn size(x: &IBig) -> UBig {
    x.unsigned_abs()
}

fn signed(negative: bool, size: UBig) -> IBig {
    if negative { -IBig::from(size) } else { IBig::from(size) }
}

fn is_negative(x: &IBig) -> bool {
    *x < IBig::ZERO
}

impl Decimal {
    pub const ZERO: Decimal = Decimal { digits: IBig::ZERO, exponent: 0, nan: false };
    pub const NAN: Decimal = Decimal { digits: IBig::ZERO, exponent: 0, nan: true };

    /// A whole number, exactly.
    pub fn whole(digits: IBig) -> Decimal {
        Decimal { digits, exponent: 0, nan: false }
    }

    pub fn small(value: i64) -> Decimal {
        Decimal::whole(IBig::from(value))
    }

    /// A float, exactly (every float is a whole number over a power of 2: times that power of 5, over the power of
    /// 10). Not a number for an infinity or a NaN.
    pub fn of_float(x: f64) -> Decimal {
        match integer_ratio(x) {
            Some((numerator, twos)) => {
                Decimal { digits: numerator * IBig::from(UBig::from(5u8).pow(twos)), exponent: -(twos as i64), nan: false }
            }
            None => Decimal::NAN,
        }
    }

    pub fn is_zero(&self) -> bool {
        !self.nan && self.digits.is_zero()
    }

    pub fn neg(&self) -> Decimal {
        Decimal { digits: -&self.digits, exponent: self.exponent, nan: self.nan }
    }

    /// The power of 10 past its first digit: its size's measure, whatever zeros its digits end in.
    fn top(&self) -> i64 {
        self.exponent.saturating_add(digit_count(&self.digits) as i64)
    }

    /// How it compares with another: None if either is not a number.
    pub fn compare(&self, other: &Decimal) -> Option<Ordering> {
        if self.nan || other.nan {
            return None;
        }
        let sign = |x: &Decimal| if x.digits.is_zero() { 0 } else if is_negative(&x.digits) { -1 } else { 1 };
        let (mine, theirs) = (sign(self), sign(other));
        if mine != theirs || mine == 0 {
            return Some(mine.cmp(&theirs));
        }
        // The same sign: by their first digits' places, and only then digit by digit (lined up, the two are then no
        // longer than their digits together)
        let sizes = if self.top() != other.top() {
            self.top().cmp(&other.top())
        } else {
            let low = self.exponent.min(other.exponent);
            let lined = |x: &Decimal| size(&x.digits) * ten_power((x.exponent - low) as usize);
            lined(self).cmp(&lined(other))
        };
        Some(if mine < 0 { sizes.reverse() } else { sizes })
    }

    /// The nearest float (ties to even), as Python's float() of a Decimal: 0 under a float's range, infinity past
    /// it, NaN for what's not a number.
    pub fn float(&self) -> f64 {
        if self.nan {
            return f64::NAN;
        }
        let negative = is_negative(&self.digits);
        // Far outside a float's range: no need for the power of 10's digits
        if self.digits.is_zero() || self.top() < -400 {
            return if negative { -0.0 } else { 0.0 };
        }
        if self.top() > 400 {
            return if negative { f64::NEG_INFINITY } else { f64::INFINITY };
        }
        if self.exponent >= 0 {
            int_float(&(&self.digits * IBig::from(ten_power(self.exponent as usize))))
        } else {
            quotient(&self.digits, &IBig::from(ten_power(self.exponent.unsigned_abs() as usize)))
        }
    }

    /// Its value as the tests compare it: its digits without the zeros at their end (with its sign), and the power
    /// of 10 they're times. 0 is ("0", 0); None for what's not a number.
    pub fn text(&self) -> Option<(String, i64)> {
        if self.nan {
            return None;
        }
        if self.digits.is_zero() {
            return Some(("0".to_string(), 0));
        }
        let all = self.digits.to_string();
        let kept = all.trim_end_matches('0');
        Some((kept.to_string(), self.exponent + (all.len() - kept.len()) as i64))
    }
}

/// A precision, in digits: the arithmetic of Python's decimal module at a context of that precision (its default
/// rounding, half to even). Every result is the exact one rounded once to that many digits, whatever digits what
/// it's worked out from has (a float taken exactly has up to 767).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Digits(pub usize);

impl Digits {
    /// digits times 10^exponent, and a little more past its last digit (away from 0) if `more`, rounded to the
    /// precision. With `more`, the digits must be more than the precision's (so the little more only breaks ties).
    fn rounded(&self, digits: IBig, exponent: i64, more: bool) -> Decimal {
        let count = digit_count(&digits);
        if count <= self.0 {
            return Decimal { digits, exponent, nan: false };
        }
        let dropped = count - self.0;
        let negative = is_negative(&digits);
        let (mut kept, rest) = size(&digits).div_rem(ten_power(dropped));
        let up = match rest.cmp(&(UBig::from(5u8) * ten_power(dropped - 1))) {
            Ordering::Greater => true,
            Ordering::Equal => more || kept.bit(0),
            Ordering::Less => false,
        };
        if up {
            kept += UBig::ONE;
        }
        Decimal { digits: signed(negative, kept), exponent: exponent + dropped as i64, nan: false }
    }

    pub fn add(&self, a: &Decimal, b: &Decimal) -> Decimal {
        if a.nan || b.nan {
            return Decimal::NAN;
        }
        if a.digits.is_zero() || b.digits.is_zero() {
            let other = if a.digits.is_zero() { b } else { a };
            return self.rounded(other.digits.clone(), other.exponent, false);
        }
        let (high, low) = if a.top() >= b.top() { (a, b) } else { (b, a) };
        // One wholly below the other's digits and the precision's only says which way a tie goes: it stands in as
        // a 1 two digits past the last that counts (so numbers 10^1000000 apart are never lined up)
        let reach = high.top() - (digit_count(&high.digits).max(self.0) as i64 + 2);
        if low.top() < reach {
            let shift = (high.exponent - reach) as usize;
            let lined = &high.digits * IBig::from(ten_power(shift));
            let nudge = if is_negative(&low.digits) { -IBig::ONE } else { IBig::ONE };
            return self.rounded(lined + nudge, reach, false);
        }
        let exponent = a.exponent.min(b.exponent);
        let lined = |x: &Decimal| &x.digits * IBig::from(ten_power((x.exponent - exponent) as usize));
        self.rounded(lined(a) + lined(b), exponent, false)
    }

    pub fn sub(&self, a: &Decimal, b: &Decimal) -> Decimal {
        self.add(a, &b.neg())
    }

    pub fn mul(&self, a: &Decimal, b: &Decimal) -> Decimal {
        if a.nan || b.nan {
            return Decimal::NAN;
        }
        self.rounded(&a.digits * &b.digits, a.exponent.saturating_add(b.exponent), false)
    }

    /// a / b: not a number for b = 0.
    pub fn div(&self, a: &Decimal, b: &Decimal) -> Decimal {
        if a.nan || b.nan || b.digits.is_zero() {
            return Decimal::NAN;
        }
        if a.digits.is_zero() {
            return Decimal::ZERO;
        }
        // The quotient's whole part to a digit more than the precision at least, and whether anything is left
        let shift = (self.0 + 1 + digit_count(&b.digits)).saturating_sub(digit_count(&a.digits));
        let (whole, rest) = (size(&a.digits) * ten_power(shift)).div_rem(size(&b.digits));
        let negative = is_negative(&a.digits) != is_negative(&b.digits);
        self.rounded(signed(negative, whole), a.exponent.saturating_sub(b.exponent) - shift as i64, !rest.is_zero())
    }

    /// The square root: not a number for a negative one.
    pub fn sqrt(&self, x: &Decimal) -> Decimal {
        if x.nan || is_negative(&x.digits) {
            return Decimal::NAN;
        }
        if x.digits.is_zero() {
            return Decimal::ZERO;
        }
        // Its digits out to twice the precision and two more, over an even power of 10: their whole root has a
        // digit more than the precision at least, and what's left under it says whether it's the root itself
        let mut shift = (2 * self.0 + 2).saturating_sub(digit_count(&x.digits));
        if (x.exponent - shift as i64).rem_euclid(2) == 1 {
            shift += 1;
        }
        let (root, rest) = (size(&x.digits) * ten_power(shift)).sqrt_rem();
        self.rounded(IBig::from(root), (x.exponent - shift as i64) / 2, !rest.is_zero())
    }

    /// 2^k, rounded. (Python's power of a whole exponent is libmpdec's, by squaring at a few digits more and
    /// rounded again, within a tenth of a last digit of the exact power before that: the same as this wherever the
    /// power isn't that near a tie, and in every one of the 300,000 powers tried.)
    pub fn power_of_two(&self, k: i64) -> Decimal {
        let size = k.unsigned_abs() as usize;
        if k >= 0 {
            self.rounded(IBig::ONE << size, 0, false)
        } else {
            self.rounded(IBig::from(UBig::from(5u8).pow(size)), k, false)
        }
    }

    /// A fraction: its numerator over its denominator, rounded (the add-on's number()).
    pub fn fraction(&self, x: &RBig) -> Decimal {
        self.div(&Decimal::whole(x.numerator().clone()), &Decimal::whole(IBig::from(x.denominator().clone())))
    }
}

/// A complex number of two decimals.
#[derive(Clone, Debug)]
pub struct C {
    pub re: Decimal,
    pub im: Decimal,
}

impl C {
    pub fn new(re: Decimal, im: Decimal) -> C {
        C { re, im }
    }

    pub fn real(re: Decimal) -> C {
        C { re, im: Decimal::ZERO }
    }

    /// A complex number of floats, exactly.
    pub fn of(z: Complex) -> C {
        C { re: Decimal::of_float(z.re), im: Decimal::of_float(z.im) }
    }

    pub fn add(&self, o: &C, k: Digits) -> C {
        C { re: k.add(&self.re, &o.re), im: k.add(&self.im, &o.im) }
    }

    pub fn sub(&self, o: &C, k: Digits) -> C {
        C { re: k.sub(&self.re, &o.re), im: k.sub(&self.im, &o.im) }
    }

    pub fn mul(&self, o: &C, k: Digits) -> C {
        C {
            re: k.sub(&k.mul(&self.re, &o.re), &k.mul(&self.im, &o.im)),
            im: k.add(&k.mul(&self.re, &o.im), &k.mul(&self.im, &o.re)),
        }
    }

    pub fn div(&self, o: &C, k: Digits) -> C {
        let d = o.abs2(k);
        C {
            re: k.div(&k.add(&k.mul(&self.re, &o.re), &k.mul(&self.im, &o.im)), &d),
            im: k.div(&k.sub(&k.mul(&self.im, &o.re), &k.mul(&self.re, &o.im)), &d),
        }
    }

    pub fn abs2(&self, k: Digits) -> Decimal {
        k.add(&k.mul(&self.re, &self.re), &k.mul(&self.im, &self.im))
    }

    pub fn to_complex(&self) -> Complex {
        Complex::new(self.re.float(), self.im.float())
    }

    fn is_nan(&self) -> bool {
        self.re.nan || self.im.nan
    }
}

/// x's n-th root (n = 3 or 5: n - 1 a power of 2), by Newton's method from first(z), the float root of x as a
/// float z, which picks the branch; a value below a float's range is scaled up by a power of 2^n first.
pub fn root(x: &C, n: u32, first: impl Fn(Complex) -> Complex, k: Digits) -> C {
    if x.is_nan() {
        return C::new(Decimal::NAN, Decimal::NAN);
    }
    if x.re.is_zero() && x.im.is_zero() {
        return C::new(Decimal::ZERO, Decimal::ZERO);
    }
    let mut x = x.clone();
    let mut shift = 0i64;
    while x.to_complex().is_zero() {
        x = x.mul(&C::real(k.power_of_two(100 * n as i64)), k);
        shift += 100;
    }
    let mut v = C::of(first(x.to_complex()));
    let order = C::real(Decimal::small(n as i64));
    let limit = Decimal { digits: IBig::ONE, exponent: 4 - 2 * k.0 as i64, nan: false };
    // v^(n - 1) by squaring: v^2 for a cube root, squared once more for a fifth
    let squarings = (32 - (n.max(2) - 1).leading_zeros()).saturating_sub(2);
    for _ in 0..64 {
        let mut power = v.mul(&v, k);
        for _ in 0..squarings {
            power = power.mul(&power, k);
        }
        let step = power.mul(&v, k).sub(&x, k).div(&power.mul(&order, k), k);
        v = v.sub(&step, k);
        if matches!(step.abs2(k).compare(&k.mul(&v.abs2(k), &limit)), Some(Ordering::Less | Ordering::Equal)) {
            break;
        }
    }
    if shift != 0 { v.mul(&C::real(k.power_of_two(-shift)), k) } else { v }
}

/// The principal cube root (the float start picks it).
pub fn cube_root(x: &C, k: Digits) -> C {
    root(x, 3, |z| z.powf(1.0 / 3.0), k)
}

pub type D3 = [Decimal; 3];

/// The chart's constants as decimals at a precision: the floats exactly, and the domain's walls' unit normals
/// ([`chart::WALLS`]) to the precision.
#[derive(Clone, Debug)]
pub struct Constants {
    pub digits: Digits,
    pub a: Vec<Decimal>,
    pub i13: C,
    pub ra: C,
    pub cb: C,
    pub cc: C,
    pub i: C,
    pub half: Decimal,
    pub walls: [D3; 3],
}

impl Constants {
    pub fn new(digits: Digits) -> Constants {
        let half = digits.sqrt(&Decimal { digits: IBig::from(5), exponent: -1, nan: false });
        let (zero, one) = (Decimal::ZERO, Decimal::small(1));
        Constants {
            digits,
            a: chart::A_RANCIC.iter().map(|a| Decimal::of_float(*a)).collect(),
            i13: C::of(chart::I13),
            ra: C::real(Decimal::of_float(chart::RA)),
            cb: C::of(chart::CB),
            cc: C::of(chart::CC),
            i: C::new(Decimal::ZERO, Decimal::small(1)),
            walls: [
                [zero.clone(), zero.clone(), one],
                [zero.clone(), half.clone(), half.neg()],
                [half.clone(), half.neg(), zero],
            ],
            half,
        }
    }

    /// n(P) for the domain's point P = (N, a, b), a and b exact: (x, y, z) at the precision (the chart's
    /// reference's n0, with every digit).
    pub fn direction(&self, big_n: &IBig, a: &RBig, b: &RBig) -> D3 {
        let k = self.digits;
        let two_n = RBig::from(big_n << 1);
        let share = |c: &RBig| k.fraction(&((RBig::from(big_n.clone()) - c) / &two_n));
        let z = C::new(share(a), share(b));
        let square = z.mul(&z, k);
        let big_z = square.mul(&square, k);
        let mut w_series = C::new(Decimal::ZERO, Decimal::ZERO);
        for coefficient in self.a[1..].iter().rev() {
            w_series = w_series.add(&C::real(coefficient.clone()), k).mul(&big_z, k);
        }
        let u = self.i13.mul(&cube_root(&w_series.mul(&self.i, k), k), k);
        let w = u.sub(&self.ra, k).div(&self.cb.add(&self.cc.mul(&u, k), k), k);
        let s = k.add(&Decimal::small(1), &w.abs2(k));
        let two = Decimal::small(2);
        [k.div(&k.sub(&two, &s), &s), k.div(&k.mul(&two, &w.re), &s), k.div(&k.mul(&two, &w.im), &s)]
    }
}

pub fn add(u: &D3, v: &D3, k: Digits) -> D3 {
    [k.add(&u[0], &v[0]), k.add(&u[1], &v[1]), k.add(&u[2], &v[2])]
}

pub fn scaled(u: &D3, s: &Decimal, k: Digits) -> D3 {
    [k.mul(&u[0], s), k.mul(&u[1], s), k.mul(&u[2], s)]
}

pub fn dot(u: &D3, v: &D3, k: Digits) -> Decimal {
    k.add(&k.add(&k.mul(&u[0], &v[0]), &k.mul(&u[1], &v[1])), &k.mul(&u[2], &v[2]))
}

/// A domain wall's reflection of a vector ([`chart::WALLS`]: z = 0, y = z, x = y), exactly: a sign change or a
/// swap.
pub fn reflect(m: &D3, wall: usize) -> D3 {
    match wall {
        0 => [m[0].clone(), m[1].clone(), m[2].neg()],
        1 => [m[0].clone(), m[2].clone(), m[1].clone()],
        _ => [m[1].clone(), m[0].clone(), m[2].clone()],
    }
}

/// A world's points placed with a precision's digits: [`Placer::offsets`] and [`Placer::placed`] are the world's
/// float placement for exact offsets, with decimals out.
#[derive(Clone, Debug)]
pub struct Placer {
    pub digits: Digits,
    /// N = 2^n, and the folded anchor (N, a, b).
    pub big_n: IBig,
    pub a: IBig,
    pub b: IBig,
    /// The anchor's fold: folded = G anchor.
    pub g: [[i64; 3]; 3],
    /// n(A), in the folded anchor's frame and in the map's cube axes.
    pub n0: D3,
    pub n_a: D3,
    /// N times the anchor's distance from each wall, measured from the wall's foot nearest it along the face (the
    /// chart's reference's wall_distances()), so the folds join exactly.
    pub walls: D3,
    pub rho: Decimal,
    /// The walls' unit normals the reflections' shifts are worked out with: at [`AMBIENT_DIGITS`], as the add-on's
    /// (see there). The walls' distances are measured with the precision's own.
    pub fold_normals: [D3; 3],
    constants: Constants,
    directions: HashMap<(RBig, RBig), D3>,
}

impl Placer {
    /// The placer of the world N = 2^n whose anchor folds by g to (N, a, b), rho map units to a unit, at digits
    /// digits. None unless n >= 0, N >= a >= b >= 0 and there is a digit at least.
    pub fn new(n: i64, a: &IBig, b: &IBig, g: [[i64; 3]; 3], rho: f64, digits: usize) -> Option<Placer> {
        if n < 0 || digits == 0 {
            return None;
        }
        let big_n = IBig::ONE << n as usize;
        if !(big_n >= *a && a >= b && *b >= IBig::ZERO) {
            return None;
        }
        let k = Digits(digits);
        let mut placer = Placer {
            digits: k,
            big_n: big_n.clone(),
            a: a.clone(),
            b: b.clone(),
            g,
            n0: [Decimal::ZERO, Decimal::ZERO, Decimal::ZERO],
            n_a: [Decimal::ZERO, Decimal::ZERO, Decimal::ZERO],
            walls: [Decimal::ZERO, Decimal::ZERO, Decimal::ZERO],
            rho: Decimal::of_float(rho),
            fold_normals: Constants::new(Digits(AMBIENT_DIGITS)).walls,
            constants: Constants::new(k),
            directions: HashMap::new(),
        };
        let (at_a, at_b) = (RBig::from(a.clone()), RBig::from(b.clone()));
        placer.n0 = placer.direction_kept(&at_a, &at_b);
        let middle = RBig::from(a + b) / RBig::from(IBig::from(2));
        let feet = [(at_a.clone(), RBig::ZERO), (middle.clone(), middle), (RBig::from(big_n.clone()), at_b.clone())];
        let scale = Decimal::whole(big_n);
        for (wall, (foot_a, foot_b)) in feet.iter().enumerate() {
            if *foot_a == at_a && *foot_b == at_b {
                continue;
            }
            let foot = placer.direction_kept(foot_a, foot_b);
            let m = [0, 1, 2].map(|i| k.mul(&k.sub(&foot[i], &placer.n0[i]), &scale));
            let inside = dot(&m, &placer.constants.walls[wall], k).neg();
            if inside.compare(&Decimal::ZERO) == Some(Ordering::Greater) {
                placer.walls[wall] = inside;
            }
        }
        placer.n_a = placer.unfold(&placer.n0);
        Some(placer)
    }

    /// direction(), kept by the point.
    fn direction_kept(&mut self, a: &RBig, b: &RBig) -> D3 {
        let key = (a.clone(), b.clone());
        if let Some(direction) = self.directions.get(&key) {
            return direction.clone();
        }
        if self.directions.len() > DIRECTIONS_KEPT {
            self.directions.clear();
        }
        let direction = self.constants.direction(&self.big_n, a, b);
        self.directions.insert(key, direction.clone());
        direction
    }

    /// A vector of the folded anchor's frame in the map's cube axes: G^T v.
    pub fn unfold(&self, v: &D3) -> D3 {
        let k = self.digits;
        [0, 1, 2].map(|i| {
            let part = |row: usize| k.mul(&Decimal::small(self.g[row][i]), &v[row]);
            k.add(&k.add(&part(0), &part(1)), &part(2))
        })
    }

    /// N (n(A + d) - n(A)) (cube axes, units) for points A + d of the cube's surface, d exact (the cube's axes):
    /// three decimals for each, as the float placement works it out.
    pub fn offsets(&mut self, deltas: &[[RBig; 3]]) -> Vec<D3> {
        let k = self.digits;
        let whole = |x: &IBig| RBig::from(x.clone());
        let (w0, w1, w2) = (whole(&self.b), whole(&(&self.a - &self.b)), whole(&(&self.big_n - &self.a)));
        let scale = Decimal::whole(self.big_n.clone());
        let minus_two = Decimal::small(-2);
        let mut out = Vec::with_capacity(deltas.len());
        for delta in deltas {
            let mut d = [0, 1, 2].map(|row| {
                let mut sum = RBig::ZERO;
                for (column, part) in delta.iter().enumerate() {
                    sum += RBig::from(IBig::from(self.g[row][column])) * part;
                }
                sum
            });
            // Folded into the domain, exactly, noting the walls in turn
            let mut walls = Vec::new();
            for _ in 0..chart::FOLD_STEPS {
                if d[2] < -w0.clone() {
                    d[2] = -(w0.clone() + &w0) - &d[2];
                    walls.push(0);
                } else if d[1].clone() - &d[2] < -w1.clone() {
                    (d[1], d[2]) = (d[2].clone() - &w1, d[1].clone() + &w1);
                    walls.push(1);
                } else if d[0].clone() - &d[1] < -w2.clone() {
                    (d[0], d[1]) = (d[1].clone() - &w2, d[0].clone() + &w2);
                    walls.push(2);
                } else {
                    break;
                }
            }
            let n1 = self.direction_kept(&(whole(&self.a) + &d[1]), &(whole(&self.b) + &d[2]));
            let mut m = [0, 1, 2].map(|i| k.mul(&k.sub(&n1[i], &self.n0[i]), &scale));
            // Back through the reflections, first ones last:
            // m' = s_1 ... s_k m + sum_j s_1 ... s_(j-1) (-2 s_j nu_j)
            for wall in walls.into_iter().rev() {
                m = reflect(&m, wall);
                m = add(&m, &scaled(&self.fold_normals[wall], &k.mul(&minus_two, &self.walls[wall]), k), k);
            }
            out.push(self.unfold(&m));
        }
        out
    }

    /// The points A + d on the sphere in map coordinates from the map's origin, and the sphere's unit normals
    /// there (the float placement's, with no lift): two lists of decimal triples.
    pub fn placed(&mut self, deltas: &[[RBig; 3]]) -> (Vec<D3>, Vec<D3>) {
        let k = self.digits;
        let ms = self.offsets(deltas);
        let one = Decimal::small(1);
        let unit = k.div(&one, &Decimal::whole(self.big_n.clone()));
        let points = ms.iter().map(|m| scaled(m, &self.rho, k)).collect();
        let normals = ms
            .iter()
            .map(|m| {
                let n = add(&self.n_a, &scaled(m, &unit, k), k);
                scaled(&n, &k.div(&one, &k.sqrt(&dot(&n, &n, k))), k)
            })
            .collect();
        (points, normals)
    }
}
