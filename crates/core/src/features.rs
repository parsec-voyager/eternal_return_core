//! The drone's flight features (the add-on's flight.py FlightFeatures): what the brake, auto scale, the scale and zoom
//! controls, lens clip, stop at surface, tidal lock, gravity, orbit, wrap and loop do to the drone, in the add-on's
//! order, applied to the drone's pose (where its camera is, which way it and its physics' frame are turned, how big it
//! is) in f64; and the HUD's readouts (the add-on's odometer.py: Altitude, Speed, Scale and Scale Speed in the world's
//! meters, jumps left out). Each feature reads what the one before left and the host writes the pose once a frame: one
//! rounding into a float32 host, the camera read off the pose, not worked out again.
//!
//! The physics steps in fixed STEPs (the add-on's 0.01 s tick) whatever the host's frame rate, so the drone flies the
//! same on a 60 Hz screen and a 120 Hz headset; the host shows the pose between the last two steps (shown()). Each step
//! measures the selected object once (Surroundings::measure(), after the physics moved the drone) and carries that
//! through its own moves, which scale about the camera or the pivot or turn about the pivot, and so change it in known
//! ways; only a zoom toward a surface (the Mesh setting), a wrap or a loop measures again. The physics flies in its own
//! frame, as the add-on's flies in the Drone object's space: tidal lock and orbit turn the frame, so the drone's
//! velocity and the way auto leveling levels turn with it. The scale limits are settings, held wherever they're finite
//! (the add-on's scale() and fit_scale_range()), looped at where the scene loops: a float64 host needs none, except
//! where a self-similar scene loops at them; a float32 host (Blender's) needs them held, looping or not, or its drone's
//! matrix rounds to a scale of 0 (the flight crate's Live::set_hold_limits() passes them on for it).

use crate::physics::{
    Commands, DroneParams, DroneState, Quat, Vec3, quat_from_euler_xyz, quat_multiply, rotation_matrix, step,
};

/// The fixed step (s): the add-on's tick
pub const STEP: f64 = 0.01;
/// At most this long a frame is stepped (s): a long gap (the computer asleep) isn't flown as one huge stretch
pub const MOST_FRAME: f64 = 0.1;
/// Lens clip (Bounded) keeps the clip start this share short of what auto scale measures to
const BOUNDED_BUFFER: f64 = 0.01;
/// With auto scale, a step's move carries the drone at most this share of the way to what auto scale measures to (as
/// stop at surface takes a step through it back to halfway): approach_share()
pub const MOST_APPROACH: f64 = 0.5;
/// The brake thickens the air up to this density (kg/m^3)
pub const MAX_DRAG: f64 = 33_000_000.0;
/// Tidal lock turns the drone by at most this much a step (rad): a bigger change of direction is a jump (the drone
/// flew through the object's center), not flight around it
pub const TIDAL_LOCK_MOST: f64 = std::f64::consts::FRAC_PI_2;
/// The readouts are measured over this many steps (0.1 s: the add-on's 6 frames at 60 fps)
pub const READ_STEPS: u32 = 10;

/// The drone's pose: where its camera is (world or map units), the drone's orientation (the physics', in the world's
/// axes), the physics' frame (the add-on's Drone object's rotation: auto leveling levels to its Z, gravity pulls along
/// it with nothing selected; tidal lock and orbit turn it), and its scale (world units a drone meter)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub position: Vec3,
    pub orientation: Quat,
    pub frame: Quat,
    pub scale: f64,
}

impl Pose {
    /// The pose a share t of the way from this one to another: positions in a straight line, the scale by the same
    /// share of its ratio, the turn the shorter way round
    pub fn between(&self, to: &Pose, t: f64) -> Pose {
        let p = |k: usize| self.position[k] + (to.position[k] - self.position[k]) * t;
        let between = |a: Quat, mut b: Quat| {
            if a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3] < 0.0 {
                b = [-b[0], -b[1], -b[2], -b[3]];
            }
            let q = [0, 1, 2, 3].map(|k| a[k] + (b[k] - a[k]) * t);
            let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
            q.map(|x| x / n)
        };
        let scale = if self.scale > 0.0 && to.scale > 0.0 { self.scale * (to.scale / self.scale).powf(t) } else { to.scale };
        Pose {
            position: [p(0), p(1), p(2)],
            orientation: between(self.orientation, to.orientation),
            frame: between(self.frame, to.frame),
            scale,
        }
    }
}

/// A frame's controls: the flight's commands (the rates' sticks_to_commands()), the scale, zoom and lens clip
/// controls' factors a second and the brake's (each 1 at rest: convert_control()), and the orbit switch (0 to 1:
/// control_position(); past 0, the sticks' turns turn the drone about the selected object too)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Controls {
    pub commands: Commands,
    pub scale: f64,
    pub zoom: f64,
    pub lens_clip: f64,
    pub brake: f64,
    pub orbit: f64,
}

/// Split Axes: measured along the chosen axes only (of the world's, turned by rotation): to the line (two axes) or
/// plane (one axis) through the point measured to
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplitAxes {
    pub axes: [bool; 3],
    pub rotation: Quat,
}

/// The axes orbit turns about: the drone camera's, the selected object's, or the world's
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrbitAxes {
    Drone,
    Selected,
    World,
}

