//! What a floor drawn through a lower resolution pass needs whatever it draws (the add-on's auto_resolution.py and the
//! Mandelbrot floor's lens): the share of the view's pixels to draw at, lowered while frames miss the display's refresh
//! (AutoResolution), and the lens the pass is taken through (lens()): the view's own on a screen, on a headset one wide
//! enough for both eyes, so a single pass, taken from between them, serves both. The sphere maps' node and the
//! Mandelbrot floor's (mandelbrot.rs) use these; only the sphere maps' ask for a headset's own count (headset()).

use crate::earth::{HEADSET_HALF_HEIGHT, HEADSET_TANGENTS};
use godot::classes::camera_3d::KeepAspect;
use godot::classes::{Camera3D, Viewport};
use godot::prelude::*;
use std::collections::VecDeque;
use std::time::Instant;

/// Auto resolution (the add-on's auto_resolution.py). A frame slower than MISSED_FRAME missed the display's refresh
/// (it took two, 33 ms at 60 Hz; flight jitters a few ms around 16.7 without missing any). MISSED_TO_LOWER of the last
/// RECENT_FRAMES lower the resolution a step (a lone hitch doesn't), and FAST_FRAMES_TO_RAISE in a row without a miss
/// raise it a step. A step up that turns out too slow doubles the wait before trying it again (up to
/// MAX_RAISE_WAIT), so a resolution on the edge doesn't pulse. Frames further apart than IN_FLIGHT seconds aren't
/// frames in a row.
const MISSED_FRAME: f64 = 0.025;
const RECENT_FRAMES: usize = 12;
const MISSED_TO_LOWER: usize = 2;
const FAST_FRAMES_TO_RAISE: usize = 60;
const MAX_RAISE_WAIT: usize = 480;
const RESOLUTION_STEP: f64 = 0.05;
const MIN_RESOLUTION: f64 = 0.2;
const IN_FLIGHT: f64 = 0.1;
/// A headset's. Its frames don't come a refresh or two apart as a screen's do: with the GPU full they come evenly, a
/// little slower than the display (56 a second of 72: 17.8 ms each, none of them a "missed frame" by a screen's
/// count, every one a judder of the whole view), and on a screen's numbers a dive sat there for good. So there the
/// frames of the last HEADSET_FRAMES (a second) are averaged: slower than the display's refresh by HEADSET_SLOW lowers
/// the resolution a step (a loop's one long frame is a seventieth of that second: it doesn't), and after
/// HEADSET_RAISE frames at the display's rate (within HEADSET_KEPT of it) it's raised a step, the wait doubling (up
/// to HEADSET_MAX_RAISE_WAIT) when a step up turns out one too far.
const HEADSET_FRAMES: usize = 72;
const HEADSET_SLOW: f64 = 1.04;
const HEADSET_KEPT: f64 = 1.02;
const HEADSET_RAISE: usize = 216;
const HEADSET_MAX_RAISE_WAIT: usize = 1728;

/// The share of the view's pixels, across and down, the floor is worked out at (the add-on's AutoResolution): it drops
/// a step while frames miss the display's refresh and comes back up once they've kept up for a while
pub(crate) struct AutoResolution {
    /// A multiple of RESOLUTION_STEP, up to the setting
    resolution: Option<f64>,
    fast_frames: usize,
    recent_missed: VecDeque<bool>,
    raise_wait: usize,
    /// The last step was up, so slowing down now means it was one too far
    raised: bool,
    last_draw: Option<Instant>,
    /// A headset's refresh interval (s), if it's one that's drawn to (headset())
    headset: Option<f64>,
    /// Frames since the resolution last changed, and the last frames' lengths (s) (a headset's)
    since_change: usize,
    intervals: VecDeque<f64>,
}

impl AutoResolution {
    pub(crate) fn new() -> AutoResolution {
        AutoResolution {
            resolution: None,
            fast_frames: 0,
            recent_missed: VecDeque::new(),
            raise_wait: FAST_FRAMES_TO_RAISE,
            raised: false,
            last_draw: None,
            headset: None,
            since_change: 0,
            intervals: VecDeque::new(),
        }
    }

    /// Drawn to a headset whose display refreshes so many times a second (None: a screen): its misses counted by
    /// that, and no missed frame put up with
    pub(crate) fn headset(&mut self, refresh: Option<f64>) {
        let interval = refresh.filter(|hz| *hz > 1.0).map(|hz| 1.0 / hz);
        if interval.is_some() != self.headset.is_some() {
            self.raise_wait = if interval.is_some() { HEADSET_RAISE } else { FAST_FRAMES_TO_RAISE };
            self.intervals.clear();
        }
        self.headset = interval;
    }

