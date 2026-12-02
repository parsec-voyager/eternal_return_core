//! A flat-faced surface map's giant frames levels ([`eternal_return_engine::mesh_giants`]) against the add-on's own
//! (vectors/engine/mesh_giants.json, tools/record_engine_mesh_giants.py: surface.add_levels() and parts.exact_build()
//! on four maps, near and very near the surface, with two view windows): the pieces' measures (parts.Shape), each
//! level's pieces picked for its window (kinds and keys, in order, exactly) and the faces cut to it (as many, as many
//! corners, their sum and a sample to a billionth of the window: the Python's sums run in another order).

mod common;

use dashu::integer::IBig;
use eternal_return_engine::below::{Below, World};
use eternal_return_engine::chart::{Bilinear, Chart, V3};
use eternal_return_engine::mesh::{Key, Mesh, Whole};
use eternal_return_engine::mesh_giants::{self, GiantShape, Here};
use eternal_return_engine::mesh_pieces;
use eternal_return_engine::solids::Piece;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

/// The most points a level kept whole has (the add-on's surface.GLOBAL_POINTS)
const GLOBAL_POINTS: f64 = 20000.0;

fn float(v: &Value) -> f64 {
    f64::from_bits(v.as_u64().expect("a float's bits"))
}

fn floats(v: &Value) -> Vec<f64> {
    v.as_array().expect("a list").iter().map(float).collect()
}

fn triples(v: &Value) -> Vec<V3> {
    floats(v).chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect()
}

fn big(v: &Value) -> IBig {
    v.as_str().expect("a whole number as text").parse().expect("a whole number")
}

/// A key as the add-on's tuple (kind, a, b, c), in decimal
fn tuple(key: &Key) -> Vec<String> {
    match key {
        Key::Vertex(v) => vec!["0".into(), v.to_string(), "0".into(), "0".into()],
        Key::Edge(e, t) => vec!["1".into(), e.to_string(), t.to_string(), "0".into()],
        Key::Face(f, i, j) => vec!["2".into(), f.to_string(), i.to_string(), j.to_string()],
    }
}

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
                polygon: p["polygon"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|c| [c[0].as_f64().unwrap(), c[1].as_f64().unwrap()])
                    .collect(),
                low: p.get("low").and_then(|x| x.as_f64()).unwrap_or(0.0),
                high: p.get("high").and_then(|x| x.as_f64()).unwrap_or(1.0),
                open: p
                    .get("open")
                    .and_then(|o| o.as_array())
                    .map(|o| o.iter().map(|x| x.as_str().unwrap().to_string()).collect())
                    .unwrap_or_default(),
            }
        })
        .collect()
}

