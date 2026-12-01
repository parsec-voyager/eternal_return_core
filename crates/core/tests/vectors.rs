//! The golden vectors (`spec/vectors.md`), recorded from the add-on in float32.
//!
//! Every file under `vectors/physics/` gets two checks: a **rollout** (our own states, step after step, so errors
//! can accumulate) and a **one-step** check (each step starts from the *recorded* previous state, so a mistake in
//! one rule shows up where it happens instead of being smeared over the flight). `vectors/rates/rates.json`
//! checks the stick shaping sample by sample.
//!
//! Run with `cargo test -- --nocapture` to see the worst errors per file.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;
use eternal_return_core::physics::{Commands, DroneParams, DroneState, Quat, Vec3, step};
use eternal_return_core::rates::{FlightMode, RotationAxes, StickAxes, StickSettings, Sticks, sticks_to_commands};

/// `|Δp| ≤ 1e-4·(1 + |p|)` and the same for velocity.
const LINEAR_TOLERANCE: f64 = 1e-4;
/// Angle between the quaternions, radians.
const ANGLE_TOLERANCE: f64 = 5e-4;
/// `|Δ| ≤ 1e-5·(1 + |expected|)` for the rates.
const RATES_TOLERANCE: f64 = 1e-5;

/// Appends one formatted line to a report. Each test prints its whole table at once, so tables from tests
/// running in parallel don't interleave.
macro_rules! row {
    ($out:expr, $($arg:tt)*) => {{
        $out.push_str(&format!($($arg)*));
        $out.push('\n');
    }};
}

fn vectors_dir() -> PathBuf {
    std::env::var_os("ERC_VECTORS").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors"))
}

fn load(path: &Path) -> Value {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("can't read {}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("can't parse {}: {e}", path.display()))
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("expected a number, got {v}"))
}

fn opt_num(v: &Value) -> Option<f64> {
    if v.is_null() { None } else { Some(num(v)) }
}

fn array<const N: usize>(v: &Value) -> [f64; N] {
    let items = v.as_array().unwrap_or_else(|| panic!("expected an array, got {v}"));
    assert_eq!(items.len(), N, "expected {N} numbers, got {v}");
    std::array::from_fn(|i| num(&items[i]))
}

fn parse_params(v: &Value) -> DroneParams {
    DroneParams {
        mass: num(&v["mass"]),
        gravity: array(&v["gravity"]),
        drag_coefficient: num(&v["drag_coefficient"]),
        air_density: num(&v["air_density"]),
        reference_area: num(&v["reference_area"]),
        ground_z: opt_num(&v["ground_z"]),
        auto_level_strength: num(&v["auto_level_strength"]),
        angle_limit: opt_num(&v["angle_limit"]),
    }
}

fn parse_state(v: &Value) -> DroneState {
    DroneState {
        position: array(&v["position"]),
        velocity: array(&v["velocity"]),
        orientation: array(&v["orientation"]),
    }
}

fn parse_commands(v: &Value) -> Commands {
    Commands {
        thrust: num(&v["thrust"]),
        pitch_rate: num(&v["pitch_rate"]),
        roll_rate: num(&v["roll_rate"]),
        yaw_rate: num(&v["yaw_rate"]),
    }
}

fn distance(a: Vec3, b: Vec3) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn length(a: Vec3) -> f64 {
    distance(a, [0.0; 3])
}

/// The angle between two orientations; q and -q count as the same. Both are normalized first (the recorded
/// quaternions are float32, up to 1e-7 off unit length, which acos alone would read as nearly 1e-3 rad), and the angle
/// is `4·atan2(|q1 - q2|, |q1 + q2|)`, which keeps its digits near zero where acos loses half of them.
fn quat_angle(a: Quat, b: Quat) -> f64 {
    let normalized = |q: Quat| {
        let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
        [q[0] / n, q[1] / n, q[2] / n, q[3] / n]
    };
    let (a, b) = (normalized(a), normalized(b));
    let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    let sign = if dot >= 0.0 { 1.0 } else { -1.0 };
    let difference: f64 = (0..4).map(|i| (a[i] - sign * b[i]).powi(2)).sum::<f64>().sqrt();
    let sum: f64 = (0..4).map(|i| (a[i] + sign * b[i]).powi(2)).sum::<f64>().sqrt();
    4.0 * difference.atan2(sum)
}

