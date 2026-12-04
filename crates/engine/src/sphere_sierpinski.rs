//! The sphere maps' Sierpinski motifs, filled color rather than lines on dark: what a host's shader is given of
//! them, level by level. The add-on's sphere_sierpinski.py without its GLSL, function for function.
//!
//! - The cube's binary carpet ([`Carpet`]): Pascal's triangle mod 2 from every face's corners. Measured from a
//!   face's edges toward its middle, a square is cut out at a level where both coordinates' binary digits there are
//!   1: each cell of a level has its quarter toward the face's middle cut out, outlined along its two inner sides.
//!   The face's middle is the first level's cut-out, and three faces' right-angled gaskets meet at each cube corner.
//! - The icosahedron's Sierpinski globe ([`Gasket`]): every triangle's middle quarter is cut out and outlined, at
//!   every level, so all 20 faces are nested Sierpinski gaskets, five of them meeting at each of the icosahedron's
//!   12 corners.
//!
//! A cut-out is colored by its level (its hue turns [`HUE_STEP`] a level), bright where its points have been cut
//! out an odd number of times and dim where even, so nested cut-outs alternate. Every cut-out holds the pattern
//! again, smaller, so a dive never ends in a flat patch.
//!
//! The levels are layered: each is drawn over the coarser ones, coming in as its cells grow on screen from
//! [`SHOW_FROM`] to [`SHOW_FULL`] pixels across. The outlines stay about a pixel wide at every level ([`OUTLINE`]
//! of a cell, held between [`OUTLINE_MIN`] and [`OUTLINE_MAX`] pixels), so a coarse level's don't swell into bands.
//!
//! Every edge is at 0, 1/2 or 1 of a level's cells, dyadic, so a shader places it exactly at any level from three
//! float32 words of the anchor's place in its cell ([`words`]), which is what a level's data is:
//!
//! - The carpet's cells are the lattice's, measured from the face's middle. The carpet is mirrored across the
//!   face's middle lines and the cube's edges, which are walls of the chart's domain, so a cell past one (only a
//!   pixel rounded across it gets there) is read mirrored, and the tests of the view fold it there too. A cut-out's
//!   count needs every coarser level: the shader counts as it walks the levels, from the count above the levels it
//!   draws ([`Carpet::cuts`]).
//! - The gasket's count is the orientation of the triangle that's cut out: each cut turns a point's triangle round,
//!   so a cut-out pointing as its face does was cut an even number of times. Each level needs only its own place.
//!
//! A map is its lattice's size and its folded anchor: N = 2^n units and the anchor's two coordinates in the chart's
//! domain, whole numbers of any size ([`crate::sphere_chart::fold_point`]'s (N, a, b) for the cube,
//! [`crate::sphere_chart::ico_fold_point`]'s (N - i - j, i, j) for the icosahedron). A level is a whole number from
//! the motif's first; the functions answer None for one below what they're made for (where the add-on's raise), and
//! for n < 0.

use crate::numbers::{float_rational, int_float, quotient};
use dashu::base::{Abs, Signed};
use dashu::integer::{IBig, UBig};
use dashu::rational::RBig;

/// The motifs' name among a sphere map's (its "motif" setting).
pub const MOTIF: &str = "sierpinski";

/// A level's shapes come in as its cells grow from SHOW_FROM to SHOW_FULL pixels across (the finest level drawn is
/// the first whose cells are SHOW_FROM pixels where the floor is finest).
pub const SHOW_FROM: f64 = 4.0;
pub const SHOW_FULL: f64 = 10.0;
/// An outline's half-width: this share of a cell (the carpet's cell side, the gasket's triangle side), held between
/// OUTLINE_MIN and OUTLINE_MAX pixels of footprint.
pub const OUTLINE: f64 = 0.025;
pub const OUTLINE_MIN: f64 = 0.4;
pub const OUTLINE_MAX: f64 = 1.0;
/// The cut-outs' colors: hue by level, from HUE0 at the first; dim ones DIM of the bright ones' value.
pub const HUE0: f64 = 0.58;
pub const HUE_STEP: f64 = 0.11;
pub const SATURATION: f64 = 0.72;
pub const DIM: f64 = 0.72;
/// The outlines' color, and the color of what's never cut out (sRGB, 0 to 255).
pub const INK: [f64; 3] = [14.0, 11.5, 33.2];
pub const UNCUT: [f64; 3] = [33.2, 25.5, 71.4];
/// The cells (from the anchor's) a level's data says are out of reach.
pub const OUT_OF_REACH: i64 = 1 << 20;
/// What [`reach`] says of a count that far: big for a float32, and of the count's sign.
pub const FAR_CELLS: f64 = 1.0e9;
/// A level's rows of 4 for the shader ([`Carpet::level_rows`], [`Gasket::level_rows`]).
pub const LEVEL_ROWS: usize = 6;

