//! The flight features' golden vectors (`spec/vectors.md`, `vectors/features/`), recorded from the add-on's flight.py
//! by `tools/record_reference_features.py`: every tick replayed through the core's features with the controls the
//! add-on converted and the selection it had, and the drone camera's place and turn, the drone's scale and the clip
//! planes compared with what the add-on left, tick by tick. The recordings ran in float32: a place is good to 1e-4 of
//! the lengths it was worked from (its distance from the origin, and from the selected object it was turned or scaled
//! about), a turn to 5e-4 rad, a scale and the clip planes to 1e-4 of themselves.

use eternal_return_core::features::{Controls, Features, OrbitAxes, Pose, Settings, Target};
use eternal_return_core::physics::quat_multiply;
use eternal_return_core::{Commands, DroneParams, DroneState};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The add-on's floor under min_scale (scaling_settings.DEFAULT_MIN_SCALE)
const DEFAULT_MIN_SCALE: f64 = 1e-6;

fn vectors_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors/features")
}

fn number(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or_else(|| panic!("{k}: not a number"))
}

fn flag(v: &Value, k: &str) -> bool {
    v[k].as_bool().unwrap_or_else(|| panic!("{k}: not true or false"))
}

fn three(v: &Value) -> [f64; 3] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap(), v[2].as_f64().unwrap()]
}

fn four(v: &Value) -> [f64; 4] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap(), v[2].as_f64().unwrap(), v[3].as_f64().unwrap()]
}

/// The scene's settings as the add-on's tick takes them (min_scale no lower than its floor, the loop's factor no more
/// than the limits' ratio), the camera turned on the drone as recorded (camera)
fn settings(s: &Value, camera: [f64; 4]) -> Settings {
    let min_scale = number(s, "min_scale").max(DEFAULT_MIN_SCALE);
    let max_scale = number(s, "max_scale");
    Settings {
        auto_scale: flag(s, "auto_scale"),
        auto_scale_mesh: flag(s, "auto_scale_mesh"),
        auto_scale_max_distance: s.get("auto_scale_max_distance").and_then(|x| x.as_f64()).unwrap_or(0.0),
        // (Recorded before it was a setting: off, as they were flown)
        auto_scale_max_at_start: s.get("auto_scale_max_at_start").and_then(|x| x.as_bool()).unwrap_or(false),
        auto_scale_axes: None,
        bounded: flag(s, "bounded"),
        default_clip_start: number(s, "default_clip_start"),
        scale_lens_clip: flag(s, "scale_lens_clip"),
        scale_lens_clip_zoom: flag(s, "scale_lens_clip_zoom"),
        auto_brake: flag(s, "auto_brake"),
        brake_factor: number(s, "brake_factor"),
        min_scale,
        max_scale,
        loop_factor: flag(s, "loop").then(|| number(s, "loop_factor").min(max_scale / min_scale)),
        loops_go_deeper: false,
        tidal_lock: flag(s, "tidal_lock"),
        tidal_lock_mesh: s.get("tidal_lock_mesh").and_then(|x| x.as_bool()).unwrap_or(false),
        tidal_lock_axes: None,
        gravity_mesh: s.get("gravity_mesh").and_then(|x| x.as_bool()).unwrap_or(false),
        orbit_axes: match s["orbit_axes"].as_str() {
            Some("selected_obj_axes") => OrbitAxes::Selected,
            Some("world_axes") => OrbitAxes::World,
            _ => OrbitAxes::Drone,
        },
        camera,
        camera_tilt: number(s, "camera_tilt"),
        wrap: None,
        unit_log2: 0.0,
        physics: DroneParams { gravity: [0.0; 3], ..DroneParams::default() },
        gravity: number(s, "gravity"),
    }
}

/// The angle between two turns (radians), q and -q the same
fn angle(a: [f64; 4], b: [f64; 4]) -> f64 {
    let n = |q: [f64; 4]| {
        let l = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
        q.map(|x| x / l)
    };
    let (a, b) = (n(a), n(b));
    let s = if a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>() < 0.0 { -1.0 } else { 1.0 };
    let minus: f64 = (0..4).map(|k| (a[k] - s * b[k]).powi(2)).sum::<f64>().sqrt();
    let plus: f64 = (0..4).map(|k| (a[k] + s * b[k]).powi(2)).sum::<f64>().sqrt();
    4.0 * minus.atan2(plus)
}