/// The worst errors of one check over a whole file: absolute errors, plus each as a fraction of its tolerance
/// (the number that decides pass or fail, since the linear tolerances grow with the magnitude).
#[derive(Default)]
struct Worst {
    position: f64,
    velocity: f64,
    orientation: f64,
    /// Largest error / tolerance over all three, and the step where it happened.
    ratio: f64,
    ratio_step: usize,
}

impl Worst {
    fn compare(&mut self, i: usize, got: &DroneState, want: &DroneState) {
        let dp = distance(got.position, want.position);
        let dv = distance(got.velocity, want.velocity);
        let dq = quat_angle(got.orientation, want.orientation);
        self.position = self.position.max(dp);
        self.velocity = self.velocity.max(dv);
        self.orientation = self.orientation.max(dq);
        let ratio = (dp / (LINEAR_TOLERANCE * (1.0 + length(want.position))))
            .max(dv / (LINEAR_TOLERANCE * (1.0 + length(want.velocity))))
            .max(dq / ANGLE_TOLERANCE);
        // A NaN error must fail rather than slip through a comparison.
        if ratio > self.ratio || ratio.is_nan() {
            self.ratio = ratio;
            self.ratio_step = i;
        }
    }

    fn passed(&self) -> bool {
        self.ratio <= 1.0
    }
}

