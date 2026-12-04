//! A substitution map's floor level built in one call (the add-on's surface_substitution built_from_tiles() and
//! built_level(), with core_bars() and the record): the level's tiles as the kept levels have them
//! ([`Levels::tiles`]), trimmed if they reach far past what the build wants, re-rooted near the drone if the build
//! is coarse, their faces' roots placed and sides worked out, the bars of every tile at once
//! ([`crate::cells::bars_floor`]: the same tail as a cells map's build), cut near the camera, and what the level was
//! built for ([`Built`]). Nothing here reads the host: it runs on a worker thread, given the map and the levels.
//!
//! The build's own copy of the level, once re-rooted and its roots placed, is kept in the level's place
//! ([`Levels::keep_copy`]) if it still holds all the kept level did: the next build of that level starts from it.
//! On a smooth chart any call may stop at what the chart needs given ([`Stop::Need`]); the call is made again (what
//! was cut stays cut).

use crate::bars::{self, Bars, Tables, Tiles};
use crate::below::Below;
use crate::cell_floor::{BuildAsk, BuildConstants, record};
use crate::cells::{BarsAsk, Floor, bars_floor};
use crate::centers::centers;
use crate::keep::{self, FLOAT_N};
use crate::levels::{Here, Levels, Map, SLACK, TRIM_MIN, apart, under};
use crate::motif::{LevelBars, Motif};
use crate::numbers::quotient;
use crate::records::Built;
use crate::rule::Rule;
use crate::smooth::Stop;
use dashu::integer::IBig;
use std::collections::BTreeMap;

fn borrowed(all: &[LevelBars]) -> Vec<Bars<'_>> {
    all.iter().map(LevelBars::borrowed).collect()
}

/// Each tile's place from its face's root as the bars take it: its four coefficients times the ring's basis powers'
/// x and y, the four products summed as two interleaved fused sums (the even terms, then the odd, added). That is the
/// order of the add-on's numpy matrix product on the macOS its vectors are recorded on (found, not guessed: every
/// place of a recorded level is the same to the last bit); [`crate::kept::Kept::rel`], the level's own, sums left to
/// right and is a last bit off it in a share of the places. It matters here: a Darb-i Imam bar lies along its face's
/// side to the last digit, and whether its clip keeps a corner twice there is decided by those last bits (the
/// recorded builds come out with a few bars of one corner more, or fewer, otherwise).
fn bar_places(rule: &Rule, coef: &[i64]) -> Vec<f64> {
    let dot = |c: &[i64], basis: &[f64; 4]| {
        let even = (c[2] as f64).mul_add(basis[2], c[0] as f64 * basis[0]);
        let odd = (c[3] as f64).mul_add(basis[3], c[1] as f64 * basis[1]);
        even + odd
    };
    coef.chunks_exact(4).flat_map(|c| [dot(c, &rule.basis_x), dot(c, &rule.basis_y)]).collect()
}

/// What a rule's levels are drawn with: its tables (the kinds in order, each turn and mirroring's matrix, each
/// kind's middle and radius) as the bars take them, and its motifs' bars (outlined, and their cores alone where
/// those differ) of every kind and mirroring (a level uses those its tiles have)
#[derive(Debug, Clone)]
pub struct Drawing {
    kinds: Vec<i64>,
    rots: usize,
    orient: Vec<f64>,
    middles: Vec<f64>,
    radii: Vec<f64>,
    outlined: Vec<LevelBars>,
    cores: Option<Vec<LevelBars>>,
}

impl Drawing {
    /// The rule's tables and these motifs ([`crate::motif::rule_motifs`]'s pair) as a level's build takes them
    pub fn of(rule: &Rule, outlined: &Motif, cores: Option<&Motif>) -> Drawing {
        let bars_of = |motif: &Motif| -> Vec<LevelBars> {
            (0..rule.kinds).flat_map(|kind| [false, true].map(|mirror| motif.kinds[kind].level(kind as i64, mirror))).collect()
        };
        Drawing {
            kinds: (0..rule.kinds as i64).collect(),
            rots: rule.orient.len(),
            orient: rule.orient.iter().flatten().flatten().flatten().copied().collect(),
            middles: rule.middles.iter().flatten().copied().collect(),
            radii: rule.radii.clone(),
            outlined: bars_of(outlined),
            cores: cores.map(bars_of),
        }
    }

    fn tables(&self) -> Tables<'_> {
        Tables { kinds: &self.kinds, rots: self.rots, orient: &self.orient, middles: &self.middles, radii: &self.radii }
    }
}

/// What a floor's builds take of a substitution map, never changed in flight: what the kept levels read of it
/// ([`Map`]), each face's bend (the chart's), how its levels are drawn, and the build's constants
/// ([`BuildConstants`]: `cell_reach` isn't used here)
pub struct BuildMap<'a> {
    pub levels: &'a Map<'a>,
    pub twist: &'a [f64],
    pub drawing: &'a Drawing,
    pub constants: &'a BuildConstants,
}