/// Wrap: the camera kept within each range (None: that axis doesn't wrap) along the world's axes turned by rotation,
/// measured from pivot (None: the selected object's origin, or with nothing selected the world's), by jumps of whole
/// ranges
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wrap {
    pub ranges: [Option<(f64, f64)>; 3],
    pub rotation: Quat,
    pub pivot: Option<Vec3>,
}

/// The scene's settings for the features:
/// - auto scale on, with its Mesh setting (to the selected object's surface, not its origin) and Split Axes; Bounded
///   (the scale control grows the drone, and lens clip pushes the clip start, only as far as what auto scale measures
///   to allows); the default clip start (drone meters: the lower bound); whether scaling and zooming scale the clip
///   planes too; Auto Brake and its factor
/// - the drone's scale's limits (0 and infinity for none: a float64 host's, unless the scene loops; finite ones are
///   always held, whatever's selected, so a float32 host gives its own here, the scene looping or not) and the loop's
///   factor (None: no loop, held at the limits), and whether a loop goes deeper into the world (a self-similar map's:
///   relabels its meters) or only jumps the drone (a plain mesh's)
/// - tidal lock, with its own Mesh setting and Split Axes; gravity's Mesh setting; the axes orbit turns about, the
///   camera's rotation on the drone and its tilt (past 45 degrees, orbit's yaw turns about the view)
/// - wrap; the meters a world unit is (log2: the scene's unit scale)
/// - the physics, and gravity: its strength (negative pulls toward the selected object, or down the frame's Z)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub auto_scale: bool,
    pub auto_scale_mesh: bool,
    /// Auto scale's Max Distance (world units where the object was selected: loops and the host's rescales carry it;
    /// 0 for none): past it, the distance auto scale keeps the drone in step with is held at it
    pub auto_scale_max_distance: f64,
    /// Max Distance From the Start: the cap is the distance auto scale first measured in the flight (where the drone
    /// started), carried as the world is relabeled and kept when another object is selected, in place of the number
    pub auto_scale_max_at_start: bool,
    pub auto_scale_axes: Option<SplitAxes>,
    pub bounded: bool,
    pub default_clip_start: f64,
    pub scale_lens_clip: bool,
    pub scale_lens_clip_zoom: bool,
    pub auto_brake: bool,
    pub brake_factor: f64,
    pub min_scale: f64,
    pub max_scale: f64,
    pub loop_factor: Option<f64>,
    pub loops_go_deeper: bool,
    pub tidal_lock: bool,
    pub tidal_lock_mesh: bool,
    pub tidal_lock_axes: Option<SplitAxes>,
    pub gravity_mesh: bool,
    pub orbit_axes: OrbitAxes,
    pub camera: Quat,
    pub camera_tilt: f64,
    pub wrap: Option<Wrap>,
    pub unit_log2: f64,
    pub physics: DroneParams,
    pub gravity: f64,
}

/// The selected object to the drone, as the host measures it: its origin (the pivot zoom and orbit scale and turn
/// about, and what auto scale, tidal lock and gravity measure to without their Mesh settings), the nearest point of its
/// surface (with their Mesh settings) if the host has one, whether it's always measured to its surface (a surface map:
/// its origin is its center), its rotation (orbit about its axes) and which selection it is (another starts auto
/// scale over)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target {
    pub origin: Vec3,
    pub nearest: Option<Vec3>,
    pub surface_only: bool,
    pub rotation: Quat,
    pub selection: u64,
}

/// What the drone flies through, as the host knows it
pub trait Surroundings {
    /// The selected object measured from p (None: nothing selected)
    fn measure(&mut self, p: Vec3) -> Option<Target>;

    /// Whether the straight move from a to b crosses the selected object's surface (stop at surface, with the Mesh
    /// setting or on a surface map): the signed distances of a and b from it if so
    fn crossing(&mut self, _a: Vec3, _b: Vec3) -> Option<(f64, f64)> {
        None
    }

    /// The host's own floor, selected or not: the nearest surface to p and how near the drone may come to it (a
    /// float32 host can't draw a face nearer than a share of its object's size); None for none
    fn floor(&mut self, _p: Vec3) -> Option<(Vec3, f64)> {
        None
    }
}

/// A measure alone (no surface to cross)
impl<F: FnMut(Vec3) -> Option<Target>> Surroundings for F {
    fn measure(&mut self, p: Vec3) -> Option<Target> {
        self(p)
    }
}

/// What a frame did: how many steps it flew, and the last step's distance to what auto scale measures to
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub steps: u32,
    pub distance: Option<f64>,
}

/// The HUD's readouts (the add-on's hud.set_readings()), as log10s: the altitude in meters (None at 0; below: under
/// the world's Z = 0, with nothing selected), the speed in meters a second (None standing still), the drone's true
/// scale and its change a second
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Readings {
    pub altitude: Option<f64>,
    pub below: bool,
    pub speed: Option<f64>,
    pub scale: f64,
    pub scale_speed: f64,
}

/// The path the drone flies, jumps left out (the add-on's odometer.Odometer), read every READ_STEPS steps
#[derive(Debug, Clone, Default)]
struct Odometer {
    /// Where the path was last added up to
    last: Option<Vec3>,
    /// The path since the window started, in meters times 2^-reference (the units of a window are a few loops apart at
    /// most, so it stays in range at any depth), and the unit the last stretch was in
    path: f64,
    reference: f64,
    unit: f64,
    /// The true scale (log2) when the window started, jumps' changes left out, and the steps since
    start_scale: f64,
    steps: u32,
}

