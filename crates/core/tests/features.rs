//! The drone's flight features ([`eternal_return_core::features`]), each on its own, by hand.

use eternal_return_core::features::{
    Controls, Features, OrbitAxes, Pose, READ_STEPS, STEP, Settings, SplitAxes, Surroundings, Target, Wrap,
    control_position, convert_control,
};
use eternal_return_core::{Commands, DroneParams, DroneState};

const NO_TURN: [f64; 4] = [1.0, 0.0, 0.0, 0.0];

fn settings() -> Settings {
    Settings {
        auto_scale: false,
        auto_scale_mesh: false,
        auto_scale_max_distance: 0.0,
        auto_scale_max_at_start: false,
        auto_scale_axes: None,
        bounded: false,
        default_clip_start: 0.5,
        scale_lens_clip: true,
        scale_lens_clip_zoom: true,
        auto_brake: false,
        brake_factor: 10.0,
        min_scale: 0.0,
        max_scale: f64::INFINITY,
        loop_factor: None,
        loops_go_deeper: false,
        tidal_lock: false,
        tidal_lock_mesh: false,
        tidal_lock_axes: None,
        gravity_mesh: false,
        orbit_axes: OrbitAxes::World,
        camera: NO_TURN,
        camera_tilt: std::f64::consts::FRAC_PI_2,
        wrap: None,
        unit_log2: 0.0,
        physics: DroneParams { gravity: [0.0; 3], ..DroneParams::default() },
        gravity: 0.0,
    }
}

/// The physics with no air: a drone coasts at its speed
fn vacuum() -> Settings {
    let mut s = settings();
    s.physics.air_density = 0.0;
    s
}

fn controls() -> Controls {
    Controls { commands: Commands::default(), scale: 1.0, zoom: 1.0, lens_clip: 1.0, brake: 1.0, orbit: 0.0 }
}

fn pose() -> Pose {
    Pose { position: [10.0, 0.0, 0.0], orientation: NO_TURN, frame: NO_TURN, scale: 1.0 }
}

fn target(x: f64, selection: u64) -> Target {
    Target { origin: [x, 0.0, 0.0], nearest: None, surface_only: false, rotation: NO_TURN, selection }
}

/// The selected object's origin at (x, 0, 0)
fn sel(x: f64, selection: u64) -> impl FnMut([f64; 3]) -> Option<Target> {
    move |_| Some(target(x, selection))
}

/// Nothing selected
fn nothing() -> impl FnMut([f64; 3]) -> Option<Target> {
    |_| None
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

#[test]
fn controls_converted_as_the_add_on_converts_them() {
    // A two-way control (scale, factor 6): full stick 6 a second, center 1, inside the deadzone 1
    assert_eq!(convert_control(1.0, false, false, false, 0.1, 6.0), 6.0);
    assert_eq!(convert_control(0.05, false, false, false, 0.1, 6.0), 1.0);
    assert!(near(convert_control(-1.0, false, false, false, 0.1, 6.0), 1.0 / 6.0));
    // Inverted (lens clip): the other way
    assert!(near(convert_control(1.0, true, false, false, 0.1, 8.0), 1.0 / 8.0));
    // A one-way control (brake) rests at the bottom of its stick: 1 there, its factor at the top
    assert_eq!(convert_control(-1.0, false, true, false, 0.1, 10.0), 1.0);
    assert_eq!(convert_control(1.0, false, true, false, 0.1, 10.0), 10.0);
    // The orbit switch: its position, 0 at rest, 1 at the top
    assert_eq!(control_position(-1.0, false, true, false, 0.1), 0.0);
    assert_eq!(control_position(1.0, false, true, false, 0.1), 1.0);
}

#[test]
fn a_frame_flies_whole_steps_and_keeps_the_rest() {
    let (mut f, mut p, mut d) = (Features::new(0.1, 1e4), pose(), DroneState::default());
    let mut none = nothing();
    assert_eq!(f.frame(&mut p, &mut d, &controls(), &settings(), 2.5 * STEP, &mut none).steps, 2);
    assert_eq!(f.frame(&mut p, &mut d, &controls(), &settings(), 0.5 * STEP, &mut none).steps, 1, "the half step kept");
    assert_eq!(
        f.frame(&mut p, &mut d, &controls(), &settings(), 10.0, &mut none).steps,
        10,
        "a long gap: a tenth of a second"
    );
}

#[test]
fn zoom_scales_the_drone_about_the_pivot() {
    // Zoom at 2 a second for a second: twice as far from the pivot and twice as big; the clip planes with it
    let (mut f, mut p, mut d) = (Features::new(0.1, 1e4), pose(), DroneState::default());
    let c = Controls { zoom: 2.0, ..controls() };
    for _ in 0..100 {
        f.frame(&mut p, &mut d, &c, &settings(), STEP, &mut sel(0.0, 1));
    }
    assert!(near(p.position[0], 20.0) && near(p.scale, 2.0), "{p:?}");
    assert!(near(f.clip_start, 0.2) && near(f.clip_end, 2e4));
}

#[test]
fn auto_scale_keeps_the_drone_in_step_with_its_distance() {
    // The drone still, what it measures to brought from 10 to 5 away: half its size
    let s = Settings { auto_scale: true, ..settings() };
    let (mut f, mut p, mut d) = (Features::new(0.1, 1e4), pose(), DroneState::default());
    f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut sel(0.0, 1));
    f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut sel(5.0, 1));
    assert!(near(p.scale, 0.5), "{}", p.scale);
    // Another selection starts over: the drone keeps its size
    f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut sel(9.0, 2));
    assert!(near(p.scale, 0.5));
}

