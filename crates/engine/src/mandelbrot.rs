//! A Mandelbrot floor's exact numbers (the add-on's mandelbrot.py, its arithmetic): where the floor is in the complex
//! plane, a reference orbit iterated in fixed point, and the skip-ahead tables made from one.
//!
//! A point p of the floor is
//!
//!     c = center + units * (p - anchor)
//!
//! kept exactly ([`Mapping`]): the center in fixed point big integers with as many bits as the zoom needs
//! ([`Fixed`]), the anchor a float64 point near the drone, the units (complex units a meter) a mantissa and an
//! exponent. A host draws each pixel as a reference point's orbit ([`Orbit`]) plus a small offset it iterates in
//! floats, many iterations at a jump where [`skip_tables`] say it may.

use crate::numbers::ldexp;
use dashu::base::BitTest;
use dashu::integer::IBig;

/// Fixed point bits the center has beyond what the zoom needs (a pixel is about 1/1000 of the view under the drone)
pub const CENTER_MARGIN: i64 = 80;
/// Skip-ahead (bilinear approximation): a jump is taken while the orbit's offset from the reference is small enough
/// that its square, the part a jump leaves out, is under SKIP_EPSILON of the rest (2^-22: as close as float32 rounding
/// leaves plain iterations)
pub const SKIP_EPSILON: f64 = 1.0 / 4194304.0;
/// The skip-ahead tables are textures this many texels wide
pub const SKIP_WIDTH: usize = 1024;
/// A jump whose factors are past this is left out: they wouldn't fit a float32 texture with room to multiply
const SKIP_LIMIT: f64 = 1.0e30;
/// log2 of a radius of 0: no jump
const NO_RADIUS: f64 = -1.0e30;

/// A complex number in fixed point: (re + i im) / 2^bits
#[derive(Debug, Clone, PartialEq)]
pub struct Fixed {
    pub re: IBig,
    pub im: IBig,
    pub bits: i64,
}

/// value * 2^shift, rounded to nearest where bits are cut
pub fn shifted(value: &IBig, shift: i64) -> IBig {
    if shift >= 0 {
        return value << shift as usize;
    }
    let cut = (-shift) as usize;
    (value + (IBig::ONE << (cut - 1))) >> cut
}

/// value / 2^bits as a float, for an integer of any size
pub fn to_float(value: &IBig, bits: i64) -> f64 {
    let drop = (value.bit_len() as i64 - 60).max(0);
    let top = i64::try_from(&(value >> drop as usize)).unwrap_or(0);
    ldexp(top as f64, drop - bits)
}

/// A finite float as a whole number times a power of two, exactly: (mantissa, power)
pub fn float_parts(x: f64) -> (IBig, i64) {
    let bits = x.to_bits();
    let (exponent, fraction) = (((bits >> 52) & 0x7ff) as i64, bits & ((1u64 << 52) - 1));
    let (mantissa, power) = if exponent == 0 { (fraction, -1074) } else { (fraction | (1u64 << 52), exponent - 1075) };
    (if bits >> 63 == 1 { -IBig::from(mantissa) } else { IBig::from(mantissa) }, power)
}

/// A float as its mantissa in 0.5..1 and its exponent (C's frexp)
pub fn frexp(x: f64) -> (f64, i64) {
    if x == 0.0 || !x.is_finite() {
        return (x, 0);
    }
    let exponent = x.abs().log2().floor() as i64 + 1;
    let mut mantissa = ldexp(x, -exponent);
    let mut exponent = exponent;
    // (log2 rounds: a power of two's neighbor may land a step off)
    if mantissa.abs() >= 1.0 {
        (mantissa, exponent) = (mantissa / 2.0, exponent + 1);
    } else if mantissa.abs() < 0.5 {
        (mantissa, exponent) = (mantissa * 2.0, exponent - 1);
    }
    (mantissa, exponent)
}

/// A decimal number (digits, a point, an exponent: "-0.7436438870371587", "2.5e-3") in fixed point of bits, rounded
/// to nearest
pub fn decimal(text: &str, bits: i64) -> Result<IBig, String> {
    let bad = || format!("{text:?} isn't a decimal number");
    let text = text.trim();
    let (negative, rest) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let (number, power) = match rest.split_once(['e', 'E']) {
        Some((number, power)) => (number, power.parse::<i64>().map_err(|_| bad())?),
        None => (rest, 0),
    };
    let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
    let digits = format!("{whole}{fraction}");
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) || power.abs() > 10000 {
        return Err(bad());
    }
    let value = IBig::from_str_radix(&digits, 10).map_err(|_| bad())?;
    let tens = power - fraction.len() as i64;
    let scaled = if bits >= 0 { value << bits as usize } else { value >> (-bits) as usize };
    let ten = IBig::from(10);
    let out = if tens >= 0 {
        scaled * ten.pow(tens as usize)
    } else {
        let below = ten.pow((-tens) as usize);
        (scaled * IBig::from(2) + &below) / (below * IBig::from(2))
    };
    Ok(if negative { -out } else { out })
}

