//! kept.json: a substitution map's kept level (kept::Kept) against the add-on's Python, step by step down from
//! labeled faces: level 0, the levels below, trimmed and re-rooted on the way.

mod common;

use dashu::integer::IBig;
use eternal_return_engine::kept::{In, Kept};
use eternal_return_engine::numbers::Element;
use eternal_return_engine::rule::{Rule, Tile};
use serde_json::Value;

fn vectors() -> Vec<Value> {
    let text = std::fs::read_to_string(common::vectors("kept.json")).expect("vectors/engine/kept.json");
    let data: Value = serde_json::from_str(&text).unwrap();
    data["cases"].as_array().unwrap().clone()
}

fn float(value: &Value) -> f64 {
    f64::from_bits(value.as_u64().unwrap())
}

fn element(value: &Value) -> Element {
    std::array::from_fn(|k| value[k].as_str().unwrap().parse::<IBig>().unwrap())
}

fn ints(value: &Value) -> Vec<i64> {
    value.as_array().unwrap().iter().map(|v| v.as_i64().unwrap()).collect()
}

/// A level held against the Python's after a step: its d, scale, roots and tiles to the last digit, its places to
/// a few last bits (numpy's product of the coefficients and the basis is its BLAS's, whose order isn't ours)
fn same(level: &Kept, wanted: &Value, what: &str) -> usize {
    assert_eq!(level.d, wanted["d"].as_i64().unwrap(), "{what}: d");
    assert_eq!(level.scale.to_bits(), wanted["scale"].as_u64().unwrap(), "{what}: scale");
    let roots: Vec<(i64, Element)> = wanted["roots"].as_array().unwrap().iter().map(|r| (r[0].as_i64().unwrap(), element(&r[1]))).collect();
    assert_eq!(level.roots.len(), roots.len(), "{what}: how many roots");
    for (f, tau) in &roots {
        let root = level.roots.get(f).unwrap_or_else(|| panic!("{what}: no root for face {f}"));
        assert_eq!(&root.tau, tau, "{what}: face {f}'s root");
        assert!(root.placed.is_none(), "{what}: face {f}'s root placed");
    }
    assert_eq!(level.tiles.face, ints(&wanted["face"]), "{what}: faces");
    assert_eq!(level.tiles.kind.iter().map(|&k| k as i64).collect::<Vec<_>>(), ints(&wanted["kind"]), "{what}: kinds");
    assert_eq!(level.tiles.rot.iter().map(|&r| r as i64).collect::<Vec<_>>(), ints(&wanted["rot"]), "{what}: turns");
    let mirror: Vec<bool> = wanted["mirror"].as_array().unwrap().iter().map(|m| m.as_bool().unwrap()).collect();
    assert_eq!(level.tiles.mirror, mirror, "{what}: mirrors");
    assert_eq!(level.tiles.coef, ints(&wanted["coef"]), "{what}: coefficients");
    let rel: Vec<f64> = wanted["rel"].as_array().unwrap().iter().map(float).collect();
    assert_eq!(2 * level.rel.len(), rel.len(), "{what}: how many places");
    for (t, place) in level.rel.iter().enumerate() {
        for k in 0..2 {
            let (got, want) = (place[k], rel[2 * t + k]);
            let size = level.tiles.coef[4 * t..4 * t + 4].iter().map(|c| c.unsigned_abs() as f64).sum::<f64>().max(1.0);
            assert!((got - want).abs() <= 4.0 * f64::EPSILON * size, "{what}: tile {t}'s place: {got} for {want}");
        }
    }
    level.tiles.len()
}

#[test]
fn a_kept_levels_walk_down_is_pythons() {
    let cases = vectors();
    assert!(cases.len() >= 4);
    let (mut tiles, mut rerooted) = (0, 0);
    for (number, case) in cases.iter().enumerate() {
        let name = case["rule"].as_str().unwrap();
        let rule = Rule::shared(name).unwrap();
        let world = In { text: "w", levels: case["levels"].as_i64().unwrap(), rho: float(&case["rho"]) };
        let faces: Vec<Vec<Tile>> = case["faces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|face| {
                face.as_array()
                    .unwrap()
                    .iter()
                    .map(|t| Tile { kind: t[0].as_u64().unwrap() as usize, rot: t[1].as_u64().unwrap() as u8, mirror: t[2].as_bool().unwrap(), tau: element(&t[3]) })
                    .collect()
            })
            .collect();
        let near = ints(&case["near"]);
        let center = [0.0; 3];
        let mut level: Option<Kept> = None;
        for (at, step) in case["steps"].as_array().unwrap().iter().enumerate() {
            let op = step["op"].as_str().unwrap();
            let what = format!("case {number} ({name}), step {at} ({op})");
            let next = match (op, level.take()) {
                ("zero", None) => Kept::zero(rule, &world, center, &faces, &near, case["on_face"].as_bool().unwrap()).unwrap(),
                ("below", Some(parent)) => parent.below(rule, &world, center).unwrap(),
                ("take", Some(mut kept)) => {
                    let rows: Vec<usize> = ints(&step["rows"]).into_iter().map(|r| r as usize).collect();
                    kept.take(&rows).unwrap();
                    kept
                }
                ("reroot", Some(mut kept)) => {
                    let before = kept.roots.clone();
                    kept.reroot(rule, step["limit"].as_i64().unwrap());
                    rerooted += kept.roots.iter().filter(|(f, root)| before[f] != **root).count();
                    kept
                }
                _ => panic!("{what}: a step out of place"),
            };
            tiles += same(&next, &step["after"], &what);
            level = Some(next);
        }
    }
    // (the walks really went down and really moved roots: a recording of empty levels would pass anything)
    assert!(tiles > 5000, "{tiles} tiles");
    assert!(rerooted >= 10, "{rerooted} roots moved");
}

#[test]
fn bad_faces_and_rows_are_errors() {
    let rule = Rule::shared("penrose").unwrap();
    let world = In { text: "w", levels: 30, rho: 1.0 };
    assert!(Kept::zero(rule, &world, [0.0; 3], &[], &[0], false).is_err());
    assert!(Kept::zero(rule, &world, [0.0; 3], &[vec![]], &[0], false).is_err());
    assert!(Kept::zero(rule, &world, [0.0; 3], &[vec![]], &[-1], true).is_err());
    let mut level = Kept::zero(rule, &world, [0.0; 3], &[], &[], false).unwrap();
    assert!(level.take(&[0]).is_err());
    level.reroot(rule, 1);
    assert!(level.below(rule, &world, [0.0; 3]).unwrap().tiles.is_empty());
}
