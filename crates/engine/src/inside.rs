//! Which of a level's bars a point is in, and how far it is from their edges (the add-on's
//! surface_substitution.bar_at(): the giant levels' tint, the color of the bar the drone is in, kept for as long as
//! the sight round it stays clear of every bar's edge). Over plain data: the level's tiles (face, place in level units
//! from their face's root, turn, mirror, kind), the point on one face, the rule's turns, the prototiles' middles and
//! reaches, and the motif's bars per kind (polygons in tile units, convex, counterclockwise; listed the other way
//! round for mirrored tiles) and which of them are outline strips.
//!
//! Its arithmetic is numpy's, term for term: a turn of a point summed left to right, a norm of two the plain sum of
//! squares, hypot the platform's, and min keeping a NaN as numpy's does.

use crate::numbers::{float_rational, quotient};
use crate::settle::py_max;
use crate::tick::Shrink;
use dashu::integer::IBig;
use dashu::rational::RBig;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// A level's tiles: each one's face, place (two numbers: level units from its face's root), turn, mirror (0 or 1) and
/// kind
pub struct Tiles<'a> {
    pub face: &'a [i64],
    pub rel: &'a [f64],
    pub rot: &'a [i64],
    pub mirror: &'a [i64],
    pub kind: &'a [i64],
}

/// The rule: its turns (rot, then mirror, then a 2 x 2 matrix's rows), each kind's prototile middle (two numbers) and
/// reach, its kinds in order, and how far round the point tiles are looked at (level units)
pub struct Rule<'a> {
    pub orient: &'a [f64],
    pub middles: &'a [f64],
    pub radii: &'a [f64],
    pub kinds: &'a [i64],
    pub reach: f64,
}

/// A kind's bars: its polygons (corners of two numbers, width a polygon, the first counts[i] its own), the same with
/// each one's corners the other way round, and whether each is an outline strip
pub struct Bars {
    pub polygons: Vec<f64>,
    pub reversed: Vec<f64>,
    pub width: usize,
    pub counts: Vec<i64>,
    pub edges: Vec<bool>,
}

/// numpy's min: NaN if any is
fn np_min(values: impl Iterator<Item = f64>) -> f64 {
    let mut least = f64::INFINITY;
    for x in values {
        if x.is_nan() {
            return f64::NAN;
        }
        if x < least {
            least = x;
        }
    }
    least
}

/// Python's min of two: the first unless the second is less
fn py_min(a: f64, b: f64) -> f64 {
    if b < a { b } else { a }
}

/// The least signed distance inside a convex counterclockwise polygon's sides of the point its corners are given
/// from (size corners, corner(k)): inside, the distance to its edge; outside, negative, the most a side is passed by
/// (which bounds the distance to it from below). numpy's: hypot the platform's, at least 1e-300 (NaN kept), the
/// least NaN if any is.
fn least_inside(size: usize, corner: impl Fn(usize) -> [f64; 2]) -> f64 {
    np_min((0..size).map(|k| {
        let c = corner(k);
        let n = corner((k + 1) % size);
        let (ex, ey) = (n[0] - c[0], n[1] - c[1]);
        let length = ex.hypot(ey);
        (ex * -c[1] - ey * -c[0]) / if length.is_nan() { f64::NAN } else { length.max(1e-300) }
    }))
}

/// A tile's turn (rot, mirror), the rule's 2 x 2 matrix as its rows
fn turn(rule: &Rule, rot: i64, mirror: i64) -> [f64; 4] {
    let at = ((rot as usize) * 2 + mirror as usize) * 4;
    [rule.orient[at], rule.orient[at + 1], rule.orient[at + 2], rule.orient[at + 3]]
}

/// A tile's prototile middle, placed (level units from its face's root)
fn middle(tiles: &Tiles, rule: &Rule, t: usize) -> [f64; 2] {
    let m = turn(rule, tiles.rot[t], tiles.mirror[t]);
    let k = tiles.kind[t] as usize;
    let (mx, my) = (rule.middles[2 * k], rule.middles[2 * k + 1]);
    [tiles.rel[2 * t] + (m[0] * mx + m[1] * my), tiles.rel[2 * t + 1] + (m[2] * mx + m[3] * my)]
}