/// A color, sRGB 0 to 255 or linear 0 to 1 as said.
pub type Color = [f64; 3];

// ----- what the motifs share with the stars (the add-on's sphere.py) -----

/// A hue, saturation and value as sRGB, 0 to 255 (the hue's whole turns dropped). Plain arithmetic in the add-on's
/// order, so the same to the last bit.
pub fn hsv(h: f64, s: f64, v: f64) -> Color {
    // The hue's fraction, never negative: a hue just under a whole turn from below 0 rounds to 1, the next sextant
    let turn = h % 1.0;
    let h = if turn < 0.0 { turn + 1.0 } else { turn.abs() };
    if s == 0.0 {
        return [v * 255.0; 3];
    }
    let sextant = (h * 6.0) as i64;
    let f = h * 6.0 - sextant as f64;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    let (r, g, b) = match sextant.rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [r * 255.0, g * 255.0, b * 255.0]
}

/// An sRGB color, 0 to 255, as linear floats: a view's output is color managed, so it takes linear colors.
pub fn srgb_to_linear(rgb: Color) -> Color {
    rgb.map(|c| {
        let c = c / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    })
}

/// A fraction as the nearest float (ties to even), whatever its parts' sizes.
fn fraction_float(value: &RBig) -> f64 {
    quotient(value.numerator(), &IBig::from(value.denominator().clone()))
}

/// An exact value as three float32s whose sum is it to about 2^-72 of 1: each the nearest to what the ones before
/// leave (rounded to a float first, as the add-on's, so the same words to the last bit). A value past float32's
/// range has no words: the first is infinite and the others 0.
pub fn words(value: &RBig) -> [f32; 3] {
    let mut out = [0.0f32; 3];
    let mut rest = value.clone();
    for word in &mut out {
        *word = fraction_float(&rest) as f32;
        match float_rational(f64::from(*word)) {
            Some(exact) => rest -= exact,
            None => break,
        }
    }
    out
}

// ----- the two motifs' -----

/// A count of cells for the shader, or a big number of the same sign when it's out of reach (the sign compared, not
/// copied: a count past 2^1024, a level's cells from a dive that deep, has no float).
pub fn reach(cells: &IBig) -> f64 {
    if cells.clone().abs() < IBig::from(OUT_OF_REACH) {
        int_float(cells)
    } else if cells.is_positive() {
        FAR_CELLS
    } else {
        -FAR_CELLS
    }
}

/// A cut-out's color (sRGB 0 to 255) at a pattern's level index (the carpet's level - 1, the gasket's level),
/// bright if its points were cut out an odd number of times.
pub fn hole_srgb(index: i64, odd: bool) -> Color {
    hsv(HUE0 + HUE_STEP * index as f64, SATURATION, if odd { 1.0 } else { DIM })
}

/// [`hole_srgb`]'s bright and dim colors, linear, for the shader.
pub fn hole_colors(index: i64) -> (Color, Color) {
    (srgb_to_linear(hole_srgb(index, true)), srgb_to_linear(hole_srgb(index, false)))
}

/// Both motifs' shader constants (the add-on's shader defines of the same names, in capitals).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Defines {
    pub show_from: f64,
    pub show_full: f64,
    pub outline: f64,
    /// [`OUTLINE`] in the gasket's skew coordinates, of which a triangle's height is 1.
    pub outline_skew: f64,
    pub outline_min: f64,
    pub outline_max: f64,
    /// [`INK`], linear.
    pub ink: Color,
}