#[test]
fn giant_levels_match_the_add_on() {
    let data: Value =
        serde_json::from_str(&std::fs::read_to_string(common::vectors("mesh_giants.json")).unwrap()).unwrap();
    let maps = data["maps"].as_array().unwrap();
    assert!(!maps.is_empty());
    let mut with_faces = 0;
    for map in maps {
        let name = map["name"].as_str().unwrap();
        let m = &map["mesh"];
        let corners: Vec<Vec<usize>> = m["corners"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f.as_array().unwrap().iter().map(|c| c.as_u64().unwrap() as usize).collect())
            .collect();
        let mesh =
            Mesh::new(corners.clone(), floats(&m["sigma_lo"]), floats(&m["sigma_hi"]), floats(&m["bend"])).unwrap();
        let flat = Bilinear::new(&triples(&m["positions"]), &corners).unwrap();
        let chart = Chart::Flat(&flat);
        let w = &map["world"];
        let k = w["k"].as_i64().unwrap();
        let (levels, world) = World::from_text(w["text"].as_str().unwrap(), float(&w["rho"]), k, &mesh).unwrap();
        let giant = GiantShape::of(&pieces(&map["pieces"]));
        // The pieces' measures, as parts.Shape has them
        let s = &map["shape"];
        let close = |a: f64, b: f64| (a - b).abs() <= 1e-12 * (1.0 + b.abs());
        let (plan, floor) = (floats(&s["plan"]), floats(&s["floor"]));
        assert!(
            close(giant.plan[0], plan[0]) && close(giant.plan[1], plan[1]),
            "{name}: plan {:?} against {plan:?}",
            giant.plan
        );
        assert!(close(giant.floor[0], floor[0]) && close(giant.floor[1], floor[1]), "{name}: floor");
        assert!(close(giant.past, float(&s["past"])), "{name}: past {} against {}", giant.past, float(&s["past"]));
        assert!(close(giant.solids.meet, float(&s["meet"])), "{name}: meet");
        match (giant.core, s["core"].is_null()) {
            (None, true) => {}
            (Some((r, low, high)), false) => {
                let c = floats(&s["core"]);
                assert!(
                    close(r, c[0]) && close(low, c[1]) && close(high, c[2]),
                    "{name}: core {:?} against {c:?}",
                    giant.core
                );
            }
            (found, _) => panic!("{name}: core {found:?} against {}", s["core"]),
        }
        let mut wholes: BTreeMap<i64, Arc<Whole>> = BTreeMap::new();
        for (n, case) in map["cases"].as_array().unwrap().iter().enumerate() {
            let b = &case["below"];
            let d = floats(&b["d"]);
            let below = Below {
                face: b["face"].as_u64().unwrap() as usize,
                base: (big(&b["base"][0]), big(&b["base"][1])),
                d: [d[0], d[1]],
                base_offset: [0.0; 3],
                foot: [0.0; 3],
                normal: None,
                height: 0.0,
            };
            let camera = floats(&case["camera"]);
            let here = Here {
                mesh: &mesh,
                chart: &chart,
                world: &world,
                levels,
                k,
                below: &below,
                camera: [camera[0], camera[1], camera[2]],
                h: float(&case["h"]),
                view: float(&case["view"]),
            };
            let asked: Vec<(i64, f64, f64)> = case["levels"]
                .as_array()
                .unwrap()
                .iter()
                .map(|l| (l["level"].as_i64().unwrap(), float(&l["window"]), float(&l["size"])))
                .collect();
            for &(level, ..) in &asked {
                let m = IBig::from(k).pow(level.max(0) as usize);
                if mesh_pieces::is_whole(&mesh, &m, GLOBAL_POINTS) && !wholes.contains_key(&level) {
                    wholes.insert(level, Arc::new(mesh.whole(&chart, &m).unwrap()));
                }
            }
            let built = mesh_giants::build(&here, &giant, &asked, &|level| wholes.get(&level).cloned())
                .unwrap_or_else(|e| panic!("{name}, case {n}: {e:?}"));
            for (got, want) in built.iter().zip(case["levels"].as_array().unwrap()) {
                let at = format!("{name}, case {n}, level {}", got.level);
                let faces = want.get("faces");
                match (&got.faces, faces) {
                    (None, None) => {}
                    (Some((corners, sizes, _)), Some(f)) => {
                        with_faces += 1;
                        assert_eq!(sizes.len() as u64, f["count"].as_u64().unwrap(), "{at}: faces");
                        assert_eq!(sizes.iter().sum::<i64>() as u64, f["corners"].as_u64().unwrap(), "{at}: corners");
                        let window = got.reach;
                        let sum = floats(&f["sum"]);
                        for i in 0..3 {
                            let total: f64 = corners.chunks_exact(3).map(|c| c[i]).sum();
                            let count = sizes.iter().sum::<i64>() as f64;
                            assert!(
                                (total - sum[i]).abs() <= 1e-9 * window * count,
                                "{at}: corners' sum {total} against {}",
                                sum[i]
                            );
                        }
                        let starts: Vec<usize> = std::iter::once(0)
                            .chain(sizes.iter().scan(0usize, |s, &n| {
                                *s += n as usize;
                                Some(*s)
                            }))
                            .collect();
                        for (r, sample) in f["rows"].as_array().unwrap().iter().zip(f["sample"].as_array().unwrap()) {
                            let r = r.as_u64().unwrap() as usize;
                            let want = floats(sample);
                            let got = &corners[3 * starts[r]..3 * starts[r + 1]];
                            assert_eq!(got.len(), want.len(), "{at}: face {r}'s corners");
                            for (a, b) in got.iter().zip(&want) {
                                assert!((a - b).abs() <= 1e-9 * window, "{at}: face {r}: {got:?} against {want:?}");
                            }
                        }
                    }
                    (found, want) => panic!(
                        "{at}: faces {:?} against {:?}",
                        found.as_ref().map(|f| f.1.len()),
                        want.map(|f| &f["count"])
                    ),
                }
            }
            // The pieces picked for each level, exactly and in order, from the add-on's record
            for want in case["levels"].as_array().unwrap() {
                let level = want["level"].as_i64().unwrap();
                let window = float(&want["window"]);
                let picked: Vec<(i64, Vec<Vec<String>>)> = want["pieces"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| {
                        (
                            p[0].as_i64().unwrap(),
                            p[1].as_array()
                                .unwrap()
                                .iter()
                                .map(|k| {
                                    k.as_array().unwrap().iter().map(|c| c.as_str().unwrap().to_string()).collect()
                                })
                                .collect(),
                        )
                    })
                    .collect();
                let stretch = mesh_giants::stretch_under(&here);
                let found =
                    mesh_giants::level_keys(&here, &giant, level, window, stretch, wholes.get(&level).map(|w| &**w))
                        .unwrap();
                let found: Vec<(i64, Vec<Vec<String>>)> =
                    found.iter().map(|(kind, keys)| (*kind, keys.iter().map(tuple).collect())).collect();
                assert_eq!(found, picked, "{name}, case {n}, level {level}: the pieces picked");
            }
        }
        println!("{name}: {} cases", map["cases"].as_array().unwrap().len());
    }
    assert!(with_faces > 10, "only {with_faces} levels with faces");
}
