//! The drone's scaling features (the add-on's flight.py FlightFeatures, their scaling part): what the brake, auto
//! scale, the scale and zoom controls and lens clip do to the drone, in the add-on's order, applied to the drone's pose
//! (where its camera is, which way it's turned, how big it is) in f64. Each feature reads what the one before left and
//! the host writes the pose once a frame: one rounding into a float32 host, the camera read off the pose, not worked
//! out again.
//!
//! The physics steps in fixed STEPs (the add-on's 0.01 s tick) whatever the host's frame rate, so the drone flies the
//! same on a 60 Hz screen and a 120 Hz headset; the host shows the pose between the last two steps (shown()). Each step
//! measures the selected object once (the host's measure, after the physics moved the drone) and carries that through
//! its own moves, which scale about the camera or the pivot and so change the distance by a known factor; only a zoom
//! toward a surface (the Mesh setting) measures again. The features have no scale limit or loop of their own: a float64
//! host needs neither (min_scale and max_scale are settings, a float32 host's).

use crate::physics::{Commands, DroneParams, DroneState, Quat, Vec3, step};

/// The fixed step (s): the add-on's tick
pub const STEP: f64 = 0.01;
/// At most this long a frame is stepped (s): a long gap (the computer asleep) isn't flown as one huge stretch
pub const MOST_FRAME: f64 = 0.1;
/// Auto scale shrinks the drone within a clip start of what it measures to, and the scale control (Bounded) grows it
/// only until that's a clip start away, this share short of it
pub const GROWTH_BUFFER: f64 = 0.01;
/// Lens clip (Bounded) keeps the clip start this share short of what auto scale measures to
const BOUNDED_BUFFER: f64 = 0.01;
/// The brake thickens the air up to this density (kg/m^3)
pub const MAX_DRAG: f64 = 33_000_000.0;

/// The drone's pose: where its camera is (world or map units), its orientation (the physics'), and its scale (world
/// units a drone meter)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub position: Vec3,
    pub orientation: Quat,
    pub scale: f64,
}

/// A frame's controls: the flight's commands (the rates' sticks_to_commands()), and the scale, zoom and lens clip
/// controls' factors a second and the brake's (each 1 at rest: convert_control())
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Controls {
    pub commands: Commands,
    pub scale: f64,
    pub zoom: f64,
    pub lens_clip: f64,
    pub brake: f64,
}

/// The scene's settings for the features: auto scale on; Bounded (the scale control grows the drone, and lens clip
/// pushes the clip start, only as far as what auto scale measures to allows); the default clip start (drone meters:
/// the lower bound); whether scaling and zooming scale the clip planes too; Auto Brake and its factor; the drone's
/// scale's limits (a float32 host's; 0 and infinity for none); and the physics (gravity: its strength toward what
/// auto scale measures to)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub auto_scale: bool,
    pub bounded: bool,
    pub default_clip_start: f64,
    pub scale_lens_clip: bool,
    pub scale_lens_clip_zoom: bool,
    pub auto_brake: bool,
    pub brake_factor: f64,
    pub min_scale: f64,
    pub max_scale: f64,
    pub physics: DroneParams,
    pub gravity: f64,
}

/// The selected object to the drone, as the host measures it: the point auto scale measures to and gravity pulls
/// toward (its origin; with the Mesh setting, the nearest point of its surface), whether that point stays put when the
/// drone moves (an origin does), the pivot zoom scales about (its origin), the nearest surface with how near the drone
/// may come to it (stop at surface), and which selection it is (another starts auto scale over)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target {
    pub point: Vec3,
    pub fixed: bool,
    pub pivot: Vec3,
    pub surface: Option<(Vec3, f64)>,
    pub selection: u64,
}

/// What a frame did: how many steps it flew, and the last step's distance to what auto scale measures to
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub steps: u32,
    pub distance: Option<f64>,
}