impl Odometer {
    /// The first window, from p, a unit 2^unit meters, the true scale (log2) scale
    fn start(&mut self, p: Vec3, unit: f64, scale: f64) {
        (self.last, self.reference, self.unit, self.start_scale) = (Some(p), unit, unit, scale);
    }

    fn add(&mut self, p: Vec3) {
        if let Some(last) = self.last {
            self.path += length(sub(p, last)) * (self.unit - self.reference).exp2();
        }
        self.last = Some(p);
    }

    /// A jump from before to after (a wrap, a loop): the flight up to it counts, the move doesn't, nor the true
    /// scale's change (scale_change, log2)
    fn jump(&mut self, before: Vec3, after: Vec3, unit: f64, scale_change: f64) {
        self.add(before);
        self.last = Some(after);
        self.unit = unit;
        self.start_scale += scale_change;
    }

    /// The end of a step at p: once READ_STEPS have gone by, (log10 of the speed in meters a second, or None; the true
    /// scale's change a second as a log10)
    fn read(&mut self, p: Vec3, unit: f64, scale: f64) -> Option<(Option<f64>, f64)> {
        self.add(p);
        self.unit = unit;
        self.steps += 1;
        if self.steps < READ_STEPS {
            return None;
        }
        let seconds = self.steps as f64 * STEP;
        let log2 = std::f64::consts::LOG10_2;
        let speed = (self.path > 0.0).then(|| self.path.log10() + self.reference * log2 - seconds.log10());
        let scale_speed = (scale - self.start_scale) * log2 / seconds;
        (self.path, self.reference, self.start_scale, self.steps) = (0.0, unit, scale, 0);
        Some((speed, scale_speed))
    }
}

/// The features' state from step to step: the clip planes (world units), the readouts, auto scale's reference distance
/// and what it still owes, the selection it's for, the brake's density, gravity's pull (world axes, m/s^2), where the
/// last step ended (stop at surface), what auto scale measured to then (the next move is held short of it) and the
/// way to what tidal lock keeps at its angle, the meters a unit is past the scene's (log2: loops of a world that goes
/// deeper, the host's rescales), the odometer, the time not yet stepped and the pose a step ago
#[derive(Debug, Clone)]
pub struct Features {
    pub clip_start: f64,
    pub clip_end: f64,
    pub readings: Option<Readings>,
    reference: Option<f64>,
    remainder: f64,
    /// How much loops and the host's rescales have relabeled the world since auto scale's reference was taken: Max
    /// Distance is measured there
    carry: f64,
    /// Max Distance From the Start's cap: the flight's first measured distance, carried as the world is relabeled
    /// (never reset by a selection)
    start: Option<f64>,
    selection: Option<u64>,
    brake_density: Option<f64>,
    pull: Option<Vec3>,
    surface_start: Option<(u64, Vec3)>,
    aim: Option<Vec3>,
    tidal: Option<(u64, Vec3)>,
    relabel: f64,
    looped: bool,
    odometer: Odometer,
    left: f64,
    before: Option<Pose>,
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn times(a: Vec3, s: f64) -> Vec3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn length(a: Vec3) -> f64 {
    dot(a, a).sqrt()
}

/// q at unit length: the features compose turns every step, and a turn's rounding, fed through the frame and the
/// camera into the next turn, grew without bound (an orbit's quaternions overflowed in under half a second)
fn unit(q: Quat) -> Quat {
    let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    [q[0] / n, q[1] / n, q[2] / n, q[3] / n]
}

fn conj(q: Quat) -> Quat {
    [q[0], -q[1], -q[2], -q[3]]
}

/// v turned by q
fn rotate(q: Quat, v: Vec3) -> Vec3 {
    let m = rotation_matrix(q);
    [dot(m[0], v), dot(m[1], v), dot(m[2], v)]
}

/// The turn by angle about a unit axis
fn turn_by(axis: Vec3, angle: f64) -> Quat {
    let (s, c) = (0.5 * angle).sin_cos();
    [c, axis[0] * s, axis[1] * s, axis[2] * s]
}

impl SplitAxes {
    /// v's part along the chosen axes (world axes)
    pub fn project(&self, v: Vec3) -> Vec3 {
        let mut local = rotate(conj(self.rotation), v);
        for (x, on) in local.iter_mut().zip(self.axes) {
            if !on {
                *x = 0.0;
            }
        }
        rotate(self.rotation, local)
    }
}

fn split(v: Vec3, axes: Option<SplitAxes>) -> Vec3 {
    axes.map_or(v, |a| a.project(v))
}

/// A control's position from its raw one (-1 to 1) as the add-on reads it (controls.convert_control()): inverted, a
/// one-way control's stick mapped to 0..1 (unless it's centered, whose lower half does nothing), the deadzone cut out
/// (the rest of the stick stretched over the whole range)
pub fn control_position(raw: f64, invert: bool, one_way: bool, centered: bool, deadzone: f64) -> f64 {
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
    x
}

/// A factor control's factor a second from its raw position: its factor raised to its position (control_position())
pub fn convert_control(raw: f64, invert: bool, one_way: bool, centered: bool, deadzone: f64, factor: f64) -> f64 {
    factor.powf(control_position(raw, invert, one_way, centered, deadzone))
}

impl Target {
    /// What auto scale and gravity (mesh: their Mesh setting) measure to: the nearest surface point, or the origin
    fn point(&self, mesh: bool) -> Vec3 {
        match self.nearest {
            Some(p) if mesh || self.surface_only => p,
            _ => self.origin,
        }
    }

