//! sub_giants.json: a substitution map's giant frames levels built for a camera (sub_giants::build) against the add-on's
//! Python (parts_substitution's add_levels_job(), levels_pieces() and parts.exact_build()), on the arguments of window
//! builds recorded in flight on whole maps (a Penrose plane and sphere, a Darb-i Imam torus), deep worlds and shallow, a
//! window split at cubes round the camera or not, the drone at its recorded height and a thousandth, billionth and
//! tenth-billionth of it (for float64 to be enough for all the pieces, some, and none: tools/record_engine_sub_giants.py).
//!
//! The kept levels the windows are cut from are the engine's own (cut by [`Levels::kept_levels`] from the faces down).
//! Exactly: how many pieces reach each window and how many of those float64 is enough for, how many faces and corners
//! each level has, and the faces' sizes (hashed in order). Within the tolerances below: the corners (summed, and a
//! sample of faces one by one).
//!
//! Tolerances. The faces' corners are map units from the camera, a window across or less, and come out of the same
//! kernels the Python runs (the core's: held to the Python's own by pieces.json); the pieces they are given are the
//! Python's to the bit (sub_pieces.rs holds that). They agree to rounding: the worst of the 384 sampled corners is 2.4e-16
//! of its level's window (a last bit of a float64 as big as the window), from the exact way's rounding of the camera's
//! offset (rounded once from numbers of hundreds of digits) and numpy's order of summation. The tolerances leave room for
//! another platform's: the sums to a trillionth of the sum of absolute values, each sampled corner to a trillionth of its
//! level's window.
//!
//! sub_giants_smooth.json: the same on the smooth monkey (a Penrose map on a subdivision surface: its chart made from the
//! mesh by the supplier, each call made again whole at a `Stop::Need`): the 10 window builds recorded in flight (worlds
//! n 15 to 99) and three of them with the drone smaller over the surface, held by the same checks and tolerances: every
//! count and size exactly, the corners within 1.8e-15 of their level's window at worst (the pieces' places, which come
//! from the supplier's chart here and the add-on's there, are the same to the last bit or two: sub_pieces.rs).

mod common;
#[path = "common/sub_map.rs"]
mod sub_map;

use eternal_return_engine::below::{Below, World, below};
use eternal_return_engine::levels::{Here, Levels, Map};
use eternal_return_engine::mesh_giants::GiantShape;
use eternal_return_engine::solids::Piece;
use eternal_return_engine::sub_giants::{self, Ask};
use serde_json::Value;
use std::collections::BTreeMap;
use sub_map::{SubMap, big, float, floats, hash_words, lattice_of, point, read, sub_map};

/// Each sum to this share of the sum of absolute values
const SUM_SHARE: f64 = 1e-12;
/// Each sampled corner to this share of its level's window
const CORNER_SHARE: f64 = 1e-12;

/// The pieces as the map's settings give them (parts.py's "pieces")
fn pieces(v: &Value) -> Vec<Piece> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let axes = p.get("axes").and_then(|a| a.as_str()).unwrap_or("xy");
            let axis = |c: char| "xyz".find(c).unwrap();
            Piece {
                kind: usize::from(p.get("on").and_then(|o| o.as_str()) == Some("edge")),
                a: axis(axes.chars().next().unwrap()),
                b: axis(axes.chars().nth(1).unwrap()),
                polygon: p["polygon"].as_array().unwrap().iter().map(|c| [c[0].as_f64().unwrap(), c[1].as_f64().unwrap()]).collect(),
                low: p.get("low").and_then(|x| x.as_f64()).unwrap_or(0.0),
                high: p.get("high").and_then(|x| x.as_f64()).unwrap_or(1.0),
                open: p.get("open").and_then(|o| o.as_array()).map(|o| o.iter().map(|x| x.as_str().unwrap().to_string()).collect()).unwrap_or_default(),
            }
        })
        .collect()
}