#[test]
fn max_distance_holds_auto_scale_and_the_worlds_rescales_carry_it() {
    // Max Distance 20, the drone 10 from what it measures to: out to 40, it grows only as far as 20 does (twice), then
    // back in to 15 it's in step again (1.5)
    let s = Settings { auto_scale: true, auto_scale_max_distance: 20.0, ..settings() };
    let (mut f, mut p, mut d) = (Features::new(0.1, 1e4), pose(), DroneState::default());
    f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut sel(0.0, 1));
    f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut sel(-30.0, 1));
    assert!(near(p.scale, 2.0), "held at Max Distance: {}", p.scale);
    f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut sel(-5.0, 1));
    assert!(near(p.scale, 1.5), "back in step: {}", p.scale);
    // The host's world relabeled 4 times bigger (a loop): Max Distance goes with it, 80 of these units; the drone 60
    // away (15 of the old) at scale 6, out to 80 it's in step still (8), past it it holds (without the carry, 20 would
    // have held it at 6)
    f.rescale(4.0, [0.0; 3]);
    (p.position, p.scale) = ([p.position[0] * 4.0, 0.0, 0.0], p.scale * 4.0);
    f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut sel(-20.0, 1));
    assert!(near(p.scale, 6.0), "{}", p.scale);
    f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut sel(-40.0, 1));
    assert!(near(p.scale, 8.0), "carried to 80: {}", p.scale);
    f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut sel(-80.0, 1));
    assert!(near(p.scale, 8.0), "held past it: {}", p.scale);
}

#[test]
fn max_distance_from_the_start_holds_the_drone_at_its_starting_size() {
    // From the Start, the drone 10 from what it measures to at the start: out to 40, it holds its size (1); another
    // object selected 5 away, out to 30, it grows only as far as the start's 10 (twice)
    let s = Settings { auto_scale: true, auto_scale_max_at_start: true, auto_scale_max_distance: 1000.0, ..settings() };
    let (mut f, mut p, mut d) = (Features::new(0.1, 1e4), pose(), DroneState::default());
    f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut sel(0.0, 1));
    f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut sel(-30.0, 1));
    assert!(near(p.scale, 1.0), "held at its starting size: {}", p.scale);
    f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut sel(5.0, 2));
    f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut sel(-20.0, 2));
    assert!(near(p.scale, 2.0), "another selection: capped at the start's 10, from 5: {}", p.scale);
    // The world relabeled 4 times bigger (a loop): the start's distance goes with it, 40 of these units. A third object
    // selected 20 away, out to 100: grown as far as 40 (twice, to 16); an uncarried 10 would have held it at 8
    f.rescale(4.0, [0.0; 3]);
    (p.position, p.scale) = ([p.position[0] * 4.0, 0.0, 0.0], p.scale * 4.0);
    f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut sel(20.0, 3));
    f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut sel(-60.0, 3));
    assert!(near(p.scale, 16.0), "the start's distance, carried: {}", p.scale);
}

