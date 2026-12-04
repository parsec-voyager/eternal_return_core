//! fractal_sierpinski.json and fractal_gem_galaxy.json: the endless digit fractals (the Sierpinski tetrahedron, the gem
//! galaxy's Cantor dust of cubes) against the add-on's own (its fractal.py and endless.py, recorded by
//! tools/record_engine_fractal.py on the maps' files): the exact settings, each level's base for six anchors, which
//! cells are alive, the top levels and their cells, the level ranges, whole level builds (frames, counts, every word the
//! add-on writes for a point, digested, and three builds' first 500 points word for word), keep_background() and
//! choose_digit(), and a flight of loops down and up and recenters replayed step by step (the anchor, the horizon, the
//! random digits, the remainder, the levels rebuilt and every level's frame held after) all to the bit; the closest
//! points, searches, distances and crossings within CLOSE.

mod common;

use dashu::integer::{IBig, UBig};
use dashu::rational::RBig;
use eternal_return_engine::chart::V3;
use eternal_return_engine::fractal::{
    self, Build, Fractal, Lattice, Measures, anchor_text, build_level, choose_digit, crossing, exact, keep_background,
    level_range, make_up_digits, recenter_steps, refresh, scale_anchor, scale_frame, search, search_near, shift_frame,
};
use serde_json::Value;
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

/// The closest points and distances, the searches' and crossings' too, are held within CLOSE of the cell's size (or
/// the point's distance from the origin, whichever is bigger), the rest to the bit: numpy's einsum sums the dot
/// products of the closest point on a triangle in an order of its own (neither left to right nor right to left, and
/// not one per row), which a few last bits of the dot products show, and the triangle's corners and edges then carry
/// them on. Everything else is whole numbers, exact fractions or plain float arithmetic in numpy's order.
const CLOSE: f64 = 1e-12;

const MAPS: [&str; 2] = ["fractal_sierpinski.json", "fractal_gem_galaxy.json"];

fn vectors(name: &str) -> Value {
    let path = common::vectors(name);
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())))
        .unwrap()
}

fn list(v: &Value) -> &Vec<Value> {
    v.as_array().expect("a list")
}

fn float(v: &Value) -> f64 {
    f64::from_bits(v.as_u64().expect("a float's bits"))
}

fn floats(v: &Value) -> Vec<f64> {
    list(v).iter().map(float).collect()
}

fn three(v: &Value) -> V3 {
    let f = floats(v);
    [f[0], f[1], f[2]]
}

fn whole(v: &Value) -> IBig {
    v.as_str().expect("a whole number in decimal").parse().expect("a whole number")
}

fn wholes(v: &Value) -> [IBig; 3] {
    let w: Vec<IBig> = list(v).iter().map(whole).collect();
    [w[0].clone(), w[1].clone(), w[2].clone()]
}

fn fraction(v: &Value) -> RBig {
    let parts = list(v);
    RBig::from_parts(whole(&parts[0]), UBig::try_from(whole(&parts[1])).unwrap())
}

fn frame(v: &Value) -> [RBig; 3] {
    let f: Vec<RBig> = list(v).iter().map(fraction).collect();
    [f[0].clone(), f[1].clone(), f[2].clone()]
}

fn ints(v: &Value) -> Vec<i64> {
    list(v).iter().map(|x| x.as_i64().unwrap()).collect()
}

/// The worst difference seen (a share of its scale), how many values were compared and how many to the bit
#[derive(Default)]
struct Worst(f64, usize, usize);

impl Worst {
    fn near(&mut self, what: &str, got: V3, want: V3, scale: f64) {
        let scale = scale.max(want.iter().fold(0.0f64, |m, x| m.max(x.abs()))).max(1e-300);
        for k in 0..3 {
            let off = (got[k] - want[k]).abs() / scale;
            self.0 = self.0.max(off);
            assert!(off <= CLOSE, "{what}: {got:?} where {want:?} is wanted ({off:.2e} of its scale)");
            self.2 += (got[k].to_bits() == want[k].to_bits()) as usize;
        }
        self.1 += 3;
    }

    fn told(&self) -> String {
        format!("{} values, {} to the bit, the rest within {:.1e} of their scale", self.1, self.2, self.0)
    }

    fn near1(&mut self, what: &str, got: f64, want: f64, scale: f64) {
        self.near(what, [got, 0.0, 0.0], [want, 0.0, 0.0], scale);
    }
}

