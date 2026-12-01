//! Which of a level's bars a point is in ([`eternal_return_engine::inside`]): a square bar worked out by hand, and asks
//! recorded in flight on the Penrose and Darb maps with the add-on's own answers (vectors/engine/inside.json, recorded
//! by its tools/probes/bar_at_check.py).

mod common;

use eternal_return_engine::inside::{Bars, Index, Rule, Tiles, bar, bar_indexed};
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
    let path = common::vectors("inside.json");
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
        // And from an index of the tiles: the same, to the bit
        let index = Index::new(&rule);
        assert_eq!(bar_indexed(&index, &tiles, case["f"].as_i64().unwrap(), [here[0], here[1]], float(&case["per"]), float(&case["clearance"]), &rule, &bars), (found, clearance), "case {number}: indexed");
    }
    assert!(in_bar > 0, "some recorded asks are in a bar");
}

#[test]
fn an_index_finds_what_a_look_at_every_tile_finds() {
    // Tiles of two kinds on three faces, scattered over 200 x 200 level units, turned and mirrored every way; points
    // all over, and past what the index's squares can say (looked at the way every tile is)
    let mut state = 99u64;
    let mut next = || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (state >> 11) as f64 / (1u64 << 53) as f64
    };
    let n = 3000;
    let face: Vec<i64> = (0..n).map(|_| (next() * 3.0) as i64).collect();
    let rel: Vec<f64> = (0..2 * n).map(|_| next() * 200.0 - 100.0).collect();
    let rot: Vec<i64> = (0..n).map(|_| (next() * 4.0) as i64).collect();
    let mirror: Vec<i64> = (0..n).map(|_| (next() * 2.0) as i64).collect();
    let kind: Vec<i64> = (0..n).map(|_| (next() * 2.0) as i64).collect();
    let tiles = Tiles { face: &face, rel: &rel, rot: &rot, mirror: &mirror, kind: &kind };
    // Quarter turns, mirrored across x
    let orient: Vec<f64> = (0..4)
        .flat_map(|r| {
            let (c, s) = ([1.0, 0.0, -1.0, 0.0][r], [0.0, 1.0, 0.0, -1.0][r]);
            [c, -s, s, c, c, s, s, -c]
        })
        .collect();
    let rule = Rule { orient: &orient, middles: &[0.3, 0.1, -0.2, 0.4], radii: &[1.5, 1.0], kinds: &[0, 1], reach: 3.5 };
    let bars = squares_of_two_kinds();
    let index = Index::new(&rule);
    let mut found = 0;
    for _ in 0..2000 {
        let f = (next() * 4.0) as i64;
        let here = [next() * 220.0 - 110.0, next() * 220.0 - 110.0];
        let plain = bar(&tiles, f, here, 2.0, 50.0, &rule, &bars);
        assert_eq!(bar_indexed(&index, &tiles, f, here, 2.0, 50.0, &rule, &bars), plain, "face {f} at {here:?}");
        found += plain.0.is_some() as usize;
    }
    assert!(found > 0, "some points are in a bar");
    // A face whose tiles are in two clumps far apart (squares widened till there are few enough), asked near both
    let far_face: Vec<i64> = vec![7; n];
    let far_rel: Vec<f64> = (0..n).flat_map(|t| {
        let away = if t % 2 == 0 { 0.0 } else { 3e6 };
        [rel[2 * t] + away, rel[2 * t + 1] - away]
    }).collect();
    let spread = Tiles { face: &far_face, rel: &far_rel, rot: &rot, mirror: &mirror, kind: &kind };
    let spread_index = Index::new(&rule);
    for _ in 0..500 {
        let away = if next() < 0.5 { 0.0 } else { 3e6 };
        let here = [next() * 220.0 - 110.0 + away, next() * 220.0 - 110.0 - away];
        assert_eq!(bar_indexed(&spread_index, &spread, 7, here, 2.0, 50.0, &rule, &bars), bar(&spread, 7, here, 2.0, 50.0, &rule, &bars), "spread at {here:?}");
    }
    // Points past a whole number's range: every tile on the face looked at, the same answer
    for here in [[1e300, 0.0], [f64::INFINITY, 1.0], [f64::NAN, 0.0]] {
        assert_eq!(bar_indexed(&index, &tiles, 1, here, 2.0, 50.0, &rule, &bars).0, bar(&tiles, 1, here, 2.0, 50.0, &rule, &bars).0);
    }
}

/// squares() for kinds 0 and 1
fn squares_of_two_kinds() -> BTreeMap<i64, Bars> {
    let mut bars = squares();
    let one = squares().remove(&0).unwrap();
    bars.insert(1, one);
    bars
}

#[test]
fn a_cells_maps_piece_and_its_clearance() {
    use dashu::integer::IBig;
    use eternal_return_engine::inside::{CellMotif, cell};
    // One piece in a square cell, the square [0.25, 0.75]^2, its paint 3; a world of 4 cells across a face (2 levels
    // of 2), rho and sigma 1: level 0's cell the face, 4 units across
    let mut motif = CellMotif::default();
    let square = vec![0.25, 0.25, 0.75, 0.25, 0.75, 0.75, 0.25, 0.75];
    motif.bars.insert(0, Bars { polygons: square, reversed: Vec::new(), width: 4, counts: vec![4], edges: vec![false] });
    motif.paints.insert(0, vec![3]);
    let (n, one) = (IBig::from(4), IBig::from(1));
    // The middle of cell (1, 1): in the piece, a quarter of a cell (1 unit at level 2) from its edges; the face's
    // nearest side 0.375 of it (1.5 units) away
    assert_eq!(cell(&n, 2, 2, 1.0, 2, 4, (&one, &one), [0.5, 0.5], 1.0, &motif), (Some((false, 3)), 0.25));
    // Its corner: outside the piece, a quarter of a cell short of two of its sides; the face's sides a quarter away
    assert_eq!(cell(&n, 2, 2, 1.0, 2, 4, (&one, &one), [0.0, 0.0], 1.0, &motif), (None, 0.25));
    // Level 1 (2 cells across): the same point is (0.75, 0.75) of cell (0, 0), the piece's corner: in it, on its edge
    assert_eq!(cell(&n, 2, 2, 1.0, 1, 4, (&one, &one), [0.5, 0.5], 1.0, &motif).0, Some((false, 3)));
    // A d that isn't finite: no answer
    assert!(cell(&n, 2, 2, 1.0, 2, 4, (&one, &one), [f64::NAN, 0.0], 1.0, &motif).1.is_nan());
}