#[test]
fn scale_limits_hold_back() {
    // Scaling up by hand past max_scale 1.5: held at it
    let s = Settings { max_scale: 1.5, ..settings() };
    let (mut f, mut p, mut d) = (Features::new(0.1, 1e4), pose(), DroneState::default());
    let c = Controls { scale: 4.0, ..controls() };
    for _ in 0..100 {
        f.frame(&mut p, &mut d, &c, &s, STEP, &mut sel(0.0, 1));
    }
    assert!(near(p.scale, 1.5), "{}", p.scale);
}

#[test]
fn the_brake_thickens_the_air_while_the_throttle_is_at_zero() {
    // Moving at 10 m/s with no thrust: braked, it's down to under half the speed it coasts at after half a second
    // (the air 30 times thicker by then; drag grows with the square of the speed, so slow drones slow gently)
    let s = Settings { auto_brake: true, ..settings() };
    let (mut f, mut p) = (Features::new(0.1, 1e4), pose());
    let mut braked = DroneState { velocity: [10.0, 0.0, 0.0], ..DroneState::default() };
    for _ in 0..50 {
        f.frame(&mut p, &mut braked, &controls(), &s, STEP, &mut nothing());
    }
    let (mut g, mut q) = (Features::new(0.1, 1e4), pose());
    let mut coasting = DroneState { velocity: [10.0, 0.0, 0.0], ..DroneState::default() };
    for _ in 0..50 {
        g.frame(&mut q, &mut coasting, &controls(), &settings(), STEP, &mut nothing());
    }
    assert!(braked.velocity[0] < 0.5 * coasting.velocity[0], "{} against {}", braked.velocity[0], coasting.velocity[0]);
}

#[test]
fn lens_clip_moves_the_clip_planes() {
    // Unbounded: both planes, 8 a second for a second
    let (mut f, mut p, mut d) = (Features::new(0.1, 1e4), pose(), DroneState::default());
    let c = Controls { lens_clip: 8.0, ..controls() };
    for _ in 0..100 {
        f.frame(&mut p, &mut d, &c, &settings(), STEP, &mut sel(0.0, 1));
    }
    assert!(near(f.clip_start, 0.8) && near(f.clip_end, 8e4), "{} {}", f.clip_start, f.clip_end);
    // Bounded: the clip start pushed out only to a little short of what auto scale measures to (10 away)
    let s = Settings { bounded: true, ..settings() };
    let (mut f, mut p, mut d) = (Features::new(1.0, 1e4), pose(), DroneState::default());
    for _ in 0..100 {
        f.frame(&mut p, &mut d, &c, &s, STEP, &mut sel(0.0, 1));
    }
    assert!(f.clip_start > 1.0 && f.clip_start <= 9.9 + 1e-9, "{}", f.clip_start);
}

/// Nothing selected, and the host's floor 0.1 off a surface at the origin
struct Floored;

impl Surroundings for Floored {
    fn measure(&mut self, _p: [f64; 3]) -> Option<Target> {
        None
    }

    fn floor(&mut self, _p: [f64; 3]) -> Option<([f64; 3], f64)> {
        Some(([0.0; 3], 0.1))
    }
}

#[test]
fn the_hosts_floor_keeps_the_drone_off_the_surface() {
    // Flying at a surface 1 away, at 50 m/s, the host's floor 0.1, nothing selected: held 0.1 off it, its speed into
    // it gone
    let (mut f, mut p) = (Features::new(0.1, 1e4), Pose { position: [1.0, 0.0, 0.0], ..pose() });
    let mut d = DroneState { velocity: [-50.0, 0.0, 0.0], ..DroneState::default() };
    for _ in 0..10 {
        f.frame(&mut p, &mut d, &controls(), &settings(), STEP, &mut Floored);
    }
    assert!(near(p.position[0], 0.1) && d.velocity[0] >= 0.0, "{p:?} {d:?}");
}