#[test]
fn the_giant_levels_are_pythons_in_floats_and_exact_split_or_not() {
    let c = replay("sub_giants.json");
    assert!(c.with_faces >= 20 && c.split >= 5 && c.mixed >= 1 && c.all_exact >= 5 && c.all_float >= 10, "{} levels with faces, {} split, {} mixed, {} all exact, {} all float", c.with_faces, c.split, c.mixed, c.all_exact, c.all_float);
}

#[test]
fn the_giant_levels_on_a_smooth_chart_are_pythons_in_floats_and_exact_split_or_not() {
    let c = replay("sub_giants_smooth.json");
    assert!(c.with_faces >= 12 && c.split >= 3 && c.mixed >= 1 && c.all_exact >= 3 && c.all_float >= 8, "{} levels with faces, {} split, {} mixed, {} all exact, {} all float", c.with_faces, c.split, c.mixed, c.all_exact, c.all_float);
}

/// sub_giants_smooth_darb.json: the same on the smooth Darb torus (Loop's chart on triangles, tiles cut to the faces: window
/// builds of a flight with the build processes on, n 15 to 240)
#[test]
fn the_giant_levels_on_the_smooth_darb_torus_are_pythons_in_floats_and_exact_split_or_not() {
    let c = replay("sub_giants_smooth_darb.json");
    // (a few hundred faces reach each window of a level that has any: none is split between float64 and exact, as the monkey's are)
    assert!(c.with_faces >= 5, "{} levels with faces, {} split, {} mixed, {} all exact, {} all float", c.with_faces, c.split, c.mixed, c.all_exact, c.all_float);
}

struct Counted {
    with_faces: usize,
    split: usize,
    mixed: usize,
    all_exact: usize,
    all_float: usize,
}

