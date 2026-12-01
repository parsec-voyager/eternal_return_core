//! A map's drone over its surface, for building ahead of it (the add-on's schedule.Motion and Costs): the point below's
//! velocity, smoothed in the drone's heights a second (a dive with auto scale shrinks the drone several times a second
//! and a loop makes map units 8 times bigger, while its speed in heights holds); how fast its height changes (the
//! descent); how long each engine's builds take to land, which says how far ahead to build; and what each kind of
//! build takes of the workers' time. Its arithmetic is numpy's, term for term: a step to the bit with the add-on's.

use std::collections::BTreeMap;

use crate::chart::V3;

/// The speed over the surface is smoothed over this long (s)
pub const MOTION_TIME: f64 = 0.2;
/// A build's wait until one is measured, and at most (s)
pub const LATENCY_FIRST: f64 = 0.1;
pub const LATENCY_MOST: f64 = 0.5;
/// Asked again for the same point this soon, it's the same tick's (s)
pub const SAME_TICK: f64 = 0.25;
/// A cost guess for a kind never measured (s a unit)
pub const COST_FIRST: f64 = 0.03;

/// What builds of each kind take of the workers' time, a unit, smoothed
#[derive(Debug, Clone, Default)]
pub struct Costs {
    /// Each kind's seconds a unit
    pub per: BTreeMap<String, f64>,
}

impl Costs {
    pub fn guess(&self, kind: &str, units: f64, first: f64) -> f64 {
        self.per.get(kind).copied().unwrap_or(first) * units
    }

    /// A build of a kind took seconds for units of it (none measured, or no units: nothing learned)
    pub fn took(&mut self, kind: &str, seconds: Option<f64>, units: f64) {
        // (Not "<=": a NaN units learns nothing)
        #[allow(clippy::neg_cmp_op_on_partial_ord)]
        let Some(seconds) = seconds.filter(|_| units > 0.0) else { return };
        let each = seconds / units;
        let now = match self.per.get(kind) {
            Some(&was) => was + 0.2 * (each - was),
            None => each,
        };
        self.per.insert(kind.to_string(), now);
    }
}

/// The last point below asked about: the world it was of (its text), the point (that world's map units), when, its
/// velocity in drone heights a second, and the drone's height then
#[derive(Debug, Clone)]
pub struct Last {
    pub world: String,
    pub point: V3,
    pub when: f64,
    pub relative: V3,
    pub h: f64,
}

/// A map's drone over its surface: the point below's velocity ([`Motion::velocity`]), the descent, each engine's
/// builds' latency and the costs of each kind of build
#[derive(Debug, Clone, Default)]
pub struct Motion {
    pub last: Option<Last>,
    pub latency: BTreeMap<String, f64>,
    /// d(ln h) / dt, smoothed over MOTION_TIME: below 0 diving, above climbing
    pub descent: f64,
    pub costs: Costs,
}

impl Motion {
    /// The point below's velocity over the surface (map units of this world a second), smoothed over MOTION_TIME in
    /// the drone's heights (h) a second: world is this world's text and point the point below in its map units, now
    /// the time (s), enabled whether builds go to worker threads (none: zero); placed(last) puts the last point's
    /// world's map in this one's ((offset, scale): where its origin is here, how much bigger its units are), asked
    /// only when the last point was another world's. Asked again in the same tick for the same point, the same answer.
    pub fn velocity(&mut self, world: &str, point: V3, h: f64, now: f64, enabled: bool, placed: impl FnOnce(&Last) -> (V3, f64)) -> V3 {
        if let Some(last) = &self.last {
            if last.world == world && now - last.when < SAME_TICK && last.point == point {
                return scaled(last.relative, h);
            }
        }
        let mut relative = [0.0; 3];
        let mut descent = 0.0;
        if let (true, Some(last)) = (enabled, &self.last) {
            let (offset, scale) = if last.world == world { ([0.0; 3], 1.0) } else { placed(last) };
            let dt = now - last.when;
            if dt <= 0.0 {
                (relative, descent) = (last.relative, self.descent);
            } else if dt < 4.0 * MOTION_TIME {
                let share = (dt / MOTION_TIME).min(1.0);
                let then_h = last.h * scale;
                let per = dt * (last.h * scale * h).sqrt();
                let before = last.relative;
                relative = [0, 1, 2].map(|k| {
                    let seen = (point[k] - (offset[k] + scale * last.point[k])) / per;
                    before[k] + (seen - before[k]) * share
                });
                let ratio = if then_h > 0.0 { h / then_h } else { f64::INFINITY };
                if !relative.iter().all(|x| x.is_finite()) {
                    relative = [0.0; 3];
                }
                if 0.0 < ratio && ratio < f64::INFINITY {
                    descent = self.descent + (ratio.ln() / dt - self.descent) * share;
                }
            }
        }
        self.descent = descent;
        self.last = Some(Last { world: world.to_string(), point, when: now, relative, h });
        scaled(relative, h)
    }

    /// How long a build of an engine's asked for now will take to be taken, as far as building ahead goes (s)
    pub fn wait(&self, engine: &str) -> f64 {
        self.latency.get(engine).copied().unwrap_or(LATENCY_FIRST).min(LATENCY_MOST)
    }

    /// How far the drone flies in seconds from now, in seconds of its velocity now: its speed in heights holds, so in
    /// map units it goes with its height, e^(descent t)
    pub fn travel(&self, seconds: f64) -> f64 {
        let x = self.descent * seconds;
        if x.abs() > 1e-9 { seconds * x.exp_m1() / x } else { seconds }
    }

    /// A build of an engine's was taken seconds after it was asked for
    pub fn took(&mut self, engine: &str, seconds: f64) {
        let latency = self.latency.get(engine).copied().unwrap_or(LATENCY_FIRST);
        self.latency.insert(engine.to_string(), latency + 0.2 * (seconds - latency));
    }
}

fn scaled(v: V3, h: f64) -> V3 {
    [v[0] * h, v[1] * h, v[2] * h]
}