#[test]
fn the_pose_shown_is_between_the_last_two_steps() {
    // Zooming in 2x a second about the origin: a step and a half flown, the pose shown is halfway through the step
    let (mut f, mut p, mut d) = (Features::new(0.1, 1e4), pose(), DroneState::default());
    let zooming = Controls { zoom: 2.0, ..controls() };
    let mut origin = sel(0.0, 1);
    assert_eq!(f.frame(&mut p, &mut d, &zooming, &settings(), 1.5 * STEP, &mut origin).steps, 1);
    let shown = f.shown(&p);
    assert!(near(p.scale, 2f64.powf(STEP)));
    assert!(near(shown.scale, 2f64.powf(0.5 * STEP)), "the scale by half the step's ratio: {}", shown.scale);
    assert!(near(shown.position[0], 10.0 + 0.5 * (p.position[0] - 10.0)), "the position halfway: {:?}", shown.position);
    // The host's units made 2x bigger about (1, 0, 0) (a map's loop): what's shown moves with them, no jump
    let offset = [1.0, 0.0, 0.0];
    p.position = [offset[0] + 2.0 * p.position[0], 2.0 * p.position[1], 2.0 * p.position[2]];
    p.scale *= 2.0;
    f.rescale(2.0, offset);
    let again = f.shown(&p);
    assert!(near(again.position[0], 1.0 + 2.0 * shown.position[0]) && near(again.scale, 2.0 * shown.scale));
    assert!(near(f.clip_start, 2.0 * 0.1 * 2f64.powf(STEP)), "the clip planes with them: {}", f.clip_start);
    // Moved by the host itself: shown where it is
    f.hold();
    assert_eq!(f.shown(&p).position, p.position);
}

/// A vector turned by a quaternion (the core's rotation matrix)
fn turned(q: [f64; 4], v: [f64; 3]) -> [f64; 3] {
    let m = eternal_return_core::physics::rotation_matrix(q);
    [0, 1, 2].map(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
}

/// A world vector in the frame's own axes
fn in_frame(frame: [f64; 4], v: [f64; 3]) -> [f64; 3] {
    turned([frame[0], -frame[1], -frame[2], -frame[3]], v)
}

#[test]
fn orbit_turns_the_drone_about_the_selected_object() {
    // The orbit switch on, yawing at 1 rad/s for a second about the world's axes, the camera looking ahead: the drone
    // goes a radian round the object, the same distance away, its frame turned with it, and the drone turned by the
    // orbit alone (the sticks don't turn it in place as well)
    let s = vacuum();
    let (mut f, mut p, mut d) = (Features::new(0.1, 1e4), pose(), DroneState::default());
    f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut sel(0.0, 1));
    let c = Controls { orbit: 1.0, commands: Commands { yaw_rate: 1.0, ..Commands::default() }, ..controls() };
    for _ in 0..100 {
        f.frame(&mut p, &mut d, &c, &s, STEP, &mut sel(0.0, 1));
    }
    let (sin, cos) = (-1f64).sin_cos();
    assert!(near(p.position[0], 10.0 * cos) && near(p.position[1], 10.0 * sin), "{:?}", p.position);
    let x = turned(p.frame, [1.0, 0.0, 0.0]);
    assert!(near(x[0], cos) && near(x[1], sin), "the frame turned with it: {x:?}");
    let ahead = turned(p.orientation, [1.0, 0.0, 0.0]);
    assert!(near(ahead[0], cos) && near(ahead[1], sin), "turned by the orbit alone: {ahead:?}");
}

#[test]
fn tidal_lock_keeps_the_object_at_the_same_angle() {
    // Flying past the object at 10 m/s: from the first step on, the way to it and the drone's velocity stay the same
    // in the drone's frame (it turns with its flight around the object)
    let s = Settings { tidal_lock: true, ..vacuum() };
    let (mut f, mut p) = (Features::new(0.1, 1e4), pose());
    let mut d = DroneState { velocity: [0.0, 10.0, 0.0], ..DroneState::default() };
    let way = |p: &Pose| {
        let v = in_frame(p.frame, [-p.position[0], -p.position[1], -p.position[2]]);
        let n = distance(v, [0.0; 3]);
        v.map(|x| x / n)
    };
    f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut sel(0.0, 1));
    let (first, velocity) = (way(&p), in_frame(p.frame, d.velocity));
    for _ in 0..50 {
        f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut sel(0.0, 1));
    }
    let (now, v) = (way(&p), in_frame(p.frame, d.velocity));
    assert!(distance(first, now) < 1e-9, "the way to it: {first:?} then {now:?}");
    assert!(distance(velocity, v) < 1e-9, "the velocity: {velocity:?} then {v:?}");
}

