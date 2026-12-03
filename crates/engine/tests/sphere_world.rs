//! sphere_world.json: a cube sphere map's world and placement against the add-on's own (its sphere.py, recorded by
//! tools/record_engine_sphere_world.py): the worlds' folds, texts and moves exactly, the surface's offset, height
//! and down, rays, the chart backward from a guess, the nearest lattice point and the placed points within
//! rounding.

mod common;

use dashu::integer::IBig;
use dashu::rational::RBig;
use eternal_return_engine::numbers::int_float;
use eternal_return_engine::sphere_chart::{self as chart, Complex, V3};
use eternal_return_engine::sphere_world::{self as sphere, World};
use serde_json::Value;
use std::collections::BTreeMap;

/// Rounding only: the two do the same arithmetic in the same order but for the powers, roots and logarithms of
/// their math libraries (a last bit each) and numpy's sums of products, and no step cancels (that is what the
/// world's formulas are for), so a value's error is a few dozen roundings (1e-13 at most, measured: see the test's
/// printed tallies). A value is compared by its size as a whole (a vector's length), and no less than the size of
/// what it was worked out from where a part of it is a difference (a point straight over the anchor has no offset
/// along the surface but its rounding).
const TOLERANCE: f64 = 1e-12;

fn float(v: &Value) -> f64 {
    f64::from_bits(v.as_u64().expect("a float's bits"))
}

fn floats(v: &Value) -> Vec<f64> {
    v.as_array().expect("floats").iter().map(float).collect()
}

fn v3(v: &Value) -> V3 {
    let f = floats(v);
    [f[0], f[1], f[2]]
}

/// A flat list of floats as points.
fn points(v: &Value) -> Vec<V3> {
    floats(v).chunks(3).map(|c| [c[0], c[1], c[2]]).collect()
}

fn complex(v: &Value) -> Complex {
    Complex::new(float(&v[0]), float(&v[1]))
}

fn whole(v: &Value) -> IBig {
    v.as_str().expect("a whole number in decimal").parse().expect("a whole number")
}

fn wholes(v: &Value) -> [IBig; 3] {
    [whole(&v[0]), whole(&v[1]), whole(&v[2])]
}

/// The largest error of each kind of value met, and how many were compared.
#[derive(Default)]
struct Tally(BTreeMap<String, (usize, f64)>);

impl Tally {
    /// got against want, both flat lists of floats, by the list's size (and no less than `floor`): within
    /// `tolerance` of it. Infinities and NaN must be the same ones.
    fn close(&mut self, kind: &str, at: &str, got: &[f64], want: &[f64], floor: f64, tolerance: f64) {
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
        entry.1 = entry.1.max(error / (tolerance / TOLERANCE));
        assert!(error <= tolerance, "{kind} at {at}: {got:?} where {want:?} is wanted ({error:e} of its size)");
    }

    fn report(&self) {
        for (kind, (count, worst)) in &self.0 {
            println!("{kind}: {count}, the worst off by {worst:.1e} of its size (of its tolerance's, where that is wider)");
        }
    }
}

/// A lattice point found from a float offset D: got is want, or as near it as D's rounding. Next to a cube's corner
/// the lattice pinches (a map unit is up to N^(1/4) units of it), so a point some way off is more units from the
/// anchor than a float has digits for, and the nearest lattice point is then only as good as D, which both sides
/// round: within the tolerance of its step from `from`. Where the step fits a float's digits, it must be the same.
/// Returns whether it's the same.
fn same_lattice_point(at: &str, got: &[IBig; 3], want: &[IBig; 3], from: &[IBig; 3]) -> bool {
    if got == want {
        return true;
    }
    let size = (0..3).map(|i| int_float(&(&want[i] - &from[i])).abs()).fold(0.0, f64::max);
    let off = (0..3).map(|i| int_float(&(&got[i] - &want[i])).abs()).fold(0.0, f64::max);
    assert!(size > 9007199254740992.0 && off <= size * TOLERANCE, "{at}: {got:?} where {want:?} is wanted, from {from:?}");
    false
}

fn vectors() -> Value {
    let path = common::vectors("sphere_world.json");
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))).unwrap()
}

fn world_of(case: &Value) -> World {
    World::new(case["n"].as_i64().unwrap(), wholes(&case["A"]), float(&case["rho"])).expect("a world")
}

fn at_of(case: &Value) -> String {
    format!("the world 2^{} at {}, rho {}", case["n"], case["text"], float(&case["rho"]))
}