/// Whether tile t (its middle placed) is near enough the point here for its bars to matter
fn near(tiles: &Tiles, rule: &Rule, t: usize, placed: [f64; 2], here: [f64; 2]) -> bool {
    let (cx, cy) = (placed[0] - here[0], placed[1] - here[1]);
    (cx * cx + cy * cy).sqrt() <= rule.reach + rule.radii[tiles.kind[t] as usize]
}

/// The tiles on face f round the point here (level units), in their order: further ones' bars are at least the
/// reach away, which caps the clearance
fn near_rows(tiles: &Tiles, f: i64, here: [f64; 2], rule: &Rule) -> Vec<usize> {
    (0..tiles.face.len()).filter(|&t| tiles.face[t] == f && near(tiles, rule, t, middle(tiles, rule, t), here)).collect()
}

/// The bar of the tiles on face f that the point here is in: (whether it's an outline strip, or None if it's in none;
/// the least of clearance and how far the point is from any of their bars' edges, times per)
pub fn bar(tiles: &Tiles, f: i64, here: [f64; 2], per: f64, clearance: f64, rule: &Rule, bars: &BTreeMap<i64, Bars>) -> (Option<bool>, f64) {
    if !tiles.face.contains(&f) {
        return (None, clearance);
    }
    bar_of_rows(tiles, &near_rows(tiles, f, here, rule), here, per, clearance, rule, bars)
}

/// A level's tiles' middles placed (as [`bar`] places them) in a grid of squares a face at a time, each face's the
/// first time it's asked about: an ask looks at the tiles in the nine squares round the point only, not every tile on
/// its face (a giant level's tens of thousands, a third of a millisecond an ask, and a walk down the giant levels after
/// a loop asks some twenty: the add-on's giant_tint()). A walk asks about the face under the drone only, so the rest
/// are never put in a grid. Its rule's middles turned every way are worked out once (turned).
pub struct Index {
    size: f64,
    turned: Vec<[f64; 2]>,
    kinds: usize,
    faces: Mutex<BTreeMap<i64, Arc<FaceGrid>>>,
}

/// One face's tiles counted into a grid of squares at least as wide as the index's size (wider where they're spread
/// thin; per_cell: one over its width), from origin: square (i, j)'s tiles are cells[starts[c]..starts[c + 1]],
/// c = i * nj + j. Those whose middles aren't numbers are looked at every time (always). Only the grid is kept, a
/// tile's middle worked out again when it's looked at: a giant level's face put in a grid with its tiles' places and
/// middles took some 2 MB of fresh memory, most of the time it took.
struct FaceGrid {
    count: usize,
    origin: [f64; 2],
    per_cell: f64,
    ni: usize,
    nj: usize,
    starts: Vec<u32>,
    cells: Vec<u32>,
    always: Vec<u32>,
}

