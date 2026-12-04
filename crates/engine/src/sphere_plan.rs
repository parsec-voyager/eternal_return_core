//! What the sphere floor's shader is given for a cube sphere map, the CPU side: the add-on's sphere.py, the stars'
//! level data and uniform answers (what each level has at the anchor, and whether it is one color over the view), the
//! point below and its lattice points, the plan of a frame (which levels are drawn, the finest, the color under them,
//! the chart's Newton steps) and the rows of the two uniform buffers the shader reads, function for function. What
//! draws (the GPU's buffers, the matrices, the fog's numbers, a planet's image and its tiles) isn't here: the rows are
//! plain arrays for a host to put in its own buffers.
//!
//! The plan walks any motif's levels ([`Motif`]: what the add-on's Plan asks of its motif object), the stars'
//! ([`CubeStars`], what [`Plan::new`] draws) or the binary carpet's ([`Carpet`], `Plan::<Carpet>::with_motif`); the
//! icosahedron's plan ([`crate::sphere_ico::IcoPlan`]) walks its own two motifs the same way. Over a planet
//! ([`Plan::with_planet`], [`crate::planet`]) it starts at the planet's handoff level instead of the motif's first.
//!
//! The shader walks a pixel's levels coarse to fine, each from the folded anchor's cell position at that level, kept
//! exactly here and handed over as three float32 words a coordinate (their sum is it to about 2^-72 of 1), because a
//! cell a billion levels deep has a position no float32 holds. A level is left out of the walk where it is one color
//! over the whole view, decided exactly ([`uniform_exact`]) with the view's extent as an interval; the coarsest such
//! level gives the color under the rest ([`Plan::base`]).
//!
//! Nothing here panics on bad numbers: where the add-on raises (a view past a float's range, a point with no
//! offset) these return `None`.

use crate::numbers::{float_rational, int_float, ldexp, quotient};
use crate::sphere_chart::{Complex, Reference, V3};
use crate::sphere_sierpinski::{hsv, srgb_to_linear, words, Carpet, CarpetLevel, Color, Uniform, LEVEL_ROWS};
use crate::planet::{self, Handoff};
use crate::sphere_world::{self as world_math, World, WorldCharts, CHART_SIGN, LEVEL_SHIFT, UNIT_ANGLE};
use dashu::base::{BitTest, UnsignedAbs};
use dashu::integer::{IBig, UBig};
use dashu::rational::RBig;
use std::f64::consts::{PI, SQRT_2};

// ----- the motif: what each level draws, in cell units of the cells centered on the lattice's corners -----

/// The 8-point star's diamond: |u| + |w| = STAR (u, w from the cell's middle). Every line is at a dyadic fraction with
/// a few bits, so the GPU puts it exactly where a cell's position minus the line's is computed exactly in float32.
pub const STAR: f64 = 23.0 / 64.0;
/// Its square's half-size, STAR / sqrt 2 to 0.1%.
pub const S_HALF: f64 = 65.0 / 256.0;
/// Its outline's width.
pub const RING: f64 = 13.0 / 512.0;
/// The diamond's outline half-width in fx + fy: RING / 2 * sqrt 2 to 0.2%.
pub const RING_DIAGONAL: f64 = 37.0 / 2048.0;
/// The gold lines' half-width.
pub const LINE: f64 = 5.0 / 512.0;
/// Where the gold lines stop short of a cell's corner (the lattice's cell middles).
pub const GAP: f64 = 5.0 / 128.0;
/// The cube corners' suns have this many points, between a level's star and the next level's sun (half the size).
pub const SUN_POINTS: i64 = 16;
pub const SUN_OUTER: f64 = 0.485;
pub const SUN_INNER: f64 = 0.39;
/// Levels whose cells are this many times the view's extent are tested for being one color throughout (exactly, so
/// any number above 8 is right; every level below it is drawn per pixel).
pub const COARSE: f64 = 16.0;
/// The finest level drawn: its star outline at least this many pixels wide where the floor is finest.
pub const FINEST_PIXELS: f64 = 0.3;
/// The most levels a pixel walks.
pub const MAX_LEVELS: usize = 48;
/// Levels up to 2^FINE_LEVELS times the finest drawn are drawn with the pixel's place in its cell in plain float32,
/// good to 6e-8 cells, far below a footprint at the finest's scale: only coarser levels need every line placed exactly.
pub const FINE_LEVELS: i64 = 16;

/// Terms of Rančić's series the GPU sums: in the domain |Z| <= 1/4, so term 14 is below float32's rounding.
pub const GPU_TERMS: usize = 14;
/// The most Newton steps the GPU takes inverting the series.
pub const GPU_NEWTON: usize = 3;
/// How close the fewest steps it takes must come to many more, relative to the view's extent (float32's rounding is
/// 2^-24).
pub const NEWTON_ERROR: f64 = 1.0 / 4294967296.0;