pub fn defines() -> Defines {
    Defines {
        show_from: SHOW_FROM,
        show_full: SHOW_FULL,
        outline: OUTLINE,
        outline_skew: OUTLINE * 2.0 / 3.0f64.sqrt(),
        outline_min: OUTLINE_MIN,
        outline_max: OUTLINE_MAX,
        ink: srgb_to_linear(INK),
    }
}

/// What a level is over a view, when it's one thing all over it ([`Carpet::uniform`], [`Gasket::uniform`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Uniform {
    /// An edge or an outline may pass through the view: the level is drawn pixel by pixel.
    Mixed,
    /// No cut-out of the level reaches the view: nothing of it to draw.
    Uncut,
    /// One cut-out of the level covers the view: its color (sRGB 0 to 255), the color under the finer levels.
    Color(Color),
}

/// 2^exponent, exactly.
fn power_of_two(exponent: i64) -> RBig {
    let power = UBig::ONE << exponent.unsigned_abs() as usize;
    if exponent >= 0 {
        RBig::from(power)
    } else {
        RBig::from_parts(IBig::ONE, power)
    }
}

/// A coordinate's cell at a level and its place in it, 0 <= place < 1 (cells of `cell` units from 0).
fn cell_place(coordinate: &IBig, cell: &RBig) -> (IBig, RBig) {
    let q = RBig::from(coordinate.clone()) / cell;
    let k = q.floor();
    let place = q - RBig::from(k.clone());
    (k, place)
}

fn half() -> RBig {
    RBig::from_parts(IBig::ONE, UBig::from(2u8))
}

fn eighth() -> RBig {
    RBig::from_parts(IBig::ONE, UBig::from(8u8))
}

// ----- the cube's binary carpet -----

/// Where a view is along one axis of the carpet at a level ([`carpet_zone`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    /// In the cut-outs' half of a cell: [0, 1/2] from the cell's side toward the face's middle.
    Cut,
    /// In the other half.
    Far,
}

/// Where a view is along one axis of the carpet at a level: `c` the folded anchor's coordinate (units from the
/// face's middle), `extent` the view's reach either side of it (units), `cell` the level's cells (units), `side`
/// the cube's edge (N units from the middle) and `margin` how far (in cells) the level's edges must stay for no
/// pixel to cover them. Cut if the view stays in the cut-outs' half of a cell, Far if in the other half, else None
/// (as for cells of no size). The view is folded across the face's middle line (0) and the cube's edge first, where
/// the carpet is mirrored.
pub fn carpet_zone(c: &IBig, extent: &RBig, cell: &RBig, side: &IBig, margin: &RBig) -> Option<Zone> {
    if cell.is_zero() {
        return None;
    }
    let (c, side) = (RBig::from(c.clone()), RBig::from(side.clone()));
    let (mut lo, mut hi) = (&c - extent, &c + extent);
    if lo < RBig::ZERO {
        hi = hi.max(-lo);
        lo = RBig::ZERO;
    }
    if hi > side {
        lo = lo.min(&side + &side - &hi);
        hi = side.clone();
    }
    let across = (&side / cell).trunc();
    let (x_lo, x_hi) = (lo / cell, hi / cell);
    let last = across - IBig::ONE;
    let k = x_lo.floor().min(last.clone());
    let at = RBig::from(k.clone());
    if x_hi > &at + RBig::ONE {
        return None;
    }
    // Across the middle line the cut-out carries on mirrored, and past the cube's edge the cell is this one mirrored
    let near = if k.is_zero() { RBig::ZERO } else { margin.clone() };
    let far = if k == last { RBig::ZERO } else { margin.clone() };
    let middle = &at + half();
    if x_lo >= &at + near && x_hi <= &middle - margin {
        return Some(Zone::Cut);
    }
    if x_lo >= &middle + margin && x_hi <= at + RBig::ONE - far {
        return Some(Zone::Far);
    }
    None
}

