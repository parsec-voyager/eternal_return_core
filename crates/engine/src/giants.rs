//! A floor's giant levels (levels too big to draw, past tick::GIANT sights): the add-on's
//! surface_substitution.giant_answer(), the giant levels' edge in FloorTick._take() and giant_tint(), for maps whose
//! levels are cells. A giant level's answer is the piece the point below is in (inside::cell()) and how far it is
//! from any piece's edge, kept while the sight round the drone stays clear of them. The edge: a giant level one of
//! whose pieces' edges is within sight is drawn, not left to the tint (it would show all or nothing, and change in a
//! frame). The tint: the piece of the finest giant level the drone is in, walked down level by level, the walk kept
//! whole (Walked) so a tick asks once however deep the map is.
//!
//! A substitution map's giant levels are the same walk with another [`Source`] of answers (its kept levels' bars:
//! [`crate::rule_giants`]).
//!
//! The arithmetic is the add-on's term for term: math.dist's for whether an answer holds (settle::py_dist()), a
//! square root of the squares summed left to right for how far it reaches.

use crate::below::{Places, World};
use crate::chart::{Chart, V3};
use crate::inside::{CellMotif, cell};
use crate::mesh::Mesh;
use crate::settle::{py_dist, py_max, py_min};
use crate::smooth::Stop;
use dashu::integer::IBig;
use std::collections::BTreeMap;

/// Giant levels are only ever this many levels deep or more (a world's levels)
pub const FLOAT_N: i64 = 24;
/// A giant level is drawn while one of its pieces' edges is within this many sights, and kept drawn within EDGE_KEEP
pub const EDGE_DRAW: f64 = 1.0;
pub const EDGE_KEEP: f64 = 2.0;
/// How many giant levels the edge looks at, coarser from the coarsest drawable one
pub const EDGE_LEVELS: usize = 3;

/// A piece found: whether it's an outline strip, and its paint
pub type Found = Option<(bool, i64)>;

/// The tint: the level its piece is from, and the piece
pub type Tint = Option<(i64, (bool, i64))>;

/// The tick's world and point below as the giant levels need them: today's world (its text, World, levels, k x k a
/// level, on a mesh and its chart), the face below (its sides and sigma), the base (I, J) and d there, the foot (map
/// units), the sight, and the map's motif
pub struct Here<'a> {
    pub text: &'a str,
    pub world: &'a World,
    pub levels: i64,
    pub k: i64,
    pub mesh: &'a Mesh,
    pub chart: &'a Chart<'a>,
    pub face: usize,
    pub sides: usize,
    pub sigma: f64,
    pub base: (&'a IBig, &'a IBig),
    pub d: [f64; 2],
    pub foot: V3,
    pub sight: f64,
    pub motif: &'a CellMotif,
}

/// Where a giant level's answer comes from when the one kept no longer holds: the piece the point below is in, and how
/// far it is from any piece's edge ([`Found`], map units). A cells map's is [`cell`] ([`Giants::answer`]); a
/// substitution map's is the bar of the level's kept tiles ([`crate::rule_giants::RuleSource`]).
pub trait Source {
    /// Called before level d is asked about in the edge (not in the tint): a substitution map keeps the level first
    /// if it isn't kept (the add-on's `kept_levels(.., lowest=d)`), a cells map's levels are found anew
    fn ensure(&mut self, _d: i64) -> Result<(), Stop> {
        Ok(())
    }

    /// Level d's answer for the point below
    fn answer(&mut self, d: i64) -> Result<(Found, f64), Stop>;
}

/// A cells map's answers: [`cell`] on the face below
struct CellSource<'a, 'b>(&'a Here<'b>);

impl Source for CellSource<'_, '_> {
    fn answer(&mut self, d: i64) -> Result<(Found, f64), Stop> {
        let here = self.0;
        Ok(cell(&here.world.n, here.levels, here.k, here.world.rho, d, here.sides, here.base, here.d, here.sigma, here.motif))
    }
}

/// What an answer was worked out for: its world's text, the foot then (that world's map units) and how far round it
/// the answer holds
#[derive(Debug, Clone)]
struct Held {
    world: String,
    center: V3,
    window: f64,
}

/// The giant levels a tint walk went by, finest first: each answer's world, center and window, and their places and
/// reaches in one world's map (text); the first level, and whether the last is the one the walk's piece is from
#[derive(Debug, Clone, Default)]
struct Walked {
    text: String,
    worlds: Vec<String>,
    centers: Vec<V3>,
    windows: Vec<f64>,
    places: Vec<V3>,
    reaches: Vec<f64>,
    first: i64,
    found_last: bool,
}

impl Walked {
    fn take(&mut self, other: &Walked, i: usize, j: usize) {
        self.worlds.extend_from_slice(&other.worlds[i..j]);
        self.centers.extend_from_slice(&other.centers[i..j]);
        self.windows.extend_from_slice(&other.windows[i..j]);
        self.places.extend_from_slice(&other.places[i..j]);
        self.reaches.extend_from_slice(&other.reaches[i..j]);
    }