#[test]
fn gravity_pulls_toward_the_selected_object() {
    // Gravity -9.81 with the object 10 away along -x: after a second the drone falls toward it at about 9.81 m/s (the
    // first step, before anything was measured, pulled down the frame's Z)
    let s = Settings { gravity: -9.81, ..vacuum() };
    let (mut f, mut p, mut d) = (Features::new(0.1, 1e4), pose(), DroneState::default());
    for _ in 0..100 {
        f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut sel(0.0, 1));
    }
    assert!(d.velocity[0] < -9.5 && d.velocity[0] > -9.9, "{:?}", d.velocity);
    assert!(
        d.velocity[2] < 0.0 && d.velocity[2] > -9.81 * STEP - 1e-12,
        "the first step's fall, then pulled back up toward the object: {:?}",
        d.velocity
    );
}

#[test]
fn wrap_jumps_by_whole_ranges_and_the_readouts_leave_it_out() {
    // 10 m/s along x, wrapping at +-10 about the origin: a step past 10 comes back in at -10, and what's shown jumps
    // with it; the speed reads 10 m/s, the jump of 20 m left out
    let wrap = Wrap { ranges: [Some((-10.0, 10.0)); 3], rotation: NO_TURN, pivot: Some([0.0; 3]) };
    let s = Settings { wrap: Some(wrap), ..vacuum() };
    let (mut f, mut p) = (Features::new(0.1, 1e4), Pose { position: [9.95, 0.0, 0.0], ..pose() });
    let mut d = DroneState { velocity: [10.0, 0.0, 0.0], ..DroneState::default() };
    f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut sel(0.0, 1));
    assert!((p.position[0] + 9.95).abs() < 1e-9, "{:?}", p.position);
    assert!((f.shown(&p).position[0] + 10.05).abs() < 1e-9, "shown a step back, jumped too: {:?}", f.shown(&p));
    for _ in 1..READ_STEPS {
        f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut sel(0.0, 1));
    }
    let r = f.readings.expect("read after READ_STEPS steps");
    assert!((r.speed.unwrap() - 1.0).abs() < 1e-9, "log10 of 10 m/s: {r:?}");
    assert!((r.altitude.unwrap() - p.position[0].abs().log10()).abs() < 1e-9 && r.scale == 0.0, "{r:?}");
}

#[test]
fn a_loop_keeps_the_scale_within_its_limits() {
    // Zooming in at 4 a second for two seconds, looping by 4 at scales 0.5 and 2: the drone stays within them, as far
    // from the object for its size as it was
    let s = Settings { min_scale: 0.5, max_scale: 2.0, loop_factor: Some(4.0), ..vacuum() };
    let (mut f, mut p, mut d) = (Features::new(0.1, 1e4), pose(), DroneState::default());
    let c = Controls { zoom: 0.25, ..controls() };
    for _ in 0..200 {
        f.frame(&mut p, &mut d, &c, &s, STEP, &mut sel(0.0, 1));
        assert!((0.5..=2.0).contains(&p.scale), "{}", p.scale);
    }
    assert!(near(p.position[0] / p.scale, 10.0), "{p:?}");
    assert!(near(f.clip_start / p.scale, 0.1), "the clip planes loop with it: {}", f.clip_start);
}

#[test]
fn stop_at_surface_takes_back_a_step_through_a_plane() {
    // Auto scale on Z alone measures to the plane z = 0; a step at 500 m/s from 1 above it would end 4 below: it's
    // taken back to halfway to the plane instead
    let z_only = SplitAxes { axes: [false, false, true], rotation: NO_TURN };
    let s = Settings { auto_scale: true, auto_scale_axes: Some(z_only), ..vacuum() };
    let (mut f, mut p) = (Features::new(0.1, 1e4), Pose { position: [0.0, 0.0, 1.0], ..pose() });
    let mut d = DroneState::default();
    f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut sel(0.0, 1));
    d.velocity = [0.0, 0.0, -500.0];
    f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut sel(0.0, 1));
    assert!(near(p.position[2], 0.5), "{:?}", p.position);
}