    /// Whether that point stays put as the drone moves (an origin does)
    fn fixed(&self, mesh: bool) -> bool {
        self.nearest.is_none() || !(mesh || self.surface_only)
    }
}

impl Features {
    /// The features at the start, the clip planes as the scene has them (world units at the drone's scale)
    pub fn new(clip_start: f64, clip_end: f64) -> Features {
        Features {
            clip_start,
            clip_end,
            readings: None,
            reference: None,
            remainder: 1.0,
            carry: 1.0,
            start: None,
            selection: None,
            brake_density: None,
            pull: None,
            surface_start: None,
            aim: None,
            tidal: None,
            relabel: 0.0,
            looped: false,
            odometer: Odometer::default(),
            left: 0.0,
            before: None,
        }
    }

    /// The host's world relabeled: its units made s times bigger and its origin moved to offset (a map's loop: a unit
    /// is s times fewer meters; its recenter, s = 1). The pose is the host's to move; what the features keep in its
    /// units moves with it.
    pub fn rescale(&mut self, s: f64, offset: Vec3) {
        self.clip_start *= s;
        self.clip_end *= s;
        self.reference = self.reference.map(|r| r * s);
        self.carry *= s;
        self.start = self.start.map(|d| d * s);
        let moved = |p: Vec3| add(offset, times(p, s));
        if let Some((_, p)) = self.surface_start.as_mut() {
            *p = moved(*p);
        }
        self.aim = self.aim.map(moved);
        if let Some(before) = self.before.as_mut() {
            before.position = moved(before.position);
            before.scale *= s;
        }
        self.odometer.last = self.odometer.last.map(moved);
        self.relabel -= s.log2();
    }

    /// The pose moved by the host itself (not stepped: free flight, a jump): nothing to show between
    pub fn hold(&mut self) {
        self.before = None;
    }

    /// The pose to show now: between the last two steps, by how far the frame got toward the next (positions in a
    /// straight line, the scale by the same share of its ratio, the turn the shorter way round)
    pub fn shown(&self, pose: &Pose) -> Pose {
        let Some(before) = self.before else { return *pose };
        before.between(pose, (self.left / STEP).clamp(0.0, 1.0))
    }

    /// A frame of dt (s): as many STEPs as it has time for, each the physics then the features (step())
    pub fn frame(
        &mut self,
        pose: &mut Pose,
        drone: &mut DroneState,
        controls: &Controls,
        settings: &Settings,
        dt: f64,
        world: &mut dyn Surroundings,
    ) -> Frame {
        self.left += dt.clamp(0.0, MOST_FRAME);
        let mut frame = Frame { steps: 0, distance: None };
        while self.left >= STEP {
            self.left -= STEP;
            self.before = Some(*pose);
            frame.distance = self.step(pose, drone, controls, settings, world);
            frame.steps += 1;
        }
        frame
    }