/// A level of the carpet at an anchor, for the shader ([`Carpet::level_data`]).
#[derive(Clone, Debug, PartialEq)]
pub struct CarpetLevel {
    /// The folded anchor's place in its cell along a, then b: three float32 words each.
    pub words: [f32; 6],
    /// Along a and b: the cells from the anchor's own below which the carpet is mirrored (the face's middle line).
    pub low: [f64; 2],
    /// And from which on (the cube's edge).
    pub high: [f64; 2],
    /// `low` measured from the cube's corner, the same along both.
    pub corner_low: f64,
    /// The level's cut-outs' colors, bright and dim, linear.
    pub colors: (Color, Color),
    /// The level's cells, in units (None for the corner's data, which isn't asked it).
    pub cell: Option<RBig>,
}

/// The cube's binary carpet (see the module's words), for a sphere map's plan and its shader: level ell's cells are
/// 2N / 2^ell units, and its pattern's index (its color's) is ell - 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Carpet;

impl Carpet {
    pub const NAME: &'static str = MOTIF;
    pub const LAYOUT: &'static str = "cube";
    /// Level 1's cells are a face's quarters, which meet at its middle.
    pub const FIRST_LEVEL: i64 = 1;
    /// The color under every level (sRGB 0 to 255).
    pub const BASE: Color = UNCUT;
    /// A pixel's footprint in the finest level drawn, in its cells, at most: finer levels don't show yet.
    pub const FINEST_FOOTPRINT: f64 = 1.0 / SHOW_FROM;

    /// A level's cells in units: 2N / 2^level. None for a level below 0.
    pub fn cell(n: i64, level: i64) -> Option<RBig> {
        (n >= 0 && level >= 0).then(|| power_of_two(n + 1 - level))
    }

    /// The folded anchor's place in its cell of a level along a and b (three float32 words each), the cells from
    /// its own below which the carpet is mirrored (the face's middle line) and from which on (the cube's edge),
    /// along each, and the level's colors. None for a level below the first.
    pub fn level_data(n: i64, a: &IBig, b: &IBig, level: i64) -> Option<CarpetLevel> {
        if level < Self::FIRST_LEVEL {
            return None;
        }
        let cell = Self::cell(n, level)?;
        let across = IBig::ONE << (level - 1) as usize;
        let (ka, ra) = cell_place(a, &cell);
        let (kb, rb) = cell_place(b, &cell);
        let (wa, wb) = (words(&ra), words(&rb));
        Some(CarpetLevel {
            words: [wa[0], wa[1], wa[2], wb[0], wb[1], wb[2]],
            low: [reach(&-ka.clone()), reach(&-kb.clone())],
            high: [reach(&(&across - ka)), reach(&(&across - kb))],
            corner_low: reach(&-across),
            colors: hole_colors(level - 1),
            cell: Some(cell),
        })
    }

    /// [`Carpet::level_data`] measured from the cube's corner, (N, N), the start of the cells past the cube's edge.
    /// None for a level below the first.
    pub fn corner_level_data(level: i64) -> Option<CarpetLevel> {
        if level < Self::FIRST_LEVEL {
            return None;
        }
        let corner_low = reach(&-(IBig::ONE << (level - 1) as usize));
        Some(CarpetLevel { words: [0.0; 6], low: [corner_low; 2], high: [0.0; 2], corner_low, colors: hole_colors(level - 1), cell: None })
    }

    /// A level's rows of 4 for the shader's levelAt(): first the chart's steps to the level's cells from the anchor
    /// and from the corner (the plan's, signed), then the level's data. A host clamps them to float32's range.
    pub fn level_rows(data: &CarpetLevel, kappa_anchor: f64, kappa_corner: f64) -> [[f64; 4]; LEVEL_ROWS] {
        let w = data.words.map(f64::from);
        let (bright, dim) = data.colors;
        [
            [kappa_anchor, kappa_corner, data.corner_low, 0.0],
            [w[0], w[1], w[2], w[3]],
            [w[4], w[5], data.low[0], data.high[0]],
            [data.low[1], data.high[1], 0.0, 0.0],
            [bright[0], bright[1], bright[2], 0.0],
            [dim[0], dim[1], dim[2], 0.0],
        ]
    }

