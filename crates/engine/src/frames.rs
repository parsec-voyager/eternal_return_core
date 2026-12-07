//! The 3D frames' builds due in a tick (the add-on's parts.rated_builds(), in parts.settle()): which levels are
//! built again, out to how many cells, round where, and at what priority. Over plain data: each level with an object
//! this tick (in turn: the instanced ones, then the early ones soonest wanted first), its cells' size there, its time
//! if it's built early, and its last build (the lattice point it was built round, that point's up and cells, and how
//! that build's map sits in today's: offset and scale); the drone's motion; the settings. The host asks for the builds
//! (each round the point below where the drone will be) and keeps the level objects.
//!
//! Its arithmetic is Python's, term for term: numpy's dot and norm of three numbers summed left to right, Python's min
//! and max, x ** 2 the platform's pow ([`crate::settle`]'s), math.expm1.

use crate::chart::V3;
use crate::settle::{priority, py_max, py_min, view_share};

/// The tunables the host passes in (the add-on's parts and schedule constants)
#[derive(Debug, Clone, Copy)]
pub struct Tunables {
    pub ink: f64,
    pub refresh: f64,
    pub view_reach: f64,
    pub urgency_time: f64,
    pub lead_most: f64,
    pub loops_stale: i64,
}

/// The tick: the drone h high over q (map units), where it will be when a build asked for now is written (soon), its
/// velocity and speed, how much it looks the way it flies (facing), the map's descent rate, the world's level n; the
/// settings' "margin", "build" and "ahead" (cells), the first level, whether the view's reach is on; a build's wait
/// (s), and what a build costs a cell squared (cost_cells) and whole (cost_whole).
#[derive(Debug, Clone)]
pub struct Tick {
    pub h: f64,
    pub q: V3,
    pub soon: V3,
    pub velocity: V3,
    pub speed: f64,
    pub facing: f64,
    pub descent: f64,
    pub n: i64,
    pub margin: f64,
    pub build: f64,
    pub ahead: f64,
    pub first: i64,
    pub in_view: bool,
    pub wait: f64,
    pub cost_cells: f64,
    pub cost_whole: f64,
}

/// A level's last build (the add-on's parts.Built): its level, the world level n it was built at, the cells it reaches
/// (infinite: the whole level), the lattice point it was built round, that point's up and cells (its own units), and
/// how its map sits in today's (a point here is offset + scale times one there)
#[derive(Debug, Clone)]
pub struct Built {
    pub level: i64,
    pub n: i64,
    pub radius: f64,
    pub center: V3,
    pub up: V3,
    pub cell: f64,
    pub offset: V3,
    pub scale: f64,
}

impl Built {
    /// How far a point of today's map is from the build's center along the surface, in its cells (Built.away() of the
    /// point in the build's own units)
    fn away(&self, point: V3) -> f64 {
        let own = [0, 1, 2].map(|k| (point[k] - self.offset[k]) / self.scale);
        let v = [0, 1, 2].map(|k| own[k] - self.center[k]);
        let along = v[0] * self.up[0] + v[1] * self.up[1] + v[2] * self.up[2];
        let w = [0, 1, 2].map(|k| v[k] - along * self.up[k]);
        (w[0] * w[0] + w[1] * w[1] + w[2] * w[2]).sqrt() / self.cell
    }
}

/// A level with an object this tick: its cells' size where the drone is, its time if it's built early (s from now),
/// how far the first level reaches (lattice.first_radius(): read only for the first, and for a level kept whole,
/// where it's infinite), and its last build
#[derive(Debug, Clone)]
pub struct Level {
    pub level: i64,
    pub size: f64,
    pub early: Option<f64>,
    pub first_radius: f64,
    pub built: Option<Built>,
}

/// A build due: its priority (lower first), the level, the cells it reaches, its lead (cells) and the point to build
/// round (an early level's), else round where the drone will be (the host's)
#[derive(Debug, Clone, PartialEq)]
pub struct Due {
    pub priority: f64,
    pub level: i64,
    pub radius: f64,
    pub led: f64,
    pub at: Option<V3>,
}

/// How far the drone flies in seconds, in seconds of its velocity now (schedule.Motion.travel()): its speed in heights
/// holds, so in map units it goes with its height
fn travel(descent: f64, seconds: f64) -> f64 {
    let x = descent * seconds;
    if x.abs() > 1e-9 { seconds * x.exp_m1() / x } else { seconds }
}