#[test]
fn physics_vectors() {
    let mut paths: Vec<PathBuf> = fs::read_dir(vectors_dir().join("physics"))
        .expect("vectors/physics exists")
        .map(|entry| entry.expect("readable entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    paths.sort();
    assert!(!paths.is_empty(), "no physics vectors found");

    let mut out = String::from("\n");
    row!(
        out,
        "{:<17} {:>6} | {:>9} {:>9} {:>9} {:>6} | {:>9} {:>9} {:>9} {:>6}",
        "physics vector",
        "steps",
        "roll |dp|",
        "|dv|",
        "angle",
        "/tol",
        "step |dp|",
        "|dv|",
        "angle",
        "/tol"
    );
    let mut failures = Vec::new();
    let mut overall = (Worst::default(), Worst::default());
    for path in &paths {
        let data = load(path);
        let name = data["name"].as_str().unwrap_or("?").to_owned();
        let dt = num(&data["dt"]);
        let params = parse_params(&data["params"]);
        let initial = parse_state(&data["initial"]);
        let steps = data["steps"].as_array().expect("steps array");

        let mut rollout = Worst::default();
        let mut one_step = Worst::default();
        let mut ours = initial;
        let mut recorded_previous = initial;
        for (i, entry) in steps.iter().enumerate() {
            let commands = parse_commands(&entry["commands"]);
            let recorded = parse_state(entry);

            ours = step(&ours, &commands, &params, dt);
            rollout.compare(i, &ours, &recorded);

            let single = step(&recorded_previous, &commands, &params, dt);
            one_step.compare(i, &single, &recorded);
            recorded_previous = recorded;
        }

        row!(
            out,
            "{:<17} {:>6} | {:>9.2e} {:>9.2e} {:>9.2e} {:>6.3} | {:>9.2e} {:>9.2e} {:>9.2e} {:>6.3}",
            name,
            steps.len(),
            rollout.position,
            rollout.velocity,
            rollout.orientation,
            rollout.ratio,
            one_step.position,
            one_step.velocity,
            one_step.orientation,
            one_step.ratio,
        );
        if !rollout.passed() {
            failures.push(format!("{name} rollout: {:.3}x tolerance at step {}", rollout.ratio, rollout.ratio_step));
        }
        if !one_step.passed() {
            failures.push(format!("{name} one-step: {:.3}x tolerance at step {}", one_step.ratio, one_step.ratio_step));
        }
        for (all, this) in [(&mut overall.0, &rollout), (&mut overall.1, &one_step)] {
            all.position = all.position.max(this.position);
            all.velocity = all.velocity.max(this.velocity);
            all.orientation = all.orientation.max(this.orientation);
            all.ratio = all.ratio.max(this.ratio);
        }
    }
    row!(
        out,
        "{:<17} {:>6} | {:>9.2e} {:>9.2e} {:>9.2e} {:>6.3} | {:>9.2e} {:>9.2e} {:>9.2e} {:>6.3}",
        "WORST",
        "",
        overall.0.position,
        overall.0.velocity,
        overall.0.orientation,
        overall.0.ratio,
        overall.1.position,
        overall.1.velocity,
        overall.1.orientation,
        overall.1.ratio,
    );
    row!(out, "(/tol = worst error as a fraction of its tolerance; 1.0 would be the limit)");
    print!("{out}");
    assert!(failures.is_empty(), "physics vectors out of tolerance:\n{}", failures.join("\n"));
}

fn parse_stick_settings(v: &Value) -> StickSettings {
    let mode = v["mode"].as_str().expect("mode string");
    let flag = |axis: &str| v["invert"][axis].as_bool().expect("invert flag");
    let stick_axes = |key: &str| StickAxes {
        throttle: num(&v[key]["throttle"]),
        yaw: num(&v[key]["yaw"]),
        pitch: num(&v[key]["pitch"]),
        roll: num(&v[key]["roll"]),
    };
    let rotation_axes =
        |key: &str| RotationAxes { yaw: num(&v[key]["yaw"]), pitch: num(&v[key]["pitch"]), roll: num(&v[key]["roll"]) };
    StickSettings {
        mode: FlightMode::from_name(mode).unwrap_or_else(|| panic!("unknown mode {mode}")),
        invert: StickAxes { throttle: flag("throttle"), yaw: flag("yaw"), pitch: flag("pitch"), roll: flag("roll") },
        deadzone: stick_axes("deadzone"),
        throttle_centered: v["throttle_centered"].as_bool().expect("throttle_centered"),
        max_thrust: num(&v["max_thrust"]),
        center_rate: rotation_axes("center_rate"),
        max_rate: rotation_axes("max_rate"),
        expo: rotation_axes("expo"),
        ..StickSettings::default()
    }
}

#[test]
fn rates_vectors() {
    let data = load(&vectors_dir().join("rates/rates.json"));
    let cases = data["cases"].as_array().expect("cases array");
    assert!(!cases.is_empty(), "no rates cases found");

    let mut out = String::from("\n");
    row!(
        out,
        "{:<28} {:>7} | {:>9} {:>9} {:>9} {:>9} | {:>6}",
        "rates case",
        "samples",
        "thrust",
        "yaw",
        "pitch",
        "roll",
        "/tol"
    );
    let mut failures = Vec::new();
    let mut overall = 0.0_f64;
    for case in cases {
        let settings = parse_stick_settings(&case["settings"]);
        settings.validate().expect("recorded settings are valid");
        let name = case["settings"]["name"].as_str().unwrap_or("?");
        let samples = case["samples"].as_array().expect("samples array");
        let mut worst = [0.0_f64; 4];
        let mut worst_ratio = 0.0_f64;
        for sample in samples {
            let x = num(&sample["stick"]);
            let sticks = Sticks { throttle: x, yaw: x, pitch: x, roll: x };
            let got = sticks_to_commands(&sticks, &settings);
            let pairs = [
                (got.thrust, num(&sample["throttle"])),
                (got.yaw_rate, num(&sample["yaw"])),
                (got.pitch_rate, num(&sample["pitch"])),
                (got.roll_rate, num(&sample["roll"])),
            ];
            for (axis, (got, want)) in pairs.into_iter().enumerate() {
                let error = (got - want).abs();
                let ratio = error / (RATES_TOLERANCE * (1.0 + want.abs()));
                worst[axis] = worst[axis].max(error);
                if ratio > 1.0 || ratio.is_nan() {
                    failures.push(format!("{name} stick {x}: axis {axis} got {got}, want {want}"));
                }
                worst_ratio = worst_ratio.max(ratio);
            }
        }
        overall = overall.max(worst_ratio);
        row!(
            out,
            "{:<28} {:>7} | {:>9.2e} {:>9.2e} {:>9.2e} {:>9.2e} | {:>6.3}",
            name,
            samples.len(),
            worst[0],
            worst[1],
            worst[2],
            worst[3],
            worst_ratio
        );
    }
    row!(out, "{:<28} {:>7} | {:>39} | {:>6.3}", "WORST", "", "", overall);
    print!("{out}");
    assert!(failures.is_empty(), "rates vectors out of tolerance:\n{}", failures.join("\n"));
}
