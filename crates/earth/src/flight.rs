//! What the flight asks of the Earth's tiles (the add-on's sphere.py with 3D tiles): the ground under the drone, the
//! valley level auto scale measures its height over, and the floor that holds it off the ground.
//!
//! Auto scale measures the drone's height alone, over the valley it's in (base_height()): measured to the nearest
//! ground, the drone slowed down for every mountain it came near, and crawled over their tops, where it should skim
//! them fast, slow down only into the valleys, and launch off the slopes like ramps. It doesn't jump, either, as a
//! finer tile's ground comes in or a cliff's edge goes by.
//!
//! The floor (floor_move()) is the lens clip's reach over the ground, which grows with the drone: over the mountains,
//! where it's big for how near the ground is, it skims their tops further up, and on the valley's floor it comes down
//! close. Flown into the floor at a slant, what's left of the flight is its part along it, so the drone glides along
//! the ground, up and down slopes and along cliffs.

use crate::geo::{V3, across, add, dot, length, sub, times, up_and_height};
use crate::tileset::Tileset;
use std::time::Instant;

/// base_height()'s least, meters: where dives end, the drone held a floor over the valley's floor as for this height
pub const BASE_LEAST: f64 = 10.0;
/// follow_base(): the rings looked down from (shares of the reach), the rays on each and how many a tick, how long the
/// level takes to ease most of the way (seconds, the time constant), and a gap after which a flight starts over
const VALLEY_RINGS: [f64; 3] = [0.25, 0.5, 1.0];
const VALLEY_RAYS: usize = 8;
const VALLEY_PER_TICK: usize = 1;
const BASE_EASE: f64 = 1.0;
const BASE_STALE: f64 = 1.0;
/// The floor's most, a share of the drone's height over the valley level: held there, the drone is at most as far
/// over the ground as the ground is over the valley level
const FLOOR_MOST: f64 = 0.5;
/// floor_move()'s passes at most, and how far within the floor counts as on it (a share of it: float64's rounding)
const FLOOR_PASSES: usize = 4;
const FLOOR_TOLERANCE: f64 = 1e-6;
/// The share of the nearest ground's distance that finer tiles may have moved it by since it was measured
const FLOOR_SLACK: f64 = 0.1;
/// floor_move() looks for the nearest ground again only once the drone may be within this many floors of it
const FLOOR_CLEAR: f64 = 2.0;
/// surface_distance() searches again once the point has moved this share of the distance, or after this many seconds
const NEAREST_MOVE: f64 = 0.05;
const NEAREST_AGE: f64 = 0.1;
/// The flight's measure of the drone's distance to the ground is taken while it's no older than this (seconds)
pub const NEAREST_FRESH: f64 = 0.5;
/// How near the last search's point a point is the same place, as a share of its height over the ground
const GROUND_SAME: f64 = 1.0e-6;

/// The Earth's settings a map carries (the add-on's sphere settings): the lowest valley level, meters over the
/// ellipsoid (the Dead Sea's shore); how far around the drone the valley level is looked for, as a share of its height
/// over the lowest (0: the lowest everywhere); and the floor, a share of the lens clip's reach (0: none)
#[derive(Debug, Clone, Copy)]
pub struct Settings {
    pub base: f64,
    pub valley: f64,
    pub floor: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { base: -430.0, valley: 2.0, floor: 1.1 }
    }
}

/// surface_distance()'s last search: when, from where, how far, and the nearest point found
#[derive(Debug, Clone, Copy)]
struct Nearest {
    made: f64,
    point: V3,
    distance: f64,
    contact: Option<V3>,
}

/// follow_base()'s state: the valley level, the level it eases toward (meters over the ellipsoid), the lowest ground
/// of the round of points so far, the round's next point, and the tick's time
#[derive(Debug, Clone, Copy)]
struct Base {
    base: f64,
    target: f64,
    round_low: Option<f64>,
    index: usize,
    at: f64,
}

