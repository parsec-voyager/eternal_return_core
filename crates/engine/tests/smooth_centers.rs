//! centers_smooth.json: the faces a level 0 takes (faces::Faces::near) and the point below as each face near it sees it
//! (centers::centers), on the smooth monkey's map (vectors/engine/map_monkey_penrose.json: its chart made from the mesh
//! by the supplier, each call made again at a `Stop::Need`), against the add-on's Python (tools/record_engine_centers.py
//! --smooth: surface_substitution.near_faces() and Centers over the worlds of the calls recorded in flight on
//! tile_monkey_penrose). The flat cases are vectors.rs's `faces_near` and `centers_seen`; the checks are the same.
//!
//! Exactly: the faces taken, the faces placed and their order, the point's own face's (u, v) and ideal point, the
//! anchor's exact point, every ideal point worked out again from the (u, v) given. Within a tolerance: the (u, v) and
//! left over of the faces placed across sides, as the flat cases: 1e-12 of the window (in map units; the worst seen here
//! is 1.4e-14 of the window for (u, v), 9e-17 for the left over). The Python gets a face's (u, v) from the points of its
//! smooth chart (a point and its first derivatives, a least-squares step), each good to rounding times the face's size's
//! inverse per derivative order; the faces across are within a ring of the point's, the cases' windows reach their sides
//! only, and the face is about the window's size or bigger, so the rounding is not magnified: the flat tolerance holds.

mod common;
#[path = "common/sub_map.rs"]
mod sub_map;

use dashu::integer::IBig;
use dashu::rational::RBig;
use eternal_return_engine::below;
use eternal_return_engine::centers::centers;
use eternal_return_engine::keep::World;
use eternal_return_engine::numbers::quotient;
use eternal_return_engine::tick::Under;
use serde_json::Value;
use sub_map::{SubMap, big, float, floats, ints};

fn fraction(value: &Value) -> RBig {
    RBig::from_parts(big(&value[0]), value[1].as_str().unwrap().parse::<dashu::integer::UBig>().unwrap())
}

fn as_float(x: &RBig) -> f64 {
    quotient(x.numerator(), &IBig::from(x.denominator().clone()))
}

/// A case's world as the tick has it, bridged to the levels' (keep::World::of()): its anchor's exact point is the Python's
fn world_of(map: &SubMap, case: &Value) -> World {
    let world = &case["world"];
    let n = world["n"].as_i64().unwrap();
    let ticked = below::World::new(IBig::ONE << n as usize, float(&world["rho"]), world["face"].as_u64().unwrap() as usize, big(&world["U"]), big(&world["V"]));
    let found = map.asked(|| World::of(&ticked, &map.chart(), n)).unwrap();
    let d = RBig::from(big(&world["anchor"][1]));
    for k in 0..3 {
        let wanted = RBig::from(big(&world["anchor"][0][k])) / &d;
        assert_eq!(RBig::from(found.anchor.x[k].clone()) / RBig::from(found.anchor.d.clone()), wanted, "the anchor's coordinate {k}");
    }
    assert_eq!((found.n, found.rho.to_bits()), (n, float(&world["rho"]).to_bits()));
    found
}

#[test]
fn the_faces_a_shallow_level_zero_takes_on_a_smooth_chart_are_pythons() {
    let (asked, taken, left) = faces_near("monkey_penrose", "centers_smooth.json");
    // (faces taken and faces left out both: a recording of all or none would pass a test that always says so)
    assert!(asked >= 8 && taken >= 1000 && left >= 1000, "{asked} asks took {taken} faces and left {left}");
}

/// centers_smooth_darb.json: the same on the smooth Darb torus (Loop's chart on 1,980 triangles, a girih rule whose tiles
/// are cut to the faces; tools/record_engine_centers.py --smooth over the calls of a flight on it, n 0 to 54): a case's
/// faces are the map's own, and the tolerance is the monkey's. Most of the placed faces are at the walks' ends, across
/// sides of triangles that meet five and seven to a corner
#[test]
fn the_faces_a_shallow_level_zero_takes_on_the_smooth_darb_torus_are_pythons() {
    let (asked, taken, left) = faces_near("darb_torus_smooth", "centers_smooth_darb.json");
    assert!(asked >= 8 && taken >= 1000 && left >= 1000, "{asked} asks took {taken} faces and left {left}");
}

#[test]
fn the_point_below_as_the_faces_near_see_it_on_the_smooth_darb_torus_is_pythons() {
    let across = point_below("darb_torus_smooth", "centers_smooth_darb.json", 9);
    assert!(across >= 30, "{across} faces across sides");
}

fn faces_near(map: &str, file: &str) -> (usize, usize, usize) {
    let map = sub_map::sub_map(map);
    let cases = sub_map::read(file);
    let cases = cases["near"].as_array().unwrap();
    assert!(cases.len() >= 2);
    let (mut asked, mut taken, mut left) = (0, 0, 0);
    for (number, case) in cases.iter().enumerate() {
        let name = format!("case {number} ({}, n {})", case["from"], case["world"]["n"]);
        let world = world_of(&map, case);
        let center = floats(&case["center"]);
        for ask in case["asks"].as_array().unwrap() {
            let found = map.faces.near(&world, [center[0], center[1], center[2]], float(&ask[0]));
            assert_eq!(found, ints(&ask[1]), "{name}: the faces within {}", float(&ask[0]));
            asked += 1;
            taken += found.len();
            left += map.faces.radius.len() - found.len();
        }
    }
    (asked, taken, left)
}