impl FaceGrid {
    fn new(index: &Index, tiles: &Tiles, f: i64) -> FaceGrid {
        let on = |t: &usize| tiles.face[*t] == f;
        let finite = |m: &[f64; 2]| m[0].is_finite() && m[1].is_finite();
        // The box round the face's tiles' middles that are numbers
        let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        let mut count = 0;
        for t in (0..tiles.face.len()).filter(on) {
            count += 1;
            let m = index.middle(tiles, t);
            if finite(&m) {
                for k in 0..2 {
                    if m[k] < low[k] {
                        low[k] = m[k];
                    }
                    if m[k] > high[k] {
                        high[k] = m[k];
                    }
                }
            }
        }
        // Squares as wide as the size, or twice, four times... as wide, till there are no more than some four a tile:
        // an ask looks at three squares either way however wide they are
        let most = 4.0 * count as f64 + 4096.0;
        let mut cell = index.size;
        let across = |cell: f64, k: usize| ((high[k] - low[k]) / cell).floor() + 1.0;
        while cell.is_finite() && low[0] <= high[0] && across(cell, 0) * across(cell, 1) > most {
            cell *= 2.0;
        }
        let (ni, nj) = if low[0] <= high[0] && cell.is_finite() && cell > 0.0 {
            (across(cell, 0) as usize, across(cell, 1) as usize)
        } else {
            (0, 0)
        };
        let per_cell = 1.0 / cell;
        let square = |t: usize| -> Option<usize> {
            let m = index.middle(tiles, t);
            (finite(&m) && ni > 0).then(|| {
                let i = (((m[0] - low[0]) * per_cell).floor() as usize).min(ni - 1);
                let j = (((m[1] - low[1]) * per_cell).floor() as usize).min(nj - 1);
                i * nj + j
            })
        };
        // Each square's tiles counted, then put in its run
        let mut starts = vec![0u32; ni * nj + 1];
        let mut always = Vec::new();
        for t in (0..tiles.face.len()).filter(on) {
            match square(t) {
                Some(c) => starts[c + 1] += 1,
                None => always.push(t as u32),
            }
        }
        for c in 0..ni * nj {
            starts[c + 1] += starts[c];
        }
        let mut filled = starts.clone();
        let mut cells = vec![0u32; starts[ni * nj] as usize];
        for t in (0..tiles.face.len()).filter(on) {
            if let Some(c) = square(t) {
                cells[filled[c] as usize] = t as u32;
                filled[c] += 1;
            }
        }
        FaceGrid { count, origin: low, per_cell, ni, nj, starts, cells, always }
    }

    /// [`near_rows`] from the grid: the same tiles in the same order
    fn near_rows(&self, index: &Index, tiles: &Tiles, f: i64, here: [f64; 2], rule: &Rule) -> Vec<usize> {
        let (x, y) = ((here[0] - self.origin[0]) * self.per_cell, (here[1] - self.origin[1]) * self.per_cell);
        if !(x.is_finite() && y.is_finite()) {
            // (A point that isn't a number, or past the squares' reach: every tile on the face looked at)
            return near_rows(tiles, f, here, rule);
        }
        let mut found: Vec<u32> = self.always.clone();
        if x > -2.0 && y > -2.0 && x < self.ni as f64 + 1.0 && y < self.nj as f64 + 1.0 {
            let (i, j) = (x.floor() as i64, y.floor() as i64);
            for si in (i - 1).max(0)..=(i + 1).min(self.ni as i64 - 1) {
                for sj in (j - 1).max(0)..=(j + 1).min(self.nj as i64 - 1) {
                    let c = si as usize * self.nj + sj as usize;
                    found.extend_from_slice(&self.cells[self.starts[c] as usize..self.starts[c + 1] as usize]);
                }
            }
        }
        let mut near_ones: Vec<usize> =
            found.into_iter().map(|t| t as usize).filter(|&t| near(tiles, rule, t, index.middle(tiles, t), here)).collect();
        near_ones.sort_unstable();
        near_ones
    }
}

impl Index {
    pub fn new(rule: &Rule) -> Index {
        let biggest = rule.radii.iter().fold(0.0f64, |a, &b| if b > a { b } else { a });
        // Each turn, mirror and kind's middle turned, with middle()'s terms (the same numbers)
        let kinds = rule.middles.len() / 2;
        let mut turned = Vec::with_capacity(rule.orient.len() / 8 * 2 * kinds);
        for rot in 0..(rule.orient.len() / 8) as i64 {
            for mirror in 0..2 {
                let m = turn(rule, rot, mirror);
                for k in 0..kinds {
                    let (mx, my) = (rule.middles[2 * k], rule.middles[2 * k + 1]);
                    turned.push([m[0] * mx + m[1] * my, m[2] * mx + m[3] * my]);
                }
            }
        }
        // (A hair wider than the farthest a tile looked at can be, so the squares' own rounding never puts one two
        // squares from the point)
        Index { size: (rule.reach + biggest) * (1.0 + 1e-9), turned, kinds, faces: Mutex::new(BTreeMap::new()) }
    }

