//! A substitution map's kept levels (the add-on's surface_substitution State, as much of it as is its levels, with
//! kept_levels(), tiles(), kept(), want_tiles(), keep_copy() and let_go()): each level's tiles near where the drone
//! was ([`Kept`]), kept from build to build so a level is cut from the one above it once, not from the faces down
//! every time.
//!
//! A level here is never changed, only replaced (the tick and the builds' threads read them at once: each takes an
//! `Arc`). A build asks for its level's tiles ([`Levels::tiles`]): the kept level if it covers the build's window,
//! else cut from the finest kept level that does, with the levels between, each as wide as the builds asking for it
//! lately need ([`Levels::want_tiles`]: the floor's and the frames' builds share the levels). Two builds wanting a
//! level not kept yet cut it once: the second waits for the first's cut. The tick keeps the giant levels itself
//! ([`Levels::kept_levels`]: the tint reads them where it stands), and lets go of the levels finer than any drawn
//! ([`Levels::let_go`]).
//!
//! A level kept in another world (before a loop or a recenter) covers what it covered, placed in today's map
//! ([`crate::below::World::place_of`]); asked for, it's made today's ([`Kept::rebased`]) and kept as that.
//!
//! On a smooth chart any call may stop at what the chart needs given ([`Stop::Need`]): nothing is half done then,
//! and the call is made again.

use crate::below::{self, Below};
use crate::centers::centers;
use crate::chart::{Chart, V3};
use crate::faces::Faces;
use crate::keep::{self, FLOAT_N};
use crate::kept::{In, Kept};
use crate::mesh::Mesh;
use crate::rule::Rule;
use crate::settle::{py_max, py_min};
use crate::smooth::Stop;
use crate::tick::{Shrink, Under, surface_tile};
use std::collections::BTreeMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

/// A level's tiles are kept for a window this much wider than wanted, plus this many of its tiles
pub const SLACK: f64 = 1.5;
pub const SLACK_TILES: f64 = 2.0;
/// [`Levels::kept_levels`] asks this many levels coarser than the finest by default
pub const KEPT_ASKED: i64 = 48;
/// A build's need of a level's tiles is widened to the other builds' needs of it asked for within this long (s), as
/// far as this many times the wider of the two
pub const NEED_TIME: f64 = 0.5;
pub const NEED_MOST: f64 = 4.0;
/// How much a face may stretch a tile beyond the level's tile edge where the drone is, for the reach of a parent's
/// children past it
pub const PAD_STRETCH: f64 = 4.0;
/// A level is trimmed before it's split only if its children would be more than this many: trimming a few is more
/// work than it saves
pub const TRIM_MIN: usize = 4000;
/// A rule's map's faces split 2 x 2 a level of its world
pub(crate) const K: i64 = 2;
/// How many pairs of worlds' places are kept
const PLACES_KEPT: usize = 256;

/// What the levels read of a map, never changed in flight: its rule, mesh, chart and the point below's search, its
/// faces as the rule sees them, each mesh vertex's tile edge (the tick's), and how many times wider than wanted a
/// level may be before it's trimmed (the host's tunable, the one its builds are due by)
pub struct Map<'a> {
    pub rule: &'a Rule,
    pub mesh: &'a Mesh,
    pub chart: &'a Chart<'a>,
    pub search: &'a below::Search,
    pub faces: &'a Faces,
    pub corner_edges: &'a [f64],
    pub overbuilt: f64,
}

/// The world a level is asked for in: its text, the world, and its levels
#[derive(Clone, Copy)]
pub struct Here<'a> {
    pub text: &'a str,
    pub world: &'a below::World,
    pub levels: i64,
}

impl Here<'_> {
    fn within(&self) -> In<'_> {
        In { text: self.text, levels: self.levels, rho: self.world.rho }
    }
}

/// A level's tiles handed to a build ([`Levels::tiles`]): a level of its own, to trim and re-root, and the kept
/// level it's a copy of (for [`Levels::keep_copy`])
#[derive(Debug, Clone)]
pub struct Taken {
    pub level: Kept,
    source: Arc<Kept>,
}

/// What a build needs of a level's tiles: round where, out to how far, in which world's map units
#[derive(Debug, Clone)]
struct Need {
    world: String,
    center: V3,
    window: f64,
}