#[test]
fn constants_and_worlds() {
    let all = vectors();
    let c = &all["constants"];
    assert_eq!(sphere::GUESS_GROWTH.to_bits(), c["GUESS_GROWTH"].as_u64().unwrap());
    assert_eq!(sphere::GUESS_SLACK.to_bits(), c["GUESS_SLACK"].as_u64().unwrap());
    assert_eq!(sphere::GUESS_TRIES as u64, c["GUESS_TRIES"].as_u64().unwrap());
    assert_eq!(sphere::UNIT_ANGLE.to_bits(), c["unit_angle"].as_u64().unwrap());
    assert_eq!(sphere::LEVEL_SHIFT, c["level_shift"].as_i64().unwrap());
    assert_eq!(sphere::CHART_SIGN, c["chart_sign"].as_i64().unwrap());
    let mut tally = Tally::default();
    let worlds = all["worlds"].as_array().unwrap();
    for case in worlds {
        let at = at_of(case);
        let world = world_of(case);
        let n = case["n"].as_u64().unwrap() as usize;
        assert_eq!(world.text(), case["text"].as_str().unwrap(), "{at}: its text");
        let read = World::from_text(case["text"].as_str().unwrap(), world.rho).expect("a world from its text");
        assert_eq!((read.n, &read.anchor), (world.n, &world.anchor), "{at}: read back from its text");
        assert_eq!(world.folded, wholes(&case["A_f"]), "{at}: the folded anchor");
        let rows: Vec<Vec<i64>> = case["G"].as_array().unwrap().iter().map(|r| r.as_array().unwrap().iter().map(|x| x.as_i64().unwrap()).collect()).collect();
        assert_eq!(world.g.iter().map(|r| r.to_vec()).collect::<Vec<_>>(), rows, "{at}: the fold");
        assert_eq!(world.big_n(), IBig::ONE << n);
        assert_eq!(world.kappa().to_bits(), case["kappa"].as_u64().unwrap(), "{at}: kappa");
        // The normal is the anchor's reference's direction, as good as the chart's own (its roots and powers)
        tally.close("a world's normal", &at, &world.normal(), &floats(&case["normal"]), 1.0, TOLERANCE);
        if !case["to_corner"].is_null() {
            let got = world.to_corner();
            assert_eq!([got.re.to_bits(), got.im.to_bits()], [case["to_corner"][0].as_u64().unwrap(), case["to_corner"][1].as_u64().unwrap()], "{at}: to its corner");
        }
        for cell in case["cells"].as_array().unwrap() {
            let want = RBig::from_parts_signed(whole(&cell[1]), whole(&cell[2]));
            assert_eq!(world.cell(cell[0].as_u64().unwrap() as usize), want, "{at}: the cell of level {}", cell[0]);
        }
        assert_eq!(world.dived_anchor(7), wholes(&case["dived"]), "{at}: dived");
        assert_eq!(World::climbed_anchor(&world.anchor, n.min(2)), wholes(&case["climbed"]), "{at}: climbed");
        // The exact placer's anchor is the world's
        let placer = world.placer(64).expect("a placer");
        assert_eq!((&placer.a, &placer.b, placer.g), (&world.folded[1], &world.folded[2], world.g), "{at}: its placer");
    }
    // What isn't a world: an anchor off the cube, a negative depth, the icosahedron's text, a broken one
    let anchor = |x: i64, y: i64, z: i64| [IBig::from(x), IBig::from(y), IBig::from(z)];
    assert!(World::new(3, anchor(7, 0, 0), 1.0).is_none() && World::new(3, anchor(9, 0, 0), 1.0).is_none());
    assert!(World::new(-1, anchor(1, 0, 0), 1.0).is_none() && World::new(0, anchor(1, -1, 0), 1.0).is_some());
    assert!(World::from_text("ico 4 0 1 2 8 4 4", 1.0).is_none() && World::from_text("3 8 0", 1.0).is_none());
    assert!(World::from_text("3 8 0 -8", 1.0).is_some() && World::from_text("3 8 0 -8 1", 1.0).is_none());
    tally.report();
    println!("{} worlds", worlds.len());
}

