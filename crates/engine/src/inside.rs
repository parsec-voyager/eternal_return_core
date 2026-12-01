//! Which of a level's bars a point is in, and how far it is from their edges (the add-on's
//! surface_substitution.bar_at(): the giant levels' tint, the color of the bar the drone is in, kept for as long as
//! the sight round it stays clear of every bar's edge). Over plain data: the level's tiles (face, place in level units
//! from their face's root, turn, mirror, kind), the point on one face, the rule's turns, the prototiles' middles and
//! reaches, and the motif's bars per kind (polygons in tile units, convex, counterclockwise; listed the other way
//! round for mirrored tiles) and which of them are outline strips.
//!
//! Its arithmetic is numpy's, term for term: a turn of a point summed left to right, a norm of two the plain sum of
//! squares, hypot the platform's, and min keeping a NaN as numpy's does.

use std::collections::BTreeMap;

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

/// The bar of the tiles on face f that the point here is in: (whether it's an outline strip, or None if it's in none;
/// the least of clearance and how far the point is from any of their bars' edges, times per)
pub fn bar(tiles: &Tiles, f: i64, here: [f64; 2], per: f64, clearance: f64, rule: &Rule, bars: &BTreeMap<i64, Bars>) -> (Option<bool>, f64) {
    let turn = |rot: i64, mirror: i64| -> [f64; 4] {
        let at = ((rot as usize) * 2 + mirror as usize) * 4;
        [rule.orient[at], rule.orient[at + 1], rule.orient[at + 2], rule.orient[at + 3]]
    };
    let rows: Vec<usize> = (0..tiles.face.len()).filter(|&t| tiles.face[t] == f).collect();
    if rows.is_empty() {
        return (None, clearance);
    }
    // Only the tiles round the point (level units): further bars are at least that far, which caps the clearance
    let biggest = rule.radii.iter().fold(f64::NEG_INFINITY, |a, &b| if b > a { b } else { a });
    let rows: Vec<usize> = rows
        .into_iter()
        .filter(|&t| {
            let m = turn(tiles.rot[t], tiles.mirror[t]);
            let k = tiles.kind[t] as usize;
            let (mx, my) = (rule.middles[2 * k], rule.middles[2 * k + 1]);
            let cx = tiles.rel[2 * t] + (m[0] * mx + m[1] * my) - here[0];
            let cy = tiles.rel[2 * t + 1] + (m[2] * mx + m[3] * my) - here[1];
            (cx * cx + cy * cy).sqrt() <= rule.reach + rule.radii[k]
        })
        .collect();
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
                    let m = turn(tiles.rot[t], mirror as i64);
                    let corner = |p: usize, k: usize| -> [f64; 2] {
                        let at = (p * kind_bars.width + k) * 2;
                        let (x, y) = (polygons[at], polygons[at + 1]);
                        [(m[0] * x + m[1] * y) + tiles.rel[2 * t] - here[0], (m[2] * x + m[3] * y) + tiles.rel[2 * t + 1] - here[1]]
                    };
                    for &p in &which {
                        // Signed distance inside each side (counterclockwise polygons; mirrored ones are listed reversed)
                        let least = np_min((0..size).map(|k| {
                            let c = corner(p, k);
                            let n = corner(p, (k + 1) % size);
                            let (ex, ey) = (n[0] - c[0], n[1] - c[1]);
                            let length = ex.hypot(ey);
                            (ex * -c[1] - ey * -c[0]) / if length.is_nan() { f64::NAN } else { length.max(1e-300) }
                        }));
                        leasts.push((least, p));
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
