//! A Mandelbrot floor's exact numbers (the add-on's mandelbrot.py, its arithmetic): where the floor is in the complex
//! plane, a reference orbit iterated in fixed point, the search for a longer-lived one near the drone, and the
//! skip-ahead tables made from one.
//!
//! A point p of the floor is `c = center + units * (p - anchor)`, kept exactly ([`Mapping`]): the center in fixed point big integers with as many bits as the zoom needs
//! ([`Fixed`]), the anchor a float64 point near the drone, the units (complex units a meter) a mantissa and an
//! exponent. A host draws each pixel as a reference point's orbit ([`Orbit`]) plus a small offset it iterates in
//! floats, many iterations at a jump where [`skip_tables`] say it may. [`References`] keeps the reference near the
//! point below the drone, iterating the next one and searching ([`Search`]) a chunk a frame.

use crate::numbers::ldexp;
use dashu::base::BitTest;
use dashu::integer::IBig;

/// Fixed point bits the center has beyond what the zoom needs (a pixel is about 1/1000 of the view under the drone)
pub const CENTER_MARGIN: i64 = 80;
/// Fixed point bits a reference orbit has beyond what the zoom needs, which also covers its rounding errors growing
/// along the orbit
pub const ORBIT_MARGIN: i64 = 64;
/// A reference whose orbit's bits fall within this many of what the zoom needs is replaced at once
pub const ORBIT_MIN_MARGIN: i64 = 16;
/// Reference orbit iterations a frame (the add-on's: about 0.6 ms a 1000 at 160 bits in Python)
pub const ORBIT_STEPS: usize = 2000;
/// The most iterations a pixel, or an orbit, is given
pub const MAX_ITERATIONS: usize = 50000;
/// The reference search: candidates in a disk SEARCH_RADIUS drone heights round the point below the drone, and the
/// iterations a frame it spends on them
pub const SEARCH_CANDIDATES: usize = 64;
pub const SEARCH_RADIUS: f64 = 8.0;
pub const SEARCH_STEPS: usize = 250;
/// A new search for a better reference starts once the drone has moved SEARCH_MOVE heights or zoomed SEARCH_ZOOM times
/// since the last (or at once, if the reference has to go): a dive changes the zoom by 10% every few frames, and a
/// search every frame cost the add-on 3.6 ms of each
pub const SEARCH_MOVE: f64 = 4.0;
pub const SEARCH_ZOOM: f64 = 2.0;
/// A reference further than REFERENCE_REACH drone heights from the point below the camera is searched away from, and
/// one further than REFERENCE_LIMIT is replaced at once: a pixel's offset from it, in float32, would blur the view
pub const REFERENCE_REACH: f64 = 30.0;
pub const REFERENCE_LIMIT: f64 = 200.0;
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

