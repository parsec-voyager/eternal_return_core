//! sphere_pieces.json: the cube sphere map's 3D frames level against the add-on's own (parts_sphere.py, recorded by
//! tools/record_engine_sphere_pieces.py): the cube's mesh; the chart's measures (cells, the lattice point below and its
//! key, near, where the drone is in its cell, the distortion, cells' sizes, where a level built for another world is);
//! and instanced levels round the point below, each: its posts and beams counted, a sample of them and their sums, the
//! lattice rows they stand on (keys exactly), where the point is in the map (floats, or decimals to the last digit),
//! and the camera in the pieces' own units.

mod common;

use dashu::integer::{IBig, UBig};
use dashu::rational::RBig;
use eternal_return_engine::layout::Solids;
use eternal_return_engine::mesh::Key;
use eternal_return_engine::sphere_exact::Decimal;
use eternal_return_engine::sphere_pieces::{self as sp, Cube, LazyPlacer, Origin};
use eternal_return_engine::sphere_plan::Below;
use eternal_return_engine::sphere_world::World;
use serde_json::Value;
use std::collections::BTreeMap;

/// Rounding only. The Python places a lattice point in numpy's order of operations (sums of products, powers and
/// logarithms of its math library) and the pieces' lay-out in numpy's too; the two do the same arithmetic otherwise,
/// and a piece's own units keep every difference of two places a few bits from the point it's round (no step
/// cancels: that's what the level's own world is for), so a value's error is a few dozen roundings of its size: 2e-14 at
/// most, measured (the tallies printed). The one exception is the camera in the pieces' units, which is the camera less
/// the point's place over a unit of the level, far smaller than either: it is held to the float64 rounding of that place
/// the add-on itself allows for (the `rounding` it returns), which is how far two roundings of it can put it apart.
const TOLERANCE: f64 = 1e-12;

fn float(v: &Value) -> f64 {
    f64::from_bits(v.as_u64().expect("a float's bits"))
}

fn floats(v: &Value) -> Vec<f64> {
    v.as_array().expect("floats").iter().map(float).collect()
}

fn big(v: &Value) -> IBig {
    v.as_str().expect("a whole number in decimal").parse().expect("a whole number")
}

fn fraction(v: &Value) -> RBig {
    RBig::from_parts(big(&v[0]), UBig::try_from(big(&v[1])).expect("a denominator"))
}

fn point(v: &Value) -> [RBig; 3] {
    [fraction(&v[0]), fraction(&v[1]), fraction(&v[2])]
}

fn key_text(key: &Key) -> Vec<String> {
    match key {
        Key::Vertex(v) => vec!["0".into(), v.to_string(), "0".into(), "0".into()],
        Key::Edge(e, t) => vec!["1".into(), e.to_string(), t.to_string(), "0".into()],
        Key::Face(f, i, j) => vec!["2".into(), f.to_string(), i.to_string(), j.to_string()],
    }
}

fn texts(v: &Value) -> Vec<String> {
    v.as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect()
}

fn decimal_is(got: &Decimal, want: &Value) -> bool {
    got.text() == Some((want[0].as_str().unwrap().to_string(), want[1].as_i64().unwrap()))
}

fn world_of(w: &Value) -> World {
    let anchor = [big(&w["A"][0]), big(&w["A"][1]), big(&w["A"][2])];
    World::new(w["n"].as_i64().unwrap(), anchor, float(&w["rho"])).expect("a world")
}

fn at_of(w: &Value) -> String {
    format!("the world 2^{} {} at {}", w["n"], w["kind"].as_str().unwrap(), w["text"].as_str().unwrap())
}

/// The largest error of each kind of value met.
#[derive(Default)]
struct Tally(BTreeMap<String, (usize, f64)>);