#[test]
fn a_long_orbit_stays_a_rotation() {
    // Orbiting about the camera's axes for 30 s with the zoom scene's camera on its drone (a quaternion a hair off unit
    // length): the drone's quaternions stay unit, its distance from the object kept
    let c = [4.371138828673793e-08, -1.0, 6.716431288222727e-17, -6.716431288222727e-17];
    let view = [0.5209147930145264, 0.38184893131256104, -0.45135077834129333, -0.6157284379005432];
    let orientation = eternal_return_core::physics::quat_multiply(view, [c[0], -c[1], -c[2], -c[3]]);
    let s = Settings { orbit_axes: OrbitAxes::Drone, camera: c, ..vacuum() };
    let (mut f, mut d) = (Features::new(1.0, 1e5), DroneState::default());
    let mut p = Pose { position: [27.5, 0.0, 0.0], orientation, frame: NO_TURN, scale: 10.0 };
    let k = Controls {
        orbit: 1.0,
        commands: Commands { yaw_rate: 3.0, pitch_rate: 1.0, ..Commands::default() },
        ..controls()
    };
    for _ in 0..3000 {
        f.frame(&mut p, &mut d, &k, &s, STEP, &mut sel(0.0, 1));
    }
    let norm = |q: [f64; 4]| (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    assert!((norm(p.orientation) - 1.0).abs() < 1e-12 && (norm(p.frame) - 1.0).abs() < 1e-12, "{p:?}");
    assert!((distance(p.position, [0.0; 3]) - 27.5).abs() < 1e-9, "{p:?}");
}

#[test]
fn new_scale_limits_take_hold_at_once() {
    // At scale 1, the limits become 4 to 16 (a click's config) with a loop by 8: looped up to 8 at once, as far from
    // the object for its size as before; without the loop, held at the nearer limit, in place
    let s = Settings { min_scale: 4.0, max_scale: 16.0, loop_factor: Some(8.0), ..vacuum() };
    let (mut f, mut p, mut d) = (Features::new(0.1, 1e4), pose(), DroneState::default());
    f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut sel(0.0, 1));
    assert!(near(p.scale, 8.0) && near(p.position[0], 80.0), "{p:?}");
    let s = Settings { loop_factor: None, ..s };
    let (mut f, mut p, mut d) = (Features::new(0.1, 1e4), pose(), DroneState::default());
    f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut sel(0.0, 1));
    assert!(near(p.scale, 4.0) && near(p.position[0], 10.0), "{p:?}");
    // With nothing selected too (the add-on's fit_scale_range() holds it whatever's selected), not at the next scaling
    let (mut f, mut p, mut d) = (Features::new(0.1, 1e4), pose(), DroneState::default());
    f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut nothing());
    assert!(near(p.scale, 4.0) && near(p.position[0], 10.0), "{p:?}");
    assert!(near(f.clip_start, 0.4), "the clip planes with it: {}", f.clip_start);
}

#[test]
fn finite_limits_hold_a_long_flight_without_a_loop() {
    // A float32 host's limits (Blender's: Live::set_hold_limits() in the flight crate passes them on), no loop. The
    // scale control held down (1/6 a second) for a minute with nothing selected: held at min_scale, the clip planes
    // with it; with no limits (a float64 host's), it goes on shrinking, as Blender's float32 drone can't follow
    let held = Settings { min_scale: 1e-3, max_scale: 1e3, ..vacuum() };
    let down = Controls { scale: 1.0 / 6.0, ..controls() };
    for (s, limited) in [(held, true), (vacuum(), false)] {
        let (mut f, mut p, mut d) = (Features::new(0.1, 1e4), pose(), DroneState::default());
        for _ in 0..6000 {
            f.frame(&mut p, &mut d, &down, &s, STEP, &mut nothing());
        }
        if limited {
            assert!(near(p.scale, 1e-3) && near(f.clip_start / p.scale, 0.1), "held at min_scale: {p:?}");
        } else {
            assert!(p.scale < 1e-40, "unlimited, it shrinks on: {}", p.scale);
        }
    }
    // Zooming in about the selected object for 20 s: held at min_scale, its place scaled about the object as far as the
    // limit let it (10 away at scale 1, so 1e-2 away at 1e-3)
    let (mut f, mut p, mut d) = (Features::new(0.1, 1e4), pose(), DroneState::default());
    let zoom_in = Controls { zoom: 0.25, ..controls() };
    for _ in 0..2000 {
        f.frame(&mut p, &mut d, &zoom_in, &held, STEP, &mut sel(0.0, 1));
    }
    assert!(near(p.scale, 1e-3) && near(p.position[0], 1e-2), "{p:?}");
    // Auto scale's owed share: the object comes 5 times nearer (scale 0.2 wanted, held at min_scale 0.5, 0.4 owed),
    // then back out by 2.5 (the owed share paid: still 0.5) and by 2 more: back at scale 1 where it started, not 2.5
    let s = Settings { auto_scale: true, min_scale: 0.5, max_scale: 1e3, ..vacuum() };
    let (mut f, mut p, mut d) = (Features::new(0.1, 1e4), pose(), DroneState::default());
    for (x, scale) in [(0.0, 1.0), (8.0, 0.5), (5.0, 0.5), (0.0, 1.0)] {
        f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut sel(x, 1));
        assert!(near(p.scale, scale), "the object at {x}: scale {} (wanted {scale})", p.scale);
    }
}