#[test]
fn the_point_below_as_the_faces_near_see_it_on_a_smooth_chart_is_pythons() {
    let across = point_below("monkey_penrose", "centers_smooth.json", 9);
    assert!(across >= 30, "{across} faces across sides");
}

/// The cases of a file of a smooth map's: how many faces were placed across the sides of the point's own
fn point_below(map: &str, file: &str, least_cases: usize) -> usize {
    let map = sub_map::sub_map(map);
    let cases = sub_map::read(file);
    let cases = cases["cases"].as_array().unwrap();
    assert!(cases.len() >= least_cases);
    let (mut placed, mut across, mut singular, mut worst_uv, mut worst_extra) = (0, 0, 0, 0.0f64, 0.0f64);
    for (number, case) in cases.iter().enumerate() {
        let name = format!("case {number} (n {}, window {})", case["world"]["n"], float(&case["window"]));
        let world = world_of(&map, case);
        let (base, d) = ((big(&case["below"]["base"][0]), big(&case["below"]["base"][1])), floats(&case["below"]["d"]));
        let foot = floats(&case["foot"]);
        let foot = [foot[0], foot[1], foot[2]];
        let under = Under { face: case["below"]["face"].as_u64().unwrap() as usize, base: (&base.0, &base.1), d: [d[0], d[1]], height: 0.0, foot };
        let window = float(&case["window"]);
        let found = map.asked(|| centers(&map.mesh, &map.chart(), &map.faces, &world, &under, foot, window)).unwrap();
        let wanted = case["out"].as_array().unwrap();
        // The same faces, placed in the same order (a deep level 0 takes their tiles in it)
        assert_eq!(found.order, wanted.iter().map(|row| row[0].as_i64().unwrap()).collect::<Vec<i64>>(), "{name}: the faces placed");
        assert_eq!((found.uv.len(), found.seen.len()), (wanted.len(), wanted.len()), "{name}: how many");
        // Map units a unit of a face's (u, v)
        let unit = world.rho * 2f64.powi(world.n as i32);
        for (at, row) in wanted.iter().enumerate() {
            let f = row[0].as_i64().unwrap();
            let (u, v, extra) = (fraction(&row[1]), fraction(&row[2]), float(&row[3]));
            let (got_u, got_v) = &found.uv[&f];
            let seen = &found.seen[&f];
            if at == 0 {
                // The point's own face: exact, its ideal point too
                assert_eq!((got_u, got_v), (&u, &v), "{name}: the point below in its own face");
                assert_eq!((&seen.x, &seen.y), (&sub_map::q5(&row[4]), &sub_map::q5(&row[5])), "{name}: its ideal point");
                assert_eq!(seen.extra.to_bits(), 0f64.to_bits(), "{name}: nothing left over in its own face");
            } else {
                let off = (as_float(&(got_u - &u)).abs().max(as_float(&(got_v - &v)).abs()) * unit) / window;
                let off_extra = (seen.extra - extra).abs() / window;
                // A face reached through a corner where the chart's parametrization is singular (Loop's patch at an
                // extraordinary vertex of the Darb torus: the Jacobian's singular values are 1e-7 and 1e-12 there, and
                // which face the walk comes by decides it) has the foot at 1e12 of its units, a least-squares step of
                // 1e21 map units in a Jacobian that is itself only what its depth of evaluation makes it. Such a face
                // is a trillion faces away from the foot in its own frame, so no tile of a window is in it (levels.rs
                // holds the levels' tiles to the Python's on this map); its place is the Python's to a share of
                // itself (the worst seen is 2e-5), what is left over to a billionth of the window
                let far = as_float(&u).abs().max(as_float(&v).abs()) >= SINGULAR;
                let (allowed, allowed_extra) = if far { (1e-3 * as_float(&u).abs().max(as_float(&v).abs()) * unit / window, 1e-9) } else { (TOLERANCE, TOLERANCE) };
                singular += far as usize;
                if !far {
                    worst_uv = worst_uv.max(off);
                    worst_extra = worst_extra.max(off_extra);
                }
                assert!(off <= allowed, "{name}: face {f}'s (u, v) is {off} windows off");
                assert!(off_extra <= allowed_extra, "{name}: face {f}'s left over is {off_extra} windows off: {} for {extra}", seen.extra);
                assert_eq!(map.faces.ideal_exact(f as usize, got_u, got_v).unwrap(), (seen.x.clone(), seen.y.clone()), "{name}: face {f}'s ideal point");
                across += 1;
            }
            placed += 1;
        }
    }
    println!("{placed} faces placed, {across} across sides, {singular} of them far in their own frames; worst (u, v) {worst_uv:e} windows, worst left over {worst_extra:e} windows");
    across
}

/// In windows (map units against the case's window): the flat cases' (see the top)
const TOLERANCE: f64 = 1e-12;
/// How far from its face's corner (face units) a placed face's foot is for the step to count as past what a float's
/// Jacobian makes of it: the regular faces are within 150 of it, the singular ones 1e12 (see their use)
const SINGULAR: f64 = 1e6;
