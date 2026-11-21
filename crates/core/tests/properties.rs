//! The properties listed at the end of `spec/physics.md`, plus a few rate-curve facts from `spec/rates.md`.
//! The golden vectors pin the behavior down at the recorded points; these check the laws between them.

use eternal_return_core::physics::{
    Commands, DroneParams, DroneState, Quat, Vec3, apply_drag, euler_xyz, quat_from_euler_xyz, quat_multiply,
    rotation_matrix, step,
};
use eternal_return_core::rates::{
    FlightMode, StickSettings, Sticks, actual_rate, flight_mode_params, sticks_to_commands,
};

const DT: f64 = 1.0 / 60.0;

/// A tiny deterministic generator (xorshift64*), so the tests need no `rand` crate and always see the same
/// numbers.
struct Rng(u64);

impl Rng {
    fn unit(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let bits = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11;
        bits as f64 / (1u64 << 53) as f64
    }

    /// Uniform in [lo, hi).
    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.unit()
    }

    fn vec3(&mut self, size: f64) -> Vec3 {
        [self.range(-size, size), self.range(-size, size), self.range(-size, size)]
    }

    /// A random unit quaternion (normalized 4D Gaussian-ish sample; uniformity doesn't matter here).
    fn quat(&mut self) -> Quat {
        let q = [self.range(-1.0, 1.0), self.range(-1.0, 1.0), self.range(-1.0, 1.0), self.range(-1.0, 1.0)];
        let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
        [q[0] / n, q[1] / n, q[2] / n, q[3] / n]
    }
}

fn distance(a: Vec3, b: Vec3) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn length(a: Vec3) -> f64 {
    distance(a, [0.0; 3])
}

/// The angle between two orientations. Computed as `2·atan2(|vector part|, |w|)` of the relative rotation
/// rather than the vectors.md `2·acos(|q1·q2|)`: acos can't resolve angles below ~1e-8 rad (acos(1 − 1e-16) is
/// already 1.4e-8), and these tests check much tighter than that.
fn quat_angle(a: Quat, b: Quat) -> f64 {
    let relative = quat_multiply([a[0], -a[1], -a[2], -a[3]], b);
    let vector = (relative[1].powi(2) + relative[2].powi(2) + relative[3].powi(2)).sqrt();
    2.0 * vector.atan2(relative[0].abs())
}