#[derive(Debug, Default)]
struct Inner {
    levels: BTreeMap<i64, Arc<Kept>>,
    /// Each level's builds' needs, by engine ("floor", "parts"): the latest, and when
    needs: BTreeMap<i64, BTreeMap<String, (Need, f64)>>,
    /// The levels being cut by a build, each with its cut's number
    cutting: BTreeMap<i64, u64>,
    cuts: u64,
    /// Where one world's map is in another's, by their texts (here, then)
    places: BTreeMap<(String, String), (V3, f64)>,
}

/// A map's kept levels (see the module's notes): shared by the tick and the builds' threads
#[derive(Debug, Default)]
pub struct Levels {
    inner: Mutex<Inner>,
    cut: Condvar,
}

/// A cut under way: its levels' marks go when it ends, however it ends, and those waiting for it are woken
struct Cutting<'a> {
    levels: &'a Levels,
    id: u64,
}

impl Drop for Cutting<'_> {
    fn drop(&mut self) {
        self.levels.lock().cutting.retain(|_, id| *id != self.id);
        self.levels.cut.notify_all();
    }
}

pub(crate) fn under(below: &Below) -> Under<'_> {
    Under { face: below.face, base: (&below.base.0, &below.base.1), d: below.d, height: below.height, foot: below.foot }
}

/// Level d's tile edge at a point below (map units)
fn tile(map: &Map, here: &Here, below: &Below, d: i64) -> f64 {
    surface_tile(map.mesh, map.corner_edges, &here.world.n, here.levels, here.world.rho, &under(below), &Shrink::Rule(map.rule), d)
}

/// The distance of two points as numpy's norm of their difference sums it (the squares left to right)
pub(crate) fn apart(a: V3, b: V3) -> f64 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// How wide a level is cut for a window wanted: SLACK times it, and SLACK_TILES of its tiles (no more than eight
/// windows: a giant level's tile is far past any window)
fn cut_window(map: &Map, here: &Here, below: &Below, d: i64, wanted: f64) -> f64 {
    wanted * SLACK + py_min(SLACK_TILES * tile(map, here, below, d), 8.0 * wanted)
}

/// Levels cut round `center` (the add-on's cut_levels()): `cuts` are (level, window) in order, each kept for its
/// window from the level above it (the one cut here before it, or `parents`' : in this world; level 0 from the
/// faces), and said to hold what its parent's tiles' children reach, no more. `below` is the point below `center`;
/// deep down the point as the faces within `centers_window` of it see it is worked out once for all the cuts.
/// Nothing given is changed.
pub fn cut_levels(
    map: &Map, here: &Here, below: &Below, parents: &BTreeMap<i64, Arc<Kept>>, cuts: &[(i64, f64)], center: V3, centers_window: f64,
) -> Result<BTreeMap<i64, Arc<Kept>>, Stop> {
    let rule = map.rule;
    let world = keep::World::of(here.world, map.chart, here.levels)?;
    let seen_from = if here.levels >= FLOAT_N { Some(centers(map.mesh, map.chart, map.faces, &world, &under(below), center, centers_window)?) } else { None };
    let nothing = BTreeMap::new();
    let seen = seen_from.as_ref().map_or(&nothing, |found| &found.seen);
    let within = here.within();
    let bad = |error: crate::level::BadTiles| Stop::Bad(error.0);
    let mut out: BTreeMap<i64, Arc<Kept>> = BTreeMap::new();
    for &(k, window) in cuts {
        let level = if k == 0 {
            // Shallow, the faces the window reaches; deep, those the point below is seen from, as they were placed
            let near = match &seen_from {
                Some(found) => found.order.clone(),
                None => map.faces.near(&world, center, window),
            };
            let mut level = Kept::zero(rule, &within, center, &map.faces.tiles, &near, !map.chart.flat()).map_err(bad)?;
            level.keep_near(rule, map.chart, map.faces, &world, seen, window, center)?;
            level
        } else {
            let source = out.get(&(k - 1)).or_else(|| parents.get(&(k - 1))).ok_or_else(|| Stop::Bad(format!("level {k} cut with no level above it")))?;
            // A parent kept far wider than this window (a coarse level the floor keeps out to the clip end) is cut
            // to what its children can reach first: they straddle it by its rule's pad at most (stretched faces
            // allowed for). Cut whole, a Darb-i Imam parent's 211 children a tile were made and thrown away, up to a
            // million a cut.
            let reach = window + PAD_STRETCH * rule.pad * tile(map, here, below, k - 1);
            let trimmed;
            let parent: &Kept = if source.tiles.len() * rule.most_children > TRIM_MIN && source.window > map.overbuilt * reach {
                let mut own = Kept::clone(source);
                own.keep_near(rule, map.chart, map.faces, &world, seen, reach, center)?;
                trimmed = own;
                &trimmed
            } else {
                source
            };
            let mut level = parent.below(rule, &within, center).map_err(bad)?;
            level.keep_near(rule, map.chart, map.faces, &world, seen, window, center)?;
            let held = source.window - apart(source.center, center);
            if held.is_finite() {
                level.window = py_min(level.window, held);
            }
            level
        };
        out.insert(k, Arc::new(level));
    }
    Ok(out)
}

