//! A substitution map's floor kept by the engine from tick to tick: the add-on's surface_substitution FloorTick (of(),
//! act() and finish()) for maps whose levels are a rule's tiles. It is [`CellFloor`]'s tick with what is the rule's put
//! in: the tick measured with the rule's shrink ([`Shrink::Rule`]), the kept levels the giant levels' tint reads cut
//! round where the drone will be ([`Levels::kept_levels`]), the giant levels' edge and tint answered from their tiles
//! ([`RuleSource`]), the levels let go that are finer than anything drawn, and the builds asked for registered with the
//! kept levels ([`Levels::want_tiles`]: a level's cut is as wide as the builds asking lately need). The records, the
//! builds under way, what a finished build costs, the decisions ([`crate::settle::decide`]) and the placing of the
//! levels are the cells floor's own code ([`CellFloor`] inside, its jobs and `build_ask()` the host's as for a cells
//! map). What the host does on its objects and workers is as for a cells map too, with a rule's build
//! ([`crate::sub_floor::build`]) on a worker, and every build at a start or with no workers here and now.

use crate::below::Below;
use crate::cell_floor::{CellFloor, Finish, Finished, Ticked, settle_tick};
use crate::chart::V3;
use crate::giants;
use crate::inside::{Bars, CellMotif};
use crate::levels::{Here, K, Levels, Map, under};
use crate::motion::Motion;
use crate::rule::Rule;
use crate::rule_giants::RuleSource;
use crate::settle::{Tunables, py_max, py_min};
use crate::smooth::Stop;
use crate::tick::{Measured, Settings, Shrink, drone, measure};
use std::collections::BTreeMap;

/// What a rule floor's tick reads of the map and the world today: the kept levels' map (rule, mesh, chart, faces,
/// the point below's search), the world's text, [`crate::below::World`] and levels, the point below the drone, the
/// outlined motif's bars a kind ([`crate::motif::Motif::inside`]: what a giant level's bar is looked for among), and
/// how much further than a coarse build's reach its box's corner is (`box_corner`: the builds' constant)
pub struct SubMap<'a> {
    pub map: &'a Map<'a>,
    /// The rule, as the map's (the engine's rules are shared statics: the last tick's measures keep it)
    pub rule: &'static Rule,
    pub here: Here<'a>,
    pub below: &'a Below,
    pub bars: &'a BTreeMap<i64, Bars>,
    pub box_corner: f64,
}

impl SubMap<'_> {
    /// The giant levels' view of the world: the drone's foot and sight (map units)
    fn giant_here<'b>(&'b self, motif: &'b CellMotif, foot: V3, sight: f64) -> giants::Here<'b> {
        let (map, below) = (self.map, self.below);
        giants::Here {
            text: self.here.text,
            world: self.here.world,
            levels: self.here.levels,
            k: K,
            mesh: map.mesh,
            chart: map.chart,
            face: below.face,
            sides: map.mesh.sides(below.face),
            sigma: map.faces.frames.sigma[below.face],
            base: (&below.base.0, &below.base.1),
            d: below.d,
            foot,
            sight,
            motif,
        }
    }
}

/// How far level d's build reaches as the tick plans it, and past where the drone will be (the add-on's
/// `reach = plan(d)[1] + plan(d)[2]`): the window it's drawn out to and the slack on it, or climbing, the sight ahead
/// (but no further than `radius` of its tiles), and how far its middle is put ahead of the drone. What the kept levels
/// are cut to cover. (settle.rs has the plan too, for the levels drawn: this one is asked of the coarser giant levels
/// as well, which its tick doesn't list.)
fn reach(m: &Measured, radius: f64, build_slack: f64, flown: f64, d: i64) -> f64 {
    let tiles = radius * m.tile0 * m.shrink(d);
    let window = py_min(m.sight, tiles);
    let margin = (build_slack - 1.0) * window;
    let past = py_min(margin, m.speed * flown);
    py_max(window + margin, py_min(m.sight_ahead, tiles)) + past
}

/// A substitution map's floor, kept from tick to tick (its motion is the map's, shared with its 3D frames: passed to
/// each tick). `floor` is the cells floor's state, whole: the host asks it for `records`, `jobs`, `build_ask()` and the
/// rest as for a cells map.
#[derive(Debug, Default)]
pub struct SubFloor {
    pub floor: CellFloor,
}