fn setup(file: &Value) -> Arc<Fractal> {
    Arc::new(Fractal::from_settings(&file["settings"]).expect("the map's settings"))
}

fn anchors(file: &Value) -> Vec<[IBig; 3]> {
    list(&file["anchors"]).iter().map(|t| fractal::parse_anchor(t.as_str().unwrap()).unwrap()).collect()
}

/// The words the add-on writes for a level's points (float32): each point, its parent's, its color and its parent's
fn words(fractal: &Fractal, build: &Build) -> Vec<u32> {
    let parents = build.parent_points(fractal);
    let mut out = Vec::with_capacity(build.points.len() * 14);
    for i in 0..build.points.len() {
        for x in build.points[i].iter().chain(&parents[i]) {
            out.push((*x as f32).to_bits());
        }
        for c in fractal.palette[build.digits[i]].iter().chain(&fractal.palette[build.parents[i]]) {
            out.push(c.to_bits());
        }
    }
    out
}

fn digest(words: &[u32]) -> u64 {
    words
        .iter()
        .enumerate()
        .fold(0u64, |sum, (j, &w)| sum.wrapping_add((w as u64).wrapping_mul((j as u64 + 1).wrapping_mul(0x9E3779B97F4A7C15))))
}

fn check_build(fractal: &Fractal, build: &Build, want: &Value, what: &str) {
    assert_eq!(build.frame, frame(&want["frame"]), "{what}: the frame");
    assert_eq!(build.points.len() as u64, want["count"].as_u64().unwrap(), "{what}: how many points");
    let words = words(fractal, build);
    assert_eq!(digest(&words).to_string(), want["digest"].as_str().unwrap(), "{what}: the points' digest");
    if let Some(kept) = want.get("words") {
        let kept: Vec<u32> = list(kept).iter().map(|w| w.as_u64().unwrap() as u32).collect();
        assert_eq!(&words[..kept.len()], &kept[..], "{what}: the first points word for word");
    }
}

#[test]
fn settings_and_exact_numbers_are_the_python_s() {
    for name in MAPS {
        let file = vectors(name);
        let fractal = setup(&file);
        for case in list(&file["exact"]) {
            let x = float(&case[0]);
            assert_eq!(exact(x), Some(fraction(&case[1])), "{name}: exact({x:e})");
        }
        assert_eq!(fractal.kept.len(), fractal.palette.len().min(fractal.kept.len()));
        let start = fractal::parse_anchor(file["anchor"].as_str().unwrap()).unwrap();
        assert_eq!(anchor_text(&start), file["anchor"].as_str().unwrap(), "{name}: the anchor's text");
    }
}

#[test]
fn bases_alive_cells_and_top_levels_are_the_python_s() {
    for name in MAPS {
        let file = vectors(name);
        let fractal = setup(&file);
        let lattices: Vec<Lattice> = anchors(&file).into_iter().map(|a| Lattice::new(fractal.clone(), a)).collect();
        for case in list(&file["bases"]) {
            let (lat, level) = (&lattices[case[0].as_u64().unwrap() as usize], case[1].as_i64().unwrap());
            assert_eq!(lat.base_index(level), wholes(&case[2]), "{name}: level {level}'s base");
            assert_eq!(lat.into_exact(level), frame(&case[3]), "{name}: level {level}'s base, exactly");
            let into = lat.into(level);
            for (k, want) in floats(&case[4]).iter().enumerate() {
                assert_eq!(into[k].to_bits(), want.to_bits(), "{name}: level {level}'s base as floats");
            }
            assert_eq!(lat.size_f(level).to_bits(), float(&case[5]).to_bits(), "{name}: level {level}'s cell size");
        }
        let lat = &lattices[0];
        for case in list(&file["alive"]) {
            assert_eq!(lat.alive(&wholes(&case[0])), case[1].as_bool().unwrap(), "{name}: alive({:?})", case[0]);
        }
        for case in list(&file["top_levels"]) {
            let lat = &lattices[case[0].as_u64().unwrap() as usize];
            let extent = float(&case[1]);
            assert_eq!(lat.top_level(extent), case[2].as_i64().unwrap(), "{name}: top_level({extent})");
        }
        for case in list(&file["tops"]) {
            let lat = &lattices[case[0].as_u64().unwrap() as usize];
            let cells = lat.top(case[1].as_i64().unwrap(), three(&case[2]), float(&case[3]));
            let flat: Vec<i64> = cells.cells.iter().flatten().copied().collect();
            assert_eq!(flat, ints(&case[4]), "{name}: top()'s cells");
            assert_eq!(cells.digits.iter().map(|&d| d as i64).collect::<Vec<_>>(), ints(&case[5]), "{name}: digits");
            assert_eq!(cells.parents.iter().map(|&d| d as i64).collect::<Vec<_>>(), ints(&case[6]), "{name}: parents");
        }
    }
}