/// The features' state from step to step: the clip planes (world units), auto scale's reference distance and what it
/// still owes, the selection it's for, the brake's density, the time not yet stepped and the pose a step ago
#[derive(Debug, Clone)]
pub struct Features {
    pub clip_start: f64,
    pub clip_end: f64,
    reference: Option<f64>,
    remainder: f64,
    selection: Option<u64>,
    brake_density: Option<f64>,
    gravity_toward: Option<Vec3>,
    left: f64,
    before: Option<Pose>,
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn length(a: Vec3) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// A control's factor from its raw position (-1 to 1) as the add-on converts it (controls.convert_control()):
/// inverted, a one-way control's stick mapped to 0..1 (unless it's centered, whose lower half does nothing), the
/// deadzone cut out (the rest of the stick stretched over the whole range), and the factor raised to it
pub fn convert_control(raw: f64, invert: bool, one_way: bool, centered: bool, deadzone: f64, factor: f64) -> f64 {
    let mut x = if invert { -raw } else { raw };
    if one_way {
        if !centered {
            x = (x + 1.0) / 2.0;
        }
        x = x.clamp(0.0, 1.0);
    }
    if deadzone > 0.0 {
        x = if deadzone >= 1.0 || x.abs() <= deadzone {
            0.0
        } else {
            ((x.abs() - deadzone) / (1.0 - deadzone)).clamp(0.0, 1.0).copysign(x)
        };
    }
    factor.powf(x)
}

impl Features {
    /// The features at the start, the clip planes as the scene has them (world units at the drone's scale)
    pub fn new(clip_start: f64, clip_end: f64) -> Features {
        Features {
            clip_start,
            clip_end,
            reference: None,
            remainder: 1.0,
            selection: None,
            brake_density: None,
            gravity_toward: None,
            left: 0.0,
            before: None,
        }
    }

    /// The host's units made s times bigger (a surface map's loop): the clip planes, the distances and the pose a step
    /// ago with them (the host moves the pose itself)
    pub fn rescale(&mut self, s: f64, offset: Vec3) {
        self.clip_start *= s;
        self.clip_end *= s;
        self.reference = self.reference.map(|r| r * s);
        let moved = |p: Vec3| [offset[0] + s * p[0], offset[1] + s * p[1], offset[2] + s * p[2]];
        self.gravity_toward = self.gravity_toward.map(moved);
        if let Some(before) = self.before.as_mut() {
            before.position = moved(before.position);
            before.scale *= s;
        }
    }

    /// The pose moved by the host itself (not stepped: free flight, a jump): nothing to show between
    pub fn hold(&mut self) {
        self.before = None;
    }

    /// The pose to show now: between the last two steps, by how far the frame got toward the next (positions in a
    /// straight line, the scale by the same share of its ratio, the turn the shorter way round)
    pub fn shown(&self, pose: &Pose) -> Pose {
        let Some(before) = self.before else { return *pose };
        let t = (self.left / STEP).clamp(0.0, 1.0);
        let p = |k: usize| before.position[k] + (pose.position[k] - before.position[k]) * t;
        let (a, mut b) = (before.orientation, pose.orientation);
        if a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3] < 0.0 {
            b = [-b[0], -b[1], -b[2], -b[3]];
        }
        let q: Vec<f64> = (0..4).map(|k| a[k] + (b[k] - a[k]) * t).collect();
        let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
        let scale = if before.scale > 0.0 && pose.scale > 0.0 {
            before.scale * (pose.scale / before.scale).powf(t)
        } else {
            pose.scale
        };
        Pose { position: [p(0), p(1), p(2)], orientation: [q[0] / n, q[1] / n, q[2] / n, q[3] / n], scale }
    }

    /// A frame of dt (s): as many STEPs as it has time for, each the physics then the features (step()); measure(the
    /// camera's position) is the host's measure of the selected object (None: nothing selected)
    pub fn frame(
        &mut self,
        pose: &mut Pose,
        drone: &mut DroneState,
        controls: &Controls,
        settings: &Settings,
        dt: f64,
        measure: &mut dyn FnMut(Vec3) -> Option<Target>,
    ) -> Frame {
        self.left += dt.clamp(0.0, MOST_FRAME);
        let mut frame = Frame { steps: 0, distance: None };
        while self.left >= STEP {
            self.left -= STEP;
            self.before = Some(*pose);
            frame.distance = self.step(pose, drone, controls, settings, measure);
            frame.steps += 1;
        }
        frame
    }