/// The motif's colors, sRGB 0 to 255: the star's square and tips by the cell's parity, the gold lines, the corner's
/// sun and the floor under every level.
#[derive(Clone, Debug, PartialEq)]
pub struct Palette {
    pub square: [Color; 4],
    pub tip: [Color; 4],
    pub gold: Color,
    pub sun: Color,
    pub floor: Color,
}

/// The palette, worked out as the add-on's (plain arithmetic in its order, so the same to the last bit).
pub fn palette() -> Palette {
    Palette {
        square: [0, 1, 2, 3].map(|p| hsv(0.63 + 0.25 * p as f64, 0.9, 1.0)),
        tip: [0, 1, 2, 3].map(|p| hsv(0.55 + 0.25 * p as f64, 0.9, 0.75)),
        gold: hsv(0.13, 0.8, 1.0),
        sun: hsv(0.12, 0.42, 1.0),
        floor: hsv(0.72, 0.6, 0.08),
    }
}

/// The shader's defines for the stars (the numbers of the add-on's star_defines()); the colors linear.
#[derive(Clone, Debug, PartialEq)]
pub struct StarDefines {
    pub star: f64,
    pub s_half: f64,
    pub line: f64,
    pub gap: f64,
    pub ring: f64,
    pub ring_diagonal: f64,
    pub sun_outer: f64,
    pub sun_inner: f64,
    pub finest_pixels: f64,
    pub half_ring: f64,
    pub star_half_width: f64,
    pub sun_points: f64,
    pub square: [Color; 4],
    pub tip: [Color; 4],
    pub gold: Color,
    pub sun: Color,
}

/// What the shader's source is given of the stars.
pub fn defines() -> StarDefines {
    let colors = palette();
    StarDefines {
        star: STAR,
        s_half: S_HALF,
        line: LINE,
        gap: GAP,
        ring: RING,
        ring_diagonal: RING_DIAGONAL,
        sun_outer: SUN_OUTER,
        sun_inner: SUN_INNER,
        finest_pixels: FINEST_PIXELS,
        half_ring: RING / 2.0,
        star_half_width: (RING / 2.0).max(RING_DIAGONAL * 0.5f64.sqrt()),
        sun_points: SUN_POINTS as f64,
        square: colors.square.map(srgb_to_linear),
        tip: colors.tip.map(srgb_to_linear),
        gold: srgb_to_linear(colors.gold),
        sun: srgb_to_linear(colors.sun),
    }
}

// ----- Python's min and max, which keep the first of two where a NaN is compared -----

/// Python's min(a, b): b only where it is less.
pub(crate) fn py_min(a: f64, b: f64) -> f64 {
    if b < a { b } else { a }
}

/// Python's max(a, b): b only where it is greater.
pub(crate) fn py_max(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}

/// numpy's max of a list: NaN if any is (a list of none is 0, which the callers never meet).
pub(crate) fn nan_max(values: impl Iterator<Item = f64>) -> f64 {
    let mut best = f64::NEG_INFINITY;
    for x in values {
        if x.is_nan() {
            return f64::NAN;
        }
        if x > best {
            best = x;
        }
    }
    best
}