#[test]
fn closest_points_on_the_shapes_are_the_python_s() {
    let file = vectors(MAPS[0]);
    let c = &file["closest"];
    let mut worst = Worst::default();
    for case in list(&c["triangle"]) {
        let p = three(&case[0]);
        let q = fractal::closest_on_triangle(p, three(&case[1]), three(&case[2]), three(&case[3]));
        worst.near("a triangle's closest point", q, three(&case[4]), fractal::norm(p));
    }
    for case in list(&c["tetra"]) {
        let (p, half) = (three(&case[0]), float(&case[1]));
        worst.near("a tetrahedron's closest point", fractal::tetra_closest(p, half), three(&case[2]), half);
    }
    for case in list(&c["octa"]) {
        let (p, half) = (three(&case[0]), float(&case[1]));
        worst.near("an octahedron's closest point", fractal::octa_closest(p, half), three(&case[2]), half);
    }
    for case in list(&c["box"]) {
        let q = fractal::box_closest(three(&case[0]), three(&case[1]));
        let want = three(&case[2]);
        assert!(q.iter().zip(&want).all(|(a, b)| a.to_bits() == b.to_bits()), "a box's closest point: {q:?} {want:?}");
    }
    println!("closest points: {}", worst.told());
}

#[test]
fn searches_and_crossings_find_the_python_s_points() {
    for name in MAPS {
        let file = vectors(name);
        let fractal = setup(&file);
        let lattices: Vec<Lattice> = anchors(&file).into_iter().map(|a| Lattice::new(fractal.clone(), a)).collect();
        let mut worst = Worst::default();
        let check = |worst: &mut Worst, what: &str, got: (Option<V3>, f64), point: &Value, distance: &Value, eye: V3| {
            let scale = fractal::norm(eye).max(fractal.cell_value);
            match (got.0, point.is_null()) {
                (Some(p), false) => worst.near(what, p, three(point), scale),
                (None, true) => {}
                _ => panic!("{what}: found {:?} where the Python found {point}", got.0),
            }
            worst.near1(what, got.1, float(distance), scale);
        };
        for case in list(&file["searches"]) {
            let (lat, eye) = (&lattices[case[0].as_u64().unwrap() as usize], three(&case[1]));
            let guess = (!case[2].is_null()).then(|| float(&case[2]));
            check(&mut worst, &format!("{name}: search_near from {eye:?}"), search_near(lat, eye, guess), &case[3], &case[4], eye);
        }
        for case in list(&file["bounded"]) {
            let (lat, eye) = (&lattices[case[0].as_u64().unwrap() as usize], three(&case[1]));
            check(&mut worst, &format!("{name}: search from {eye:?}"), search(lat, eye, float(&case[2])), &case[3], &case[4], eye);
        }
        let mut hits = 0;
        for case in list(&file["crossings"]) {
            let lat = &lattices[case[0].as_u64().unwrap() as usize];
            let (start, end, first) = (three(&case[1]), three(&case[2]), float(&case[3]));
            let found = search_near(lat, start, None).1;
            worst.near1(&format!("{name}: the distance a crossing starts from"), found, first, fractal::norm(start));
            let got = crossing(lat, start, end, first);
            match (got, case[4].is_null()) {
                (Some((a, b)), false) => {
                    let want = floats(&case[4]);
                    worst.near1(&format!("{name}: a crossing's start"), a, want[0], fractal::norm(start));
                    worst.near1(&format!("{name}: a crossing's end"), b, want[1], fractal::norm(start));
                    hits += 1;
                }
                (None, true) => {}
                _ => panic!("{name}: crossing from {start:?} to {end:?}: {got:?} where the Python has {}", case[4]),
            }
        }
        assert!(hits > 10, "{name}: only {hits} crossings hit");
        println!("{name}: searches and crossings: {}", worst.told());
    }
}