/// value * 2^shift, rounded to nearest where bits are cut, a half to the even neighbor (Python's round())
fn shifted_even(value: &IBig, shift: i64) -> IBig {
    if shift >= 0 {
        return value << shift as usize;
    }
    let cut = (-shift) as usize;
    // (the floor and what's left of it, 0 to 2^cut: a negative value's too)
    let floor = value >> cut;
    let rest = value - (&floor << cut);
    let half = IBig::ONE << (cut - 1);
    if rest > half || (rest == half && floor.bit(0)) { floor + IBig::ONE } else { floor }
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

    /// self plus a float offset, exactly (a float is a binary fraction), rounded to self's bits as the add-on's
    /// exact_plus() rounds them (Python's round(): a half to the even neighbor)
    pub fn plus(&self, offset: Complex) -> Fixed {
        let along = |x: f64| {
            let (mantissa, power) = float_parts(x);
            shifted_even(&mantissa, power + self.bits)
        };
        Fixed { re: &self.re + along(offset[0]), im: &self.im + along(offset[1]), bits: self.bits }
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

/// A complex number as floats: its real and imaginary parts
pub type Complex = [f64; 2];

fn times(a: Complex, b: Complex) -> Complex {
    [a[0] * b[0] - a[1] * b[1], a[0] * b[1] + a[1] * b[0]]
}

/// a b as numpy multiplies complex arrays: each part a fused multiply-add (re = fma(ar, br, -ai bi), im = fma(ar, bi,
/// ai br)), so the search's candidates escape where the add-on's do, to the bit (one rounding a part fewer would
/// change an escape count now and then, which candidate wins with it). A single instruction on the Mac and the Quest.
fn times_fused(a: Complex, b: Complex) -> Complex {
    [a[0].mul_add(b[0], -(a[1] * b[1])), a[0].mul_add(b[1], a[1] * b[0])]
}

/// Looks for a better reference point, a few iterations a frame (the add-on's Search): the candidate in a disk round
/// the point below the drone whose orbit lasts longest. Every pixel whose orbit outlasts the reference's has to go on
/// from its start in plain float32, which loses the view's detail at depth, so the reference wants to be as close to
/// the set as can be found. The candidates are iterated as offsets from the current reference's orbit, in float64,
/// with rebasing, so the search works at any depth.
pub struct Search {
    /// The candidates' c, as offsets from the reference's: a sunflower spiral filling the disk evenly, its center first
    pub offsets: Vec<Complex>,
    /// Each candidate's z less the reference orbit's at m, and m (rebased to 0 as the add-on's pixels are)
    pub d: Vec<Complex>,
    pub m: Vec<usize>,
    pub alive: Vec<bool>,
    /// The iteration each candidate escaped at; the search's iterations for those that haven't
    pub count: Vec<usize>,
    /// Iterations made, and how many it makes at most
    pub n: usize,
    pub iterations: usize,
}

impl Search {
    /// Candidates in a disk of radius round center (both as offsets from the reference's c), iterated up to iterations
    pub fn new(center: Complex, radius: f64, iterations: usize) -> Search {
        let offsets = (0..SEARCH_CANDIDATES)
            .map(|k| {
                // (in numpy's order: the angle is (k pi) (3 - sqrt 5), the point radius (along cos, along sin))
                let along = (k as f64 / SEARCH_CANDIDATES as f64).sqrt();
                let angle = k as f64 * std::f64::consts::PI * (3.0 - 5f64.sqrt());
                [center[0] + radius * (along * angle.cos()), center[1] + radius * (along * angle.sin())]
            })
            .collect();
        Search {
            offsets,
            d: vec![[0.0; 2]; SEARCH_CANDIDATES],
            m: vec![0; SEARCH_CANDIDATES],
            alive: vec![true; SEARCH_CANDIDATES],
            count: vec![iterations; SEARCH_CANDIDATES],
            n: 0,
            iterations,
        }
    }

    /// Iterate up to steps more on the reference's orbit (the one the search began on). The best candidate's offset
    /// from the reference once it's done (every candidate escaped, or the iterations made), else None.
    pub fn step(&mut self, orbit: &[Complex], steps: usize) -> Option<Complex> {
        let last = orbit.len() - 1;
        for _ in 0..steps {
            if self.n >= self.iterations || !self.alive.contains(&true) {
                // The first of the longest lived (numpy's argmax)
                let best = (0..SEARCH_CANDIDATES).fold(0, |best, i| if self.count[i] > self.count[best] { i } else { best });
                return Some(self.offsets[best]);
            }
            self.n += 1;
            for i in 0..SEARCH_CANDIDATES {
                if !self.alive[i] {
                    continue;
                }
                // d -> 2 Z d + d^2 + dc, in the add-on's order: ((2 Z) d + d d) + dc
                let (reference, d) = (orbit[self.m[i].min(last)], self.d[i]);
                let (twice, square) = (times_fused([2.0 * reference[0], 2.0 * reference[1]], d), times_fused(d, d));
                let d = [twice[0] + square[0] + self.offsets[i][0], twice[1] + square[1] + self.offsets[i][1]];
                self.m[i] += 1;
                let reference = orbit[self.m[i].min(last)];
                let z = [reference[0] + d[0], reference[1] + d[1]];
                let r2 = z[0] * z[0] + z[1] * z[1];
                if r2 > 4.0 {
                    (self.count[i], self.alive[i], self.d[i]) = (self.n, false, d);
                } else if r2 < d[0] * d[0] + d[1] * d[1] || self.m[i] >= last {
                    // Rebased: closer to 0 than to the reference orbit, or at its end
                    (self.d[i], self.m[i]) = (z, 0);
                } else {
                    self.d[i] = d;
                }
            }
        }
        None
    }
}

/// What an update did to the reference drawn by
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handover {
    /// The point below's orbit, iterated all at once: there was no reference, or it was too far from the drone or too
    /// imprecise for the zoom to draw by another frame
    Replaced,
    /// A finished orbit taken: the search's find (or the reference again, with more iterations)
    Taken,
}

/// A floor's reference orbits (the add-on's Floor.update_reference()): the one each pixel is drawn as an offset from,
/// kept near the point below the drone; the next one, iterated ORBIT_STEPS a frame; and the search for a longer-lived
/// one near the drone, SEARCH_STEPS a frame, which starts once the drone has moved or zoomed enough since the last or
/// the reference has to go (too far, too short for the iterations the zoom needs, or running low on bits).
#[derive(Default)]
pub struct References {
    /// The reference drawn by: a finished orbit
    pub reference: Option<Orbit>,
    /// The next reference's orbit, being iterated
    pub job: Option<Orbit>,
    /// The reference can't stay, so the next is taken however long it lives
    pub job_needed: bool,
    pub search: Option<Search>,
    /// Where the last search began (the c below the drone, the units a height), so a still drone doesn't keep searching
    pub searched: Option<(Fixed, f64)>,
}

impl References {
    /// A frame's update, below the exact c under the drone, at units_per_height complex units a drone height (a float
    /// over 0: the add-on stops past float64's range) and the iteration limit the zoom needs. Says if the reference
    /// changed.
    pub fn update(&mut self, below: &Fixed, units_per_height: f64, max_iterations: usize) -> Option<Handover> {
        self.update_stepping(below, units_per_height, max_iterations, ORBIT_STEPS)
    }

    /// [`References::update`] with the next orbit iterated orbit_steps this frame where the add-on iterates
    /// ORBIT_STEPS: a host's, to keep the orbit's share of a frame within a time of its own (a step costs with the
    /// orbit's bits: 2000 of them 0.35 ms at a zoom of 1e10 and over 1 ms past 1e100 on an M1, several times that in
    /// a headset). The decisions are the same ones, taken as many frames later as the orbit takes longer.
    pub fn update_stepping(
        &mut self,
        below: &Fixed,
        units_per_height: f64,
        max_iterations: usize,
        orbit_steps: usize,
    ) -> Option<Handover> {
        let Some(reference) = self.reference.as_ref() else {
            self.replace_now(below, units_per_height, max_iterations);
            return Some(Handover::Replaced);
        };
        let from_reference = below.minus_scaled(&reference.c, 0);
        let reach = from_reference[0].hypot(from_reference[1]) / units_per_height;
        let precision_left = reference.c.bits - needed_bits(units_per_height.log2());
        if reach > REFERENCE_LIMIT || precision_left < ORBIT_MIN_MARGIN {
            self.replace_now(below, units_per_height, max_iterations);
            return Some(Handover::Replaced);
        }
        // Too far, too short for the iterations the zoom needs now, or running low on bits: replaced as soon as the
        // next one is ready
        let length = reference.values.len();
        self.job_needed = reach > REFERENCE_REACH
            || precision_left < ORBIT_MARGIN / 2
            || (!reference.escaped && length - 1 < max_iterations);
        if let Some(job) = self.job.as_mut() {
            if job.step(orbit_steps) {
                let candidate = self.job.take().expect("the job");
                if self.job_needed || candidate.values.len() >= length {
                    self.reference = Some(candidate);
                    return Some(Handover::Taken);
                }
            }
            return None;
        }
        if self.search.is_none() {
            if let Some((c, units)) = self.searched.as_ref()
                && !self.job_needed
            {
                let moved = below.minus_scaled(c, 0);
                let zoomed = units_per_height / units;
                if moved[0].hypot(moved[1]) < SEARCH_MOVE * units && 1.0 / SEARCH_ZOOM < zoomed && zoomed < SEARCH_ZOOM {
                    return None;
                }
            }
            self.search = Some(Search::new(from_reference, SEARCH_RADIUS * units_per_height, max_iterations));
            self.searched = Some((below.clone(), units_per_height));
        }
        let (Some(search), Some(reference)) = (self.search.as_mut(), self.reference.as_ref()) else { return None };
        if let Some(found) = search.step(&reference.values, SEARCH_STEPS) {
            // The reference's c in the new orbit's bits first, so the offset isn't rounded to the old ones
            let precision = needed_bits(units_per_height.log2()) + ORBIT_MARGIN;
            let c = reference.c.with_bits(precision).plus(found);
            self.search = None;
            self.job = Some(Orbit::new(&c, precision, max_iterations));
        }
        None
    }

    /// A reference at the point below the drone, iterated all at once (there's nothing to draw by until it's there)
    fn replace_now(&mut self, below: &Fixed, units_per_height: f64, max_iterations: usize) {
        let mut orbit = Orbit::new(below, needed_bits(units_per_height.log2()) + ORBIT_MARGIN, max_iterations);
        orbit.step(MAX_ITERATIONS + 1);
        self.reference = Some(orbit);
        (self.job, self.search, self.searched) = (None, None, None);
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