#[test]
fn surface_and_rays() {
    let all = vectors();
    let mut tally = Tally::default();
    let (mut lattice_points, mut same) = (0, 0);
    for case in all["worlds"].as_array().unwrap() {
        let at = at_of(case);
        let mut world = world_of(case);
        let big_n = world.big_n();
        for point in case["points"].as_array().unwrap() {
            let p = v3(&point["p"]);
            let at = format!("{at}, the point {p:?}");
            let size = chart::length(p);
            // The offset along the surface is the point's less its lift along the normal: by the point's size, in
            // units
            tally.close("surface_offset", &at, &sphere::surface_offset(&world, p), &floats(&point["offset"]), size / world.rho, TOLERANCE);
            tally.close("height", &at, &[sphere::height(&world, p)], &[float(&point["height"])], size, TOLERANCE);
            tally.close("down", &at, &sphere::down(&world, p), &floats(&point["down"]), 1.0, TOLERANCE);
            for nearest in point["nearest"].as_array().unwrap() {
                let k = nearest[0].as_u64().unwrap() as usize;
                let (anchor, offset) = sphere::nearest_vertex(&mut world, p, &(IBig::ONE << k)).expect("a lattice point");
                let step = wholes(&nearest[1]);
                let want = [0, 1, 2].map(|i| &world.anchor[i] + &step[i]);
                let at = format!("{at}: the nearest point of the lattice of 2^{k} units");
                lattice_points += 1;
                same += same_lattice_point(&at, &anchor, &want, &world.anchor) as usize;
                assert!(anchor.iter().any(|c| *c == big_n || *c == -&big_n), "{at}: on the cube");
                // Its place is the point's along the surface and a step of the lattice: by the larger
                let floor = size.max(world.rho * (1u64 << k) as f64);
                tally.close("nearest_vertex's offset", &at, &offset, &floats(&nearest[2]), floor, TOLERANCE);
            }
        }
        for ray in case["rays"].as_array().unwrap() {
            let (c, r) = (v3(&ray[0]), v3(&ray[1]));
            let got = sphere::ray_hit(&world, c, r);
            tally.close("ray_hit", &format!("{at}, the ray from {c:?} along {r:?}"), &[got], &[float(&ray[2])], 0.0, TOLERANCE);
        }
    }
    tally.report();
    println!("{lattice_points} nearest lattice points, {same} the same and the rest within D's rounding");
}

#[test]
fn inverse_from_guesses() {
    let all = vectors();
    let mut tally = Tally::default();
    for case in all["worlds"].as_array().unwrap() {
        let mut world = world_of(case);
        for (k, inverse) in case["inverse"].as_array().unwrap().iter().enumerate() {
            let at = format!("{}, inverse {k}", at_of(case));
            let ms = points(&inverse["m"]);
            let jacobian = inverse["jacobian"].as_bool().unwrap();
            let found = sphere::inverse_from_guess(&mut world, &ms, float(&inverse["guess"]), jacobian, inverse["estimate"].as_bool().unwrap()).expect("charts");
            // The charts it settled on: the same views
            let views = [found.charts.anchor.e_delta, found.charts.corner.e_delta];
            assert_eq!(views.to_vec(), inverse["e_delta"].as_array().unwrap().iter().map(|e| e.as_i64().unwrap()).collect::<Vec<_>>(), "{at}: its views");
            let corners: Vec<bool> = inverse["corner"].as_array().unwrap().iter().map(|c| c.as_bool().unwrap()).collect();
            assert_eq!(found.corner, corners, "{at}: which reference");
            let folded = points(&inverse["mf"]);
            let reflections = floats(&inverse["R"]);
            let to_corner = world.to_corner();
            for (i, m) in ms.iter().enumerate() {
                let at = format!("{at}, point {i}");
                tally.close("a folded offset", &at, &found.folded[i], &folded[i], chart::length(*m), TOLERANCE);
                tally.close("a fold's reflection", &at, &found.reflections[i].concat(), &reflections[9 * i..9 * i + 9], 1.0, TOLERANCE);
                // The way back loses digits next to the corner (see tests/sphere_chart.rs): a point measured
                // from the anchor keeps the anchor's digits, (|z0| / |z1|)^3 fewer than its own (z the distances
                // from the corner); one measured from the corner, as many fewer as it's nearer the corner than
                // the anchor, whose offset from the corner the two sides round apart
                let want = complex(&inverse["D"][i]);
                let loss = if corners[i] {
                    let corner = found.charts.m_corner;
                    let from_corner = [0, 1, 2].map(|j| found.folded[i][j] - corner[j]);
                    (chart::length(corner) / chart::length(from_corner)).max(1.0)
                } else if to_corner.abs().is_finite() {
                    (to_corner.abs() / (to_corner - want).abs()).powi(3).max(1.0)
                } else {
                    1.0
                };
                if loss > 1e9 {
                    tally.0.entry("D past any digits (not compared)".to_string()).or_insert((0, 0.0)).0 += 1;
                    continue;
                }
                let got = found.d[i];
                tally.close("D", &at, &[got.re, got.im], &[want.re, want.im], 0.0, TOLERANCE * loss);
                if jacobian {
                    let rows: Vec<f64> = found.jacobians.as_ref().unwrap()[i].iter().flat_map(|z| [z.re, z.im]).collect();
                    let wanted: Vec<f64> = inverse["J"].as_array().unwrap()[3 * i..3 * i + 3].iter().flat_map(|z| [float(&z[0]), float(&z[1])]).collect();
                    tally.close("D's Jacobian", &at, &rows, &wanted, 0.0, TOLERANCE * loss);
                }
            }
        }
    }
    tally.report();
}