    /// One STEP, in the add-on's order: the brake, the physics (gravity toward what auto scale measured last), the
    /// measure, stop at surface, auto scale, the scale control, zoom, lens clip. The distance to what auto scale
    /// measures to, if anything's selected.
    fn step(
        &mut self,
        pose: &mut Pose,
        drone: &mut DroneState,
        controls: &Controls,
        settings: &Settings,
        measure: &mut dyn FnMut(Vec3) -> Option<Target>,
    ) -> Option<f64> {
        let density = self.brake(controls, settings);
        let mut params = settings.physics;
        params.air_density = density;
        params.gravity = match self.gravity_toward {
            Some(toward) if settings.gravity != 0.0 => {
                let d = sub(toward, pose.position);
                let n = length(d);
                if n > 0.0 {
                    [
                        d[0] / n * settings.gravity.abs(),
                        d[1] / n * settings.gravity.abs(),
                        d[2] / n * settings.gravity.abs(),
                    ]
                } else {
                    [0.0; 3]
                }
            }
            _ => [0.0; 3],
        };
        let next = step(
            &DroneState { position: [0.0; 3], velocity: drone.velocity, orientation: pose.orientation },
            &controls.commands,
            &params,
            STEP,
        );
        for k in 0..3 {
            pose.position[k] += next.position[k] * pose.scale;
        }
        (drone.velocity, pose.orientation) = (next.velocity, next.orientation);
        let Some(mut target) = measure(pose.position) else {
            self.gravity_toward = None;
            self.reference = None;
            // The scale control works with nothing selected (unbounded); zoom and Bounded need something
            if controls.scale != 1.0 {
                self.scale_about(pose, controls.scale.powf(STEP), None, settings.scale_lens_clip, false, settings);
            }
            self.lens_clip(None, controls, settings, pose);
            return None;
        };
        // Stop at surface: no nearer the nearest surface than it allows
        if let Some((point, floor)) = target.surface {
            let away = sub(pose.position, point);
            let d = length(away);
            if d < floor {
                let out = if d > 0.0 { [away[0] / d, away[1] / d, away[2] / d] } else { [0.0, 0.0, 1.0] };
                pose.position = [point[0] + out[0] * floor, point[1] + out[1] * floor, point[2] + out[2] * floor];
                let v = drone.velocity;
                let into = v[0] * out[0] + v[1] * out[1] + v[2] * out[2];
                if into < 0.0 {
                    drone.velocity = [v[0] - into * out[0], v[1] - into * out[1], v[2] - into * out[2]];
                }
            }
        }
        if self.selection != Some(target.selection) {
            self.selection = Some(target.selection);
            self.reference = None;
            self.remainder = 1.0;
        }
        let mut distance = length(sub(pose.position, target.point));
        if settings.auto_scale {
            self.auto_scale(pose, distance, controls, settings);
        } else {
            // Turned back on, auto scale starts over from the distance then
            self.reference = None;
            self.remainder = 1.0;
        }
        if controls.scale != 1.0 {
            let mut factor = controls.scale.powf(STEP);
            let bounded = settings.bounded && (settings.auto_scale || controls.zoom != 1.0);
            if bounded && settings.auto_scale && factor > 1.0 {
                factor = factor.min(self.growth_room(distance, pose, settings));
            }
            // Scaling by hand changes the drone's scale for its distance: it applies to what auto scale still owes
            let held =
                self.scale_about(pose, factor * self.remainder, None, settings.scale_lens_clip, bounded, settings);
            self.remainder = self.owed(held, settings);
        }
        if controls.zoom != 1.0 {
            let factor = controls.zoom.powf(STEP);
            let applied = factor
                / self.scale_about(pose, factor, Some(target.pivot), settings.scale_lens_clip_zoom, false, settings);
            if target.fixed {
                distance *= applied;
            } else if let Some(again) = measure(pose.position) {
                // A surface moves relative to the camera as it zooms: measured again
                target = again;
                distance = length(sub(pose.position, target.point));
            }
            // Zooming moves the drone and its size alike: auto scale's reference goes with it
            self.reference = self.reference.map(|r| r * applied);
        }
        self.lens_clip(Some(distance), controls, settings, pose);
        self.gravity_toward = Some(target.point);
        Some(distance)
    }

    /// The air the drone flies in: thickened while it brakes (Auto Brake with the throttle at zero, or the brake
    /// control held), by (factor x 100) a second up to MAX_DRAG; the scene's own once it lets go
    fn brake(&mut self, controls: &Controls, settings: &Settings) -> f64 {
        let factor = if controls.commands.thrust == 0.0 {
            if settings.auto_brake {
                Some(settings.brake_factor)
            } else if controls.brake > 1.0 {
                Some(controls.brake)
            } else {
                None
            }
        } else {
            None
        };
        let Some(factor) = factor else {
            self.brake_density = None;
            return settings.physics.air_density;
        };
        let mut density = self.brake_density.unwrap_or(settings.physics.air_density);
        if density < MAX_DRAG {
            density *= (factor * 100.0).powf(STEP);
        }
        self.brake_density = Some(density);
        density
    }