    /// Tile t's middle placed: [`middle`]'s numbers, from turned
    fn middle(&self, tiles: &Tiles, t: usize) -> [f64; 2] {
        let at = (tiles.rot[t] as usize * 2 + tiles.mirror[t] as usize) * self.kinds + tiles.kind[t] as usize;
        [tiles.rel[2 * t] + self.turned[at][0], tiles.rel[2 * t + 1] + self.turned[at][1]]
    }

    /// Face f's grid, put together the first time it's asked for
    fn face(&self, tiles: &Tiles, f: i64) -> Arc<FaceGrid> {
        let mut faces = self.faces.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        faces.entry(f).or_insert_with(|| Arc::new(FaceGrid::new(self, tiles, f))).clone()
    }
}

/// [`bar`] with the tiles' middles put in an [`Index`] made for these tiles and this rule
#[allow(clippy::too_many_arguments)]
pub fn bar_indexed(index: &Index, tiles: &Tiles, f: i64, here: [f64; 2], per: f64, clearance: f64, rule: &Rule, bars: &BTreeMap<i64, Bars>) -> (Option<bool>, f64) {
    let grid = index.face(tiles, f);
    if grid.count == 0 {
        return (None, clearance);
    }
    bar_of_rows(tiles, &grid.near_rows(index, tiles, f, here, rule), here, per, clearance, rule, bars)
}

/// The rest of [`bar`]: the bars of the tiles round the point (rows), the point in or out of each
#[allow(clippy::too_many_arguments)]
fn bar_of_rows(tiles: &Tiles, rows: &[usize], here: [f64; 2], per: f64, clearance: f64, rule: &Rule, bars: &BTreeMap<i64, Bars>) -> (Option<bool>, f64) {
    let biggest = rule.radii.iter().fold(f64::NEG_INFINITY, |a, &b| if b > a { b } else { a });
    let mut clearance = py_min(clearance, (rule.reach - biggest) * per);
    let mut found = None;
    for &kind in rule.kinds {
        let Some(kind_bars) = bars.get(&kind) else { continue };
        for mirror in [false, true] {
            let sel: Vec<usize> = rows.iter().copied().filter(|&t| tiles.kind[t] == kind && (tiles.mirror[t] != 0) == mirror).collect();
            if sel.is_empty() || kind_bars.counts.is_empty() {
                continue;
            }
            let polygons = if mirror { &kind_bars.reversed } else { &kind_bars.polygons };
            let mut sizes: Vec<i64> = kind_bars.counts.clone();
            sizes.sort();
            sizes.dedup();
            for size in sizes {
                let which: Vec<usize> = (0..kind_bars.counts.len()).filter(|&p| kind_bars.counts[p] == size).collect();
                let size = size as usize;
                let mut leasts = Vec::with_capacity(sel.len() * which.len());
                for &t in &sel {
                    let m = turn(rule, tiles.rot[t], mirror as i64);
                    let corner = |p: usize, k: usize| -> [f64; 2] {
                        let at = (p * kind_bars.width + k) * 2;
                        let (x, y) = (polygons[at], polygons[at + 1]);
                        [(m[0] * x + m[1] * y) + tiles.rel[2 * t] - here[0], (m[2] * x + m[3] * y) + tiles.rel[2 * t + 1] - here[1]]
                    };
                    for &p in &which {
                        // (Counterclockwise polygons; mirrored ones are listed reversed)
                        leasts.push((least_inside(size, |k| corner(p, k)), p));
                    }
                }
                // Inside, the least is the distance to its edge; outside, the most a side is passed by bounds the
                // distance to it from below (it's convex)
                clearance = py_min(clearance, np_min(leasts.iter().map(|&(least, _)| least.abs())) * per);
                if found.is_none() {
                    if let Some(&(_, p)) = leasts.iter().find(|&&(least, _)| least >= 0.0) {
                        found = Some(kind_bars.edges[p]);
                    }
                }
            }
        }
    }
    (found, clearance)
}

/// A cells map's motif: each kind's pieces (0 a square cell's, 1 and 2 a triangle face's cells pointing up and
/// down: Bars, their reversed lists unused) and each piece's paint
#[derive(Default)]
pub struct CellMotif {
    pub bars: BTreeMap<i64, Bars>,
    pub paints: BTreeMap<i64, Vec<i64>>,
}