#[test]
fn level_ranges_and_builds_are_the_python_s() {
    for name in MAPS {
        let file = vectors(name);
        let fractal = setup(&file);
        for case in list(&file["ranges"]) {
            let pool = case[2].as_u64().map(|p| p as usize);
            let got = level_range(&fractal, float(&case[0]), float(&case[1]), pool);
            assert_eq!(got, (case[3].as_i64().unwrap(), case[4].as_i64().unwrap()), "{name}: level_range {case}");
        }
        let lattices: Vec<Lattice> = anchors(&file).into_iter().map(|a| Lattice::new(fractal.clone(), a)).collect();
        let mut points = 0;
        for (i, case) in list(&file["builds"]).iter().enumerate() {
            let lat = &lattices[case["anchor"].as_u64().unwrap() as usize];
            let level = case["level"].as_i64().unwrap();
            let build = build_level(lat, level, three(&case["eye"]));
            check_build(&fractal, &build, case, &format!("{name}: build {i}, level {level}"));
            points += build.points.len();
        }
        println!("{name}: {} builds, {points} points", list(&file["builds"]).len());
    }
}

#[test]
fn backgrounds_and_chosen_digits_are_the_python_s() {
    for name in MAPS {
        let file = vectors(name);
        let fractal = setup(&file);
        for case in list(&file["backgrounds"]) {
            let background: Vec<[i64; 3]> = list(&case[1]).iter().map(|d| ints(d).try_into().unwrap()).collect();
            let got = keep_background(
                &wholes(&case[0]),
                &background,
                case[2].as_i64().unwrap(),
                case[3].as_i64().unwrap(),
                case[4].as_i64().unwrap(),
            );
            assert_eq!(got, wholes(&case[5]), "{name}: keep_background {case}");
        }
        for case in list(&file["chosen"]) {
            let mut picks: VecDeque<usize> = ints(&case[3]).iter().map(|&p| p as usize).collect();
            let mut pick = |count: usize| {
                assert_eq!(count, fractal.kept.len());
                picks.pop_front().expect("a digit the Python chose")
            };
            let got = choose_digit(&fractal, &wholes(&case[0]), &whole(&case[1]), three(&case[2]), &mut pick);
            assert!(picks.is_empty(), "{name}: a digit chosen the Python didn't");
            assert_eq!(got, wholes(&case[4]), "{name}: choose_digit {case}");
        }
    }
}

