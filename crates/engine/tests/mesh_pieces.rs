//! A flat-faced surface map's frames levels ([`eternal_return_engine::mesh_pieces`]) against the add-on's own
//! (vectors/engine/mesh_pieces.json, tools/record_engine_mesh_pieces.py: surface.MeshPieces on four maps, at points over
//! each): the lattice point below, to the last digit; as many posts and beams; the point's place in the map and the
//! level's scale; and the pieces' places, sizes, frames, ups, tops and the points their distances are measured from,
//! sampled and summed, to float64's rounding of the lattice's walk (the Python's by numpy, in its own order).

mod common;

use dashu::integer::IBig;
use eternal_return_engine::below::{Below, World};
use eternal_return_engine::chart::{Bilinear, Chart, V3};
use eternal_return_engine::layout::Solids;
use eternal_return_engine::mesh::{Key, Mesh};
use eternal_return_engine::mesh_pieces;
use serde_json::Value;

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

/// The key as the add-on's tuple (kind, a, b, c)
fn tuple(key: &Key) -> [IBig; 4] {
    match key {
        Key::Vertex(v) => [IBig::ZERO, IBig::from(*v), IBig::ZERO, IBig::ZERO],
        Key::Edge(e, t) => [IBig::ONE, IBig::from(*e), t.clone(), IBig::ZERO],
        Key::Face(f, i, j) => [IBig::from(2), IBig::from(*f), i.clone(), j.clone()],
    }
}

/// How far apart two numbers are, against the lengths they were worked from (scale)
fn apart(a: f64, b: f64, scale: f64) -> f64 {
    (a - b).abs() / scale.max(1e-300)
}

#[test]
fn mesh_pieces_match_the_add_on() {
    let data: Value =
        serde_json::from_str(&std::fs::read_to_string(common::vectors("mesh_pieces.json")).unwrap()).unwrap();
    let maps = data["maps"].as_array().unwrap();
    assert!(!maps.is_empty());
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
        let s = &map["solids"];
        let solids = Solids {
            vertex_top: float(&s["vertex_top"]),
            vertex_low: float(&s["vertex_low"]),
            vertex_plan: float(&s["vertex_plan"]),
            edge_top: float(&s["edge_top"]),
            meet: float(&s["meet"]),
        };
        let (posts, beams) = (map["posts"].as_bool().unwrap(), map["beams"].as_bool().unwrap());
        let mut worst = 0.0f64;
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
            let level = case["level"].as_i64().unwrap();
            let radius = if case["radius"].as_str() == Some("inf") { f64::INFINITY } else { float(&case["radius"]) };
            let at = format!("{name}, case {n} (level {level})");
            let center = mesh_pieces::lattice_point(&mesh, &below, levels, k, level).expect("a lattice point");
            let key = tuple(&mesh.key(center.0, &center.1, &center.2, &center.3));
            let want: Vec<IBig> = case["key"].as_array().unwrap().iter().map(big).collect();
            assert_eq!(key.to_vec(), want, "{at}: the lattice point");
            // A level kept whole (the add-on's surface.GLOBAL_POINTS) picked from its whole lattice
            let whole =
                mesh_pieces::is_whole(&mesh, &center.3, GLOBAL_POINTS).then(|| mesh.whole(&chart, &center.3).unwrap());
            let p = mesh_pieces::build(
                &mesh,
                &chart,
                &world,
                levels,
                k,
                level,
                &center,
                radius,
                &solids,
                posts,
                beams,
                whole.as_ref(),
            )
            .unwrap_or_else(|e| panic!("{at}: {e:?}"));
            let count = |kind: u8| p.kinds.iter().filter(|&&x| x == kind).count() as u64;
            let counted = (count(0), count(1));
            let wanted = (case["posts"].as_u64().unwrap(), case["beams"].as_u64().unwrap());
            assert_eq!(counted, wanted, "{at}: posts and beams");
            let mut fields: Vec<(&str, f64)> = Vec::new();
            let mut note = |name: &'static str, e: f64| match fields.iter_mut().find(|(n, _)| *n == name) {
                Some(f) => f.1 = f.1.max(e),
                None => fields.push((name, e)),
            };
            // The point's place in the map and the scale, each from its exact place: to their last bits
            let origin = floats(&case["origin"]);
            for i in 0..3 {
                let e = apart(p.origin[i], origin[i], origin.iter().map(|x| x.abs()).fold(1e-300, f64::max));
                assert!(e <= 1e-15, "{at}: origin {:?} against {origin:?}", p.origin);
            }
            assert!(apart(p.scale, float(&case["scale"]), float(&case["scale"])) <= 1e-15, "{at}: scale");
            // The pieces, in the level's own units (a cell's about one): sampled whole and summed
            let c = &case["center"];
            let (point, up) = (floats(&c["point"]), floats(&c["up"]));
            for i in 0..3 {
                note("center", apart(p.center.0[i], point[i], 1.0));
                note("center up", apart(p.center.1[i], up[i], 1.0));
            }
            note("center cell", apart(p.center.2, float(&c["cell"]), 1.0));
            let sample = &case["sample"];
            let rows: Vec<usize> =
                sample["rows"].as_array().unwrap().iter().map(|r| r.as_u64().unwrap() as usize).collect();
            let (places, sizes, frames) =
                (floats(&sample["places"]), floats(&sample["sizes"]), floats(&sample["frames"]));
            let (ups, tops, distances) =
                (floats(&sample["ups"]), floats(&sample["tops"]), floats(&sample["distance_points"]));
            for (s, &r) in rows.iter().enumerate() {
                let reach = 1.0 + p.places[r].iter().map(|x| x.abs()).fold(0.0, f64::max);
                for i in 0..3 {
                    note("places", apart(p.places[r][i], places[3 * s + i], reach));
                    note("ups", apart(p.ups[r][i], ups[3 * s + i], 1.0));
                    note("distance points", apart(p.distance_points[r][i], distances[3 * s + i], reach));
                }
                note("sizes", apart(p.sizes[r], sizes[s], 1.0));
                note("tops", apart(p.tops[r], tops[s], 1.0));
                for i in 0..9 {
                    note("frames", apart(p.frames[r][i], frames[9 * s + i], 1.0));
                }
            }
            let sums = &case["sums"];
            let total = |f: &dyn Fn(usize) -> f64| (0..p.kinds.len()).map(f).sum::<f64>();
            let (sum_places, sum_frames) = (floats(&sums["places"]), floats(&sums["frames"]));
            let pieces = p.kinds.len() as f64;
            for i in 0..3 {
                let reach = pieces * (1.0 + radius.min(1e3));
                note("sum of places", apart(total(&|r| p.places[r][i]), sum_places[i], reach));
            }
            for i in 0..9 {
                note("sum of frames", apart(total(&|r| p.frames[r][i]), sum_frames[i], pieces));
            }
            note("sum of sizes", apart(total(&|r| p.sizes[r]), float(&sums["sizes"]), pieces));
            let case_worst = fields.iter().map(|f| f.1).fold(0.0, f64::max);
            worst = worst.max(case_worst);
            assert!(case_worst <= 1e-9, "{at}: pieces {case_worst:.1e} apart: {fields:?}");
        }
        println!("{name}: {} cases, worst {worst:.1e}", map["cases"].as_array().unwrap().len());
    }
}
