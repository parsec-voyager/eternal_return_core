//! The golden vectors of `vectors/engine/`: what the engine's builds gave for inputs taken from real flights, to
//! the bit. The same vectors check the Python binding (`python/tests/test_engine.py`).

use eternal_return_engine::tiling::{Polygons, split_near};
use serde_json::Value;

fn vectors(name: &str) -> Vec<Value> {
    let path = format!("{}/../../vectors/engine/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
    let whole: Value = serde_json::from_str(&text).unwrap();
    whole["cases"].as_array().unwrap().clone()
}

/// Numbers written as their 64 bits.
fn floats(value: &Value) -> Vec<f64> {
    value.as_array().unwrap().iter().map(|bits| f64::from_bits(bits.as_u64().unwrap())).collect()
}

fn float(value: &Value) -> f64 {
    f64::from_bits(value.as_u64().unwrap())
}

fn ints(value: &Value) -> Vec<i64> {
    value.as_array().unwrap().iter().map(|x| x.as_i64().unwrap()).collect()
}

/// The same number: the same bits, or equal (a zero of either sign).
fn same(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits() || a == b
}

#[test]
fn split_near_matches_the_recorded_builds() {
    let cases = vectors("split_near.json");
    assert!(cases.len() >= 10);
    for (number, case) in cases.iter().enumerate() {
        let polygons = Polygons {
            points: floats(&case["points"]),
            counts: ints(&case["counts"]),
            width: case["width"].as_u64().unwrap() as usize,
            d: case["d"].as_u64().unwrap() as usize,
        };
        let middle = floats(&case["middle"]);
        let (pieces, rows) =
            split_near(&polygons, [middle[0], middle[1], middle[2]], float(&case["tile"]), float(&case["ratio"])).unwrap();
        let from = &case["from"];
        assert_eq!(pieces.width as u64, case["out_width"].as_u64().unwrap(), "case {number} ({from}): width");
        assert_eq!(pieces.counts, ints(&case["out_counts"]), "case {number} ({from}): counts");
        assert_eq!(rows, ints(&case["out_rows"]), "case {number} ({from}): rows");
        let wanted = floats(&case["out_points"]);
        assert_eq!(pieces.points.len(), wanted.len(), "case {number} ({from}): how many numbers");
        let off = pieces.points.iter().zip(&wanted).filter(|&(&a, &b)| !same(a, b)).count();
        assert_eq!(off, 0, "case {number} ({from}): {off} of {} numbers differ", wanted.len());
    }
}
