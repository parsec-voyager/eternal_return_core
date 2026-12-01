//! Which of a level's bars a point is in ([`eternal_return_engine::inside`]): a square bar worked out by hand, and asks
//! recorded in flight on the Penrose and Darb maps with the add-on's own answers (vectors/engine/inside.json, recorded
//! by its tools/probes/bar_at_check.py).

use eternal_return_engine::inside::{Bars, Rule, Tiles, bar};
use serde_json::Value;
use std::collections::BTreeMap;

/// One kind whose bars are a unit square (an outline strip) and a smaller one inside it (not one); no turns
fn squares() -> BTreeMap<i64, Bars> {
    let square = |h: f64| vec![-h, -h, h, -h, h, h, -h, h];
    let polygons = [square(1.0), square(0.5)].concat();
    let reversed: Vec<f64> = [square(1.0), square(0.5)]
        .iter()
        .flat_map(|p| p.chunks_exact(2).rev().flatten().copied().collect::<Vec<f64>>())
        .collect();
    BTreeMap::from([(0, Bars { polygons, reversed, width: 4, counts: vec![4, 4], edges: vec![true, false] })])
}

#[test]
fn a_point_in_a_square_bar_and_its_clearance() {
    // One tile of kind 0 at (10, 0) on face 3, unturned; another on face 4 (not looked at)
    let orient = [1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, -1.0];
    let tiles = Tiles { face: &[3, 4], rel: &[10.0, 0.0, 0.0, 0.0], rot: &[0, 0], mirror: &[0, 0], kind: &[0, 0] };
    let rule = Rule { orient: &orient, middles: &[0.0, 0.0], radii: &[1.5], kinds: &[0], reach: 5.0 };
    let bars = squares();
    // At the tile's middle: in both squares, the first (the outline strip) found first; clearance the inner one's 0.5,
    // in map units at 2 a level unit
    assert_eq!(bar(&tiles, 3, [10.0, 0.0], 2.0, 100.0, &rule, &bars), (Some(true), 1.0));
    // Off to the side, between the squares' edges: in the outer one only, 0.25 from both edges
    assert_eq!(bar(&tiles, 3, [10.75, 0.0], 1.0, 100.0, &rule, &bars), (Some(true), 0.25));
    // Outside both, 2 out: no bar; the clearance bounded by how far round tiles were looked at (5 - 1.5)
    assert_eq!(bar(&tiles, 3, [13.0, 0.0], 1.0, 100.0, &rule, &bars), (None, 2.0));
    // No tile on the face: no bar, the clearance as given
    assert_eq!(bar(&tiles, 7, [0.0, 0.0], 1.0, 9.0, &rule, &bars), (None, 9.0));
}

fn float(value: &Value) -> f64 {
    f64::from_bits(value.as_u64().unwrap())
}

fn floats(value: &Value) -> Vec<f64> {
    value.as_array().unwrap().iter().map(float).collect()
}

fn ints(value: &Value) -> Vec<i64> {
    value.as_array().unwrap().iter().map(|x| x.as_i64().unwrap()).collect()
}

#[test]
fn asks_recorded_in_flight_come_out_as_the_add_on_answered_them() {
    let path = format!("{}/../../vectors/engine/inside.json", env!("CARGO_MANIFEST_DIR"));
    let whole: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let cases = whole["cases"].as_array().unwrap();
    assert!(cases.len() >= 20);
    let mut in_bar = 0;
    for (number, case) in cases.iter().enumerate() {
        let (face, rel, rot, mirror, kind) =
            (ints(&case["face"]), floats(&case["rel"]), ints(&case["rot"]), ints(&case["mirror"]), ints(&case["kind"]));
        let tiles = Tiles { face: &face, rel: &rel, rot: &rot, mirror: &mirror, kind: &kind };
        let (orient, middles, radii, kinds) = (floats(&case["orient"]), floats(&case["middles"]), floats(&case["radii"]), ints(&case["kinds"]));
        let rule = Rule { orient: &orient, middles: &middles, radii: &radii, kinds: &kinds, reach: float(&case["reach"]) };
        let bars: BTreeMap<i64, Bars> = case["bars"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| {
                let bars = Bars {
                    polygons: floats(&b[1]),
                    reversed: floats(&b[2]),
                    width: b[3].as_u64().unwrap() as usize,
                    counts: ints(&b[4]),
                    edges: ints(&b[5]).into_iter().map(|e| e != 0).collect(),
                };
                (b[0].as_i64().unwrap(), bars)
            })
            .collect();
        let here = floats(&case["here"]);
        let (found, clearance) = bar(&tiles, case["f"].as_i64().unwrap(), [here[0], here[1]], float(&case["per"]), float(&case["clearance"]), &rule, &bars);
        assert_eq!(found, case["found"].as_bool(), "case {number}: the bar");
        in_bar += found.is_some() as usize;
        // To within 4 in the last place: recorded on macOS, whose hypot may be a last bit off other platforms', which a
        // division and a multiplication after it can make 2
        let want = float(&case["out_clearance"]);
        assert!(clearance == want || (clearance.to_bits() as i64 - want.to_bits() as i64).abs() <= 4, "case {number}: clearance {clearance:e} against {want:e}");
    }
    assert!(in_bar > 0, "some recorded asks are in a bar");
}