/// A float that fits a float32 (signs kept, overflow to +-1e30), as the add-on's clamp32: a NaN is 1e30.
pub fn clamp32(x: f64) -> f64 {
    py_max(-1.0e30, py_min(1.0e30, x))
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm(v: V3) -> f64 {
    dot(v, v).sqrt()
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// A fraction as the nearest float (ties to even), whatever its parts' sizes: Python's float(Fraction).
pub(crate) fn fraction_float(value: &RBig) -> f64 {
    quotient(value.numerator(), &IBig::from(value.denominator().clone()))
}

pub(crate) fn abs(x: &RBig) -> RBig {
    if *x < RBig::ZERO { RBig::ZERO - x } else { x.clone() }
}

pub(crate) fn dyadic(x: f64) -> RBig {
    float_rational(x).unwrap_or(RBig::ZERO)
}

fn half() -> RBig {
    RBig::from_parts(IBig::ONE, UBig::from(2u8))
}

/// Python's round() of a rational: to the nearest whole number, a half to the even one.
fn round_half_even(x: &RBig) -> IBig {
    let floor = x.floor();
    let rest = x - RBig::from(floor.clone());
    let odd = &floor % IBig::from(2) != IBig::ZERO;
    if rest > half() || (rest == half() && odd) { floor + IBig::ONE } else { floor }
}

// ----- the point below -----

/// The point of the sphere below a map point, folded into the chart's domain: where it is there, from the folded
/// anchor or the corner (exact base, float offset), and the fold's way back. [`Below::lattice_point`] rounds it to any
/// level's lattice: one inverse of the chart for all of them (the nearest vertex's, split in two).
#[derive(Clone, Debug)]
pub struct Below {
    /// The offset from the base, in units along a + i b.
    pub d: Complex,
    pub big_n: IBig,
    /// The base the offset is from: the domain's corner (N, N) or the folded anchor (a, b).
    pub base: [IBig; 2],
    /// The fold's way back, as the whole numbers it is: (R G)^T.
    pub unfold: [[i64; 3]; 3],
}

impl Below {
    /// The point below `p` (map coordinates). None where no charts can be made for it.
    pub fn new(world: &mut World, p: V3) -> Option<Below> {
        let m = world_math::surface_offset(world, p);
        let guess = py_max(1.0, norm(m) * 4.0);
        let found = world_math::inverse_from_guess(world, &[m], guess, false, false)?;
        let d = *found.d.first()?;
        let reflection = world_math::fold_matrix_exact(found.reflections.first()?);
        let big_n = world.big_n();
        let base = if *found.corner.first()? { [big_n.clone(), big_n.clone()] } else { [world.folded[1].clone(), world.folded[2].clone()] };
        // (R G)^T
        let mut unfold = [[0i64; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                unfold[j][i] = (0..3).map(|k| reflection[i][k].wrapping_mul(world.g[k][j])).fold(0i64, i64::wrapping_add);
            }
        }
        Some(Below { d, big_n, base, unfold })
    }

    /// The point of the lattice of `step` units (a power of 2, a whole number or a fraction under 1) nearest it,
    /// exactly, as three fractions on the cube. None for a step of 0 or an offset that is no number.
    pub fn lattice_point(&self, step: &RBig) -> Option<[RBig; 3]> {
        if *step == RBig::ZERO {
            return None;
        }
        let along = |base: &IBig, d: f64| -> Option<RBig> {
            let at = (RBig::from(base.clone()) + float_rational(d)?) / step;
            Some(step * RBig::from(round_half_even(&at)))
        };
        let (pa, pb) = (along(&self.base[0], self.d.re)?, along(&self.base[1], self.d.im)?);
        // In the domain: N >= Pa >= Pb >= 0 (a lattice point on a wall is on both sides)
        let pa = pa.min(RBig::from(self.big_n.clone())).max(RBig::ZERO);
        let pb = pb.min(pa.clone()).max(RBig::ZERO);
        let point = |row: &[i64; 3]| RBig::from(&self.big_n * IBig::from(row[0])) + &pa * RBig::from(row[1]) + &pb * RBig::from(row[2]);
        Some([point(&self.unfold[0]), point(&self.unfold[1]), point(&self.unfold[2])])
    }
}

// ----- the stars' levels -----

/// What the GPU needs of a level: the cell position of the folded anchor as three float32 words each for fx, fy,
/// fx + fy and fx - fy, the parities of the anchor's cell, the offset of the cell centered on the cube's corner (in
/// cells, or a big number when out of reach) and the level's cells (units; none measured from the corner).
#[derive(Clone, Debug, PartialEq)]
pub struct StarLevel {
    pub words: [f32; 12],
    pub parity: [i64; 3],
    pub corner: [f64; 2],
    pub cell: Option<RBig>,
}

/// The folded anchor's cell at a level, exactly: per in-face axis (a, b) the cell index k0 and its place r in the cell,
/// 0 <= r < 1, in the cells centered on the lattice's corners (shifted half a cell), C = 2N / 2^level units.
pub fn level_cell(world: &World, level: usize) -> (RBig, [(IBig, RBig); 2]) {
    let c = world.cell(level);
    let big_n = RBig::from(world.big_n());
    let place = |coord: &IBig| {
        let q = (RBig::from(coord.clone()) + &big_n + &c / RBig::from(2)) / &c;
        let k = q.floor();
        let r = q - RBig::from(k.clone());
        (k, r)
    };
    let cells = [place(&world.folded[1]), place(&world.folded[2])];
    (c, cells)
}

fn parity(k: &IBig) -> i64 {
    i64::from(k.clone().unsigned_abs().bit(0))
}

/// What the GPU needs of a level (see [`StarLevel`]).
pub fn level_data_exact(world: &World, level: usize) -> StarLevel {
    let (c, [(ka, ra), (kb, rb)]) = level_cell(world, level);
    let mut values = [0.0f32; 12];
    for (i, r) in [ra.clone(), rb.clone(), &ra + &rb, &ra - &rb].iter().enumerate() {
        values[3 * i..3 * i + 3].copy_from_slice(&words(r));
    }
    let top = IBig::ONE << level;
    let corner = |k: &IBig| {
        let d = &top - k;
        if d.unsigned_abs() < UBig::from(1u32 << 20) { int_float(&(&top - k)) } else { 1e9 }
    };
    StarLevel { words: values, parity: [parity(&ka), parity(&kb), i64::from(level == 0)], corner: [corner(&ka), corner(&kb)], cell: Some(c) }
}

/// [`level_data_exact`], the add-on keeps it by the world (a world here is cheap to ask again).
pub fn level_data(world: &World, level: usize) -> StarLevel {
    level_data_exact(world, level)
}

/// [`level_data_exact`] measured from the domain's corner (the cube's corner, (N, N)), which is the middle of a cell of
/// every level: r = 1/2 along both axes.
pub fn corner_level_data(level: usize) -> StarLevel {
    let odd = i64::from(level == 0);
    StarLevel { words: [0.5, 0.0, 0.0, 0.5, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0], parity: [odd, odd, odd], corner: [0.0, 0.0], cell: None }
}

/// Where an interval of a signed distance (negative inside) is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Inside,
    Outside,
    Partly,
}

/// Where an interval of a signed distance (negative inside) is: wholly inside, outside or across 0.
pub fn interval_side(lo: &RBig, hi: &RBig) -> Side {
    if *hi < RBig::ZERO {
        Side::Inside
    } else if *lo >= RBig::ZERO {
        Side::Outside
    } else {
        Side::Partly
    }
}

/// Whether a level is one color over the view, the square of offsets up to `extent` units along each in-face axis
/// from the folded anchor: Mixed if a piece's edge may pass through it, else the color (sRGB) of the piece covering
/// it, or Uncut for none. Exact: the lines' distances from the anchor in fractions, the view's extent as an interval.
/// None for an extent that is no number.
pub fn uniform_exact(world: &World, level: usize, extent: f64) -> Option<Uniform> {
    let (c, [(ka, ra), (kb, rb)]) = level_cell(world, level);
    let e = float_rational(extent)? / &c;
    if e >= RBig::from_parts(IBig::ONE, UBig::from(8u8)) {
        return Some(Uniform::Mixed);
    }
    let colors = palette();
    let mut pieces: Vec<(Side, Color)> = Vec::with_capacity(4);
    // The interval of a linear function of the view's offsets (its value at the anchor, its slope's L1 norm)
    let side = |value: RBig, slope: i64| {
        let reach = &e * RBig::from(slope);
        (&value - &reach, value + reach)
    };
    // Gold lines along the cells' edges (fy near 0 or 1), from GAP to 1 - GAP along them
    let one = RBig::ONE;
    for (along, across) in [(&ra, &rb), (&rb, &ra)] {
        let (lo, hi) = side(across.clone().min(&one - across) - dyadic(LINE), 1);
        let band = interval_side(&lo, &hi);
        let gap = dyadic(GAP);
        let (lo, hi) = side((&gap - along).max(along - (&one - &gap)), 1);
        let span = interval_side(&lo, &hi);
        let at = if band == Side::Outside || span == Side::Outside {
            Side::Outside
        } else if band == Side::Inside && span == Side::Inside {
            Side::Inside
        } else {
            Side::Partly
        };
        pieces.push((at, colors.gold));
    }
    // The star's outline: the band between its inner and outer boundaries (min of square and diamond distances)
    let (u, w) = (&ra - half(), &rb - half());
    let h = dyadic(RING) / RBig::from(2);
    let ring_diagonal = dyadic(RING_DIAGONAL);
    let sq = abs(&u).max(abs(&w)) - dyadic(S_HALF); // changes by at most e
    let di = abs(&u) + abs(&w) - dyadic(STAR); // by at most 2e
    let e2 = &e + &e;
    let outer_lo = (&sq - &h - &e).min(&di - &ring_diagonal - &e2);
    let outer_hi = (&sq - &h + &e).min(&di - &ring_diagonal + &e2);
    let inner_lo = (&sq + &h - &e).min(&di + &ring_diagonal - &e2);
    let inner_hi = (&sq + &h + &e).min(&di + &ring_diagonal + &e2);
    // In the band: inside the outer boundary and outside the inner
    let star = if outer_lo >= RBig::ZERO || inner_hi < RBig::ZERO {
        Side::Outside
    } else if outer_hi < RBig::ZERO && inner_lo >= RBig::ZERO {
        Side::Inside
    } else {
        Side::Partly
    };
    let cell_parity = ((parity(&ka) + parity(&kb) + i64::from(level == 0)) % 4) as usize;
    // (the add-on compares the exact square distance with the float diamond distance over sqrt 2, which is that float)
    let tipped = !(sq < dyadic(fraction_float(&di) / SQRT_2));
    pieces.push((star, if tipped { colors.tip[cell_parity] } else { colors.square[cell_parity] }));
    // The sun, in the cell centered on the cube's corner
    let top = IBig::ONE << level;
    if ka == top && kb == top {
        let radius = fraction_float(&u).hypot(fraction_float(&w));
        let reach = 2.0 * fraction_float(&e);
        if SUN_INNER * 0.9 - reach < radius && radius < SUN_OUTER + reach {
            pieces.push((Side::Partly, colors.sun));
        }
    }
    if pieces.iter().any(|(at, _)| *at == Side::Partly) {
        return Some(Uniform::Mixed);
    }
    Some(pieces.iter().find(|(at, _)| *at == Side::Inside).map_or(Uniform::Uncut, |(_, color)| Uniform::Color(*color)))
}

/// A view's extent rounded up to a power of 2, which the uniform answers are asked for (bigger is safe: a level one
/// color over a bigger square is one color over a smaller one; the add-on keeps its answers by it). None for an extent
/// that is no number, or past a float's range.
pub fn view_bucket(extent: f64) -> Option<f64> {
    let bucket = py_max(extent, 1e-300).log2().ceil();
    bucket.is_finite().then(|| ldexp(1.0, bucket as i64))
}

/// [`uniform_exact`] for the view's extent rounded up to a power of 2 ([`view_bucket`]). None for an extent that is
/// no number, or past a float's range.
pub fn uniform(world: &World, level: usize, extent: f64) -> Option<Uniform> {
    uniform_exact(world, level, view_bucket(extent)?)
}

/// The cube's star motif, as a motif for the plan and the shader: its name and layout, the coarsest level with
/// anything on it, the color under every level, the most cells a pixel spans at the finest level drawn, and the
/// functions below.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CubeStars;

impl CubeStars {
    pub const NAME: &'static str = "stars";
    pub const LAYOUT: &'static str = "cube";
    pub const FIRST_LEVEL: i64 = 0;
    pub const FINEST_FOOTPRINT: f64 = RING / FINEST_PIXELS;

    /// The color under every level, sRGB.
    pub fn base() -> Color {
        palette().floor
    }

    pub fn level_data_exact(world: &World, level: usize) -> StarLevel {
        level_data_exact(world, level)
    }

    pub fn corner_level_data(level: usize) -> StarLevel {
        corner_level_data(level)
    }

    /// A level's rows for the shader (the add-on's five; the buffer's sixth is 0): kappa from the anchor and from the
    /// corner, the level's parity, whether it's drawn in plain float32; then the words; then the parities and the
    /// corner's offset.
    pub fn level_rows(data: &StarLevel, kappa_anchor: f64, kappa_corner: f64, fine: bool) -> [[f64; 4]; 5] {
        let w = |i: usize| [0, 1, 2, 3].map(|k| f64::from(data.words[4 * i + k]));
        [
            [kappa_anchor, kappa_corner, data.parity[2] as f64, if fine { 1.0 } else { 0.0 }],
            w(0),
            w(1),
            w(2),
            [data.parity[0] as f64, data.parity[1] as f64, data.corner[0], data.corner[1]],
        ]
    }

    pub fn uniform_exact(world: &World, level: usize, extent: f64) -> Option<Uniform> {
        uniform_exact(world, level, extent)
    }

    /// What the shader's count of a pixel's cut-outs starts from below a level that covers the view: the stars cut
    /// nothing out.
    pub fn cuts(_world: &World, _level: usize) -> u8 {
        0
    }

    pub fn defines() -> StarDefines {
        defines()
    }
}

// ----- a motif, as the plan walks its levels -----

/// A sphere map's motif on a layout's world `W` (the cube's [`World`], the icosahedron's
/// [`crate::sphere_ico::IcoWorld`]): what the plan asks of it as it walks the levels, the add-on's motif objects'
/// interface (its Plan asks the same of whichever motif it draws). Each motif's own functions take what its own module
/// has (the stars' a world, the Sierpinski motifs' plain numbers); these are them under one signature, a level as the
/// plan counts it, None where the motif's own answer is None (where the add-on raises).
pub trait Motif<W> {
    /// What the shader is given of a level, at the folded anchor or measured from the domain's corner.
    type Level: Clone + std::fmt::Debug + PartialEq;

    /// The motif's name among a map's (its "motif" setting).
    fn name() -> &'static str;

    /// The coarsest level with anything on it.
    fn first_level() -> i64;

    /// A pixel's footprint in the finest level drawn, in its cells, at most: finer levels don't show yet.
    fn finest_footprint() -> f64;

    /// The color under every level, sRGB.
    fn base() -> Color;

    /// What the shader is given of a level at the folded anchor (the add-on's level_data_exact()).
    fn level_data(world: &W, level: usize) -> Option<Self::Level>;

    /// The same measured from the domain's corner.
    fn corner_level_data(level: usize) -> Option<Self::Level>;

    /// A level's rows for the shader's levelAt(), at most [`LEVEL_ROWS`] of 4 (the buffer pads a level's with zeros):
    /// first the chart's steps to the level's cells from the anchor and from the corner (the plan's, signed), then the
    /// level's data; `fine`: whether the level is drawn with the pixel's place in plain float32 (only the cube's stars
    /// tell their shader).
    fn level_rows(data: &Self::Level, kappa_anchor: f64, kappa_corner: f64, fine: bool) -> Vec<[f64; 4]>;

    /// Whether a level is one color over the view (offsets up to `extent` units from the folded anchor), asked for
    /// the extent rounded up to a power of 2 ([`view_bucket`], the add-on's uniform()). `cuts_offset`: the cut-outs
    /// above a planet's handoff, not counted (only a motif that counts them, [`Motif::cuts`], is asked with any). None
    /// for an extent that is no number, or past a float's range.
    fn uniform(world: &W, level: usize, extent: f64, cuts_offset: u8) -> Option<Uniform>;

    /// How many times (mod 2) the folded anchor is cut out at the levels from the first to `level`: what the shader's
    /// count of a pixel's cut-outs starts from below a level that covers the view.
    fn cuts(world: &W, level: usize) -> Option<u8>;
}

impl Motif<World> for CubeStars {
    type Level = StarLevel;

    fn name() -> &'static str {
        CubeStars::NAME
    }

    fn first_level() -> i64 {
        CubeStars::FIRST_LEVEL
    }

    fn finest_footprint() -> f64 {
        CubeStars::FINEST_FOOTPRINT
    }

    fn base() -> Color {
        palette().floor
    }

    fn level_data(world: &World, level: usize) -> Option<StarLevel> {
        Some(level_data(world, level))
    }

    fn corner_level_data(level: usize) -> Option<StarLevel> {
        Some(corner_level_data(level))
    }

    fn level_rows(data: &StarLevel, kappa_anchor: f64, kappa_corner: f64, fine: bool) -> Vec<[f64; 4]> {
        CubeStars::level_rows(data, kappa_anchor, kappa_corner, fine).to_vec()
    }

    /// (the stars count no cut-outs: no offset)
    fn uniform(world: &World, level: usize, extent: f64, _cuts_offset: u8) -> Option<Uniform> {
        uniform(world, level, extent)
    }

    /// The stars cut nothing out.
    fn cuts(_world: &World, _level: usize) -> Option<u8> {
        Some(0)
    }
}