impl Fixed {
    pub fn with_bits(&self, bits: i64) -> Fixed {
        Fixed { re: shifted(&self.re, bits - self.bits), im: shifted(&self.im, bits - self.bits), bits }
    }

    /// self - other in units of 2^exponent, as floats: small numbers, like an offset from a reference, at any depth
    pub fn minus_scaled(&self, other: &Fixed, exponent: i64) -> [f64; 2] {
        let bits = self.bits.max(other.bits);
        let (a, b) = (self.with_bits(bits), other.with_bits(bits));
        [to_float(&(a.re - b.re), bits + exponent), to_float(&(a.im - b.im), bits + exponent)]
    }
}

/// The bits that tell apart points 1/1000 of a view apart, under the drone, at log2 of the units a height
pub fn needed_bits(log2_units_per_height: f64) -> i64 {
    ((-log2_units_per_height).ceil() as i64).max(0) + 10
}

/// Where the floor is in the complex plane, exactly: c at map point p is center + units * (p - anchor), the center
/// exact, the anchor a float64 point near the drone, units = mantissa 2^exponent (the add-on's Mapping)
pub struct Mapping {
    pub center: Fixed,
    pub anchor: [f64; 2],
    pub mantissa: f64,
    pub exponent: i64,
}

impl Mapping {
    pub fn log2_units(&self) -> f64 {
        self.mantissa.log2() + self.exponent as f64
    }

    /// The exact c at a map point. The offset from the anchor is units times a float64 distance: exact as a binary
    /// fraction, rounded to the center's bits.
    pub fn c_at(&self, p: [f64; 2]) -> Fixed {
        let (mantissa, power) = float_parts(self.mantissa);
        let along = |from_anchor: f64| -> IBig {
            let (distance, its_power) = float_parts(from_anchor);
            shifted(&(&mantissa * distance), power + its_power + self.exponent + self.center.bits)
        };
        Fixed {
            re: &self.center.re + along(p[0] - self.anchor[0]),
            im: &self.center.im + along(p[1] - self.anchor[1]),
            bits: self.center.bits,
        }
    }

    /// The world was scaled by k about pivot (a map point, which lands on landed): the mapping with it, so every point
    /// of the floor keeps its c. The pivot is the new anchor, so the drone is never far from it.
    pub fn scale(&mut self, k: f64, pivot: [f64; 2], landed: [f64; 2]) {
        let center = self.c_at(pivot);
        let (mantissa, exponent) = frexp(self.mantissa / k);
        (self.mantissa, self.exponent) = (mantissa, self.exponent + exponent);
        // Bits for the new scale, growing as the drone dives and shrinking as it climbs
        let bits = CENTER_MARGIN + ((-self.log2_units()).ceil() as i64).max(0);
        self.center = center.with_bits(bits);
        self.anchor = landed;
    }
}

/// The orbit of 0 under z -> z^2 + c for an exact c, in fixed point of `precision` bits, a chunk at a time, until it
/// escapes (|z| > 2) or reaches limit iterations. The values, as floats, are all a GPU needs: offsets from them are
/// small next to them. (The add-on's OrbitJob.)
pub struct Orbit {
    pub c: Fixed,
    pub limit: usize,
    /// The orbit's values, real and imaginary parts
    pub values: Vec<[f64; 2]>,
    zr: IBig,
    zi: IBig,
    pub escaped: bool,
    pub done: bool,
}

impl Orbit {
    pub fn new(c: &Fixed, precision: i64, limit: usize) -> Orbit {
        Orbit {
            c: c.with_bits(precision.max(2)),
            limit,
            values: vec![[0.0, 0.0]],
            zr: IBig::ZERO,
            zi: IBig::ZERO,
            escaped: false,
            done: false,
        }
    }

    /// Iterate up to count more; true once done
    pub fn step(&mut self, count: usize) -> bool {
        let p = self.c.bits as usize;
        let four = IBig::from(4) << p;
        for _ in 0..count {
            if self.done {
                break;
            }
            if self.values.len() > self.limit {
                self.done = true;
                break;
            }
            let (zr2, zi2) = ((&self.zr * &self.zr) >> p, (&self.zi * &self.zi) >> p);
            // The last value escaped: it stays in the orbit, where a pixel that outlasts it rebases
            if self.values.len() > 1 && &zr2 + &zi2 > four {
                (self.escaped, self.done) = (true, true);
                break;
            }
            let zi = ((&self.zr * &self.zi) >> (p - 1)) + &self.c.im;
            self.zr = zr2 - zi2 + &self.c.re;
            self.zi = zi;
            self.values.push([to_float(&self.zr, p as i64), to_float(&self.zi, p as i64)]);
        }
        self.done
    }
}