    /// Whether a level is one color over the view (offsets up to `extent` units along a and b from the folded
    /// anchor): Mixed if an edge or outline may pass through it, else the color of its cut-out covering the view,
    /// or Uncut if none. Exact; the edges kept 2 views' reach away, past a pixel's outline and its own footprint.
    /// `cuts_offset`: cut-outs above a planet's handoff, not counted. None for a level below 0.
    pub fn uniform(n: i64, a: &IBig, b: &IBig, level: i64, extent: &RBig, cuts_offset: i64) -> Option<Uniform> {
        let cell = Self::cell(n, level)?;
        let e = extent / &cell;
        if e >= eighth() {
            return Some(Uniform::Mixed);
        }
        let side = IBig::ONE << n as usize;
        let margin = &e + &e;
        let zones = [a, b].map(|c| carpet_zone(c, extent, &cell, &side, &margin));
        if zones.contains(&Some(Zone::Far)) {
            return Some(Uniform::Uncut);
        }
        if zones == [Some(Zone::Cut); 2] {
            let cuts = i64::from(Self::cuts(n, a, b, level)?);
            // (a count far past any there is doesn't panic: its parity is all that's read)
            return Some(Uniform::Color(hole_srgb(level - 1, cuts.wrapping_sub(cuts_offset).rem_euclid(2) == 1)));
        }
        Some(Uniform::Mixed)
    }

    /// How many times (mod 2) the folded anchor is cut out at the levels from the first to `level`: at a level ell
    /// <= n, a coordinate is in a cell's cut-out half where its bit n - ell is 0 (the cells are 2^(n + 1 - ell)
    /// units), and below the unit lattice always (it's on the cells' sides toward the middle). On the cube's edge,
    /// never. Only asked of a level whose cut-out covers the view, so the anchor is on no coarser level's edge (but
    /// the middle line's, where the carpet is mirrored). None for a level below 0 (off the cube's edge) or a
    /// coordinate below 0, which a folded anchor's never is.
    pub fn cuts(n: i64, a: &IBig, b: &IBig, level: i64) -> Option<u8> {
        if n < 0 {
            return None;
        }
        let side = IBig::ONE << n as usize;
        if *a == side || *b == side {
            return Some(0);
        }
        if level < 0 {
            return None;
        }
        let (a, b) = (UBig::try_from(a.clone()).ok()?, UBig::try_from(b.clone()).ok()?);
        let above = level.min(n);
        let bits = ((a | b) >> (n - above) as usize) & ((UBig::ONE << above as usize) - UBig::ONE);
        let count = above as u64 - bits.count_ones() as u64 + (level - n).max(0) as u64;
        Some((count % 2) as u8)
    }
}

// ----- the icosahedron's Sierpinski globe -----

/// A level of the gasket at an anchor, for the shader ([`Gasket::level_data`]).
#[derive(Clone, Debug, PartialEq)]
pub struct GasketLevel {
    /// The folded anchor's place in its triangle, I, J and I + J: three float32 words each.
    pub words: [f32; 9],
    /// How many cells the anchor is from V, the domain's corner (for the shader's error bounds).
    pub to_corner: f64,
    /// The level's cut-outs' colors, bright and dim, linear.
    pub colors: (Color, Color),
    /// The level's triangles' side, in units (None for the corner's data, which isn't asked it).
    pub cell: Option<RBig>,
}

/// The icosahedron's Sierpinski globe (see the module's words), for a sphere map's plan and its shader: level ell's
/// triangles are N / 2^ell units on a side, and its pattern's index is ell. Places are in skew coordinates (I, J,
/// and I + J, of which a triangle's height is 1): the middle lines of a level's triangles are where any of them is
/// k + 1/2, and a triangle points as its face does where I + J's cell is I's plus J's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gasket;

impl Gasket {
    pub const NAME: &'static str = MOTIF;
    pub const LAYOUT: &'static str = "ico";
    /// Level 0's triangle is the face.
    pub const FIRST_LEVEL: i64 = 0;
    pub const BASE: Color = UNCUT;
    pub const FINEST_FOOTPRINT: f64 = 1.0 / SHOW_FROM;