/// The cube's binary carpet ([`crate::sphere_sierpinski`]'s) at the folded anchor (N, a, b).
impl Motif<World> for Carpet {
    type Level = CarpetLevel;

    fn name() -> &'static str {
        Carpet::NAME
    }

    fn first_level() -> i64 {
        Carpet::FIRST_LEVEL
    }

    fn finest_footprint() -> f64 {
        Carpet::FINEST_FOOTPRINT
    }

    fn base() -> Color {
        Carpet::BASE
    }

    fn level_data(world: &World, level: usize) -> Option<CarpetLevel> {
        Carpet::level_data(world.n, &world.folded[1], &world.folded[2], i64::try_from(level).ok()?)
    }

    fn corner_level_data(level: usize) -> Option<CarpetLevel> {
        Carpet::corner_level_data(i64::try_from(level).ok()?)
    }

    fn level_rows(data: &CarpetLevel, kappa_anchor: f64, kappa_corner: f64, _fine: bool) -> Vec<[f64; 4]> {
        Carpet::level_rows(data, kappa_anchor, kappa_corner).to_vec()
    }

    fn uniform(world: &World, level: usize, extent: f64, cuts_offset: u8) -> Option<Uniform> {
        let extent = float_rational(view_bucket(extent)?)?;
        let level = i64::try_from(level).ok()?;
        Carpet::uniform(world.n, &world.folded[1], &world.folded[2], level, &extent, i64::from(cuts_offset))
    }

    fn cuts(world: &World, level: usize) -> Option<u8> {
        Carpet::cuts(world.n, &world.folded[1], &world.folded[2], i64::try_from(level).ok()?)
    }
}

