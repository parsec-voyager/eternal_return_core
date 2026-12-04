//! A substitution map's giant levels' answers (the add-on's surface_substitution.inside_bar() and the substitution
//! branch of giant_answer()): which of a giant level's bars the point below is in, and how far it is from their edges.
//! The walk that keeps the answers, the edge and the tint is [`crate::giants::Giants`]'s, the same as a cells map's;
//! [`RuleSource`] is where it gets an answer from when the one kept no longer holds.
//!
//! A giant level is too big to draw, so its tiles are kept only where the drone is, and the question is asked in the
//! level's own units, exactly: the point below as the face below sees it ([`crate::centers::Centers`]: exact), times
//! the level's size, less the face's root (an exact ring point), is the point's place from the root, in floats good to
//! the last bit however deep the map is. The bars it can be in are those of the kept tiles round that place
//! ([`crate::inside::bar_indexed`]); the clearance is how far it is from the edge of any of them, and the face's sides
//! and the level's window cap it.

use crate::below::Below;
use crate::centers::{Centers, centers};
use crate::chart::V3;
use crate::giants::{Found, Source};
use crate::inside::{self, Bars};
use crate::keep::{self, exact_xy};
use crate::kept::Kept;
use crate::levels::{Here, Levels, Map, under};
use crate::numbers::{ldexp, quotient};
use crate::rule::Rule;
use crate::settle::{py_max, py_min};
use crate::smooth::Stop;
use dashu::integer::IBig;
use dashu::rational::RBig;
use std::collections::BTreeMap;

/// How far round the point tiles are looked at in a giant level, in Penrose prototiles' reach: the other rules' the
/// same in units of their own
pub const INSIDE_REACH: f64 = 2.5;

/// How far round the point a rule's giant level's tiles are looked at (level units): [`INSIDE_REACH`] times its
/// biggest radius, in Penrose's
pub fn inside_reach(rule: &Rule) -> f64 {
    let biggest = |rule: &Rule| rule.radii.iter().fold(f64::NEG_INFINITY, |a, &b| if b > a { b } else { a });
    let penrose = Rule::shared("penrose").map_or(1.0, biggest);
    INSIDE_REACH * biggest(rule) / penrose
}

fn float_of(x: &RBig) -> f64 {
    quotient(x.numerator(), &IBig::from(x.denominator().clone()))
}

/// Which bar of giant level `d` (`level`, in today's world, None if it isn't kept) the point below is in, and how far
/// it is from any of the level's bars' edges: (whether the bar is an outline strip, None if it's in none; the least
/// of that clearance and how far it is from its face's sides and the level's window, map units at least). `bars` are
/// the motif's per kind ([`crate::motif::Motif::inside`]), `face` the face below and `centers` the point below as the
/// faces near it see it.
pub fn inside_bar(
    rule: &Rule, map: &Map, here: &Here, bars: &BTreeMap<i64, Bars>, face: usize, level: Option<&Kept>, centers: &Centers, d: i64,
) -> Result<(Option<bool>, f64), Stop> {
    let f = face as i64;
    let (Some(level), Some(seen)) = (level, centers.seen.get(&f)) else { return Ok((None, 0.0)) };
    if level.tiles.is_empty() {
        return Ok((None, 0.0));
    }
    let sigma = map.faces.frames.sigma.get(face).copied().ok_or_else(|| Stop::Bad(format!("no sigma for face {face}")))?;
    let per = level.scale * py_max(sigma, 1e-300);
    // How far the point is from its face's sides: past them, other faces' bars aren't looked at
    let (u, v) = centers.uv.get(&f).map(|(u, v)| (float_of(u), float_of(v))).ok_or_else(|| Stop::Bad(format!("no (u, v) for face {face}")))?;
    let inside = if map.mesh.sides(face) == 3 {
        py_min(py_min(u, v), 1.0 - u - v)
    } else {
        py_min(py_min(py_min(u, 1.0 - u), v), 1.0 - v)
    };
    // (Deep down, an endless plane's, the face's sides are past any sight)
    let wide = ldexp(map.mesh.sigma_lo(face), here.levels);
    let side = if wide.is_infinite() { f64::INFINITY } else { inside * here.world.rho * wide };
    let clearance = py_min(side, level.window);
    let Some(root) = level.roots.get(&f) else { return Ok((None, clearance)) };
    // The point in the level's own units from its face's root, exactly, then as floats
    let (x, y) = exact_xy(rule, &root.tau);
    let grow = rule.q_grow(d);
    let place = [seen.x.mul(&grow).sub(&x).float(), seen.y.mul(&grow).sub(&y).float() * rule.ring.stretch];
    let indexed = level.index(rule, inside_reach(rule));
    let kinds: Vec<i64> = (0..rule.kinds as i64).collect();
    let (found, clearance) = inside::bar_indexed(&indexed.index, &indexed.tiles(), f, place, per, clearance, &indexed.rule(&kinds), bars);
    Ok((found, clearance))
}

/// A substitution map's giant levels' answers for one tick (or one tint's walk): the point below and its world, the map
/// and its kept levels, and the point below as the faces near it see it, worked out the first time a level needs it
/// (the add-on's `centers` list of giant_answer()). A [`crate::giants::Giants`]' source.
pub struct RuleSource<'a> {
    pub map: &'a Map<'a>,
    pub levels: &'a Levels,
    pub here: Here<'a>,
    pub below: &'a Below,
    pub bars: &'a BTreeMap<i64, Bars>,
    /// The drone's foot and the sight round it (map units)
    pub foot: V3,
    pub sight: f64,
    /// Where the drone will be and how far each level's build reaches (map units): what a level the edge finds not
    /// kept is kept for (the tick's own `foot_soon` and `reach`)
    pub foot_soon: V3,
    pub reach: &'a dyn Fn(i64) -> f64,
    centers: Option<Centers>,
}

impl<'a> RuleSource<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        map: &'a Map<'a>, levels: &'a Levels, here: Here<'a>, below: &'a Below, bars: &'a BTreeMap<i64, Bars>, foot: V3, sight: f64, foot_soon: V3,
        reach: &'a dyn Fn(i64) -> f64,
    ) -> RuleSource<'a> {
        RuleSource { map, levels, here, below, bars, foot, sight, foot_soon, reach, centers: None }
    }
}

impl Source for RuleSource<'_> {
    /// A level not kept is kept: the finest asked (the add-on's `kept_levels(.., lowest=d)`), cut from the one above
    fn ensure(&mut self, d: i64) -> Result<(), Stop> {
        if self.levels.get(d).is_none() {
            self.levels.kept_levels(self.map, &self.here, self.below, d, self.foot_soon, self.reach, Some(d))?;
        }
        Ok(())
    }

    /// The add-on's giant_answer() where it works the answer out: the colors are the host's (a Hankin motif has one
    /// paint, 0)
    fn answer(&mut self, d: i64) -> Result<(Found, f64), Stop> {
        if self.centers.is_none() {
            let world = keep::World::of(self.here.world, self.map.chart, self.here.levels)?;
            let found = centers(self.map.mesh, self.map.chart, self.map.faces, &world, &under(self.below), self.foot, self.sight)?;
            self.centers = Some(found);
        }
        // (Kept loops ago: made today's, its scale and window in today's map units)
        let level = self.levels.level(self.map, &self.here, d)?;
        let found = self.centers.as_ref().expect("just made");
        let (strip, clearance) = inside_bar(self.map.rule, self.map, &self.here, self.bars, self.below.face, level.as_deref(), found, d)?;
        Ok((strip.map(|strip| (strip, 0)), clearance))
    }
}