impl Levels {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Level d as it's kept (in whatever world it was cut or last asked for in)
    pub fn get(&self, d: i64) -> Option<Arc<Kept>> {
        self.lock().levels.get(&d).cloned()
    }

    /// Every level kept
    pub fn all(&self) -> BTreeMap<i64, Arc<Kept>> {
        self.lock().levels.clone()
    }

    /// Where the map of the world of that text is in today's ([`below::World::place_of`]): worked out once a pair of
    /// worlds
    fn place(&self, map: &Map, here: &Here, text: &str) -> Result<(V3, f64), Stop> {
        if text == here.text {
            return Ok(([0.0; 3], 1.0));
        }
        let key = (here.text.to_owned(), text.to_owned());
        if let Some(&found) = self.lock().places.get(&key) {
            return Ok(found);
        }
        let (then, other) = below::World::from_text(text, here.world.rho, K, map.mesh).ok_or_else(|| Stop::Bad(format!("a world's text: {text}")))?;
        let found = here.world.place_of(map.chart, &other, K, here.levels, then)?;
        let mut inner = self.lock();
        if inner.places.len() >= PLACES_KEPT {
            inner.places.clear();
        }
        inner.places.insert(key, found);
        Ok(found)
    }

    /// Whether a level (kept in any world) covers `window` round `center` of today's map
    pub fn covers(&self, map: &Map, here: &Here, level: &Kept, center: V3, window: f64) -> Result<bool, Stop> {
        let (offset, scale) = self.place(map, here, &level.world)?;
        Ok(level.covers(offset, scale, center, window))
    }

    /// A kept level made today's, if it's another world's, and kept as that if it's still the one kept
    fn todays(&self, map: &Map, here: &Here, level: Arc<Kept>) -> Result<Arc<Kept>, Stop> {
        if level.world == here.text {
            return Ok(level);
        }
        let (offset, scale) = self.place(map, here, &level.world)?;
        let fresh = Arc::new(level.rebased(map.rule, &here.within(), offset, scale));
        let mut inner = self.lock();
        if inner.levels.get(&level.d).is_some_and(|kept| Arc::ptr_eq(kept, &level)) {
            inner.levels.insert(level.d, Arc::clone(&fresh));
        }
        Ok(fresh)
    }

    /// Level d as kept, in today's world (the add-on's parent_of(), and what its tint reads); None if it isn't kept
    pub fn level(&self, map: &Map, here: &Here, d: i64) -> Result<Option<Arc<Kept>>, Stop> {
        match self.get(d) {
            Some(level) => self.todays(map, here, level).map(Some),
            None => Ok(None),
        }
    }

    /// Kept level d if it covers `window` round `center` (map units, today's), in today's world, else None (the
    /// add-on's kept())
    pub fn kept(&self, map: &Map, here: &Here, d: i64, center: V3, window: f64) -> Result<Option<Arc<Kept>>, Stop> {
        let Some(level) = self.get(d) else { return Ok(None) };
        if !self.covers(map, here, &level, center, window)? {
            return Ok(None);
        }
        self.todays(map, here, level).map(Some)
    }