    /// Its levels placed in today's map
    fn place(&mut self, places: &mut Places, here: &Here) -> Result<(), Stop> {
        if self.text != here.text {
            for row in 0..self.worlds.len() {
                let (offset, scale) = places.place(here.mesh, here.chart, here.k, here.text, here.world, &self.worlds[row])?;
                let c = self.centers[row];
                self.places[row] = [offset[0] + scale * c[0], offset[1] + scale * c[1], offset[2] + scale * c[2]];
                self.reaches[row] = scale * self.windows[row];
            }
            self.text = here.text.to_owned();
        }
        Ok(())
    }

    /// For each level: whether its answer would hold with no piece found, for a walk from the foot (the sight round
    /// it clear of its edges, with room to spare for math.dist's other rounding), and how far it reaches past the sight
    fn holding(&self, here: &Here) -> (Vec<bool>, Vec<f64>) {
        let mut hold = Vec::with_capacity(self.places.len());
        let mut lefts = Vec::with_capacity(self.places.len());
        for (place, &reach) in self.places.iter().zip(&self.reaches) {
            let g = [place[0] - here.foot[0], place[1] - here.foot[1], place[2] - here.foot[2]];
            let far = (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt();
            let left = reach - far - here.sight;
            hold.push(far.is_finite() && far * (1.0 + 1e-12) + 1e-150 + here.sight <= reach);
            lefts.push(if left.is_finite() { left } else { 0.0 });
        }
        if self.found_last {
            if let Some(last) = hold.last_mut() {
                *last = false;
            }
        }
        (hold, lefts)
    }
}

/// The last walk: the level it walked down from, its piece and the level that's from, how far round the foot it holds
#[derive(Debug, Clone)]
struct Walk {
    top: i64,
    found: Found,
    source: Option<i64>,
    held: Held,
    walked: Walked,
}

/// A cells map's giant levels' answers and last tint walk, kept from tick to tick (where each world they were worked
/// out in is in today's: the owner's Places, passed to each call)
#[derive(Debug, Default)]
pub struct Giants {
    answers: BTreeMap<i64, (Found, Held)>,
    walk: Option<Walk>,
}

impl Giants {
    /// Where an answer's foot is in today's map, and how far round it the answer holds
    fn placed(places: &mut Places, here: &Here, held: &Held) -> Result<(V3, f64), Stop> {
        let (offset, scale) = places.place(here.mesh, here.chart, here.k, here.text, here.world, &held.world)?;
        let c = held.center;
        Ok(([offset[0] + scale * c[0], offset[1] + scale * c[1], offset[2] + scale * c[2]], scale * held.window))
    }

    /// Whether an answer still holds round center out to window (covers())
    fn covers(places: &mut Places, here: &Here, held: &Held, center: V3, window: f64) -> Result<bool, Stop> {
        let (place, reach) = Self::placed(places, here, held)?;
        Ok(py_dist(place, center) + window <= reach)
    }

    /// Giant level d's answer for the point below (giant_answer()): the piece it's in, and how much further than the
    /// sight the nearest of the level's pieces' edges is (map units), the answer kept while it holds
    pub fn answer(&mut self, places: &mut Places, here: &Here, d: i64) -> Result<(Found, f64), Stop> {
        self.answer_with(places, here, d, &mut CellSource(here))
    }

