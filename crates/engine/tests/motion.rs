//! The drone's motion ([`eternal_return_engine::motion`]) on calls recorded in flight (vectors/engine/motion.json: the
//! add-on's schedule.Motion in a tile_monkey dive, 4,000 calls in their order on one Motion, loops and recenters
//! among them, by its tools/probes/motion_check.py, which also holds every call of whole flights to the bit): made in
//! turn of one Motion, each answer the add-on's. To within 1e-12 of it: the platform's ln and expm1 may be a bit off
//! macOS's, and the smoothing carries it on.

mod common;

use eternal_return_engine::motion::Motion;
use serde_json::Value;

fn float(v: &Value) -> f64 {
    f64::from_bits(v.as_u64().unwrap())
}

fn near(a: f64, b: f64) -> bool {
    a == b || (a - b).abs() <= 1e-12 * a.abs().max(b.abs())
}

#[test]
fn a_flights_calls_come_out_as_the_add_on_answered_them() {
    let path = common::vectors("motion.json");
    let whole: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let cases = whole["cases"].as_array().unwrap();
    assert!(cases.len() >= 1000);
    let mut motion = Motion::default();
    let (mut across, mut exact) = (0, 0);
    for (number, case) in cases.iter().enumerate() {
        let args = case["args"].as_array().unwrap();
        let want: Vec<f64> = case["answer"].as_array().unwrap().iter().map(float).collect();
        let got: Vec<f64> = match case["call"].as_str().unwrap() {
            "velocity" => {
                let point: Vec<f64> = args[1].as_array().unwrap().iter().map(float).collect();
                let placed = args[5].as_array().map(|p| {
                    let p: Vec<f64> = p.iter().map(float).collect();
                    ([p[0], p[1], p[2]], p[3])
                });
                across += placed.is_some() as usize;
                let v = motion.velocity(args[0].as_str().unwrap(), [point[0], point[1], point[2]], float(&args[2]), float(&args[3]), args[4].as_bool().unwrap(), |_last| {
                    placed.expect("placed given whenever the last point was another world's")
                });
                vec![v[0], v[1], v[2], motion.descent]
            }
            "wait" => vec![motion.wait(args[0].as_str().unwrap())],
            "travel" => vec![motion.travel(float(&args[0]))],
            "took" => {
                let engine = args[0].as_str().unwrap();
                motion.took(engine, float(&args[1]));
                vec![motion.wait(engine)]
            }
            "costs_guess" => vec![motion.costs.guess(args[0].as_str().unwrap(), float(&args[1]), float(&args[2]))],
            "costs_took" => {
                let kind = args[0].as_str().unwrap();
                motion.costs.took(kind, if args[1].is_null() { None } else { Some(float(&args[1])) }, float(&args[2]));
                vec![motion.costs.guess(kind, 1.0, eternal_return_engine::motion::COST_FIRST)]
            }
            other => panic!("a call of {other}"),
        };
        assert_eq!(got.len(), want.len());
        assert!(got.iter().zip(&want).all(|(a, b)| near(*a, *b)), "call {number} ({}): {got:?} against {want:?}", case["call"]);
        exact += got.iter().zip(&want).all(|(a, b)| a.to_bits() == b.to_bits()) as usize;
    }
    assert!(across > 0, "some calls after a loop or a recenter");
    eprintln!("{exact} of {} calls to the bit", cases.len());
}