    /// One STEP, in the add-on's order: the brake; the physics (in its frame, gravity's pull as the last step left
    /// it, its move held short of what auto scale measured to: approach_share()); the measure; stop at surface; tidal
    /// lock; wrap; auto scale, the scale control and zoom (each looping at the scale's limits if the scene loops); orbit;
    /// lens clip; wrap again; then what the next step reads (where it ended and what auto scale measured to there, the
    /// way tidal lock keeps, gravity's pull) and the readouts. The distance to what auto scale measures to, if
    /// anything's selected.
    fn step(
        &mut self,
        pose: &mut Pose,
        drone: &mut DroneState,
        controls: &Controls,
        settings: &Settings,
        world: &mut dyn Surroundings,
    ) -> Option<f64> {
        self.looped = false;
        if self.odometer.last.is_none() {
            let unit = settings.unit_log2 + self.relabel;
            self.odometer.start(pose.position, unit, self.true_scale(pose, unit));
        }
        self.physics(pose, drone, controls, settings);
        if let Some((point, floor)) = world.floor(pose.position) {
            Self::keep_off(pose, drone, point, floor);
        }
        let Some(mut target) = world.measure(pose.position) else {
            (self.pull, self.reference, self.selection, self.surface_start, self.aim, self.tidal) =
                (None, None, None, None, None, None);
            // With nothing selected, the scale control works unbounded, and zoom scales about the camera (the add-on's
            // selection falls back to the drone camera); no loop, which needs something to loop about
            if pose.scale < settings.min_scale || pose.scale > settings.max_scale {
                // Outside the scale's limits (letting go applied a default config that changed them): held at the
                // nearer at once, in place, as the add-on's fit_scale_range() holds it whatever's selected. A float32
                // host's limits are what keep its drone drawable, and they'd otherwise wait for the next scaling.
                self.scale_about(pose, 1.0, None, true, false, None, settings);
            }
            if controls.scale != 1.0 {
                let factor = controls.scale.powf(STEP);
                self.scale_about(pose, factor, None, settings.scale_lens_clip, false, None, settings);
            }
            if controls.zoom != 1.0 {
                let factor = controls.zoom.powf(STEP);
                self.scale_about(pose, factor, None, settings.scale_lens_clip_zoom, false, None, settings);
            }
            self.lens_clip(None, controls, settings, pose);
            self.wrap(pose, None, settings);
            self.read(pose, None, settings);
            return None;
        };
        self.stop_at_surface(pose, &target, settings, world);
        if settings.tidal_lock {
            self.tidal_lock(pose, drone, &target, settings);
        }
        if self.selection != Some(target.selection) {
            self.selection = Some(target.selection);
            self.reference = None;
            self.remainder = 1.0;
            self.carry = 1.0;
        }
        // Outside the scale's limits (a click's scaling config changed them): within them at once, by looping if the
        // scene loops (the view the same), else in place (the add-on's fit_scale_range()); a loop isn't flight, so
        // auto scale's reference goes with it
        if pose.scale < settings.min_scale || pose.scale > settings.max_scale {
            let before = self.distance(pose, &target, settings);
            let looping = Some(target.point(settings.auto_scale_mesh));
            if self.scale_about(pose, 1.0, None, true, false, looping, settings) != 1.0 {
                self.remainder = 1.0;
            }
            if self.looped {
                target = world.measure(pose.position)?;
                let after = self.distance(pose, &target, settings);
                if before > 0.0 {
                    self.reference = self.reference.map(|r| r * after / before);
                    self.carry *= after / before;
                    self.start = self.start.map(|d| d * after / before);
                }
                self.looped = false;
            }
        }
        // Wrapped before measuring too: a fast drone can leave the repeating part of the world in a step, and measured
        // from out there, auto scale would grow it for being far away. The distance after the jump is the real one.
        if self.wrap(pose, Some(&target), settings) {
            target = world.measure(pose.position)?;
        }
        let mut distance = self.distance(pose, &target, settings);
        let looping = Some(target.point(settings.auto_scale_mesh));
        if settings.auto_scale {
            self.auto_scale(pose, distance, controls, settings, looping);
        } else {
            // Turned back on, auto scale starts over from the distance then
            self.reference = None;
            self.remainder = 1.0;
            self.carry = 1.0;
        }
        if controls.scale != 1.0 {
            let factor = controls.scale.powf(STEP);
            let bounded = settings.bounded && (settings.auto_scale || controls.zoom != 1.0);
            // Scaling by hand changes the drone's scale for its distance: it applies to what auto scale still owes
            let held = self.scale_about(
                pose,
                factor * self.remainder,
                None,
                settings.scale_lens_clip,
                bounded,
                looping,
                settings,
            );
            self.remainder = self.owed(held, settings);
        }
        if controls.zoom != 1.0 {
            let factor = controls.zoom.powf(STEP);
            let held = self.scale_about(
                pose,
                factor,
                Some(target.origin),
                settings.scale_lens_clip_zoom,
                false,
                looping,
                settings,
            );
            let applied = factor / held;
            if target.fixed(settings.auto_scale_mesh) {
                distance *= applied;
            } else if !self.looped
                && let Some(again) = world.measure(pose.position)
            {
                // A surface moves relative to the camera as it zooms: measured again
                target = again;
                distance = self.distance(pose, &target, settings);
            }
            // Zooming moves the drone and its size alike: auto scale's reference goes with it
            self.reference = self.reference.map(|r| r * applied);
        }
        if self.looped {
            // A loop jumped the drone: measured again, and auto scale's reference scaled by the jump, which isn't
            // flight
            let again = world.measure(pose.position)?;
            let old = distance;
            target = again;
            distance = self.distance(pose, &target, settings);
            if old > 0.0 {
                self.reference = self.reference.map(|r| r * distance / old);
                self.carry *= distance / old;
                self.start = self.start.map(|d| d * distance / old);
            }
        }
        if controls.orbit > 0.0 {
            self.orbit(pose, drone, &mut target, controls, settings);
        }
        self.lens_clip(Some(distance), controls, settings, pose);
        if self.wrap(pose, Some(&target), settings)
            && let Some(again) = world.measure(pose.position)
        {
            target = again;
            distance = self.distance(pose, &target, settings);
        }
        self.surface_start = settings.auto_scale.then_some((target.selection, pose.position));
        self.aim = settings.auto_scale.then(|| target.point(settings.auto_scale_mesh));
        self.tidal = settings.tidal_lock.then(|| (target.selection, self.tidal_direction(pose, &target, settings)));
        self.pull = Some(self.gravity_pull(pose, &target, settings));
        self.read(pose, Some(distance), settings);
        Some(distance)
    }

    /// The brake, then one STEP of the physics in its frame (the add-on's Drone object's space): the drone's velocity
    /// and orientation into the frame's axes and back, its move scaled into world units
    fn physics(&mut self, pose: &mut Pose, drone: &mut DroneState, controls: &Controls, settings: &Settings) {
        // Orbiting (the switch on, with something selected as of the last step), orbit turns the drone itself: the
        // sticks don't turn it as well, only the throttle flies it (the add-on's fly_frame())
        let mut commands = controls.commands;
        if controls.orbit > 0.0 && self.selection.is_some() {
            (commands.pitch_rate, commands.roll_rate, commands.yaw_rate) = (0.0, 0.0, 0.0);
        }
        let mut params = settings.physics;
        params.air_density = self.brake(controls, settings);
        let into = conj(pose.frame);
        // Gravity: the last step's pull toward the selected object, or with nothing selected, down the frame's Z
        let pull = self.pull.unwrap_or_else(|| rotate(pose.frame, [0.0, 0.0, settings.gravity]));
        params.gravity = rotate(into, pull);
        let local = DroneState {
            position: [0.0; 3],
            velocity: rotate(into, drone.velocity),
            orientation: quat_multiply(into, pose.orientation),
        };
        let next = step(&local, &commands, &params, STEP);
        let mut moved = times(rotate(pose.frame, next.position), pose.scale);
        let share = self.approach_share(pose, moved, settings);
        if share < 1.0 {
            moved = times(moved, share);
        }
        pose.position = add(pose.position, moved);
        drone.velocity = rotate(pose.frame, next.velocity);
        pose.orientation = unit(quat_multiply(pose.frame, next.orientation));
    }