    /// A level's triangles' side in units: N / 2^level. None for a level below 0.
    pub fn cell(n: i64, level: i64) -> Option<RBig> {
        (n >= 0 && level >= 0).then(|| power_of_two(n - level))
    }

    /// The folded anchor's place at a level, in its triangles along the skew axes: the triangles' side, and each
    /// axis's cell and place in it, 0 <= place < 1. None for a level below 0.
    pub fn level_cell(n: i64, i: &IBig, j: &IBig, level: i64) -> Option<(RBig, [(IBig, RBig); 2])> {
        let cell = Self::cell(n, level)?;
        let places = [cell_place(i, &cell), cell_place(j, &cell)];
        Some((cell, places))
    }

    /// The folded anchor's place in its triangle of a level, I, J and I + J (three float32 words each), how many
    /// cells it is from V and the level's colors. None for a level below 0.
    pub fn level_data(n: i64, i: &IBig, j: &IBig, level: i64) -> Option<GasketLevel> {
        let (cell, [(ki, ri), (kj, rj)]) = Self::level_cell(n, i, j, level)?;
        let (wi, wj, ws) = (words(&ri), words(&rj), words(&(&ri + &rj)));
        Some(GasketLevel {
            words: [wi[0], wi[1], wi[2], wj[0], wj[1], wj[2], ws[0], ws[1], ws[2]],
            to_corner: reach(&(ki + kj + IBig::from(2))),
            colors: hole_colors(level),
            cell: Some(cell),
        })
    }

    /// [`Gasket::level_data`] measured from V, a corner of every level.
    pub fn corner_level_data(level: i64) -> GasketLevel {
        GasketLevel { words: [0.0; 9], to_corner: 0.0, colors: hole_colors(level), cell: None }
    }

    /// A level's rows of 4 for the shader's levelAt() (as [`Carpet::level_rows`]).
    pub fn level_rows(data: &GasketLevel, kappa_anchor: f64, kappa_corner: f64) -> [[f64; 4]; LEVEL_ROWS] {
        let w = data.words.map(f64::from);
        let (bright, dim) = data.colors;
        [
            [kappa_anchor, kappa_corner, data.to_corner, 0.0],
            [w[0], w[1], w[2], w[3]],
            [w[4], w[5], w[6], w[7]],
            [w[8], 0.0, 0.0, 0.0],
            [bright[0], bright[1], bright[2], 0.0],
            [dim[0], dim[1], dim[2], 0.0],
        ]
    }

    /// [`Carpet::uniform`] for the gasket: the view reaches 2 e in skew units (e its extent in triangle sides), and
    /// its middle lines are kept as far again away. Past the domain's walls the lattice carries on mirrored, and so
    /// do the middle lines and cut-outs (only their brightness would turn, across a face's edge, which no cut-out
    /// crosses). None for a level below 0.
    pub fn uniform(n: i64, i: &IBig, j: &IBig, level: i64, extent: &RBig) -> Option<Uniform> {
        let (cell, [(_, ri), (_, rj)]) = Self::level_cell(n, i, j, level)?;
        let e = extent / &cell;
        if e >= eighth() {
            return Some(Uniform::Mixed);
        }
        let half = half();
        let sum = &ri + &rj;
        let fs = &sum - RBig::from(sum.floor());
        let nearest = (&ri - &half).abs().min((&rj - &half).abs()).min((&fs - &half).abs());
        if nearest <= RBig::from(4u8) * e {
            return Some(Uniform::Mixed);
        }
        let up = sum < RBig::ONE;
        let cut = if up { ri < half && rj < half && fs > half } else { ri > half && rj > half && fs < half };
        Some(if cut { Uniform::Color(hole_srgb(level, up)) } else { Uniform::Uncut })
    }

    /// The gasket counts no cut-outs: a cut-out's brightness is its triangle's orientation.
    pub fn cuts(_n: i64, _i: &IBig, _j: &IBig, _level: i64) -> u8 {
        0
    }
}