/// A plane at z = 0 as a host measures it: a surface it always measures to (a surface map's; a sphere's at the
/// drone's size), a step down through it crossing it (stop at surface) if `crossing`, else with no crossing() given
struct Floor {
    crossing: bool,
}

impl Surroundings for Floor {
    fn measure(&mut self, p: [f64; 3]) -> Option<Target> {
        let below = [p[0], p[1], 0.0];
        Some(Target {
            origin: [0.0, 0.0, -1e3],
            nearest: Some(below),
            surface_only: true,
            rotation: NO_TURN,
            selection: 1,
        })
    }

    fn crossing(&mut self, a: [f64; 3], b: [f64; 3]) -> Option<(f64, f64)> {
        (self.crossing && a[2] > 0.0 && b[2] <= 0.0).then_some((a[2], b[2]))
    }
}

#[test]
fn a_fast_drone_never_flies_through_what_auto_scale_measures_to() {
    // Straight down at a plane (a surface measured to, with stop at surface's crossing() and without) or at an origin,
    // from 10 of its meters (where a surface map starts it) or 0.25 (grown up to it by hand), at 30 N to 10 kN (a
    // gamepad's full throttle is 100 N: a 0.5 kg drone's top speed 71 m/s, 0.71 of its meters a step), in frames of
    // 1/60 and 1/20 s: it comes in and shrinks, never reaching it. Auto scale shrinks it after each step by the distance
    // the step left; a step longer than the distance (from 0.25 m at 30 N on) came out on the far side.
    let s = Settings { auto_scale: true, auto_brake: true, ..settings() };
    for thrust in [30.0, 100.0, 300.0, 1000.0, 10_000.0] {
        for dt in [1.0 / 60.0, 1.0 / 20.0] {
            for meters in [10.0, 0.25] {
                for kind in ["surface", "surface with no crossing()", "origin"] {
                    let mut world: Box<dyn Surroundings> = match kind {
                        "surface" => Box::new(Floor { crossing: true }),
                        "origin" => Box::new(sel(0.0, 1)),
                        _ => Box::new(Floor { crossing: false }),
                    };
                    // Upside down (its thrust straight down), 10 units up and that many of its meters
                    let upside_down = [0.0, 1.0, 0.0, 0.0];
                    let scale = 10.0 / meters;
                    let mut p = Pose { position: [0.0, 0.0, 10.0], orientation: upside_down, frame: NO_TURN, scale };
                    let (mut f, mut d) = (Features::new(0.1, 1e4), DroneState::default());
                    // (a step at rest first: the distance taken where it was selected)
                    f.frame(&mut p, &mut d, &controls(), &s, STEP, world.as_mut());
                    let c = Controls { commands: Commands { thrust, ..Commands::default() }, ..controls() };
                    let mut flown = 0.0;
                    while flown < 3.0 {
                        f.frame(&mut p, &mut d, &c, &s, dt, world.as_mut());
                        flown += dt;
                        assert!(
                            p.position[2] > 0.0,
                            "{kind}, {thrust} N, frames of {dt:.3} s, from {meters} m: through after {flown:.3} s: {p:?}"
                        );
                    }
                    assert!(
                        p.scale < 0.01 * scale,
                        "{kind}, {thrust} N, {dt:.3} s, from {meters} m: not coming in: {p:?}"
                    );
                }
            }
        }
    }
}