/// Whether the point below is in one of a cells map's level's pieces (a giant level's answer: the add-on's
/// surface_cells.inside()): (None, or (whether it's an outline strip, its paint), how far it is from any piece's edge in
/// its cell or from its face's sides, map units at least). The point is the world's base (I, J) on a face of so many
/// sides plus d level steps, in a world of n cells across a face (levels of them, k x k a level; its map's rho, the
/// face's sigma); its place in the level's cells exact however deep (the add-on's Below.cell_place()), and since every
/// piece is cut to its cell, the cell it's in holds all that can hold it. NaN for a d that isn't finite.
#[allow(clippy::too_many_arguments)]
pub fn cell(n: &IBig, levels: i64, k: i64, rho: f64, level: i64, sides: usize, base: (&IBig, &IBig), d: [f64; 2], sigma: f64, motif: &CellMotif) -> (Option<(bool, i64)>, f64) {
    let (Some(d0), Some(d1)) = (float_rational(d[0]), float_rational(d[1])) else { return (None, f64::NAN) };
    let shift = levels - level;
    let k_big = IBig::from(k);
    let place = |b: &IBig, d: RBig| -> RBig {
        let u = RBig::from(b.clone()) + d;
        if shift >= 0 { u / RBig::from(k_big.pow(shift as usize)) } else { u * RBig::from(k_big.pow(shift.unsigned_abs() as usize)) }
    };
    let (u, v) = (place(base.0, d0), place(base.1, d1));
    let across = k_big.pow(level.max(0) as usize);
    let cell_of = |u: &RBig| u.floor().max(IBig::ZERO).min(&across - IBig::ONE);
    let here_of = |u: RBig, i: IBig| {
        let x = u - RBig::from(i);
        quotient(x.numerator(), &IBig::from(x.denominator().clone()))
    };
    let (i, j) = (cell_of(&u), cell_of(&v));
    let here = [here_of(u, i), here_of(v, j)];
    let kind = if sides == 4 { 0 } else if here[0] + here[1] <= 1.0 { 1 } else { 2 };
    let shrink = Shrink::Cells(k);
    let per = py_min(rho * shrink.shrink_float(level, levels) * py_max(sigma, 1e-300), 1e300);
    let unit = py_min(rho * shrink.shrink_float(0, levels) * sigma, 1e300);
    let inv_n = quotient(&IBig::ONE, n);
    let fu = quotient(base.0, n) + d[0] * inv_n;
    let fv = quotient(base.1, n) + d[1] * inv_n;
    let sides_left: Vec<f64> = if kind == 0 { vec![fu, 1.0 - fu, fv, 1.0 - fv] } else { vec![fu, fv, 1.0 - fu - fv] };
    let nearest_side = sides_left[1..].iter().fold(sides_left[0], |a, &b| py_min(a, b));
    let mut clearance = py_max(nearest_side, 0.0) * unit;
    let mut found = None;
    if let (Some(bars), Some(paints)) = (motif.bars.get(&kind), motif.paints.get(&kind)) {
        let mut sizes = bars.counts.clone();
        sizes.sort();
        sizes.dedup();
        for size in sizes {
            let which: Vec<usize> = (0..bars.counts.len()).filter(|&p| bars.counts[p] == size).collect();
            let size = size as usize;
            let leasts: Vec<(f64, usize)> = which
                .iter()
                .map(|&p| {
                    let corner = |c: usize| {
                        let at = (p * bars.width + c) * 2;
                        [bars.polygons[at] - here[0], bars.polygons[at + 1] - here[1]]
                    };
                    (least_inside(size, corner), p)
                })
                .collect();
            clearance = py_min(clearance, np_min(leasts.iter().map(|&(least, _)| least.abs())) * per);
            if found.is_none() {
                if let Some(&(_, p)) = leasts.iter().find(|&&(least, _)| least >= 0.0) {
                    found = Some((bars.edges[p], paints[p]));
                }
            }
        }
    }
    (found, clearance)
}