#[test]
fn features_vectors() {
    let mut files: Vec<PathBuf> = std::fs::read_dir(vectors_dir())
        .expect("vectors/features")
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no feature vectors");
    for path in files {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let name = v["name"].as_str().unwrap_or("?").to_string();
        let initial = &v["initial"];
        // The recorded orientations are the camera's: the drone's is that turned back by the camera's turn on it (the
        // physics thrusts along the drone's up)
        let on_drone =
            if initial["camera_on_drone"].is_null() { [1.0, 0.0, 0.0, 0.0] } else { four(&initial["camera_on_drone"]) };
        let s = settings(&v["settings"], on_drone);
        let back = [on_drone[0], -on_drone[1], -on_drone[2], -on_drone[3]];
        let clip = &initial["clip"];
        let mut f = Features::new(clip[0].as_f64().unwrap(), clip[1].as_f64().unwrap());
        let mut pose = Pose {
            position: three(&initial["position"]),
            orientation: quat_multiply(four(&initial["orientation"]), back),
            frame: [1.0, 0.0, 0.0, 0.0],
            scale: number(initial, "scale"),
        };
        let mut drone = DroneState::default();
        let (mut worst_place, mut worst_turn, mut worst_scale, mut worst_clip) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        // Flown by the thrust: the add-on's physics steps a frame at a time (60 a second), between its ticks, so the
        // replay follows the add-on's path: a tick's features where the last tick's record left the drone, then the
        // physics' move to this one's (auto scale scales about the camera: it doesn't move it); what's checked is what
        // the features made of it, the scale and the clip planes
        let moved = v["moved"].as_bool().unwrap_or(false);
        for (i, step) in v["steps"].as_array().unwrap().iter().enumerate() {
            let c = &step["controls"];
            let controls = Controls {
                commands: Commands {
                    thrust: if moved { 0.0 } else { number(c, "throttle") },
                    pitch_rate: number(c, "pitch"),
                    roll_rate: number(c, "roll"),
                    yaw_rate: number(c, "yaw"),
                },
                scale: number(c, "scale"),
                zoom: number(c, "zoom"),
                lens_clip: number(c, "lens_clip"),
                brake: number(c, "brake"),
                orbit: number(c, "orbit"),
            };
            // The selection the add-on had this tick, the same selection throughout: its origin, and where it's a box
            // (the scenes' target cube) the nearest point of its surface to where the core measures from (the
            // add-on's Mesh settings measure to it)
            let selected = (!step["selected"].is_null()).then(|| three(&step["selected"]));
            let half = step.get("box").filter(|b| !b.is_null()).map(three);
            let mut measure = |p: [f64; 3]| {
                selected.map(|origin| Target {
                    origin,
                    nearest: half.map(|h| [0, 1, 2].map(|k| origin[k] + (p[k] - origin[k]).clamp(-h[k], h[k]))),
                    surface_only: false,
                    rotation: [1.0, 0.0, 0.0, 0.0],
                    selection: 1,
                })
            };
            f.frame(&mut pose, &mut drone, &controls, &s, number(&v, "dt"), &mut measure);
            if moved {
                pose.position = three(&step["position"]);
            }
            // A place to float32's rounding of the lengths it was worked from: its distance from the origin, and from
            // the selected object it was turned or scaled about
            let want = three(&step["position"]);
            let length = |a: [f64; 3]| a.iter().map(|x| x * x).sum::<f64>().sqrt();
            let lever = selected.map_or(0.0, |o| length([want[0] - o[0], want[1] - o[1], want[2] - o[2]]));
            let place = length([pose.position[0] - want[0], pose.position[1] - want[1], pose.position[2] - want[2]])
                / (1.0 + length(want) + lever);
            let turn = angle(quat_multiply(pose.orientation, on_drone), four(&step["orientation"]));
            let scale = (pose.scale / number(step, "scale") - 1.0).abs();
            let clips = &step["clip"];
            let clip = (f.clip_start / clips[0].as_f64().unwrap() - 1.0)
                .abs()
                .max((f.clip_end / clips[1].as_f64().unwrap() - 1.0).abs());
            (worst_place, worst_turn, worst_scale, worst_clip) =
                (worst_place.max(place), worst_turn.max(turn), worst_scale.max(scale), worst_clip.max(clip));
            assert!(
                place <= 1e-4 && turn <= 5e-4 && scale <= 1e-4 && clip <= 1e-4,
                "{name}, tick {i}: place {place:.2e}, turn {turn:.2e}, scale {scale:.2e}, clip {clip:.2e}\n  core {pose:?} clip {} {}\n  add-on {step}",
                f.clip_start,
                f.clip_end
            );
        }
        println!(
            "{name}: worst place {worst_place:.1e}, turn {worst_turn:.1e}, scale {worst_scale:.1e}, clip {worst_clip:.1e}"
        );
    }
}