impl SubFloor {
    /// The last tick as measured (None before one)
    pub fn measured(&self) -> Option<&Measured<'static>> {
        self.floor.measured.as_ref()
    }

    /// The coarsest level the last tick draws, after the giant levels' edge (None before a tick)
    pub fn drawable(&self) -> Option<i64> {
        self.floor.last.map(|(_, _, drawable)| drawable)
    }

    /// A tick (see the module's doc): the map today, the kept levels (shared with the builds' threads), the camera (map
    /// units), the settings (the sight in map units), the time now and when the finished builds were collected, whether
    /// it's a start and whether the host has workers, and the builds finished since the last tick. The Asks among the
    /// decisions are registered with the levels ([`SubFloor::want`]); the host asks its workers.
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self, motion: &mut Motion, map: &SubMap, levels: &Levels, camera: V3, settings: Settings, tunables: &Tunables, now: f64, collected_at: f64, start: bool,
        workers: bool, finished: Vec<Finished>,
    ) -> Result<Ticked, Stop> {
        let f = &mut self.floor;
        let (here, below) = (&map.here, map.below);
        let first = f.records.coarsest_drawn().is_none() && start;
        let (height, foot) = drone(&under(below), here.world.rho);
        // Every world placed in today's first (as a cells floor's tick: placing one, a smooth chart may need something
        // of the host, and the host asks the tick again; by then nothing's changed)
        let mut worlds: Vec<String> = f.records.worlds().chain(f.giants.worlds()).cloned().collect();
        worlds.extend(motion.last.iter().map(|last| last.world.clone()));
        worlds.extend(finished.iter().filter_map(|done| match done {
            Finished::Built { world, .. } => Some(world.clone()),
            Finished::Failed { .. } => None,
        }));
        for world in &worlds {
            f.places.place(map.map.mesh, map.map.chart, K, here.text, here.world, world)?;
        }
        let last_place = match motion.last.as_ref() {
            Some(last) if last.world != here.text => Some(f.places.place(map.map.mesh, map.map.chart, K, here.text, here.world, &last.world)?),
            _ => None,
        };
        let velocity = motion.velocity(here.text, foot, height, now, workers, |_last| last_place.expect("placed above"));
        let wait = if workers && !first { motion.wait("floor") } else { 0.0 };
        let flown = motion.travel(wait);
        let m = measure(map.map.mesh, map.map.corner_edges, &here.world.n, here.levels, here.world.rho, Shrink::Rule(map.rule), &under(below), camera, velocity, flown, motion.descent, settings.clone());
        f.collect(motion, finished, collected_at);
        let reach = |d: i64| reach(&m, settings.radius, tunables.build_slack, flown, d);
        // The giant levels the tint reads are kept round where the drone will be, and the edge asks for the levels it
        // looks at that aren't
        if m.drawable > 0 {
            levels.kept_levels(map.map, here, below, m.drawable - 1, m.foot_soon, &reach, Some(m.drawable - 1))?;
        }
        let motif = CellMotif::default();
        let gh = map.giant_here(&motif, m.foot, m.sight);
        let drawable = {
            let records = &f.records;
            let mut source = RuleSource::new(map.map, levels, *here, below, map.bars, m.foot, m.sight, m.foot_soon, &reach);
            f.giants.edge_with(&mut f.places, &gh, m.drawable, |d| records.is_drawn(d), &mut source)?
        };
        levels.let_go(m.finest + 2);
        let floor_wait = motion.wait("floor");
        f.last = Some((m.foot, m.sight, drawable));
        f.measured = Some(m.clone());
        f.sinking = crate::settle::sinking(motion.descent, floor_wait) * tunables.dive_lead;
        if first || !workers {
            return Ok(Ticked::Start);
        }
        let tick = settle_tick(&m, &settings, motion, velocity, flown, floor_wait, drawable);
        let jobs: Vec<i64> = f.jobs.iter().map(|(d, _)| *d).collect();
        let decided = f.records.decide(&mut f.places, map.map.mesh, map.map.chart, K, here.text, here.world, &tick, tunables, &jobs)?;
        f.apply(&decided);
        for action in &decided.actions {
            if let crate::settle::Action::Ask { d, coarse, center, reach, .. } = *action {
                self.want(map, levels, d, coarse, center, reach, now);
            }
        }
        Ok(Ticked::Flight(decided))
    }

    /// A build of level d, round `center` out to `reach` (map units), registered with the kept levels (the add-on's
    /// build() before it asks its worker): the level's tiles are wanted out as far as its box's corner if it's coarse.
    /// The tick does it for each Ask it decides; the host does it for a build it makes at a start or with no workers.
    #[allow(clippy::too_many_arguments)]
    pub fn want(&self, map: &SubMap, levels: &Levels, d: i64, coarse: bool, center: V3, reach: f64, now: f64) {
        levels.want_tiles("floor", d, map.here.text, center, reach * if coarse { map.box_corner } else { 1.0 }, now);
    }

    /// After the tick's writes and builds (wanted: (d, shown, coarse), finest first; covered: a coarse level's bar
    /// holds the view; the map as the tick had it): each level wanted placed, the giant levels' tint, and the levels
    /// with objects, finest first
    pub fn finish(&mut self, map: &SubMap, levels: &Levels, wanted: &[(i64, f64, bool)], covered: bool) -> Result<Finish, Stop> {
        let f = &mut self.floor;
        let Some((foot, sight, drawable)) = f.last else { return Err(Stop::Bad("finish() before a tick".into())) };
        let places = f.placed_wanted(map.map.mesh, map.map.chart, K, map.here.text, map.here.world, wanted)?;
        let top = drawable.max(f.records.coarsest_drawn().unwrap_or(drawable));
        let tint = if covered {
            None
        } else {
            let motif = CellMotif::default();
            let gh = map.giant_here(&motif, foot, sight);
            // (the tint ensures no level: where the drone will be and how far a build reaches are not read)
            let nothing = |_: i64| 0.0;
            let mut source = RuleSource::new(map.map, levels, map.here, map.below, map.bars, foot, sight, foot, &nothing);
            f.giants.tint_with(&mut f.places, &gh, top, &mut source)?
        };
        Ok(Finish { places, tint, pushed: f.records.with_objects() })
    }
}