pub struct Ground {
    pub settings: Settings,
    started: Instant,
    nearest: Option<Nearest>,
    base: Option<Base>,
    /// ground_height()'s last search: the selection and the tiles' changes it was made in, the point, and the way down
    /// to the ground
    last: Option<((i64, u64), V3, Option<f64>)>,
}

/// The shortest move x with normals[i] . x >= bounds[i] for every i (normals unit): the nearest place off a few
/// planes at once. The constraints it rests on are a subset (at most 3 in 3D), where x is a combination of their
/// normals with no negative weight: tried in turn, the shortest that keeps every constraint.
pub fn off_planes(normals: &[V3], bounds: &[f64]) -> V3 {
    if bounds.iter().all(|b| *b <= 0.0) {
        return [0.0; 3];
    }
    let count = bounds.len();
    let most = bounds.iter().fold(0.0f64, |m, b| m.max(b.abs()));
    let keeps = |x: V3| (0..count).all(|i| dot(normals[i], x) >= bounds[i] - FLOOR_TOLERANCE * most);
    let mut subsets: Vec<Vec<usize>> = Vec::new();
    for a in 0..count {
        subsets.push(vec![a]);
    }
    for a in 0..count {
        for b in a + 1..count {
            subsets.push(vec![a, b]);
        }
    }
    for a in 0..count {
        for b in a + 1..count {
            for c in b + 1..count {
                subsets.push(vec![a, b, c]);
            }
        }
    }
    let mut best: Option<V3> = None;
    let mut size = 1;
    for subset in &subsets {
        if subset.len() > size {
            if best.is_some() {
                break;
            }
            size = subset.len();
        }
        let k = subset.len();
        // N N^T w = b, by elimination
        let mut m = [[0.0f64; 4]; 3];
        for i in 0..k {
            for j in 0..k {
                m[i][j] = dot(normals[subset[i]], normals[subset[j]]);
            }
            m[i][k] = bounds[subset[i]];
        }
        let mut singular = false;
        for col in 0..k {
            let pivot = (col..k).max_by(|a, b| m[*a][col].abs().partial_cmp(&m[*b][col].abs()).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or(col);
            if m[pivot][col].abs() < 1e-12 {
                singular = true;
                break;
            }
            m.swap(col, pivot);
            for row in 0..k {
                if row != col {
                    let f = m[row][col] / m[col][col];
                    for j in col..=k {
                        m[row][j] -= f * m[col][j];
                    }
                }
            }
        }
        if singular {
            continue;
        }
        let weights: Vec<f64> = (0..k).map(|i| m[i][k] / m[i][i]).collect();
        if weights.iter().any(|w| *w < 0.0) {
            continue;
        }
        let mut x = [0.0; 3];
        for i in 0..k {
            x = add(x, times(normals[subset[i]], weights[i]));
        }
        if keeps(x) && best.is_none_or(|b| dot(x, x) < dot(b, b)) {
            best = Some(x);
        }
    }
    // No subset keeps them all (planes facing each other across a gap narrower than the floor): out of the last one
    best.unwrap_or_else(|| times(normals[count - 1], bounds[count - 1]))
}

impl Ground {
    pub fn new(settings: Settings) -> Ground {
        Ground { settings, started: Instant::now(), nearest: None, base: None, last: None }
    }

    fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    /// How far a point (ECEF meters) is above the ground of the tiles selected last, straight down (meters; negative
    /// under it), or None where no tile is loaded under it
    pub fn ground_height(&mut self, tiles: &mut Tileset, point: V3) -> Option<f64> {
        let state = (tiles.latest()?.number, tiles.loaded);
        // The same place as last time, to a rounding: a step asks several times from the same place
        if let Some((kept, at, Some(t))) = self.last
            && kept == state
            && length(sub(point, at)) < GROUND_SAME * t.abs()
        {
            return Some(t);
        }
        let down = times(up_and_height(point).0, -1.0);
        let t = tiles
            .ground(point, down)
            // In a hole (a tile not in yet): the ground of the tile standing in for it, which is what's drawn there
            .or_else(|| tiles.hole_ground(point, down))
            // Off the selection's ground (flown off it since): the finest tile loaded there. None, and auto scale
            // measured to sea level, kilometers below the Alps' ground.
            .or_else(|| tiles.loaded_ground(point, down, None));
        self.last = Some((state, point, t));
        t
    }

    /// How far a point is from the nearest point of the ground of the tiles selected last (meters): no further than
    /// the ground straight down (ground_height()), negative under it, None where no tile is under it. What the floor,
    /// the Altitude readout and the ground the tiles select around the drone measure: straight down, the ground jumps
    /// at every cliff's edge. The search is made again only once the point has moved NEAREST_MOVE of the distance or
    /// NEAREST_AGE seconds have passed; until then, the distance is to the nearest point found last (a second-order
    /// error: exact while it stays the nearest), never more than straight down.
    pub fn surface_distance(&mut self, tiles: &mut Tileset, point: V3) -> Option<f64> {
        let ground = self.ground_height(tiles, point)?;
        if ground <= 0.0 {
            return Some(ground);
        }
        let now = self.now();
        if let Some(last) = self.nearest
            && now - last.made < NEAREST_AGE
            && length(sub(point, last.point)) < NEAREST_MOVE * last.distance
        {
            return Some(last.contact.map_or(ground, |c| ground.min(length(sub(point, c)))));
        }
        // No further than the nearest point found last, if it's still there: beside a cliff, high over the valley
        // floor, the search within the distance straight down measured thousands of triangles
        let mut found = None;
        if let Some(contact) = self.nearest.and_then(|n| n.contact) {
            found = tiles.nearest_ground(point, length(sub(point, contact)) * (1.0 + 1e-9));
        }
        if found.is_none() {
            found = tiles.nearest_ground(point, ground);
        }
        let d = found.map_or(ground, |f| f.0.min(ground));
        self.nearest = Some(Nearest { made: now, point, distance: d, contact: found.map(|f| f.1) });
        Some(d)
    }

    /// The flight's last measure of the drone's distance to the ground (meters), if it's fresh
    pub fn measured(&self) -> Option<f64> {
        self.nearest.filter(|n| self.now() - n.made < NEAREST_FRESH).map(|n| n.distance)
    }

    /// The valley level auto scale measures the drone's height over, meters over the ellipsoid: the lowest until the
    /// drone has flown
    pub fn base(&self) -> f64 {
        self.base.map_or(self.settings.base, |b| b.base)
    }

    /// How far a point is over the valley level, at least BASE_LEAST meters: the height auto scale measures
    pub fn base_height(&self, point: V3) -> f64 {
        (up_and_height(point).1 - self.base()).max(BASE_LEAST)
    }

    /// The lowest ground (meters over the ellipsoid) of the loaded tiles straight down from points around point, on
    /// rings out to reach meters across the planet's surface (samples: which of them, numbered ring by ring), or None
    /// where none's loaded. The finest tile loaded at each, in view or not: behind the drone, the valley it came from
    /// is still loaded.
    fn valley_ground(&self, tiles: &mut Tileset, point: V3, reach: f64, samples: std::ops::Range<usize>) -> Option<f64> {
        let up = up_and_height(point).0;
        let (side, other) = across(up);
        let among = tiles.loaded_around(point, VALLEY_RINGS[VALLEY_RINGS.len() - 1] * reach);
        let mut lowest: Option<f64> = None;
        for sample in samples {
            let (ring, k) = (sample / VALLEY_RAYS, sample % VALLEY_RAYS);
            let angle = (k as f64 + 0.5 * (ring % 2) as f64) * std::f64::consts::TAU / VALLEY_RAYS as f64;
            let out = VALLEY_RINGS[ring] * reach;
            let q = add(point, add(times(side, out * angle.cos()), times(other, out * angle.sin())));
            let (up_q, h_q) = up_and_height(q);
            if let Some(t) = tiles.loaded_ground(q, times(up_q, -1.0), Some(&among)) {
                let h = h_q - t;
                lowest = Some(lowest.map_or(h, |l: f64| l.min(h)));
            }
        }
        lowest
    }

    /// Once a tick, the valley level under a drone camera at point: the lowest ground around it, within the valley
    /// setting's share of its height over the lowest level, never under that nor over the ground straight below the
    /// drone. On a ridge that takes in the valleys beside it, so the drone's height is over the valley, not the
    /// ridge, and over a city it's the streets' level. Looked for at a point a tick, a round of them giving the level
    /// to ease toward over BASE_EASE seconds, so a lower valley come into reach grows the drone smoothly; dropped to
    /// the ground straight below at once, though, so flown off an edge whose lower ground wasn't in reach yet, the
    /// drone isn't measured as under the valley level and shrunk to BASE_LEAST.
    pub fn follow_base(&mut self, tiles: &mut Tileset, point: V3) {
        let lowest = self.settings.base;
        let share = self.settings.valley;
        let now = self.now();
        if share <= 0.0 || !tiles.has_tiles() {
            self.base = Some(Base { base: lowest, target: lowest, round_low: None, index: 0, at: now });
            return;
        }
        let altitude = up_and_height(point).1;
        let below = self.ground_height(tiles, point).map(|ground| altitude - ground);
        let reach = share * (altitude - lowest).max(BASE_LEAST);
        let count = VALLEY_RINGS.len() * VALLEY_RAYS;
        let least = |a: Option<f64>, b: Option<f64>| match (a, b) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let Some(kept) = self.base.filter(|k| now - k.at <= BASE_STALE) else {
            // A flight starting, or one long after the last: the level where the drone is now, all at once, not eased
            // from where it was
            let found = self.valley_ground(tiles, point, reach, 0..count);
            let level = least(found, below).map_or(lowest, |low| lowest.max(low));
            self.base = Some(Base { base: level, target: level, round_low: None, index: 0, at: now });
            return;
        };
        let Base { mut base, mut target, mut round_low, mut index, at } = kept;
        let found = self.valley_ground(tiles, point, reach, index..(index + VALLEY_PER_TICK).min(count));
        round_low = least(round_low, found);
        index += VALLEY_PER_TICK;
        if index >= count {
            if let Some(low) = least(round_low, below) {
                target = lowest.max(low);
            }
            (round_low, index) = (None, 0);
        }
        base += (target - base) * (1.0 - (-(now - at) / BASE_EASE).exp());
        if let Some(below) = below {
            base = base.min(lowest.max(below));
        }
        self.base = Some(Base { base, target, round_low, index, at: now });
    }

    /// The floor over the tiles' ground for a drone at point, meters: the floor setting's share of how far the
    /// drone camera's lens clip reaches (clip_reach, meters), no more than FLOOR_MOST of its height over the valley
    /// level: auto scale grows the drone as the floor lifts it, and the floor with it, so a drone whose floor reached
    /// its height would be lifted ever higher, never coming to rest
    pub fn floor_of(&self, point: V3, clip_reach: f64) -> f64 {
        (self.settings.floor.max(0.0) * clip_reach).min(FLOOR_MOST * self.base_height(point))
    }

    /// The move (meters) that takes a drone camera at point out of the floor over the tiles' ground, or None if it
    /// isn't in it. The least move out. Each pass finds the ground's nearest point and holds the drone a floor off the
    /// plane through it, square to the way out (from under the ground, the way out through that point; straight up
    /// where none is drawn near), and the move is to the nearest place off all the passes' planes at once
    /// (off_planes()). In a crease, out of one slope is into the other: pushed out of one at a time, the drone shook.
    pub fn floor_move(&mut self, tiles: &mut Tileset, end: V3, clip_reach: f64) -> Option<V3> {
        let floor = self.floor_of(end, clip_reach);
        if floor <= 0.0 || tiles.latest().is_none() {
            return None;
        }
        // The planes, as n.move >= b for the move from end (meters, small: no cancellation against the planet's
        // radius)
        let (mut normals, mut bounds): (Vec<V3>, Vec<f64>) = (Vec::new(), Vec::new());
        let mut movement = [0.0; 3];
        let mut contact = None;
        for _ in 0..FLOOR_PASSES {
            let point = add(end, movement);
            let Some(ground) = self.ground_height(tiles, point) else { break };
            let up = up_and_height(point).0;
            let (out, depth, nearest);
            if ground >= 0.0 {
                // Far over it by the nearest ground measured last, it isn't searched for again until the drone may be
                // within FLOOR_CLEAR floors of it, or NEAREST_FRESH s on
                let now = self.now();
                let clear = |last: &Nearest, floors: f64| {
                    (1.0 - FLOOR_SLACK) * last.distance - length(sub(point, last.point)) > floors * floor
                };
                if ground > floor
                    && let Some(last) = &self.nearest
                    && now - last.made < NEAREST_FRESH
                    && clear(last, FLOOR_CLEAR)
                {
                    break;
                }
                // Nothing's within the floor if the nearest ground found last was further than the floor and the way
                // flown since, with FLOOR_SLACK of it for finer tiles come in since
                if ground > floor {
                    self.surface_distance(tiles, point);
                }
                if ground > floor
                    && let Some(last) = &self.nearest
                    && clear(last, 1.0)
                {
                    break;
                }
                // The nearest ground can be beside it (a slope, a cliff), no further than straight down
                let found = tiles.nearest_ground(point, ground.min(floor));
                let d = found.map_or(ground.min(floor), |f| f.0);
                if d >= floor * (1.0 - FLOOR_TOLERANCE) {
                    break;
                }
                nearest = found.map(|f| f.1);
                out = match nearest {
                    Some(q) if d > 0.0 => times(sub(point, q), 1.0 / d),
                    _ => up,
                };
                depth = floor - d;
            } else {
                let found = tiles.nearest_ground(point, -ground);
                let d = found.map_or(-ground, |f| f.0);
                nearest = found.map(|f| f.1);
                out = match nearest {
                    Some(q) if d > 0.0 => times(sub(q, point), 1.0 / d),
                    _ => up,
                };
                depth = floor + d;
            }
            // Off the plane by the floor: out . (end + move - point) >= depth
            normals.push(out);
            bounds.push(depth + dot(out, movement));
            movement = off_planes(&normals, &bounds);
            contact = nearest;
        }
        if movement == [0.0; 3] {
            return None;
        }
        if contact.is_some() {
            // The next measure of the ground from the point the floor holds the drone off, so the two agree
            self.nearest = Some(Nearest { made: self.now(), point: add(end, movement), distance: floor, contact });
        }
        Some(movement)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planes() {
        // Out of one plane: straight along its normal
        let x = off_planes(&[[0.0, 0.0, 1.0]], &[2.0]);
        assert!((x[2] - 2.0).abs() < 1e-12 && x[0] == 0.0);
        // A crease of two slopes at right angles: out of both at once
        let s = 0.5f64.sqrt();
        let x = off_planes(&[[s, 0.0, s], [-s, 0.0, s]], &[1.0, 1.0]);
        assert!(x[0].abs() < 1e-12 && (x[2] - 2.0f64.sqrt()).abs() < 1e-12);
        // One already kept: only the other counts
        let x = off_planes(&[[0.0, 0.0, 1.0], [1.0, 0.0, 0.0]], &[1.0, -5.0]);
        assert!((x[2] - 1.0).abs() < 1e-12 && x[0].abs() < 1e-12);
        assert_eq!(off_planes(&[[0.0, 0.0, 1.0]], &[-1.0]), [0.0; 3]);
    }
}