/// The builds due this tick, the most worth first (parts.rated_builds())
pub fn due(tick: &Tick, tunables: &Tunables, levels: &[Level]) -> Vec<Due> {
    let t = tick;
    // The share of the view a build out to radius cells of size puts its pieces in
    let share = |size: f64, radius: f64| {
        tunables.ink * if radius.is_infinite() { 1.0 } else { view_share(radius * size, t.h, tunables.view_reach) }
    };
    // How long until the drone has flown that many cells of size (0 if it has)
    let cells_away = |size: f64, cells: f64| {
        if cells <= 0.0 {
            0.0
        } else if t.speed > 0.0 {
            cells * size / t.speed
        } else {
            10.0
        }
    };
    // Its lead along the flight, as far as the view looks that way
    let lead = |size: f64, cells: f64| -> V3 {
        if t.facing > 0.0 {
            let k = t.facing * py_min(cells * size, t.speed * tunables.lead_most) / t.speed;
            t.velocity.map(|v| v * k)
        } else {
            [0.0; 3]
        }
    };
    // (stake, wanted in s, level, radius, lead, the point to build round)
    let mut due: Vec<(f64, f64, i64, f64, f64, Option<V3>)> = Vec::new();
    for item in levels {
        let (level, size) = (item.level, item.size);
        let built = item.built.as_ref().filter(|b| b.level == level && (t.n - b.n).abs() <= tunables.loops_stale);
        if let Some(early) = item.early {
            // Built once, out to "build", round where the drone will be when it's wanted (schedule.Motion.travel());
            // built again only after it's wanted
            if built.is_none() {
                let k = travel(t.descent, early);
                let at = [0, 1, 2].map(|i| t.q[i] + t.velocity[i] * k);
                due.push((share(size, t.build), early, level, t.build, t.margin, Some(at)));
            }
            continue;
        }
        // The coarsest level has none coarser going on past its edge: it reaches as far as the window, if it can
        // (and any other level the host keeps whole: its first_radius infinite)
        let own = level == t.first || item.first_radius.is_infinite();
        let viewed = t.in_view && !own;
        let radius = if own {
            item.first_radius
        } else if viewed {
            t.ahead
        } else {
            t.build
        };
        // How far the drone may move from where it was built round before it's built again: with the view's reach,
        // what's shown all round moves with the drone (the add-on's aim()), so "margin" as much a share of "ahead" as of
        // "build". Its lead, cells: with the view's reach, as far as keeps the drone's "build" all round inside what's
        // built when the build is asked for (two leads behind its center), and it's built again once the point a lead
        // ahead of the drone is that lead and "step" past its center: a build lasts 2.5 times the flight it did.
        let mut step = if viewed { t.margin * t.ahead / t.build } else { t.margin };
        let led = if viewed { (t.ahead - t.build) / 2.0 } else { t.margin };
        if viewed {
            step += led;
        }
        // One the drone has left the build of shows nothing round it: built again as if never built (its quick build
        // first). Asked for its full reach, a coarse level's was ten times the quick build's cost for the same share of
        // the view, and it waited a second and a half behind the floor's.
        let behind = built.is_some_and(|b| b.radius.is_finite() && radius.is_finite() && b.away(t.soon) > b.radius);
        let Some(built) = built.filter(|_| !behind) else {
            // A level with nothing of its own drawn is built out to "build" first, a tenth of the pieces of "ahead",
            // and out to its full reach after: in a fast dive some six new levels came a second, each built in full
            // (about 110 ms on a worker thread), and most were passed before they were drawn, the view only floor
            let quick = viewed && radius.is_finite();
            let reach = if quick { t.build } else { radius };
            due.push((share(size, reach), 0.0, level, reach, if quick { t.margin } else { led }, None));
            continue;
        };
        // (whole, it stays as it is: the first as the add-on has it, whatever its last build reached; another level
        // built round the drone before it was to be kept whole is built again, whole)
        if radius.is_infinite() && (level == t.first || built.radius.is_infinite()) {
            continue;
        }
        if built.radius != radius {
            // Its quick build, or a reach that's changed: built to radius, worth the ring it adds, wanted once the drone
            // nears the edge of what's there
            let moved = built.away(t.soon);
            let (stake, needed_in) = if built.radius >= radius {
                (tunables.refresh * share(size, radius), 0.0)
            } else {
                (
                    py_max(share(size, radius) - share(size, py_max(built.radius - moved, 0.0)), 0.0),
                    cells_away(size, built.radius - t.margin - moved),
                )
            };
            due.push((stake, needed_in, level, radius, led, None));
            continue;
        }
        let ahead = lead(size, led);
        let moved = built.away([0, 1, 2].map(|k| t.soon[k] + ahead[k]));
        if moved > step {
            // Worth the share of the view it adds to what's still in reach of the last build round the drone, wanted
            // once the drone will be near its edge when it lands
            let stake = py_max(share(size, radius) - share(size, py_max(radius - moved, 0.0)), tunables.refresh * share(size, radius));
            due.push((stake, cells_away(size, radius - step - moved), level, radius, led, None));
        }
    }
    let mut rated: Vec<Due> = due
        .into_iter()
        .map(|(stake, needed_in, level, radius, led, at)| {
            let cost = if radius.is_infinite() { t.cost_whole * 1.0 } else { t.cost_cells * (radius * radius) };
            Due { priority: priority(stake, needed_in, t.wait, cost, tunables.urgency_time), level, radius, led, at }
        })
        .collect();
    // (Python's sorted(): stable, the earlier of equals first)
    rated.sort_by(|a, b| a.priority.partial_cmp(&b.priority).unwrap_or(std::cmp::Ordering::Equal));
    rated
}