    /// [`Giants::answer`] with the answer, where the one kept doesn't hold, from `source`
    pub fn answer_with(&mut self, places: &mut Places, here: &Here, d: i64, source: &mut dyn Source) -> Result<(Found, f64), Stop> {
        let kept = self.answers.get(&d).map(|(_, held)| held.clone());
        let holds = match kept {
            Some(held) => Self::covers(places, here, &held, here.foot, here.sight)?,
            None => false,
        };
        if !holds {
            let (found, clearance) = source.answer(d)?;
            self.answers.insert(d, (found, Held { world: here.text.to_owned(), center: here.foot, window: clearance }));
        }
        let (found, held) = self.answers[&d].clone();
        let (place, reach) = Self::placed(places, here, &held)?;
        let g = [place[0] - here.foot[0], place[1] - here.foot[1], place[2] - here.foot[2]];
        let left = reach - (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt() - here.sight;
        Ok((found, if left.is_finite() { left } else { 0.0 }))
    }

    /// The coarsest level drawn, from drawable (tick::Measured's): a giant level one of whose pieces' edges is within
    /// EDGE_DRAW sights (EDGE_KEEP if it's drawn: drawn(d)) is drawn as a coarse level, up to EDGE_LEVELS of them
    pub fn edge(&mut self, places: &mut Places, here: &Here, drawable: i64, drawn: impl Fn(i64) -> bool) -> Result<i64, Stop> {
        self.edge_with(places, here, drawable, drawn, &mut CellSource(here))
    }

    /// [`Giants::edge`] with the answers from `source`, which is asked to `ensure` each level first
    pub fn edge_with(&mut self, places: &mut Places, here: &Here, drawable: i64, drawn: impl Fn(i64) -> bool, source: &mut dyn Source) -> Result<i64, Stop> {
        let mut drawable = drawable;
        if here.levels < FLOAT_N {
            return Ok(drawable);
        }
        for _ in 0..EDGE_LEVELS {
            let d = drawable - 1;
            if d < 0 {
                break;
            }
            source.ensure(d)?;
            let (_, left) = self.answer_with(places, here, d, source)?;
            if left > (if drawn(d) { EDGE_KEEP } else { EDGE_DRAW }) * here.sight {
                break;
            }
            drawable = d;
        }
        Ok(drawable)
    }

    /// The piece of the finest giant level coarser than top the drone is in, with that level (giant_tint()); None if
    /// none, or the map isn't deep enough for giant levels. Walked down from top, each level's answer kept; the walk
    /// kept whole, so while it holds a tick asks nothing, and when it lapses the levels whose answers still hold are
    /// taken from it in runs.
    pub fn tint(&mut self, places: &mut Places, here: &Here, top: i64) -> Result<Tint, Stop> {
        self.tint_with(places, here, top, &mut CellSource(here))
    }

    /// [`Giants::tint`] with the answers from `answers`
    pub fn tint_with(&mut self, places: &mut Places, here: &Here, top: i64, answers: &mut dyn Source) -> Result<Tint, Stop> {
        if here.levels < FLOAT_N || top <= 0 {
            return Ok(None);
        }
        let mut stop = 0;
        if let Some(held) = self.walk.as_ref().map(|walk| walk.held.clone()) {
            if Self::covers(places, here, &held, here.foot, here.sight)? {
                let walk = self.walk.as_ref().expect("just looked");
                if walk.top == top {
                    return Ok(walk.source.zip(walk.found));
                }
                if walk.top < top {
                    stop = walk.top;
                }
            }
        }
        let mut walk = self.walk.take();
        let mut hold = None;
        if let Some(last) = walk.as_mut() {
            if stop == 0 {
                last.walked.place(places, here)?;
                let (holds, lefts) = last.walked.holding(here);
                let loose: Vec<usize> = (0..holds.len()).filter(|&i| !holds[i]).collect();
                hold = Some((holds, lefts, loose));
            }
        }
        let mut walked = Walked { text: here.text.to_owned(), ..Walked::default() };
        let mut room = f64::INFINITY;
        let (mut found, mut source, mut found_last, mut ended) = (None, None, false, true);
        let mut d = top - 1;
        while d >= stop {
            if let (Some(last), Some((holds, lefts, loose))) = (walk.as_ref(), hold.as_ref()) {
                let i = last.walked.first - d;
                if 0 <= i && (i as usize) < holds.len() && holds[i as usize] {
                    let i = i as usize;
                    let k = loose.partition_point(|&x| x < i);
                    let j = if k < loose.len() { loose[k] } else { holds.len() };
                    let least = lefts[i..j].iter().fold(f64::INFINITY, |a, &b| if b < a { b } else { a });
                    room = py_min(room, least);
                    walked.take(&last.walked, i, j);
                    d -= (j - i) as i64;
                    continue;
                }
            }
            let (answer, left) = self.answer_with(places, here, d, answers)?;
            room = py_min(room, left);
            let held = self.answers[&d].1.clone();
            let (place, reach) = Self::placed(places, here, &held)?;
            walked.worlds.push(held.world);
            walked.centers.push(held.center);
            walked.windows.push(held.window);
            walked.places.push(place);
            walked.reaches.push(reach);
            if answer.is_some() {
                (found, source, found_last, ended) = (answer, Some(d), true, false);
                break;
            }
            d -= 1;
        }
        if ended && stop != 0 {
            let last = walk.as_mut().expect("a walk to stop at");
            let (place, reach) = Self::placed(places, here, &last.held)?;
            let g = [place[0] - here.foot[0], place[1] - here.foot[1], place[2] - here.foot[2]];
            let left = reach - (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt() - here.sight;
            room = py_min(room, if left.is_finite() { left } else { 0.0 });
            (found, source) = (last.found, last.source);
            if last.walked.first == stop - 1 {
                last.walked.place(places, here)?;
                walked.take(&last.walked, 0, last.walked.worlds.len());
                found_last = last.walked.found_last;
            }
        }
        if !room.is_finite() {
            room = 0.0;
        }
        (walked.first, walked.found_last) = (top - 1, found_last);
        self.walk = Some(Walk { top, found, source, held: Held { world: here.text.to_owned(), center: here.foot, window: here.sight + py_max(room, 0.0) }, walked });
        Ok(source.zip(found))
    }
}

impl Giants {
    /// Every world an answer or the last walk was worked out in (their texts)
    pub fn worlds(&self) -> impl Iterator<Item = &String> {
        let walk = self.walk.iter().flat_map(|walk| std::iter::once(&walk.held.world).chain(walk.walked.worlds.iter()));
        self.answers.values().map(|(_, held)| &held.world).chain(walk)
    }
}