// ----- the plan -----

/// The fewest Newton steps the GPU's inverse of the chart's series needs for the folded offsets `mf` (the view's
/// samples, measured from `reference`): the first guess is good to the square of the view's size relative to its
/// distance from the corner, and each step squares that, so deep down views need none.
pub fn newton_steps(reference: &Reference, mf: &[V3]) -> usize {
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

/// What a frame draws of a motif (the stars unless said), from the drone camera's place: the chart's reference at the
/// folded anchor, scaled for the view; the walls' distances; the levels drawn per pixel, coarse to fine, each with its
/// level data; the color under them (the motif's base, or the color of a coarser level covering the view) and the
/// shader's count of cut-outs to start from (the motif's cuts()).
/// Over a planet ([`Plan::with_planet`]), the motif starts at its handoff level ([`planet::handoff_level`]: handoff of
/// the planet's finest texels a cell) and the planet is under it where no coarser level covers the view (on_planet);
/// cut-outs are counted from the handoff, so the motif starts afresh on the planet whatever its hidden coarser levels
/// did.
#[derive(Clone, Debug)]
pub struct Plan<M: Motif<World> = CubeStars> {
    pub n: i64,
    pub rho: f64,
    pub kappa: f64,
    pub fold: [[i64; 3]; 3],
    pub normal: V3,
    /// How far over the sphere the camera is.
    pub height: f64,
    /// The chart's references at the folded anchor and the domain's corner, scaled for the view.
    pub charts: WorldCharts,
    /// The Newton steps of the anchor's and the corner's inverses.
    pub newton: (usize, usize),
    /// The domain's walls' distances from the anchor ([`Reference::wall_distances`]).
    pub walls: V3,
    /// The view's extent from the anchor, in units.
    pub extent: f64,
    pub finest: i64,
    /// Levels from here up are drawn with the pixel's place in its cell in plain float32.
    pub fine_from: i64,
    /// The coarsest level the plan walks: the motif's first, or over a planet its handoff level.
    pub first: i64,
    /// The color under the levels drawn, sRGB.
    pub base: Color,
    /// The count of cut-outs above the levels drawn, mod 2 (the stars cut nothing: 0).
    pub base_cuts: i64,
    /// Whether the planet is under the levels drawn (none of its motif's levels covers the view); false without one.
    pub on_planet: bool,
    /// The levels drawn, coarse to fine.
    pub levels: Vec<usize>,
    pub data: Vec<M::Level>,
    pub corner_data: Vec<M::Level>,
}

/// Where the plans of either layout start over a planet and what they count from there (the add-on's Plan's): the
/// coarsest level walked (the motif's first, or the handoff level where that's finer), and the cut-outs above it not
/// counted, mod 2 (the motif's count to the level just above the handoff). Without a planet, the motif's first and
/// none. None where the add-on raises.
pub(crate) fn planet_start<W, M: Motif<W>>(
    world: &W,
    level_shift: i64,
    unit_angle: f64,
    planet: Option<&Handoff>,
) -> Option<(i64, u8)> {
    let first_level = M::first_level();
    let Some(planet) = planet else { return Some((first_level, 0)) };
    let first = first_level.max(planet::handoff_level(first_level, level_shift, unit_angle, planet)?);
    let offset = if first > first_level { M::cuts(world, usize::try_from(first - 1).ok()?)? % 2 } else { 0 };
    Some((first, offset))
}

impl Plan<CubeStars> {
    /// The stars' plan for a camera at map point `camera` (pixel_angle: radians a pixel spans; clip_end: how far the
    /// view reaches). None where the add-on raises: a view that is no number or is past a float's range, no finest
    /// level.
    pub fn new(world: &mut World, camera: V3, pixel_angle: f64, clip_end: f64) -> Option<Plan> {
        Self::with_motif(world, camera, pixel_angle, clip_end)
    }
}

impl<M: Motif<World>> Plan<M> {
    /// The plan of the motif M for a camera at map point `camera` (as [`Plan::new`]).
    pub fn with_motif(world: &mut World, camera: V3, pixel_angle: f64, clip_end: f64) -> Option<Plan<M>> {
        Self::with_planet(world, camera, pixel_angle, clip_end, None)
    }

    /// The plan of the motif M over a planet if there's one (the add-on's Plan with its planet and handoff), else as
    /// [`Plan::with_motif`].
    pub fn with_planet(world: &mut World, camera: V3, pixel_angle: f64, clip_end: f64, planet: Option<&Handoff>) -> Option<Plan<M>> {
        let normal = world.normal();
        let height = world_math::height(world, camera);
        let radius = if world.n < 1000 { ldexp(world.rho, world.n) } else { f64::INFINITY };
        // How far the view reaches over the sphere: to the horizon or the clip end
        let above = py_max(height, 0.0);
        let horizon = if radius.is_finite() { (above * (2.0 * radius + above)).sqrt() } else { f64::INFINITY };
        let reach = py_max(height, py_min(horizon, clip_end));
        // Sample the view around the point below the camera, out to its reach: offsets in units, and units per map unit
        let toward = world_math::down(world, camera);
        let below = [0, 1, 2].map(|i| camera[i] + height * toward[i]);
        let mut e1 = cross(normal, if normal[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] });
        let length = norm(e1);
        e1 = e1.map(|x| x / length);
        let e2 = cross(normal, e1);
        let radii: Vec<f64> = (0..20).map(|k| reach * ldexp(1.0, -2 * k)).filter(|r| *r > height * 1e-2).collect();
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
        let m: Vec<V3> = points.iter().map(|p| world_math::surface_offset(world, *p)).collect();
        let guess = py_max(1e-300, nan_max(m.iter().map(|v| norm(*v))));
        let found = world_math::inverse_from_guess(world, &m, guess, true, true)?;
        let jacobians = found.jacobians.as_ref()?;
        let sample_scale = found.charts.anchor.scale;
        // The view's extent from the anchor (corner points measured from the corner, so moved by the anchor's offset
        // from it), and the part near the corner from the corner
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
        // there (the chart's stretch: dD = J dm / scale, and dm = dmap / rho near the point). At the cube's corner itself
        // the chart's stretch is infinite (cells pinch to nothing): no sample there.
        let mut least: Option<f64> = None;
        for (point, jacobian) in points.iter().zip(jacobians) {
            let distance = norm([0, 1, 2].map(|i| point[i] - camera[i]));
            let stretch = norm(jacobian.map(|z| z.abs())) / (sample_scale * world.rho) / SQRT_2;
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
        // Levels with cells under FINE_CELLS times the finest's are drawn in plain float32 (paintFine() in the shader)
        let fine_from = finest - FINE_LEVELS;
        // Over a planet, from the handoff, the cut-outs above it not counted
        let (first, offset) = planet_start::<World, M>(world, LEVEL_SHIFT, UNIT_ANGLE, planet)?;
        // Coarse to fine: walk up from the finest until a level covers the view
        let (mut base, mut base_cuts, mut per_pixel, mut on_planet) = (M::base(), 0i64, Vec::new(), planet.is_some());
        let covers = dyadic(COARSE) * float_rational(extent)?;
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
        Some(Plan {
            n: world.n,
            rho: world.rho,
            kappa: world.kappa(),
            fold: world.g,
            normal,
            height,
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

/// The sphere buffer's rows by name, in the buffer's order (the add-on's SPHERE_ROWS, after its four matrices).
pub const SPHERE_ROWS: [&str; 26] = [
    "uCamera", "uNormal", "uWalls", "uCornerOffset", "uRefA0", "uRefA1", "uRefA2", "uRefA3", "uRefA4", "uRefC0", "uRefC1", "uRefC2", "uRefC3",
    "uRefC4", "uBase", "uFog", "uAir", "uUp", "uHaze", "uClearAir", "uSun", "uPixelSize", "uTiles", "uMotif", "uPlanet", "uPlanetGrid",
];

/// A chart reference's values for the shader, five rows of 4, and the Newton steps its inverse takes.
pub fn reference_rows(reference: &Reference, newton: usize) -> [[f64; 4]; 5] {
    let r = reference;
    [
        [r.z0.re, r.z0.im, r.big_z0.re, r.big_z0.im],
        [r.v0.re, r.v0.im, r.w0.re, r.w0.im],
        [r.n0[0], r.n0[1], r.n0[2], r.s0],
        [r.t, r.r, r.rho1, r.sigma],
        [r.scale, newton as f64, 0.0, 0.0],
    ]
}

/// The fold matrix as the shader's mat4 (GLSL keeps matrices by columns), as the add-on puts it in the buffer's
/// fourth matrix.
pub fn fold_matrix(fold: &[[i64; 3]; 3]) -> [f32; 16] {
    let mut out = [0.0f32; 16];
    out[15] = 1.0;
    for (r, row) in fold.iter().enumerate() {
        for (c, x) in row.iter().enumerate() {
            out[4 * c + r] = *x as f32;
        }
    }
    out
}

pub(crate) fn row32(row: [f64; 4]) -> [f32; 4] {
    row.map(|x| clamp32(x) as f32)
}

/// The inputs of a frame the plan doesn't have: the shader's rows after the matrices, as the add-on fills them.
#[derive(Clone, Debug)]
pub struct Frame {
    /// The camera, map coordinates.
    pub camera: V3,
    /// The pixel's size in the view's units, across and down.
    pub pixel_size: [f64; 2],
    /// The fog's rows: uFog, uAir, uUp, uHaze and uClearAir.
    pub fog: [[f64; 4]; 5],
    pub sun_direction: V3,
    /// The main pass's size and the tile pass's.
    pub tiles: [f64; 4],
    /// Whether the sphere's depth is behind everything (under 3D tiles).
    pub behind: bool,
}

/// The sphere buffer's rows for a frame, 26 of 4 in [`SPHERE_ROWS`]' order, as float32 (clamped to fit): the
/// planet's rows are as without a planet (a host drawing one puts [`crate::planet::planet_rows`] in their place).
pub fn sphere_rows<M: Motif<World>>(plan: &Plan<M>, frame: &Frame) -> Vec<[f32; 4]> {
    let c = |v: V3| [clamp32(v[0]), clamp32(v[1]), clamp32(v[2]), 0.0];
    let base = srgb_to_linear(plan.base);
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
/// MAX_LEVELS levels with zeros): first kappa, the reference's dz~ to the level's cells, from the anchor and from the
/// corner (signed: the cube's chart measures from the face's corner, against the axes), then the motif's. None for a
/// level whose kappa is past a float's range (the add-on raises).
pub fn level_buffer<M: Motif<World>>(plan: &Plan<M>) -> Option<Vec<[f32; 4]>> {
    let (anchor, corner) = (&plan.charts.anchor, &plan.charts.corner);
    let mut out = Vec::with_capacity(plan.levels.len() * LEVEL_ROWS);
    for (level, data) in plan.levels.iter().zip(&plan.data) {
        let kappa = |reference: &Reference| {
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