impl Tally {
    /// got against want (flat lists of floats), by the list's size (and no less than `floor`)
    fn close(&mut self, kind: &str, at: &str, got: &[f64], want: &[f64], floor: f64) {
        assert_eq!(got.len(), want.len(), "{kind} at {at}: how many numbers");
        let entry = self.0.entry(kind.to_string()).or_insert((0, 0.0));
        entry.0 += 1;
        if want.iter().any(|x| !x.is_finite()) || got.iter().any(|x| !x.is_finite()) {
            for (g, w) in got.iter().zip(want) {
                assert!(g == w || (g.is_nan() && w.is_nan()), "{kind} at {at}: {got:?} where {want:?} is wanted");
            }
            return;
        }
        let size = want.iter().fold(0.0f64, |s, x| s.hypot(*x)).max(floor);
        let off = got.iter().zip(want).fold(0.0f64, |s, (g, w)| s.hypot(g - w));
        let error = if off == 0.0 { 0.0 } else { off / size };
        entry.1 = entry.1.max(error);
        assert!(error <= TOLERANCE, "{kind} at {at}: {got:?} where {want:?} is wanted ({error:e} of its size)");
    }

    fn report(&self) {
        for (kind, (count, worst)) in &self.0 {
            println!("{kind}: {count}, the worst off by {worst:.1e} of its size");
        }
    }
}

fn vectors() -> Value {
    let path = common::vectors("sphere_pieces.json");
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))).unwrap()
}

#[test]
fn the_cube_is_the_adds_ons() {
    let all = vectors();
    let c = &all["constants"];
    assert_eq!(sp::REDUCED, c["REDUCED"].as_i64().unwrap());
    assert_eq!(sp::NEAR_SHIFT as u64, c["NEAR_SHIFT"].as_u64().unwrap());
    assert_eq!(sp::NEAR_N, c["NEAR_N"].as_i64().unwrap());
    assert_eq!(sp::DISTORTION_LIMIT.to_bits(), c["DISTORTION_LIMIT"].as_u64().unwrap());
    assert_eq!(sp::SAG.to_bits(), c["SAG"].as_u64().unwrap());
    assert_eq!(sp::GLOBAL_POINTS, c["GLOBAL_POINTS"].as_f64().unwrap());
    // One cube is shared by every builder thread (the spec says so)
    fn shared<T: Send + Sync>() {}
    shared::<Cube>();
    let cube = Cube::new();
    let faces: Vec<Vec<u64>> = all["cube"]["corners"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f.as_array().unwrap().iter().map(|c| c.as_u64().unwrap()).collect())
        .collect();
    let got: Vec<Vec<u64>> = cube.faces().iter().map(|f| f.iter().map(|&c| c as u64).collect()).collect();
    assert_eq!(got, faces, "the faces' loops");
    for k in ["sigma_lo", "sigma_hi", "bend"] {
        assert!(floats(&all["cube"][k]).iter().all(|&x| x == floats(&all["cube"][k])[0]), "{k}: six alike");
    }
    assert_eq!(floats(&all["cube"]["sigma_lo"])[0], 2.0);
    assert_eq!(floats(&all["cube"]["sigma_hi"])[0], 2.0);
    assert_eq!(floats(&all["cube"]["bend"])[0], 0.0);
}