fn rotate(q: Quat, v: Vec3) -> Vec3 {
    let m = rotation_matrix(q);
    std::array::from_fn(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
}

#[test]
fn zero_dt_returns_the_input_state() {
    let mut rng = Rng(0x5eed_0001);
    // With the drone inside the angle limit and above the ground, so neither has anything to correct.
    let params = DroneParams {
        ground_z: Some(-100.0),
        auto_level_strength: 0.5,
        angle_limit: Some(1.5),
        ..DroneParams::default()
    };
    for _ in 0..200 {
        let orientation = quat_from_euler_xyz([rng.range(-1.0, 1.0), rng.range(-1.0, 1.0), rng.range(-3.0, 3.0)]);
        let state = DroneState { position: rng.vec3(50.0), velocity: rng.vec3(20.0), orientation };
        let commands = Commands {
            thrust: rng.range(-30.0, 30.0),
            pitch_rate: rng.range(-10.0, 10.0),
            roll_rate: rng.range(-10.0, 10.0),
            yaw_rate: rng.range(-10.0, 10.0),
        };
        for params in [DroneParams::default(), params] {
            let next = step(&state, &commands, &params, 0.0);
            assert_eq!(next.position, state.position);
            assert_eq!(next.velocity, state.velocity);
            assert!(quat_angle(next.orientation, state.orientation) < 1e-7);
        }
    }
}

#[test]
fn no_drag_is_exact_constant_acceleration() {
    let mut rng = Rng(0x5eed_0002);
    for _ in 0..20 {
        let params = DroneParams { air_density: 0.0, gravity: rng.vec3(10.0), ..DroneParams::default() };
        let thrust = rng.range(-20.0, 20.0);
        let orientation = rng.quat();
        let commands = Commands { thrust, ..Commands::default() };
        let local_up = rotate(orientation, [0.0, 0.0, 1.0]);
        let acceleration: Vec3 = std::array::from_fn(|i| params.gravity[i] + thrust / params.mass * local_up[i]);

        let mut state = DroneState { orientation, ..DroneState::default() };
        let mut position_expected = [0.0; 3];
        for n in 1..=600 {
            state = step(&state, &commands, &params, DT);
            let v_expected: Vec3 = std::array::from_fn(|i| n as f64 * DT * acceleration[i]);
            // Semi-implicit Euler: the position moves with each step's new velocity.
            position_expected = std::array::from_fn(|i| position_expected[i] + v_expected[i] * DT);
            assert!(distance(state.velocity, v_expected) <= 1e-12 * (1.0 + length(v_expected)), "step {n}");
            assert!(distance(state.position, position_expected) <= 1e-12 * (1.0 + length(position_expected)));
            assert!(quat_angle(state.orientation, orientation) < 1e-12);
        }
    }
}

#[test]
fn free_fall_approaches_terminal_speed_and_never_exceeds_it() {
    for params in [
        DroneParams::default(),
        DroneParams {
            mass: 1.2,
            gravity: [0.0, 0.0, -3.7],
            drag_coefficient: 1.1,
            air_density: 0.5,
            reference_area: 0.06,
            ..DroneParams::default()
        },
    ] {
        let g = length(params.gravity);
        let terminal =
            (2.0 * params.mass * g / (params.air_density * params.drag_coefficient * params.reference_area)).sqrt();
        if params == DroneParams::default() {
            assert!((terminal - 15.8).abs() < 0.05, "default terminal speed {terminal}");
        }
        for dt in [DT, 0.1, 1.0] {
            let mut state = DroneState::default();
            let mut previous_speed = 0.0;
            for _ in 0..(600.0 / dt) as usize {
                state = step(&state, &Commands::default(), &params, dt);
                let speed = length(state.velocity);
                assert!(speed < terminal, "speed {speed} exceeds terminal {terminal} at dt {dt}");
                assert!(speed >= previous_speed, "free fall slowed down");
                previous_speed = speed;
            }
            // The implicit drag settles a little short of the true terminal speed: v² + g·dt·v = vt².
            let settled = (-g * dt + ((g * dt).powi(2) + 4.0 * terminal * terminal).sqrt()) / 2.0;
            assert!((previous_speed - settled).abs() < 1e-9 * terminal, "dt {dt}: {previous_speed} vs {settled}");
            if dt == DT {
                assert!(terminal - previous_speed < 0.1, "free fall at {previous_speed}, terminal {terminal}");
            }
        }
    }
}

#[test]
fn drag_never_flips_the_velocity() {
    let mut rng = Rng(0x5eed_0003);
    let params = DroneParams::default();
    for _ in 0..1000 {
        let v = rng.vec3(1e3);
        for dt in [DT, 1.0, 1e3, 1e9, 1e300] {
            let after = apply_drag(v, &params, dt);
            let dot = v[0] * after[0] + v[1] * after[1] + v[2] * after[2];
            assert!(dot >= 0.0, "drag flipped {v:?} to {after:?} at dt {dt}");
            assert!(length(after) <= length(v));
        }
        // Through the full step too, with gravity and thrust off so only drag changes v.
        let state = DroneState { velocity: v, ..DroneState::default() };
        let weightless = DroneParams { gravity: [0.0; 3], ..params };
        let after = step(&state, &Commands::default(), &weightless, 1e6).velocity;
        let dot = v[0] * after[0] + v[1] * after[1] + v[2] * after[2];
        assert!(dot >= 0.0);
    }
    assert_eq!(apply_drag([0.0; 3], &params, 1e9), [0.0; 3]);
}

#[test]
fn euler_round_trip_reproduces_the_rotation() {
    let mut rng = Rng(0x5eed_0004);
    let check = |q: Quat| {
        let e = euler_xyz(q);
        let back = quat_from_euler_xyz(e);
        let angle = quat_angle(q, back);
        // Inside the spec's gimbal-lock band (cos(ey) <= 16 float32 epsilons, about 1.9e-6) the extraction sets
        // ez = 0 and folds the rest into ex, which is only exact at cos(ey) = 0: the miss is O(cos ey), so a few
        // micro-radians at most. Everywhere else the round trip is exact to rounding.
        let m = rotation_matrix(q);
        let tolerance = if m[0][0].hypot(m[1][0]) <= 16.0 * f32::EPSILON as f64 { 1e-5 } else { 1e-9 };
        assert!(angle < tolerance, "round trip of {q:?} (euler {e:?}) is off by {angle} rad");
    };
    for _ in 0..10_000 {
        check(rng.quat());
    }
    // Near gimbal lock (ey = ±90°): exactly on it, just inside and just outside the spec's threshold.
    let half_pi = std::f64::consts::FRAC_PI_2;
    for offset in [0.0, 1e-9, 1e-7, 1.5e-6, 1.9e-6, 2e-6, 3e-6, 1e-5, 1e-3] {
        for sign in [1.0, -1.0] {
            for _ in 0..200 {
                let ey = sign * (half_pi - offset);
                let e = [rng.range(-3.0, 3.0), ey, rng.range(-3.0, 3.0)];
                check(quat_from_euler_xyz(e));
            }
        }
    }
    // Euler angles that are already the small answer come back unchanged.
    for _ in 0..1000 {
        let e = [rng.range(-1.5, 1.5), rng.range(-1.5, 1.5), rng.range(-1.5, 1.5)];
        let back = euler_xyz(quat_from_euler_xyz(e));
        assert!(distance(e, back) < 1e-9, "{e:?} came back as {back:?}");
    }
}

#[test]
fn rotating_the_whole_problem_rotates_the_result() {
    let mut rng = Rng(0x5eed_0005);
    for _ in 0..200 {
        let turn = rng.quat();
        let params = DroneParams { gravity: rng.vec3(10.0), ..DroneParams::default() };
        let turned_params = DroneParams { gravity: rotate(turn, params.gravity), ..params };
        let mut state = DroneState { position: rng.vec3(10.0), velocity: rng.vec3(10.0), orientation: rng.quat() };
        let mut turned = DroneState {
            position: rotate(turn, state.position),
            velocity: rotate(turn, state.velocity),
            orientation: quat_multiply(turn, state.orientation),
        };
        // Commands are in the drone's local axes, so the same sticks fly the turned problem.
        for _ in 0..60 {
            let commands = Commands {
                thrust: rng.range(-30.0, 30.0),
                pitch_rate: rng.range(-10.0, 10.0),
                roll_rate: rng.range(-10.0, 10.0),
                yaw_rate: rng.range(-10.0, 10.0),
            };
            state = step(&state, &commands, &params, DT);
            turned = step(&turned, &commands, &turned_params, DT);
            let p = rotate(turn, state.position);
            let v = rotate(turn, state.velocity);
            assert!(distance(p, turned.position) < 1e-9 * (1.0 + length(p)));
            assert!(distance(v, turned.velocity) < 1e-9 * (1.0 + length(v)));
            assert!(quat_angle(quat_multiply(turn, state.orientation), turned.orientation) < 1e-9);
        }
    }
}

#[test]
fn angle_limit_lands_exactly_on_the_limit() {
    // Pitching hard from level with the limit on: the pitch angle climbs, then stops exactly at the limit.
    let limit = 1.0;
    let params = DroneParams { angle_limit: Some(limit), ..DroneParams::default() };
    for sign in [1.0, -1.0] {
        for (pitch_rate, roll_rate, axis) in [(sign * 8.0, 0.0, 0), (0.0, sign * 8.0, 1)] {
            let mut state = DroneState::default();
            let commands = Commands { pitch_rate, roll_rate, ..Commands::default() };
            for _ in 0..120 {
                state = step(&state, &commands, &params, DT);
            }
            let e = euler_xyz(state.orientation);
            assert!((e[axis] - sign * limit).abs() < 1e-9, "axis {axis} sign {sign}: {e:?}");
        }
    }
}

#[test]
fn ground_stops_the_fall_and_keeps_the_slide() {
    let params = DroneParams { ground_z: Some(0.0), ..DroneParams::default() };
    let state = DroneState { position: [0.0, 0.0, 0.01], velocity: [3.0, -2.0, -5.0], ..DroneState::default() };
    let next = step(&state, &Commands::default(), &params, DT);
    assert_eq!(next.position[2], 0.0);
    assert_eq!(next.velocity[2], 0.0);
    assert!(next.velocity[0] > 0.0 && next.velocity[1] < 0.0, "the slide was lost: {:?}", next.velocity);
}

#[test]
fn rate_curve_endpoints_and_center() {
    for (c, m, e) in [(2.53, 9.3, 0.5), (3.49, 3.49, 0.0), (1.22, 17.45, 1.0), (10.47, 5.24, 0.5)] {
        assert!((actual_rate(1.0, c, m, e) - m).abs() < 1e-12);
        assert!((actual_rate(-1.0, c, m, e) + m).abs() < 1e-12);
        assert_eq!(actual_rate(0.0, c, m, e), 0.0);
        // Slope at the center is the center rate (for E > 0 the shaped term vanishes faster than x).
        if e > 0.0 {
            let h = 1e-9;
            assert!((actual_rate(h, c, m, e) / h - c).abs() < 1e-3 * c);
        }
    }
    // E = 0: 0^0 = 1, so the curve is the straight line C·x + (M − C)·x = M·x.
    assert_eq!(actual_rate(0.0, 2.0, 5.0, 0.0), 0.0);
    assert!((actual_rate(0.3, 2.0, 5.0, 0.0) - 1.5).abs() < 1e-12);
}

#[test]
fn centered_sticks_give_nothing() {
    for mode in [FlightMode::Acro, FlightMode::ThreeD, FlightMode::Horizon, FlightMode::Angle] {
        let settings = StickSettings { mode, ..StickSettings::default() };
        let commands = sticks_to_commands(&Sticks::default(), &settings);
        assert_eq!(commands, Commands::default(), "{mode:?}");
        let commands = sticks_to_commands(&Sticks { throttle: -0.0, yaw: -0.0, pitch: -0.0, roll: -0.0 }, &settings);
        assert!(commands.thrust == 0.0 && commands.yaw_rate == 0.0 && commands.pitch_rate == 0.0);
        assert!(commands.roll_rate == 0.0 && !commands.roll_rate.is_nan());
    }
}

#[test]
fn flight_modes_set_the_physics_params() {
    let base = StickSettings { auto_level_strength: 0.35, angle_limit: 0.7, ..StickSettings::default() };
    let with = |mode| flight_mode_params(&StickSettings { mode, ..base });
    assert_eq!(with(FlightMode::Acro), (0.0, None));
    assert_eq!(with(FlightMode::ThreeD), (0.0, None));
    assert_eq!(with(FlightMode::Horizon), (0.35, None));
    assert_eq!(with(FlightMode::Angle), (0.35, Some(0.7)));
}

#[test]
fn defaults_match_the_spec() {
    let s = StickSettings::default();
    assert_eq!(s.mode, FlightMode::Acro);
    assert!(s.invert.throttle && s.invert.yaw && !s.invert.pitch && !s.invert.roll);
    assert!(s.center_rate.yaw == 145f64.to_radians());
    assert!(s.max_rate.roll == 533f64.to_radians());
    assert!(s.angle_limit == 60f64.to_radians());
    // The recorded defaults (vectors/rates/rates.json, defaults_acro), to the bit.
    assert_eq!(s.center_rate.pitch, 2.530727415391778);
    assert_eq!(s.max_rate.yaw, 9.302604913129777);
    assert_eq!(s.angle_limit, 1.0471975511965976);
    assert!(s.validate().is_ok());
    assert!(DroneParams::default().validate().is_ok());
    for name in ["ACRO", "3D", "HORIZON", "ANGLE"] {
        assert_eq!(FlightMode::from_name(name).map(FlightMode::name), Some(name));
    }
    assert_eq!(FlightMode::from_name("TURTLE"), None);
}

#[test]
fn validation_rejects_bad_settings() {
    assert!(DroneParams { mass: 0.0, ..DroneParams::default() }.validate().is_err());
    assert!(DroneParams { mass: f64::NAN, ..DroneParams::default() }.validate().is_err());
    assert!(DroneParams { air_density: -1.0, ..DroneParams::default() }.validate().is_err());
    assert!(DroneParams { angle_limit: Some(-0.1), ..DroneParams::default() }.validate().is_err());
    let mut s = StickSettings::default();
    s.deadzone.pitch = 1.0;
    assert!(s.validate().is_err());
    let mut s = StickSettings::default();
    s.expo.roll = -0.5;
    assert!(s.validate().is_err());
}