    /// How much of the physics' move (world units) the step makes: all of it, unless it would carry the drone more than
    /// MOST_APPROACH of the way to what auto scale measured to at the end of the last step (along its Split Axes): then
    /// just that far. Auto scale shrinks the drone after the move, by the distance the move left: a move as long as the
    /// distance went through what it measures to (a drone grown up to a surface, flying 0.7 of its meters a step at
    /// 100 N, came out on the far side of it), and one nearly as long shrank the drone almost to nothing in one step.
    /// Held to that share, the drone shrinks no more than 1 / (1 - MOST_APPROACH) times a step coming in and never
    /// gets there, as auto scale keeping up all through the step would have it; its velocity in its own meters is kept.
    /// A slower move is made exactly as it was.
    fn approach_share(&self, pose: &Pose, moved: Vec3, settings: &Settings) -> f64 {
        let Some(point) = self.aim.filter(|_| settings.auto_scale) else { return 1.0 };
        let way = split(sub(point, pose.position), settings.auto_scale_axes);
        // (the move's way toward it times the distance, against the share of the distance's square: no root taken)
        let (toward, square) = (dot(moved, way), dot(way, way));
        if toward > MOST_APPROACH * square { MOST_APPROACH * square / toward } else { 1.0 }
    }

    /// The distance auto scale keeps the drone's scale in step with: to what it measures to, along its Split Axes
    fn distance(&self, pose: &Pose, target: &Target, settings: &Settings) -> f64 {
        length(split(sub(target.point(settings.auto_scale_mesh), pose.position), settings.auto_scale_axes))
    }

    /// The way to what tidal lock keeps at its angle: the selected object's origin, or with its Mesh setting its
    /// nearest surface point, along its Split Axes
    fn tidal_direction(&self, pose: &Pose, target: &Target, settings: &Settings) -> Vec3 {
        let point = if settings.tidal_lock_mesh { target.nearest.unwrap_or(target.origin) } else { target.origin };
        split(sub(point, pose.position), settings.tidal_lock_axes)
    }

    /// Gravity's pull (world axes, m/s^2): its strength toward what it measures to (its origin, or with its Mesh
    /// setting its surface), along auto scale's Split Axes; negative strengths pull in
    fn gravity_pull(&self, pose: &Pose, target: &Target, settings: &Settings) -> Vec3 {
        let down = split(sub(target.point(settings.gravity_mesh), pose.position), settings.auto_scale_axes);
        let n = length(down);
        if n > 0.0 && settings.gravity != 0.0 { times(down, -settings.gravity / n) } else { [0.0; 3] }
    }

    /// The drone turned by turn about pivot: its camera, its orientation and frame, and its velocity with them
    fn turn_about(pose: &mut Pose, drone: &mut DroneState, turn: Quat, pivot: Vec3) {
        pose.position = add(pivot, rotate(turn, sub(pose.position, pivot)));
        let turn = unit(turn);
        pose.orientation = unit(quat_multiply(turn, pose.orientation));
        pose.frame = unit(quat_multiply(turn, pose.frame));
        drone.velocity = rotate(turn, drone.velocity);
    }

    /// The host's floor: no nearer the surface at point than floor, the drone's speed into it gone
    fn keep_off(pose: &mut Pose, drone: &mut DroneState, point: Vec3, floor: f64) {
        let away = sub(pose.position, point);
        let d = length(away);
        if d < floor {
            let out = if d > 0.0 { times(away, 1.0 / d) } else { [0.0, 0.0, 1.0] };
            pose.position = add(point, times(out, floor));
            let into = dot(drone.velocity, out);
            if into < 0.0 {
                drone.velocity = sub(drone.velocity, times(out, into));
            }
        }
    }

    /// Stop at surface (with auto scale): a step that carried the drone through the surface auto scale measures to
    /// (the selected object's, with the Mesh setting or on a surface map: the host's crossing(); a plane with Split Axes
    /// on one axis) is taken back to halfway to it, no nearer than half the lower bound, as auto scale keeping up would
    /// have it.
    fn stop_at_surface(&mut self, pose: &mut Pose, target: &Target, settings: &Settings, world: &mut dyn Surroundings) {
        if settings.auto_scale
            && let Some((selection, start)) = self.surface_start
            && selection == target.selection
            && start != pose.position
        {
            let end = pose.position;
            let crossing = if settings.auto_scale_mesh || target.surface_only {
                world.crossing(start, end)
            } else {
                // Only one axis measures to a plane; two to a line and three to a point, which flight can't cross
                settings.auto_scale_axes.filter(|a| a.axes.iter().filter(|&&on| on).count() == 1).and_then(|a| {
                    let k = a.axes.iter().position(|&on| on)?;
                    let mut unit = [0.0; 3];
                    unit[k] = 1.0;
                    let normal = rotate(a.rotation, unit);
                    let (s, e) = (dot(normal, sub(start, target.origin)), dot(normal, sub(end, target.origin)));
                    ((s > 0.0 && e <= 0.0) || (s < 0.0 && e >= 0.0)).then_some((s, e))
                })
            };
            if let Some((s, e)) = crossing {
                let (s, e) = (s.abs(), e.abs());
                if s + e > 0.0 {
                    let halfway = s / (s + e) / 2.0;
                    let standoff = (s - self.lower_bound(pose, settings) / 2.0) / (s + e);
                    pose.position = add(start, times(sub(end, start), halfway.min(standoff).max(0.0)));
                }
            }
        }
    }