/// Skip-ahead tables for a reference orbit, packed for a shader (skip_tables())
pub struct SkipTables {
    /// A jump's factors, four floats an entry (A's parts, then B's), rows * SKIP_WIDTH entries
    pub ab: Vec<f32>,
    /// log2 of the radius a jump holds within, an entry each
    pub log_r: Vec<f32>,
    pub rows: usize,
    /// How many single steps the tables cover, the power of two levels are packed by, and how many levels
    pub count: usize,
    pub span: usize,
    pub levels: usize,
    /// log2 of the biggest radius of any jump (level 1's), past which no jump holds
    pub max_log_r: f64,
}

type Complex = [f64; 2];

fn times(a: Complex, b: Complex) -> Complex {
    [a[0] * b[0] - a[1] * b[1], a[0] * b[1] + a[1] * b[0]]
}

fn size(a: Complex) -> f64 {
    a[0].hypot(a[1])
}

/// Skip-ahead tables for a reference orbit (bilinear approximation, after Zhuoran and Claude Heiland-Allen; the
/// add-on's bla_tables()). From reference index m, an offset d steps to 2 Z_m d + d^2 + dc; leaving out d^2 it's
/// A d + B dc, A = 2 Z_m and B = 1, close enough while |d| < R = SKIP_EPSILON |A|. Two jumps in a row merge into one,
/// A = A2 A1, B = A2 B1 + B2, which holds while d holds for the first and its result, at most |A1| |d| + |B1| |dc|,
/// for the second: R = min(R1, (R2 - |B1| c_max) / |A1|), for every dc up to c_max. Level k's jumps are 2^k
/// iterations, starting at m = 1 + j 2^k, made from level k - 1's in pairs.
///
/// The radii span every depth, so they're kept as log2. Level k is packed at 2N - 2N / 2^k (N the power of 2 at or
/// above the single steps' count). None if the orbit is too short.
pub fn skip_tables(orbit: &[Complex], c_max: f64) -> Option<SkipTables> {
    if orbit.len() < 4 {
        return None;
    }
    let count = orbit.len() - 2;
    let mut levels: Vec<Vec<(Complex, Complex, f64)>> =
        vec![orbit[1..=count].iter().map(|z| ([2.0 * z[0], 2.0 * z[1]], [1.0, 0.0], SKIP_EPSILON * 2.0 * size(*z))).collect()];
    while levels[levels.len() - 1].len() >= 2 {
        let last = &levels[levels.len() - 1];
        let merged = last
            .chunks_exact(2)
            .map(|pair| {
                let ((a1, b1, r1), (a2, b2, r2)) = (pair[0], pair[1]);
                let after = (r2 - size(b1) * c_max) / size(a1);
                let r = r1.min(after.max(0.0));
                let a = times(a2, a1);
                let b = times(a2, b1);
                let b = [b[0] + b2[0], b[1] + b2[1]];
                // Past float32 in the texture, or nonsense: no jump
                let fine = !after.is_nan() && r.is_finite() && a.iter().chain(&b).all(|x| x.is_finite());
                if fine && size(a) <= SKIP_LIMIT && size(b) <= SKIP_LIMIT { (a, b, r) } else { ([0.0; 2], [0.0; 2], 0.0) }
            })
            .collect();
        levels.push(merged);
    }
    let span = 2 * count.next_power_of_two();
    let rows = span.div_ceil(SKIP_WIDTH);
    let mut ab = vec![0f32; 4 * rows * SKIP_WIDTH];
    let mut log_r = vec![NO_RADIUS as f32; rows * SKIP_WIDTH];
    for (k, level) in levels.iter().enumerate() {
        let start = span - (span >> k);
        for (i, (a, b, r)) in level.iter().enumerate() {
            ab[4 * (start + i)..4 * (start + i) + 4].copy_from_slice(&[a[0] as f32, a[1] as f32, b[0] as f32, b[1] as f32]);
            log_r[start + i] = r.log2().max(NO_RADIUS) as f32;
        }
    }
    let widest = levels.get(1).map_or(0.0, |level| level.iter().fold(0.0f64, |most, entry| most.max(entry.2)));
    let max_log_r = if widest > 0.0 { widest.log2() } else { NO_RADIUS };
    Some(SkipTables { ab, log_r, rows, count, span, levels: levels.len(), max_log_r })
}