/// A file of window builds, each against the Python's levels
fn replay(file: &str) -> Counted {
    let data = read(file);
    let texts: Vec<&str> = data["worlds"].as_array().unwrap().iter().map(|t| t.as_str().unwrap()).collect();
    let overbuilt = float(&data["overbuilt"]);
    assert_eq!(sub_giants::EXACT_SHARE, float(&data["exact_share"]), "the share of the drone's height float64 may be off by");
    let mut maps: BTreeMap<String, SubMap> = BTreeMap::new();
    let (mut with_faces, mut faces_made, mut split, mut mixed, mut all_exact, mut all_float, mut sampled) = (0, 0, 0, 0, 0, 0, 0);
    let mut worst = 0.0f64;
    for (number, case) in data["cases"].as_array().unwrap().iter().enumerate() {
        let name = case["map"].as_str().unwrap();
        let what = format!("case {number} ({name}, {})", case["from"].as_str().unwrap());
        let map = maps.entry(name.to_owned()).or_insert_with(|| sub_map(name));
        let spec = &data["maps"][name];
        let giant = GiantShape::of(&pieces(&spec["pieces"]));
        let chart = map.chart();
        let text = texts[case["world"].as_u64().unwrap() as usize];
        let (levels_n, world) = World::from_text(text, map.rho, 2, &map.mesh).unwrap();
        assert_eq!(levels_n, case["levels"].as_i64().unwrap(), "{what}: the world's levels");
        let here = Here { text, world: &world, levels: levels_n };
        let of = Map { rule: map.rule, mesh: &map.mesh, chart: &chart, search: &map.search, faces: &map.faces, corner_edges: &map.corner_edges, overbuilt };
        let lattice = lattice_of(map);
        let camera = point(&case["camera"]);
        let (h, view) = (float(&case["h"]), float(&case["view"]));
        let windows: Vec<(i64, f64, f64)> =
            case["windows"].as_array().unwrap().iter().map(|w| (w[0].as_i64().unwrap(), float(&w[1]), float(&w[2]))).collect();
        // The point below the camera: the engine finds the Python's
        let found = map.asked(|| below(&map.mesh, &chart, &map.search, &world, camera, None)).unwrap();
        let b = &case["below"];
        let under = Below {
            face: b["face"].as_u64().unwrap() as usize,
            base: (big(&b["base"][0]), big(&b["base"][1])),
            d: floats(&b["d"]).try_into().unwrap(),
            base_offset: point(&b["base_offset"]),
            foot: point(&b["foot"]),
            normal: None,
            height: float(&b["height"]),
        };
        assert_eq!((found.face, &found.base), (under.face, &under.base), "{what}: the point below");
        let store = Levels::default();
        let ask = Ask { windows: &windows, camera, h, view };
        let made = map.asked(|| sub_giants::build(&of, &lattice, &store, &here, &under, &giant, &ask)).unwrap();
        let answers = case["answers"].as_array().unwrap();
        assert_eq!(made.len(), answers.len(), "{what}: how many levels");
        for (got, wanted) in made.iter().zip(answers) {
            let level = wanted["level"].as_i64().unwrap();
            let what = format!("{what}, level {level}");
            assert_eq!(got.level.level, level, "{what}");
            assert_eq!(got.level.reach, float(&wanted["window"]), "{what}: its window");
            assert_eq!(got.level.size, float(&wanted["size"]), "{what}: its cells' size");
            assert_eq!(got.reaching as u64, wanted["reaching"].as_u64().unwrap(), "{what}: how many pieces reach the window");
            assert_eq!(got.floats as u64, wanted["floats"].as_u64().unwrap(), "{what}: how many of them float64 is enough for");
            match (&got.level.faces, wanted.get("faces")) {
                (None, None) => {}
                (Some((corners, sizes, index)), Some(w)) => {
                    assert_eq!(sizes.len() as u64, w["count"].as_u64().unwrap(), "{what}: how many faces");
                    assert_eq!(corners.len() as u64, 3 * w["corners"].as_u64().unwrap(), "{what}: how many corners");
                    assert_eq!(index.len(), sizes.len(), "{what}: the piece each face is of");
                    assert_eq!(hash_words(&sizes.iter().map(|&s| s as u64).collect::<Vec<_>>()), w["sizes_hash"].as_u64().unwrap(), "{what}: the faces' sizes");
                    let (sum, abs) = (floats(&w["sum"]), floats(&w["sum_abs"]));
                    let mut got_sum = [0.0f64; 3];
                    corners.chunks_exact(3).for_each(|c| (0..3).for_each(|k| got_sum[k] += c[k]));
                    for k in 0..3 {
                        assert!((got_sum[k] - sum[k]).abs() <= SUM_SHARE * abs[k], "{what}: the corners' sum, axis {k}: {} for {}", got_sum[k], sum[k]);
                    }
                    let starts: Vec<usize> = sizes.iter().scan(0usize, |at, &s| { let from = *at; *at += s as usize; Some(from) }).collect();
                    for (r, row) in w["rows"].as_array().unwrap().iter().enumerate() {
                        let at = row.as_u64().unwrap() as usize;
                        let wanted_corners = floats(&w["sample"][r]);
                        let mine = &corners[3 * starts[at]..3 * (starts[at] + sizes[at] as usize)];
                        assert_eq!(mine.len(), wanted_corners.len(), "{what}: face {at}'s corners");
                        for (x, y) in mine.iter().zip(&wanted_corners) {
                            let off = (x - y).abs() / got.level.reach;
                            worst = worst.max(off);
                            assert!(off <= CORNER_SHARE, "{what}: face {at}'s corner: {x} for {y} (window {})", got.level.reach);
                        }
                        sampled += 1;
                    }
                    faces_made += sizes.len();
                    with_faces += 1;
                    split += (view < got.level.reach) as usize;
                }
                (got, wanted) => panic!("{what}: faces {} for {}", got.is_some(), wanted.is_some()),
            }
            if got.reaching > 0 {
                mixed += (got.floats > 0 && got.floats < got.reaching) as usize;
                all_exact += (got.floats == 0) as usize;
                all_float += (got.floats == got.reaching) as usize;
            }
        }
    }
    println!("{with_faces} levels with faces, {faces_made} faces, {sampled} sampled, worst {worst:e}");
    Counted { with_faces, split, mixed, all_exact, all_float }
}