    /// Levels 0 to `finest`, each covering `need(d)` round `center` (map units), cut here and now (the add-on's
    /// kept_levels()): each that doesn't (or isn't kept yet) cut again from the one above it, which does by then
    /// (needs shrink down the levels). Every level from `lowest` (finest - KEPT_ASKED by default) is asked; coarser
    /// ones only up to the first that still covers (deep down there are a thousand and more). `below` is the point
    /// below the drone: a `center` that isn't its foot gets its own.
    ///
    /// Only for the levels read in the tick, the giant ones: the levels the builds draw are cut where they're built
    /// ([`Levels::tiles`]).
    #[allow(clippy::too_many_arguments)]
    pub fn kept_levels(&self, map: &Map, here: &Here, below: &Below, finest: i64, center: V3, need: &dyn Fn(i64) -> f64, lowest: Option<i64>) -> Result<(), Stop> {
        let lowest = match lowest {
            None => (finest - KEPT_ASKED).max(0),
            Some(lowest) => lowest.min(finest).max(0),
        };
        let covering = |k: i64| -> Result<bool, Stop> {
            match self.get(k) {
                Some(level) => self.covers(map, here, &level, center, need(k)),
                None => Ok(false),
            }
        };
        let mut now = Vec::new();
        for k in (0..lowest).rev() {
            if covering(k)? {
                break;
            }
            now.insert(0, k);
        }
        for k in lowest..=finest {
            if !covering(k)? {
                now.push(k);
            }
        }
        if now.is_empty() {
            return Ok(());
        }
        // The point below the cut's own center: deep down a level's tiles are kept round the point its faces see,
        // and said to be round the center given. Cut round where the drone will be from the point below it now, a
        // level said it held tiles it didn't, and every level cut from it came out empty.
        let rho = here.world.rho;
        let own;
        let cut_below = if (0..3).all(|k| center[k] == rho * below.foot[k]) {
            below
        } else {
            own = below::below(map.mesh, map.chart, map.search, here.world, center, None)?;
            &own
        };
        // One cut for them all, each from the one cut before it or the kept one above it
        let mut parents = BTreeMap::new();
        for &k in &now {
            if k > 0 && !now.contains(&(k - 1)) {
                let parent = self.level(map, here, k - 1)?.ok_or_else(|| Stop::Bad(format!("level {} isn't kept", k - 1)))?;
                parents.insert(k - 1, parent);
            }
        }
        let cuts: Vec<(i64, f64)> = now.iter().map(|&k| (k, cut_window(map, here, cut_below, k, need(k)))).collect();
        let cut = cut_levels(map, here, cut_below, &parents, &cuts, center, need(0) * SLACK * 2.0)?;
        self.lock().levels.extend(cut);
        Ok(())
    }

    /// The kept levels finer than `finest`, and what builds needed of them, let go
    pub fn let_go(&self, finest: i64) {
        let mut inner = self.lock();
        inner.levels.retain(|&k, _| k <= finest);
        inner.needs.retain(|&k, _| k <= finest);
    }

    /// A build of `engine`'s ("floor", "parts") round `center` out to `window` (map units of the world of that text)
    /// needs level d's tiles: for NEED_TIME from `now` (s), every cut of the level is that wide too
    pub fn want_tiles(&self, engine: &str, d: i64, world: &str, center: V3, window: f64, now: f64) {
        let need = Need { world: world.to_owned(), center, window };
        self.lock().needs.entry(d).or_default().insert(engine.to_owned(), (need, now));
    }

    /// How far round `center` (map units, today's) level d's tiles are wanted: `window`, or as far as the builds
    /// asking for the level lately need ([`Levels::want_tiles`])
    pub fn wanted_window(&self, map: &Map, here: &Here, d: i64, center: V3, window: f64, now: f64) -> Result<f64, Stop> {
        let lately: Vec<Need> = match self.lock().needs.get(&d) {
            Some(needs) => needs.values().filter(|(_, when)| now - when <= NEED_TIME).map(|(need, _)| need.clone()).collect(),
            None => Vec::new(),
        };
        let mut widest = window;
        for need in lately {
            let (offset, scale) = self.place(map, here, &need.world)?;
            let reach = scale * need.window;
            let far = apart([0, 1, 2].map(|k| offset[k] + scale * need.center[k]), center) + reach;
            if far.is_finite() {
                widest = py_max(widest, py_min(far, NEED_MOST * py_max(window, reach)));
            }
        }
        Ok(widest)
    }

    /// Level d's tiles covering `window` round `center` (map units, today's), as a level of its own for the caller
    /// to trim and re-root (the add-on's tiles()): the kept level's, or cut from the finest kept level that covers
    /// the window, with the levels between, each round `center` and as wide as the builds asking for it lately need
    /// (`now`: the time, s, as [`Levels::want_tiles`] was told it), and kept for the next build. A level being cut
    /// by another build is waited for. Levels apart are cut at once: nothing is locked while a cut is worked out.
    pub fn tiles(&self, map: &Map, here: &Here, d: i64, center: V3, window: f64, now: f64) -> Result<Taken, Stop> {
        self.tiles_by(map, here, d, center, window, now, true)
    }