    /// The resolution to draw at now. top: the setting (the most it may draw at), on: whether it adjusts itself
    pub(crate) fn current(&mut self, top: f64, on: bool) -> f64 {
        let top = top.clamp(MIN_RESOLUTION, 1.0);
        if !on {
            return top;
        }
        if self.resolution.is_none_or(|resolution| resolution > top) {
            self.resolution = Some(top);
        }
        self.resolution.unwrap_or(top)
    }

    /// As a frame draws: only frames drawn one after another, as in flight, change the resolution
    pub(crate) fn drawn(&mut self, top: f64, on: bool) {
        let now = Instant::now();
        if let Some(last) = self.last_draw {
            let interval = (now - last).as_secs_f64();
            if interval < IN_FLIGHT && on {
                self.adjust(interval, top);
            }
        }
        self.last_draw = Some(now);
    }

    fn adjust(&mut self, interval: f64, top: f64) {
        let top = top.clamp(MIN_RESOLUTION, 1.0);
        let current = self.current(top, true);
        if let Some(refresh) = self.headset {
            if self.intervals.len() == HEADSET_FRAMES {
                self.intervals.pop_front();
            }
            self.intervals.push_back(interval);
            self.since_change += 1;
            if self.intervals.len() < HEADSET_FRAMES {
                return;
            }
            let mean = self.intervals.iter().sum::<f64>() / HEADSET_FRAMES as f64;
            if mean > HEADSET_SLOW * refresh && current > MIN_RESOLUTION {
                let lower = ((current - RESOLUTION_STEP) / RESOLUTION_STEP).round() * RESOLUTION_STEP;
                self.resolution = Some(lower.max(MIN_RESOLUTION));
                self.raise_wait = if self.raised { (self.raise_wait * 2).min(HEADSET_MAX_RAISE_WAIT) } else { HEADSET_RAISE };
                self.raised = false;
                // (half a second of the new share's frames before it's judged: a step at a time, but not a second each)
                self.intervals.drain(..HEADSET_FRAMES / 2);
                self.since_change = 0;
            } else if self.since_change >= self.raise_wait && mean <= HEADSET_KEPT * refresh && current < top {
                self.resolution = Some((current + RESOLUTION_STEP).min(top));
                self.raised = true;
                self.intervals.clear();
                self.since_change = 0;
            }
            return;
        }
        let missed = interval > MISSED_FRAME;
        if self.recent_missed.len() == RECENT_FRAMES {
            self.recent_missed.pop_front();
        }
        self.recent_missed.push_back(missed);
        self.fast_frames = if missed { 0 } else { self.fast_frames + 1 };
        if self.recent_missed.iter().filter(|missed| **missed).count() >= MISSED_TO_LOWER && current > MIN_RESOLUTION {
            let lower = ((current - RESOLUTION_STEP) / RESOLUTION_STEP).round() * RESOLUTION_STEP;
            self.resolution = Some(lower.max(MIN_RESOLUTION));
            self.raise_wait =
                if self.raised { (self.raise_wait * 2).min(MAX_RAISE_WAIT) } else { FAST_FRAMES_TO_RAISE };
            self.raised = false;
            self.recent_missed.clear();
            self.fast_frames = 0;
        } else if self.fast_frames >= self.raise_wait && current < top {
            self.resolution = Some((current + RESOLUTION_STEP).min(top));
            self.raised = true;
            self.fast_frames = 0;
        }
    }
}

/// A view's lens: the tangents of its half angles across and up, and its pixels to a unit of tangent
pub(crate) struct Lens {
    pub across: f64,
    pub up: f64,
    pub pixels: f64,
}

/// The lens of the view drawn to. A headset's (eye: its eye's pixels): wide enough for both eyes' sides (and the head
/// free to turn a little), its eye's pixels over the tangents they span (both as the Earth's view() takes them).
/// A screen's: its camera's, the viewport's pixels over it.
pub(crate) fn lens(viewport: &Gd<Viewport>, camera: &Gd<Camera3D>, eye: Option<Vector2>) -> Option<Lens> {
    if let Some(size) = eye {
        let (across, up) = HEADSET_TANGENTS;
        return (size.y >= 1.0).then(|| Lens { across, up, pixels: 0.5 * size.y as f64 / HEADSET_HALF_HEIGHT });
    }
    let size = viewport.get_visible_rect().size;
    if !(size.x >= 1.0 && size.y >= 1.0) {
        return None;
    }
    let (half, aspect) = ((0.5 * camera.get_fov() as f64).to_radians().tan(), (size.x / size.y) as f64);
    // (fly.gd keeps the lens's width: the field of view is across)
    let (across, up) =
        if camera.get_keep_aspect_mode() == KeepAspect::WIDTH { (half, half / aspect) } else { (half * aspect, half) };
    Some(Lens { across, up, pixels: 0.5 * size.y as f64 / up })
}