#[test]
fn the_charts_measures_match() {
    let all = vectors();
    let cube = Cube::new();
    let mut tally = Tally::default();
    for w in all["worlds"].as_array().unwrap() {
        let at = at_of(w);
        let mut world = world_of(w);
        let c = &w["chart"];
        // The point below: its base exactly, its offset within the chart's rounding
        let below = Below::new(&mut world, floats(&c["camera"]).try_into().unwrap()).expect("a point below");
        let base = &c["below"]["base"];
        assert_eq!([below.base[0].to_string(), below.base[1].to_string()], [base[0].as_str().unwrap(), base[1].as_str().unwrap()], "{at}: the base");
        tally.close("below d", &at, &[below.d.re, below.d.im], &[float(&c["below"]["d"][0]), float(&c["below"]["d"][1])], 1.0);
        let to_corner = sp::to_corner(&world, &below);
        tally.close("to corner", &at, &[to_corner], &[float(&c["to_corner"])], 1.0);
        for l in c["levels"].as_array().unwrap() {
            let level = l["level"].as_i64().unwrap();
            let at = format!("{at}, level {level}");
            let cell = world.cell(level as usize);
            assert_eq!(cell, fraction(&l["cell"]), "{at}: the cell");
            let lattice_point = below.lattice_point(&cell).expect("a lattice point");
            assert_eq!(lattice_point.to_vec(), point(&l["point"]).to_vec(), "{at}: the lattice point");
            let key = cube.center(&world, &below, level).expect("a key");
            assert_eq!(key_text(&key), texts(&l["key"]), "{at}: the key");
            let world_point = cube.world_point(&key, level, &cell);
            assert_eq!(world_point.to_vec(), point(&l["world_point"]).to_vec(), "{at}: the key as a world point");
            assert_eq!(sp::on_level(&world, &lattice_point, &cell), l["on_level"].as_bool().unwrap(), "{at}: on level");
            assert_eq!(sp::near(&world, &lattice_point), l["near"].as_bool().unwrap(), "{at}: near");
            assert_eq!(cube.first_radius(level, 11.0) == f64::INFINITY, l["first_radius"].as_str() == Some("inf"), "{at}: the first radius");
            let (corners, side) = sp::cell_place(&world, &below, &cell, level).expect("a cell place");
            tally.close("corners", &at, &corners, &floats(&l["corners"]), 1.0);
            tally.close("side", &at, &[side], &[float(&l["side"])], 1.0);
            let distortion = sp::distortion(world.n, level, to_corner);
            tally.close("distortion", &at, &[distortion], &[float(&l["distortion"])], 1e-300);
        }
        let batch: Vec<i64> = c["sizes"]["levels"].as_array().unwrap().iter().map(|l| l.as_i64().unwrap()).collect();
        let sizes = sp::cell_sizes(&mut world, &batch).expect("sizes");
        tally.close("cell sizes", &at, &sizes, &floats(&c["sizes"]["sizes"]), 1e-300);
        let points: Vec<[RBig; 3]> = c["placed"]["points"].as_array().unwrap().iter().map(point).collect();
        let (places, normals) = sp::placed(&mut world, &points).expect("placed");
        tally.close("placed", &at, &places.concat(), &floats(&c["placed"]["places"]), 1.0);
        tally.close("placed normals", &at, &normals.concat(), &floats(&c["placed"]["normals"]), 1.0);
    }
    for t in all["transforms"].as_array().unwrap() {
        let anchor = [big(&t["A"][0]), big(&t["A"][1]), big(&t["A"][2])];
        let mut world = World::new(t["n"].as_i64().unwrap(), anchor, 1.0).expect("a world");
        let (offset, scale) = sp::transform(&mut world, t["then"].as_str().unwrap()).expect("a transform");
        assert_eq!(scale.to_bits(), t["scale"].as_u64().unwrap(), "transform scale");
        tally.close("transform offset", t["then"].as_str().unwrap(), &offset, &floats(&t["offset"]), 1.0);
    }
    tally.report();
}