    /// [`Levels::tiles`] for a build that doesn't wait for another's cut (the frames'): the level cut for its own
    /// window at once, beside whatever cut of it is under way, and kept unless a level that covers the window has
    /// been kept meanwhile. The floor's builds keep a level out to the clip end and the frames want a few cells of
    /// it round the drone: waiting for the floor's cut, a frames build stood idle a third of its time (the level
    /// builder's thread sampled through a dive on the smooth Darb torus, 10 December 2026), and following that flight
    /// again the frames' finest level was behind the drone twice as long as with the builds cutting their own.
    pub fn tiles_apart(&self, map: &Map, here: &Here, d: i64, center: V3, window: f64, now: f64) -> Result<Taken, Stop> {
        self.tiles_by(map, here, d, center, window, now, false)
    }

    #[allow(clippy::too_many_arguments)]
    fn tiles_by(&self, map: &Map, here: &Here, d: i64, center: V3, window: f64, now: f64, wait: bool) -> Result<Taken, Stop> {
        if d < 0 {
            return Err(Stop::Bad(format!("level {d}")));
        }
        let (k, parent, cutting) = loop {
            if let Some(found) = self.kept(map, here, d, center, window)? {
                return Ok(Taken { level: Kept::clone(&found), source: found });
            }
            let (mut k, mut parent) = (d - 1, None);
            while k >= 0 {
                parent = self.kept(map, here, k, center, window)?;
                if parent.is_some() {
                    break;
                }
                k -= 1;
            }
            if !wait {
                // (its own cut, marked nowhere: no build waits for it, and another's marks are left as they are)
                break (k, parent, None);
            }
            let mut inner = self.lock();
            if (k + 1..=d).any(|j| inner.cutting.contains_key(&j)) {
                // Another build's cut of one of these: once it's done, looked at afresh
                drop(self.cut.wait(inner).unwrap_or_else(|poisoned| poisoned.into_inner()));
                continue;
            }
            inner.cuts += 1;
            let id = inner.cuts;
            for j in k + 1..=d {
                inner.cutting.insert(j, id);
            }
            break (k, parent, Some(Cutting { levels: self, id }));
        };
        // Each level cut as wide as it's wanted, and as any finer one cut from it (its children reach only as far)
        let mut windows = BTreeMap::new();
        let mut widest = window;
        for j in (k + 1..=d).rev() {
            widest = py_max(widest, if wait { self.wanted_window(map, here, j, center, window, now)? } else { window });
            windows.insert(j, widest);
        }
        let below = below::below(map.mesh, map.chart, map.search, here.world, center, None)?;
        let cuts: Vec<(i64, f64)> = (k + 1..=d).map(|j| (j, cut_window(map, here, &below, j, windows[&j]))).collect();
        let parents: BTreeMap<i64, Arc<Kept>> = parent.into_iter().map(|parent| (k, parent)).collect();
        let cut = cut_levels(map, here, &below, &parents, &cuts, center, widest * SLACK * 2.0)?;
        let found = Arc::clone(&cut[&d]);
        if wait {
            self.lock().levels.extend(cut);
        } else {
            // (a level another build kept meanwhile that covers this window stays: it's the wider one)
            for (j, level) in cut {
                let covered = match self.get(j) {
                    Some(kept) => self.covers(map, here, &kept, center, windows[&j])?,
                    None => false,
                };
                if !covered {
                    self.lock().levels.insert(j, level);
                }
            }
        }
        drop(cutting);
        Ok(Taken { level: Kept::clone(&found), source: found })
    }

    /// A build's copy of a kept level, re-rooted and its roots placed (exactly, deep down), kept in the level's
    /// place if it still holds what it was copied from (not trimmed) and that's still the level kept: the same
    /// tiles, worked out once. Thrown away, every coarse build re-rooted its copy and placed its roots again.
    pub fn keep_copy(&self, taken: Taken) {
        let Taken { level, source } = taken;
        if level.window < source.window || level.tiles.len() != source.tiles.len() {
            return;
        }
        let mut inner = self.lock();
        if inner.levels.get(&level.d).is_some_and(|kept| Arc::ptr_eq(kept, &source)) {
            inner.levels.insert(level.d, Arc::new(level));
        }
    }
}