/// A floor level built (the add-on's built_from_tiles()): level `ask.d`'s tiles round the build's middle (a coarse
/// build's box, its reach times BOX_CORNER), asked of the kept levels at `now` (s: the clock `want_tiles` is told),
/// then the add-on's built_level(): the drone's foot is `ask.foot` and `below` the point below it (what a deep
/// level's trim keeps its tiles round); a level kept far wider than the build wants is cut down to it first, a
/// coarse build's faces whose tiles are COARSE_COEF or more from their root are re-rooted near their tiles, the
/// bars are drawn round the middle out to the reach (cut to the box if coarse, a bar holding the disk COVER_SHARE of
/// the window looked for), outlined within `ask.outline_within` of the camera, and the bars too big for their
/// distance are cut near it. The window the record says is the reach, or as far as the level's tiles held if less.
/// The tiles the bars left (none, as it is) are an error.
pub fn build(map: &BuildMap, levels: &Levels, here: &Here, below: &Below, ask: &BuildAsk, now: f64) -> Result<(Floor, Built), Stop> {
    let c = map.constants;
    let m = map.levels;
    let rule = m.rule;
    let mut taken = levels.tiles(m, here, ask.d, ask.center, ask.reach * if ask.coarse { c.box_corner } else { 1.0 }, now)?;
    let world = keep::World::of(here.world, m.chart, here.levels)?;
    let level = &mut taken.level;
    // A level kept far wider than this build wants (cut when the drone was bigger) is cut down first: kept, it held
    // every tile it had when it was small on screen, and coarse builds went through tens of thousands of them deep down
    let keep = (ask.reach + apart(ask.center, ask.foot)) * SLACK;
    if level.window > m.overbuilt * keep && level.tiles.len() > TRIM_MIN {
        let seen = if here.levels >= FLOAT_N { Some(centers(m.mesh, m.chart, m.faces, &world, &under(below), ask.foot, keep)?) } else { None };
        let none = BTreeMap::new();
        level.keep_near(rule, m.chart, m.faces, &world, seen.as_ref().map_or(&none, |found| &found.seen), keep, ask.foot)?;
    }
    if ask.coarse && level.tiles.coef.iter().any(|x| x.unsigned_abs() > c.coarse_coef.unsigned_abs()) {
        level.reroot(rule, c.coarse_coef);
    }
    let near = ask.height < ask.outline_within;
    let cut_for = ask.height * c.split_ahead;
    let held = level.window - apart(level.center, ask.center);
    let window = if held.is_finite() && held < ask.reach { held } else { ask.reach };

    // Every tile's arrays, as the bars take them
    let frames = &m.faces.frames;
    let count = level.tiles.len();
    let params = level.face_params(rule, m.chart, m.faces, &world)?;
    let sides = if frames.clip { Some(level.face_sides(rule, m.faces)?) } else { None };
    let known = frames.ev_x.len().min(frames.ev_y.len()).min(frames.sigma.len()).min(frames.sigma_hi.len()).min(map.twist.len());
    if let Some(bad) = level.tiles.face.iter().find(|&&f| f < 0 || f as usize >= known) {
        return Err(Stop::Bad(format!("a tile on face {bad} of {known}")));
    }
    let of_face = |values: &[f64]| -> Vec<f64> { level.tiles.face.iter().map(|&f| values[f as usize]).collect() };
    let kind: Vec<i64> = level.tiles.kind.iter().map(|&k| k as i64).collect();
    let rot: Vec<i64> = level.tiles.rot.iter().map(|&r| r as i64).collect();
    let mirror: Vec<u8> = level.tiles.mirror.iter().map(|&b| b as u8).collect();
    let rel = bar_places(rule, &level.tiles.coef);
    let (ev_x, ev_y, sigma, sigma_hi, twist) = (of_face(&frames.ev_x), of_face(&frames.ev_y), of_face(&frames.sigma), of_face(&frames.sigma_hi), of_face(map.twist));
    debug_assert_eq!(rel.len(), 2 * count);
    let tiles = Tiles {
        face: &level.tiles.face,
        kind: &kind,
        rot: &rot,
        mirror: &mirror,
        rel: &rel,
        place: &params.place,
        ur: &params.ur,
        vr: &params.vr,
        ev_x: &ev_x,
        ev_y: &ev_y,
        sigma: &sigma,
        sigma_hi: &sigma_hi,
        twist: &twist,
        sides: sides.as_ref().map(|(normals, offsets)| (normals.as_slice(), offsets.as_slice())),
    };

    let bars_level = bars::Level { scale: level.scale, small: rule.shrink_float(level.d, 0), unit: Some(quotient(&IBig::ONE, &here.world.n)) };
    let view = bars::View {
        center: ask.center,
        window: ask.reach,
        boxed: ask.coarse,
        cover_reach: ask.coarse.then_some(window * c.cover_share),
        camera: Some(ask.camera),
        outline_within: if near { ask.outline_within } else { 0.0 },
        height: cut_for,
    };
    let [bar_flatness, push_share, push_step, push_least_height, push_least_sin, split_ahead] = c.measures;
    let measures = bars::Measures { bar_flatness, push_share, push_step, push_least_height, push_least_sin, split_ahead };
    let outlined = borrowed(&map.drawing.outlined);
    let cores = map.drawing.cores.as_deref().map(borrowed);
    let tables = map.drawing.tables();
    let bars_ask = BarsAsk {
        tables: &tables,
        level: &bars_level,
        outlined: &outlined,
        cores: cores.as_deref(),
        view: &view,
        measures: &measures,
        split_middle: ask.camera,
        split_tile: c.split_tile * ask.height,
        split_ratio: c.split_ratio,
    };
    let floor = bars_floor(m.chart, &tiles, &bars_ask)?;
    if !floor.left.is_empty() {
        return Err(Stop::Bad(format!("{} tiles the bars left", floor.left.len())));
    }
    let built = record(&floor, ask, window, near, cut_for, c.stale_height);
    levels.keep_copy(taken);
    Ok((floor, built))
}