#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "held to a Mac's recorded numbers to the last bit: see tests/built.rs")]
fn instanced_levels_match() {
    let all = vectors();
    let cube = Cube::new();
    let s = &all["shape"];
    let solids = Solids {
        vertex_top: float(&s["vertex_top"]),
        vertex_low: float(&s["vertex_low"]),
        vertex_plan: float(&s["vertex_plan"]),
        edge_top: float(&s["edge_top"]),
        meet: float(&s["meet"]),
    };
    let mut tally = Tally::default();
    let (mut exact, mut near, mut cases) = (0, 0, 0);
    for w in all["worlds"].as_array().unwrap() {
        let at = at_of(w);
        let mut world = world_of(w);
        for case in w["cases"].as_array().unwrap() {
            cases += 1;
            let level = case["level"].as_i64().unwrap();
            let at = format!("{at}, level {level}, radius {}", case["radius"]);
            let camera: [f64; 3] = floats(&case["camera"]).try_into().unwrap();
            let h = float(&case["h"]);
            let below = Below::new(&mut world, camera).expect("a point below");
            let center = cube.center(&world, &below, level).expect("a key");
            assert_eq!(key_text(&center), texts(&case["key"]), "{at}: the lattice point");
            let radius = if case["radius"].as_str() == Some("inf") { f64::INFINITY } else { float(&case["radius"]) };
            let mut placer = LazyPlacer::new(world.n, world.rho, h);
            let p = sp::build(&cube, &mut world, level, &center, radius, &solids, true, true, &mut placer)
                .unwrap_or_else(|e| panic!("{at}: {e:?}"));
            let b = &p.built;
            let count = |kind: u8| b.kinds.iter().filter(|&&x| x == kind).count() as u64;
            assert_eq!((count(0), count(1)), (case["posts"].as_u64().unwrap(), case["beams"].as_u64().unwrap()), "{at}: posts and beams");
            assert!(b.kinds.iter().take_while(|&&k| k == 0).count() as u64 == count(0), "{at}: posts first");
            // Where the point is in the map
            match (&p.origin, case["origin"].as_object().unwrap().iter().next().unwrap()) {
                (Origin::Near(o), (kind, want)) if kind == "near" => {
                    near += 1;
                    tally.close("origin", &at, o, &floats(want), 1.0);
                }
                (Origin::Exact(o), (kind, want)) if kind == "exact" => {
                    exact += 1;
                    for k in 0..3 {
                        assert!(decimal_is(&o[k], &want[k]), "{at}: origin {k}: {:?} where {} is wanted", o[k].text(), want[k]);
                    }
                }
                (got, (kind, _)) => panic!("{at}: the origin is {got:?}, where {kind} is wanted"),
            }
            assert_eq!(p.scale_log2, case["scale_log2"].as_i64().unwrap(), "{at}: scale_log2");
            assert_eq!(p.scale().to_bits(), case["scale"].as_u64().unwrap(), "{at}: scale");
            assert_eq!(b.scale.to_bits(), case["scale"].as_u64().unwrap(), "{at}: the level's scale");
            let (local, rounding) = p.camera(&world, camera, &mut placer).expect("a camera");
            // The camera in the pieces' units is the camera less the point's place, over a unit of the level: a float's
            // rounding of the place (the rounding returned, the add-on's bound for it) is as many units as that over the
            // unit, so the two hosts' places, each rounded their own way, put it that far apart and no more
            let want = floats(&case["local"]);
            tally.close("camera rounding", &at, &[rounding], &[float(&case["rounding"])], 1e-300);
            let apart = local.iter().zip(&want).map(|(g, w)| (g - w).abs()).fold(0.0f64, f64::max);
            let size = want.iter().fold(0.0f64, |m, x| m.max(x.abs()));
            assert!(apart <= rounding + TOLERANCE * size, "{at}: camera {local:?} where {want:?} is wanted (rounding {rounding:e})");
            tally.close("camera", &at, &local, &want, rounding / TOLERANCE);
            // The pieces, in the level's own units (a cell's 2^40): sampled whole and summed
            let c = &case["center"];
            tally.close("center", &at, &b.center.0, &floats(&c["point"]), 1.0);
            tally.close("center up", &at, &b.center.1, &floats(&c["up"]), 1.0);
            tally.close("center cell", &at, &[b.center.2], &[float(&c["cell"])], 1.0);
            assert_eq!(p.middle_piece.map(|m| m as i64), case["middle_piece"].as_i64(), "{at}: the middle piece");
            let sample = &case["sample"];
            let rows: Vec<usize> = sample["rows"].as_array().unwrap().iter().map(|r| r.as_u64().unwrap() as usize).collect();
            let (places, sizes, frames) = (floats(&sample["places"]), floats(&sample["sizes"]), floats(&sample["frames"]));
            let (ups, tops, distances) = (floats(&sample["ups"]), floats(&sample["tops"]), floats(&sample["distance_points"]));
            for (n, &r) in rows.iter().enumerate() {
                let reach = p.built.places[r].iter().fold(0.0f64, |m, x| m.max(x.abs()));
                tally.close("places", &at, &b.places[r], &places[3 * n..3 * n + 3], reach);
                tally.close("ups", &at, &b.ups[r], &ups[3 * n..3 * n + 3], 1.0);
                tally.close("distance points", &at, &b.distance_points[r], &distances[3 * n..3 * n + 3], reach);
                tally.close("sizes", &at, &[b.sizes[r]], &[sizes[n]], 1e-300);
                tally.close("tops", &at, &[b.tops[r]], &[tops[n]], 1.0);
                tally.close("frames", &at, &b.frames[r], &frames[9 * n..9 * n + 9], 1.0);
                if r >= p.laid.posts {
                    let scales = floats(&sample["scales"][n]);
                    tally.close("edge scales", &at, &p.edge_scales[r - p.laid.posts], &scales, 1.0);
                }
            }
            // Each piece's lattice rows: the keys exactly, the points on the sphere in the level's units
            let stand_rows: Vec<usize> = sample["stand_rows"].as_array().unwrap().iter().map(|r| r.as_u64().unwrap() as usize).collect();
            for (n, &r) in stand_rows.iter().enumerate() {
                let stand = p.piece_rows(r);
                let keys: Vec<Vec<String>> = stand.iter().map(|&row| key_text(&p.key(row))).collect();
                let want: Vec<Vec<String>> = sample["stands"][n].as_array().unwrap().iter().map(texts).collect();
                assert_eq!(keys, want, "{at}: piece {r}'s lattice points");
                let mine: Vec<f64> = stand.iter().flat_map(|&row| p.points[row]).collect();
                let reach = mine.iter().fold(0.0f64, |m, x| m.max(x.abs()));
                tally.close("lattice points", &at, &mine, &floats(&sample["points"][n]), reach);
                let normals: Vec<f64> = stand.iter().flat_map(|&row| p.normals[row]).collect();
                tally.close("lattice normals", &at, &normals, &floats(&sample["normals"][n]), 1.0);
            }
            let sums = &case["sums"];
            let total = |f: &dyn Fn(usize) -> f64| (0..b.kinds.len()).map(f).sum::<f64>();
            let (sum_places, sum_frames) = (floats(&sums["places"]), floats(&sums["frames"]));
            let pieces = b.kinds.len() as f64;
            let reach = b.places.iter().fold(0.0f64, |m, p| m.max(p[0].abs().max(p[1].abs()).max(p[2].abs())));
            for i in 0..3 {
                tally.close("sum of places", &at, &[total(&|r| b.places[r][i])], &[sum_places[i]], pieces * reach);
            }
            for i in 0..9 {
                tally.close("sum of frames", &at, &[total(&|r| b.frames[r][i])], &[sum_frames[i]], pieces);
            }
            tally.close("sum of sizes", &at, &[total(&|r| b.sizes[r])], &[float(&sums["sizes"])], 1e-300);
            let sum_points = floats(&sums["points"]);
            for i in 0..3 {
                tally.close("sum of lattice points", &at, &[p.points.iter().map(|q| q[i]).sum::<f64>()], &[sum_points[i]], p.points.len() as f64 * reach);
            }
            // A level's point placed exactly: a piece's lattice points with the placer's digits, to the last digit
            if let Some(stand) = case.get("exact_stand") {
                let row = stand["row"].as_u64().unwrap() as usize;
                assert_eq!(placer.digits as u64, stand["digits"].as_u64().unwrap(), "{at}: digits");
                let (points, normals) = p.exact_placed(&cube, &world, &mut placer, &p.piece_rows(row)).expect("exact points");
                for (n, (pt, nr)) in points.iter().zip(&normals).enumerate() {
                    for k in 0..3 {
                        assert!(decimal_is(&pt[k], &stand["points"][n][k]), "{at}: exact point {n}.{k}");
                        assert!(decimal_is(&nr[k], &stand["normals"][n][k]), "{at}: exact normal {n}.{k}");
                    }
                }
            }
        }
    }
    println!("{cases} levels: {near} placed in floats, {exact} with digits");
    assert!(near > 20 && exact > 20, "both placements are covered");
    tally.report();
}

#[test]
fn keys_round_trip() {
    let cube = Cube::new();
    for level in 1..7i64 {
        let m = IBig::ONE << level as usize;
        let cell = RBig::from(IBig::from(2)) / RBig::from(m.clone());
        // Every lattice point of a few faces' grids, and the cube's corners and edges' points
        for (f, i, j) in [(0, IBig::ZERO, IBig::ZERO), (1, m.clone(), IBig::ZERO), (2, IBig::ONE, m.clone()), (3, m.clone() - IBig::ONE, IBig::ONE), (4, IBig::ZERO, IBig::ZERO), (5, m.clone(), m.clone())] {
            let key = cube.mesh().key(f, &i, &j, &m);
            // (the cube's own units: its cells at this level are 2 / M of them)
            let p = cube.world_point(&key, level, &cell);
            assert_eq!(cube.key_of(&p, &cell, level), Some(key), "level {level}, face {f} ({i}, {j})");
        }
    }
}