    /// Tidal lock: the drone turned about its camera with its flight around the selected object, so the object stays
    /// at the same angle in its view (a tidally locked moon), by how much the way to it changed since the last step;
    /// a change of more than TIDAL_LOCK_MOST, or of selection, is a jump, not flight
    fn tidal_lock(&mut self, pose: &mut Pose, drone: &mut DroneState, target: &Target, settings: &Settings) {
        let Some((selection, old)) = self.tidal else { return };
        if selection != target.selection {
            return;
        }
        let new = self.tidal_direction(pose, target, settings);
        let axis = cross(old, new);
        let sin = length(axis);
        if sin == 0.0 {
            return;
        }
        let angle = sin.atan2(dot(old, new));
        if angle > TIDAL_LOCK_MOST {
            return;
        }
        let camera = pose.position;
        Self::turn_about(pose, drone, turn_by(times(axis, 1.0 / sin), angle), camera);
    }

    /// Orbit (its switch past 0): the sticks' turns this step turn the drone about the selected object's origin too, in
    /// the camera's, the object's or the world's axes; with the camera tilted past 45 degrees (looking ahead, not down),
    /// yaw turns about the view and roll about the camera's up. The nearest surface point turns with the drone.
    fn orbit(
        &mut self,
        pose: &mut Pose,
        drone: &mut DroneState,
        target: &mut Target,
        controls: &Controls,
        settings: &Settings,
    ) {
        let c = controls.commands;
        if c.yaw_rate == 0.0 && c.pitch_rate == 0.0 && c.roll_rate == 0.0 {
            return;
        }
        let (yaw, pitch, roll) = (c.yaw_rate * STEP, c.pitch_rate * STEP, c.roll_rate * STEP);
        let euler =
            if settings.camera_tilt > std::f64::consts::FRAC_PI_4 { [pitch, -roll, -yaw] } else { [pitch, yaw, -roll] };
        let mut turn = quat_from_euler_xyz(euler);
        let axes = match settings.orbit_axes {
            OrbitAxes::Drone => Some(quat_multiply(pose.orientation, settings.camera)),
            OrbitAxes::Selected => Some(target.rotation),
            OrbitAxes::World => None,
        };
        if let Some(l) = axes.map(unit) {
            turn = quat_multiply(quat_multiply(l, turn), conj(l));
        }
        Self::turn_about(pose, drone, turn, target.origin);
        if let Some(n) = target.nearest.as_mut() {
            *n = add(target.origin, rotate(turn, sub(*n, target.origin)));
        }
    }

    /// Wrap: the camera brought back within the ranges by whole ranges, a jump (the drone's view the same in the
    /// repeating world: what's shown jumps with it). Whether it wrapped.
    fn wrap(&mut self, pose: &mut Pose, target: Option<&Target>, settings: &Settings) -> bool {
        let Some(w) = settings.wrap else { return false };
        let pivot = w.pivot.or(target.map(|t| t.origin)).unwrap_or([0.0; 3]);
        let local = rotate(conj(w.rotation), sub(pose.position, pivot));
        let mut offset = [0.0; 3];
        for k in 0..3 {
            if let Some((low, high)) = w.ranges[k] {
                let range = high - low;
                if range > 0.0 && !(low <= local[k] && local[k] <= high) {
                    offset[k] = -((local[k] - low) / range).floor() * range;
                }
            }
        }
        if offset == [0.0; 3] {
            return false;
        }
        let jump = rotate(w.rotation, offset);
        let before = pose.position;
        pose.position = add(pose.position, jump);
        if let Some(b) = self.before.as_mut() {
            b.position = add(b.position, jump);
        }
        let unit = settings.unit_log2 + self.relabel;
        self.odometer.jump(before, pose.position, unit, 0.0);
        true
    }

    /// The readouts, every READ_STEPS steps: the altitude over what auto scale measures to (distance; with nothing
    /// selected the height over the world's Z = 0), the speed, the true scale (the drone's in the world's meters) and
    /// its change
    fn read(&mut self, pose: &Pose, distance: Option<f64>, settings: &Settings) {
        let unit = settings.unit_log2 + self.relabel;
        let scale = self.true_scale(pose, unit);
        let Some((speed, scale_speed)) = self.odometer.read(pose.position, unit, scale) else { return };
        let log2 = std::f64::consts::LOG10_2;
        let (height, below) = match distance {
            Some(d) => (d, false),
            None => (pose.position[2].abs(), pose.position[2] < 0.0),
        };
        let altitude = (height > 0.0).then(|| height.log10() + unit * log2);
        self.readings = Some(Readings { altitude, below, speed, scale: scale * log2, scale_speed });
    }