#[test]
fn placed_points() {
    let all = vectors();
    let mut tally = Tally::default();
    for case in all["worlds"].as_array().unwrap() {
        let at = at_of(case);
        let mut world = world_of(case);
        for placed in case["placed"].as_array().unwrap() {
            let deltas = points(&placed["deltas"]);
            let (view, lift) = (float(&placed["view"]), float(&placed["lift"]));
            let offsets = sphere::surface_offsets(&mut world, &deltas, view).expect("charts");
            let (places, normals) = sphere::placed(&mut world, &deltas, view, lift).expect("charts");
            let wanted = (points(&placed["offsets"]), points(&placed["points"]), points(&placed["normals"]));
            // R lift, the size of a lifted point's parts
            let raised = if lift != 0.0 { lift * world.rho * 2f64.powi(world.n as i32) } else { 0.0 };
            for (i, delta) in deltas.iter().enumerate() {
                let at = format!("{at}, the point {delta:?} off, lifted {lift}");
                // A point across a wall is its mirror image's offset and the wall's shift, each the size of the
                // anchor's distance from the wall at most: by the view's size, not only its own
                tally.close("surface_offsets", &at, &offsets[i], &wanted.0[i], view, TOLERANCE);
                tally.close("placed points", &at, &places[i], &wanted.1[i], (world.rho * view).max(raised), TOLERANCE);
                tally.close("placed normals", &at, &normals[i], &wanted.2[i], 1.0, TOLERANCE);
            }
        }
    }
    tally.report();
}

#[test]
fn moves() {
    let all = vectors();
    let mut tally = Tally::default();
    let (mut count, mut same) = (0, 0);
    for case in all["worlds"].as_array().unwrap() {
        let mut world = world_of(case);
        for (k, step) in case["moves"].as_array().unwrap().iter().enumerate() {
            let at = format!("{}, move {k} ({})", at_of(case), step["move"]);
            count += 1;
            let before = (world.n, world.anchor.clone());
            let offset = match step["move"].as_str().unwrap() {
                "recenter" => sphere::recenter(&mut world, v3(&step["p"]), float(&step["reach"])),
                "dive" => {
                    sphere::dive(&mut world, step["k"].as_u64().unwrap() as usize);
                    tally.close("a dived world's normal", &at, &world.normal(), &floats(&step["normal"]), 1.0, TOLERANCE);
                    None
                }
                _ => {
                    let depth = step["k"].as_u64().unwrap() as usize;
                    assert_eq!(sphere::can_climb(&world, depth), step["can"].as_bool().unwrap(), "{at}: whether it can");
                    sphere::climb(&mut world, depth, v3(&step["p"]))
                }
            };
            // The world after it: the recorded one, its anchor to D's rounding where the move is longer than a
            // float's digits (measured from where the anchor was, at the new depth). The next move starts from the
            // recorded one, so that a rounding apart here isn't one there
            let want = World::from_text(step["text"].as_str().unwrap(), world.rho).expect("a recorded world");
            assert_eq!(world.n, want.n, "{at}: the depth after it");
            let from = if want.n >= before.0 {
                before.1.map(|c| c << (want.n - before.0) as usize)
            } else {
                World::climbed_anchor(&before.1, (before.0 - want.n) as usize)
            };
            same += same_lattice_point(&format!("{at}: the anchor after it"), &world.anchor, &want.anchor, &from) as usize;
            world = want;
            match step.get("offset") {
                Some(want) if !want.is_null() => {
                    let p = v3(&step["p"]);
                    let floor = chart::length(p).max(world.rho);
                    tally.close("a move's offset", &at, &offset.expect("a move"), &floats(want), floor, TOLERANCE);
                }
                _ => assert!(offset.is_none(), "{at}: no move"),
            }
        }
    }
    tally.report();
    println!("{count} moves, {same} to the same anchor and the rest within D's rounding");
}
