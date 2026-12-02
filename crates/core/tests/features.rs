//! The drone's scaling features ([`eternal_return_core::features`]), each on its own, by hand.

use eternal_return_core::features::{Controls, Features, Pose, STEP, Settings, Target, convert_control};
use eternal_return_core::{Commands, DroneParams, DroneState};

fn settings() -> Settings {
    Settings {
        auto_scale: false,
        bounded: false,
        default_clip_start: 0.5,
        scale_lens_clip: true,
        scale_lens_clip_zoom: true,
        auto_brake: false,
        brake_factor: 10.0,
        min_scale: 0.0,
        max_scale: f64::INFINITY,
        physics: DroneParams { gravity: [0.0; 3], ..DroneParams::default() },
        gravity: 0.0,
    }
}

fn controls() -> Controls {
    Controls { commands: Commands::default(), scale: 1.0, zoom: 1.0, lens_clip: 1.0, brake: 1.0 }
}

fn pose() -> Pose {
    Pose { position: [10.0, 0.0, 0.0], orientation: [1.0, 0.0, 0.0, 0.0], scale: 1.0 }
}

fn at(x: f64, selection: u64) -> Option<Target> {
    Some(Target { point: [x, 0.0, 0.0], fixed: true, pivot: [x, 0.0, 0.0], surface: None, selection })
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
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
}

#[test]
fn a_frame_flies_whole_steps_and_keeps_the_rest() {
    let (mut f, mut p, mut d) = (Features::new(0.1, 1e4), pose(), DroneState::default());
    let mut none = |_| None;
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
        f.frame(&mut p, &mut d, &c, &settings(), STEP, &mut |_| at(0.0, 1));
    }
    assert!(near(p.position[0], 20.0) && near(p.scale, 2.0), "{p:?}");
    assert!(near(f.clip_start, 0.2) && near(f.clip_end, 2e4));
}

#[test]
fn auto_scale_keeps_the_drone_in_step_with_its_distance() {
    // The drone still, what it measures to brought from 10 to 5 away: half its size
    let s = Settings { auto_scale: true, ..settings() };
    let (mut f, mut p, mut d) = (Features::new(0.1, 1e4), pose(), DroneState::default());
    f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut |_| at(0.0, 1));
    f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut |_| at(5.0, 1));
    assert!(near(p.scale, 0.5), "{}", p.scale);
    // Another selection starts over: the drone keeps its size
    f.frame(&mut p, &mut d, &controls(), &s, STEP, &mut |_| at(9.0, 2));
    assert!(near(p.scale, 0.5));
}

#[test]
fn scale_limits_hold_back() {
    // Scaling up by hand past max_scale 1.5: held at it
    let s = Settings { max_scale: 1.5, ..settings() };
    let (mut f, mut p, mut d) = (Features::new(0.1, 1e4), pose(), DroneState::default());
    let c = Controls { scale: 4.0, ..controls() };
    for _ in 0..100 {
        f.frame(&mut p, &mut d, &c, &s, STEP, &mut |_| at(0.0, 1));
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
        f.frame(&mut p, &mut braked, &controls(), &s, STEP, &mut |_| None);
    }
    let (mut g, mut q) = (Features::new(0.1, 1e4), pose());
    let mut coasting = DroneState { velocity: [10.0, 0.0, 0.0], ..DroneState::default() };
    for _ in 0..50 {
        g.frame(&mut q, &mut coasting, &controls(), &settings(), STEP, &mut |_| None);
    }
    assert!(braked.velocity[0] < 0.5 * coasting.velocity[0], "{} against {}", braked.velocity[0], coasting.velocity[0]);
}

#[test]
fn lens_clip_moves_the_clip_planes() {
    // Unbounded: both planes, 8 a second for a second
    let (mut f, mut p, mut d) = (Features::new(0.1, 1e4), pose(), DroneState::default());
    let c = Controls { lens_clip: 8.0, ..controls() };
    for _ in 0..100 {
        f.frame(&mut p, &mut d, &c, &settings(), STEP, &mut |_| at(0.0, 1));
    }
    assert!(near(f.clip_start, 0.8) && near(f.clip_end, 8e4), "{} {}", f.clip_start, f.clip_end);
    // Bounded: the clip start pushed out only to a little short of what auto scale measures to (10 away)
    let s = Settings { bounded: true, ..settings() };
    let (mut f, mut p, mut d) = (Features::new(1.0, 1e4), pose(), DroneState::default());
    for _ in 0..100 {
        f.frame(&mut p, &mut d, &c, &s, STEP, &mut |_| at(0.0, 1));
    }
    assert!(f.clip_start > 1.0 && f.clip_start <= 9.9 + 1e-9, "{}", f.clip_start);
}

#[test]
fn stop_at_surface_keeps_the_drone_off_it() {
    // Flying at a surface 1 away, at 50 m/s: held 0.1 off it, its speed into it gone
    let (mut f, mut p) = (Features::new(0.1, 1e4), Pose { position: [1.0, 0.0, 0.0], ..pose() });
    let mut d = DroneState { velocity: [-50.0, 0.0, 0.0], ..DroneState::default() };
    for _ in 0..10 {
        f.frame(&mut p, &mut d, &controls(), &settings(), STEP, &mut |_| {
            Some(Target { point: [0.0; 3], fixed: true, pivot: [0.0; 3], surface: Some(([0.0; 3], 0.1)), selection: 1 })
        });
    }
    assert!(near(p.position[0], 0.1) && d.velocity[0] >= 0.0, "{p:?} {d:?}");
}

#[test]
fn the_pose_shown_is_between_the_last_two_steps() {
    // Zooming in 2x a second about the origin: a step and a half flown, the pose shown is halfway through the step
    let (mut f, mut p, mut d) = (Features::new(0.1, 1e4), pose(), DroneState::default());
    let zooming = Controls { zoom: 2.0, ..controls() };
    let mut origin = |_| at(0.0, 1);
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