    /// The drone's true scale (log2): its scale in the world's meters, a unit 2^unit of them
    fn true_scale(&self, pose: &Pose, unit: f64) -> f64 {
        if pose.scale > 0.0 { pose.scale.log2() + unit } else { unit }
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

    /// What auto scale still owes after a scaling the limits held back by held, at most the scale limits' ratio
    /// either way (owing more is only a longer wait for nothing)
    fn owed(&self, held: f64, settings: &Settings) -> f64 {
        let most = settings.max_scale / settings.min_scale;
        held.clamp(1.0 / most, most)
    }

    /// The drone scaled by factor about pivot (None: its camera), the clip planes with it if asked (Bounded: the clip
    /// start no nearer than the lower bound). Past the scale's limits it loops about looping (the
    /// point the world repeats around: what auto scale measures to) if the scene loops and there's a selection, else
    /// is held at them. The share of factor the limits held back (1 if none).
    #[allow(clippy::too_many_arguments)]
    fn scale_about(
        &mut self,
        pose: &mut Pose,
        factor: f64,
        pivot: Option<Vec3>,
        lens_clip: bool,
        bounded: bool,
        looping: Option<Vec3>,
        settings: &Settings,
    ) -> f64 {
        let below = pose.scale * factor < settings.min_scale;
        let above = pose.scale * factor > settings.max_scale;
        if (below || above)
            && let (Some(origin), Some(loop_factor)) = (looping, settings.loop_factor)
            && loop_factor > 1.0
            && factor.is_finite()
            && factor > 0.0
        {
            // As many loops as it takes to get within the limits, then the scaling that was about to happen
            let loops = if below {
                (settings.min_scale / (pose.scale * factor)).log(loop_factor).ceil()
            } else {
                -(pose.scale * factor / settings.max_scale).log(loop_factor).ceil()
            };
            self.loop_by(pose, loop_factor.powf(loops), origin, settings);
            return self.scale_about(pose, factor, pivot, lens_clip, bounded, None, settings);
        }
        let mut applied = factor;
        if below {
            applied = settings.min_scale / pose.scale;
        } else if above {
            applied = settings.max_scale / pose.scale;
        }
        if let Some(p) = pivot {
            pose.position = add(p, times(sub(pose.position, p), applied));
        }
        pose.scale *= applied;
        if lens_clip {
            if bounded {
                // Scaled with the drone too, never nearer than the lower bound: kept where it was, scaling the drone
                // down left it far out in the drone's own meters, cutting away everything near
                self.clip_start = self.lower_bound(pose, settings).max(self.clip_start * applied);
            } else {
                self.clip_start *= applied;
            }
            self.clip_end *= applied;
        }
        factor / applied
    }

    /// A loop: the drone scaled by factor about origin, the clip planes with it, a jump (what's shown jumps with it,
    /// the odometer leaves it out); in a world that goes deeper, a unit is factor times fewer meters
    fn loop_by(&mut self, pose: &mut Pose, factor: f64, origin: Vec3, settings: &Settings) {
        let moved = |p: Vec3| add(origin, times(sub(p, origin), factor));
        let before = pose.position;
        pose.position = moved(pose.position);
        pose.scale *= factor;
        self.clip_start *= factor;
        self.clip_end *= factor;
        if let Some(b) = self.before.as_mut() {
            b.position = moved(b.position);
            b.scale *= factor;
        }
        let scale_change = if settings.loops_go_deeper {
            self.relabel -= factor.log2();
            0.0
        } else {
            factor.log2()
        };
        let unit = settings.unit_log2 + self.relabel;
        self.odometer.jump(before, pose.position, unit, scale_change);
        self.looped = true;
    }

    /// Auto scale: the drone's scale kept in step with its distance from what it measures to, since the selection
    /// (the reference); within a clip start of it, shrunk until it's that far; nothing while the zoom control is held
    fn auto_scale(
        &mut self,
        pose: &mut Pose,
        distance: f64,
        controls: &Controls,
        settings: &Settings,
        looping: Option<Vec3>,
    ) {
        let Some(reference) = self.reference else {
            // The flight's first distance: Max Distance From the Start's
            if self.start.is_none() && distance > 0.0 {
                self.start = Some(distance);
            }
            self.reference = Some(distance);
            self.remainder = 1.0;
            self.carry = 1.0;
            return;
        };
        if controls.zoom != 1.0 {
            return;
        }
        // (Within a clip start of what it measures to, it goes on in step too: the user grows the drone past there by hand,
        // the object inside the clip start, and it used to be shrunk back to it, the scale control held at it)
        if distance == reference || distance == 0.0 {
            return;
        }
        if reference == 0.0 {
            self.reference = Some(distance);
            return;
        }
        // Max Distance: past it, the distance the drone is kept in step with is held at it, so its scale holds out there
        // and goes on from it once back within (flown out of an object, its scale and speed grew without end)
        let (mut old, mut new) = (reference, distance);
        let most = if settings.auto_scale_max_at_start {
            self.start.unwrap_or(0.0)
        } else {
            settings.auto_scale_max_distance * self.carry
        };
        if most > 0.0 {
            (old, new) = (old.min(most), new.min(most));
            if old == new {
                self.reference = Some(distance);
                return;
            }
        }
        let held = self.scale_about(pose, new / old * self.remainder, None, true, false, looping, settings);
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