    /// The shortest clip start Bounded allows: the default clip start at the drone's scale
    fn lower_bound(&self, pose: &Pose, settings: &Settings) -> f64 {
        settings.default_clip_start * pose.scale
    }

    /// How much the scale control may grow the drone (Bounded, with auto scale): until what auto scale measures to is a
    /// default clip start away, and never less than 1
    fn growth_room(&self, distance: f64, pose: &Pose, settings: &Settings) -> f64 {
        (1.0f64).max((1.0 - GROWTH_BUFFER) * distance / self.lower_bound(pose, settings))
    }

    /// What auto scale still owes after a scaling the limits held back by held, at most the scale limits' ratio
    /// either way (owing more is only a longer wait for nothing)
    fn owed(&self, held: f64, settings: &Settings) -> f64 {
        let most = settings.max_scale / settings.min_scale;
        held.clamp(1.0 / most, most)
    }

    /// The drone scaled by factor about pivot (None: its camera), within its scale's limits, the clip planes with it if
    /// asked (Bounded: the clip start no nearer than the lower bound, else scaled too). The share of factor the limits
    /// held back (1 if none).
    fn scale_about(
        &mut self,
        pose: &mut Pose,
        factor: f64,
        pivot: Option<Vec3>,
        lens_clip: bool,
        bounded: bool,
        settings: &Settings,
    ) -> f64 {
        let mut applied = factor;
        if pose.scale * factor < settings.min_scale {
            applied = settings.min_scale / pose.scale;
        } else if pose.scale * factor > settings.max_scale {
            applied = settings.max_scale / pose.scale;
        }
        if let Some(p) = pivot {
            pose.position = [
                p[0] + (pose.position[0] - p[0]) * applied,
                p[1] + (pose.position[1] - p[1]) * applied,
                p[2] + (pose.position[2] - p[2]) * applied,
            ];
        }
        pose.scale *= applied;
        if lens_clip {
            if bounded {
                self.clip_start = self.lower_bound(pose, settings).max(self.clip_start);
            } else {
                self.clip_start *= applied;
            }
            self.clip_end *= applied;
        }
        factor / applied
    }

    /// Auto scale: the drone's scale kept in step with its distance from what it measures to, since the selection
    /// (the reference); within a clip start of it, shrunk until it's that far; nothing while the zoom control is held
    fn auto_scale(&mut self, pose: &mut Pose, distance: f64, controls: &Controls, settings: &Settings) {
        let Some(reference) = self.reference else {
            self.reference = Some(distance);
            self.remainder = 1.0;
            return;
        };
        if controls.zoom != 1.0 {
            return;
        }
        let lower = self.lower_bound(pose, settings);
        if distance < lower {
            if distance > 0.0 {
                let mut factor = (1.0 - GROWTH_BUFFER) * distance / lower;
                if reference > 0.0 {
                    factor = factor.min(distance / reference);
                }
                self.scale_about(pose, factor, None, true, false, settings);
                self.reference = Some(distance);
            }
            return;
        }
        if distance == reference || distance == 0.0 {
            return;
        }
        if reference == 0.0 {
            self.reference = Some(distance);
            return;
        }
        let held = self.scale_about(pose, distance / reference * self.remainder, None, true, false, settings);
        self.remainder = self.owed(held, settings);
        self.reference = Some(distance);
    }

    /// Lens clip: the clip start moved by the control (Bounded: only as far as a little short of what auto scale
    /// measures to, never nearer than the lower bound; else with the clip end too)
    fn lens_clip(&mut self, distance: Option<f64>, controls: &Controls, settings: &Settings, pose: &Pose) {
        if controls.lens_clip == 1.0 {
            return;
        }
        let mut factor = controls.lens_clip.powf(STEP);
        if settings.bounded {
            let lower = self.lower_bound(pose, settings);
            let reach = distance.unwrap_or(0.0);
            let lens_distance = reach - self.clip_start;
            let new_length = self.clip_start + (lens_distance - lens_distance / factor);
            let upper = reach * (1.0 - BOUNDED_BUFFER);
            if distance.is_some() && upper > lower {
                if controls.lens_clip > 1.0 || new_length <= upper {
                    factor = lower.max(new_length) / self.clip_start;
                }
            } else {
                let shrink = factor.min(1.0 / factor);
                factor = (lower / self.clip_start).max(shrink);
            }
        } else {
            self.clip_end *= factor;
        }
        self.clip_start *= factor;
    }
}