/// The flight replayed: each step's anchor work (made-up digits, a loop's scaling and remainder, a recenter's steps),
/// the held levels' frames relabeled with it, the refresh's levels built (by the distance the add-on asked with) and
/// every held level after; the distances Measures finds where the add-on searched, within CLOSE
#[test]
fn a_flight_of_loops_and_recenters_is_the_python_s() {
    for name in MAPS {
        let file = vectors(name);
        let fractal = setup(&file);
        let pool = Some(file["pool"].as_u64().unwrap() as usize);
        let mut lat = Lattice::new(fractal.clone(), fractal::parse_anchor(file["anchor"].as_str().unwrap()).unwrap());
        let mut horizon = file["horizon"].as_i64();
        let mut held: BTreeMap<i64, [RBig; 3]> = BTreeMap::new();
        let mut measures = Measures::default();
        let mut worst = Worst::default();
        let (mut loops, mut built, mut picked) = (0, 0, 0);
        for (number, step) in list(&file["flight"]).iter().enumerate() {
            let what = format!("{name}: flight step {number} ({})", step["op"]);
            let mut picks: VecDeque<usize> = ints(&step["picks"]).iter().map(|&p| p as usize).collect();
            picked += picks.len();
            let mut pick = |count: usize| {
                assert_eq!(count, fractal.kept.len());
                picks.pop_front().expect("a digit the Python chose")
            };
            let camera = three(&step["camera"]);
            if let Some(closest) = step.get("closest").filter(|c| !c.is_null()) {
                let eye = three(&closest[0]);
                let (point, distance) = measures.visible(&lat, eye);
                let scale = fractal::norm(eye).max(fractal.cell_value);
                assert_eq!(point.is_some(), !closest[1].is_null(), "{what}: whether something's drawn near");
                if let Some(p) = point {
                    worst.near(&format!("{what}: the closest point"), p, three(&closest[1]), scale);
                }
                worst.near1(&format!("{what}: the closest distance"), distance, float(&closest[2]), scale);
            }
            match step["op"].as_str().unwrap() {
                "prepare" => {
                    let (anchor, h) = make_up_digits(&fractal, &lat.anchor, horizon, camera, None, &mut pick);
                    lat = lat.moved(anchor);
                    horizon = h;
                    held.clear();
                }
                "loop" => {
                    loops += 1;
                    let loop_factor = float(&step["loop_factor"]);
                    assert_eq!(anchor_text(&lat.anchor), step["before"].as_str().unwrap(), "{what}: the anchor before");
                    let scaled =
                        scale_anchor(&fractal, &lat.anchor, horizon, loop_factor, three(&step["looped_at"]), &mut pick)
                            .expect("a loop by a power of the factor");
                    match (scaled.remainder, step["remainder"].is_null()) {
                        (Some(r), false) => {
                            let want = three(&step["remainder"]);
                            assert!(r.iter().zip(&want).all(|(a, b)| a.to_bits() == b.to_bits()), "{what}: remainder");
                        }
                        (None, true) => {}
                        (r, _) => panic!("{what}: the remainder {r:?} where the Python's is {}", step["remainder"]),
                    }
                    held = held
                        .iter()
                        .map(|(level, f)| (level - scaled.power, scale_frame(&fractal, f, scaled.power, &scaled.before)))
                        .collect();
                    measures.looped((fractal.factor as f64).powi(scaled.power as i32));
                    lat = lat.moved(scaled.anchor);
                    horizon = scaled.horizon;
                }
                "recenter" => {
                    let steps = recenter_steps(&fractal, three(&step["before"]));
                    assert_eq!(steps.to_vec(), ints(&step["steps"]), "{what}: the steps back");
                    held = held.iter().map(|(level, f)| (*level, shift_frame(&fractal, f, steps))).collect();
                    let anchor: [IBig; 3] = std::array::from_fn(|k| &lat.anchor[k] + IBig::from(steps[k]));
                    lat = lat.moved(anchor);
                }
                "move" => {}
                other => panic!("{what}: no step {other}"),
            }
            assert!(picks.is_empty(), "{what}: a digit the Python chose that wasn't asked for");
            assert_eq!(anchor_text(&lat.anchor), step["anchor"].as_str().unwrap(), "{what}: the anchor");
            assert_eq!(horizon, step["horizon"].as_i64(), "{what}: the horizon");
            // The refresh, by the distance the add-on chose its levels with
            for asked in list(&step["asked"]) {
                let eye = three(&asked[0]);
                let distance = float(&asked[1]);
                let at_most = measures.at_most(&lat, eye);
                worst.near1(&format!("{what}: the distance at most"), at_most, distance, fractal::norm(eye).max(1.0));
                let frames: Vec<(i64, V3)> =
                    held.iter().map(|(level, f)| (*level, f.clone().map(|v| fractal::float(&v)))).collect();
                let near = float(&step["near"]);
                let (coarse, fine, wanted) = refresh(&lat, &frames, eye, distance, near, pool, number == 0);
                held.retain(|level, _| (coarse..=fine).contains(level));
                let recorded = list(&step["built"]);
                let levels: Vec<i64> = recorded.iter().map(|b| b["level"].as_i64().unwrap()).collect();
                assert_eq!(wanted, levels, "{what}: the levels built");
                for want in recorded {
                    let level = want["level"].as_i64().unwrap();
                    let build = build_level(&lat, level, three(&want["eye"]));
                    check_build(&fractal, &build, want, &format!("{what}: level {level}"));
                    held.insert(level, build.frame);
                    built += 1;
                }
            }
            let want: Vec<(i64, [RBig; 3])> =
                list(&step["held"]).iter().map(|h| (h[0].as_i64().unwrap(), frame(&h[1]))).collect();
            let got: Vec<(i64, [RBig; 3])> = held.iter().map(|(l, f)| (*l, f.clone())).collect();
            assert_eq!(got, want, "{what}: the levels held");
        }
        assert!(loops > 40 && built > 400 && picked > 10, "{name}: {loops} loops, {built} builds, {picked} digits made up");
        println!(
            "{name}: {} flight steps, {loops} loops, {built} levels built, {picked} digits made up; distances: {}",
            list(&file["flight"]).len(),
            worst.told()
        );
    }
}
