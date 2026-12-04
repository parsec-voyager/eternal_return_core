//! sphere_plan.json: what a cube sphere map's floor shader is given for the stars, against the add-on's own (its
//! sphere.py, recorded by tools/record_engine_sphere_plan.py): each level's cell at the anchor exactly, the uniform
//! answers, the Newton steps, the point below and its lattice points, and for cameras over each world the plan and
//! the rows of the two buffers; and the add-on's five views of the shader's fixture (godot/tests), whose rows the
//! plan must come to.

mod common;

use dashu::integer::{IBig, UBig};
use dashu::rational::RBig;
use eternal_return_engine::numbers::quotient;
use eternal_return_engine::sphere_chart::V3;
use eternal_return_engine::sphere_plan::{self as plan, Frame, Plan};
use eternal_return_engine::sphere_sierpinski::{Uniform, LEVEL_ROWS};
use eternal_return_engine::sphere_world::{self as sphere, World};
use serde_json::Value;
use std::collections::BTreeMap;

/// Rounding only: the Python and the port do the same arithmetic in the same order but for the math libraries' powers,
/// roots and trigonometry (a last bit each) and numpy's sums of products, and the chart's values are made without
/// cancellation (that is what the world's formulas are for), so a float's error is a few dozen roundings (1e-13 at
/// most, measured: see the tallies printed). A float is compared by its row's or list's size as a whole.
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

fn whole(v: &Value) -> IBig {
    v.as_str().expect("a whole number in decimal").parse().expect("a whole number")
}

fn wholes(v: &Value) -> [IBig; 3] {
    [whole(&v[0]), whole(&v[1]), whole(&v[2])]
}

/// A fraction written "numerator/denominator".
fn fraction(v: &Value) -> RBig {
    let text = v.as_str().expect("a fraction");
    let (n, d) = text.split_once('/').expect("a numerator and a denominator");
    RBig::from_parts(n.parse::<IBig>().expect("a numerator"), d.parse::<UBig>().expect("a denominator"))
}

/// A string of float32s as 8 hex digits each.
fn hex32(v: &Value) -> Vec<f32> {
    let text = v.as_str().expect("float32s in hex");
    (0..text.len() / 8).map(|i| f32::from_bits(u32::from_str_radix(&text[8 * i..8 * i + 8], 16).expect("hex"))).collect()
}

fn ints(v: &Value) -> Vec<i64> {
    v.as_array().expect("whole numbers").iter().map(|x| x.as_i64().expect("a whole number")).collect()
}

fn vectors() -> Value {
    let path = common::vectors("sphere_plan.json");
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))).unwrap()
}

fn world_of(case: &Value) -> World {
    World::new(case["n"].as_i64().unwrap(), wholes(&case["A"]), float(&case["rho"])).expect("a world")
}

fn at_of(case: &Value) -> String {
    format!("the world 2^{} at {}, rho {}", case["n"], case["text"], float(&case["rho"]))
}

/// The largest error of each kind of value met, and how many were compared.
#[derive(Default)]
struct Tally(BTreeMap<String, (usize, f64)>);

impl Tally {
    /// got against want, both flat lists of floats, by the list's size: within TOLERANCE of it. Infinities and NaN
    /// must be the same ones.
    fn close(&mut self, kind: &str, at: &str, got: &[f64], want: &[f64]) {
        assert_eq!(got.len(), want.len(), "{kind} at {at}: how many numbers");
        let entry = self.0.entry(kind.to_string()).or_insert((0, 0.0));
        entry.0 += 1;
        if want.iter().any(|x| !x.is_finite()) || got.iter().any(|x| !x.is_finite()) {
            for (g, w) in got.iter().zip(want) {
                assert!(g == w || (g.is_nan() && w.is_nan()), "{kind} at {at}: {got:?} where {want:?} is wanted");
            }
            return;
        }
        let size = want.iter().fold(0.0f64, |s, x| s.hypot(*x));
        let off = got.iter().zip(want).fold(0.0f64, |s, (g, w)| s.hypot(g - w));
        let error = if off == 0.0 { 0.0 } else { off / size };
        entry.1 = entry.1.max(error);
        assert!(error <= TOLERANCE, "{kind} at {at}: {got:?} where {want:?} is wanted ({error:e} of its size)");
    }

    /// float32 rows (four numbers each) made of floats (the chart's, within rounding): each number within a float32
    /// step of the add-on's (where the float is a rounding's width from halfway between two float32s, the two can
    /// round apart), or within TOLERANCE of its row's size: a number that is the rounding left of a cancellation (a
    /// normal's component along an axis it is on, 1e-16) differs in its digits, by what the row's own size has.
    fn close32(&mut self, kind: &str, at: &str, got: &[f32], want: &[f32]) {
        assert_eq!(got.len(), want.len(), "{kind} at {at}: how many numbers");
        let (mut count, mut worst, mut differing) = (0, 0.0f64, 0);
        for (r, (g_row, w_row)) in got.chunks(4).zip(want.chunks(4)).enumerate() {
            let size = w_row.iter().fold(0.0f64, |s, x| s.hypot(f64::from(*x)));
            for (i, (g, w)) in g_row.iter().zip(w_row).enumerate() {
                count += 1;
                let steps = if g.to_bits() == w.to_bits() || (*g == 0.0 && *w == 0.0) || (g.is_nan() && w.is_nan()) {
                    0.0
                } else if g.is_finite() && w.is_finite() && g.is_sign_negative() == w.is_sign_negative() {
                    (i64::from(g.to_bits()) - i64::from(w.to_bits())).abs() as f64
                } else if g.is_finite() && w.is_finite() {
                    f64::INFINITY
                } else {
                    f64::NAN
                };
                differing += usize::from(steps != 0.0);
                if steps > 1.0 || steps.is_nan() {
                    let off = (f64::from(*g) - f64::from(*w)).abs();
                    assert!(off <= TOLERANCE * size, "{kind} at {at}: row {r} number {i} is {g:e} where {w:e} is wanted");
                } else {
                    worst = worst.max(steps);
                }
            }
        }
        let entry = self.0.entry(format!("{kind} (float32 numbers, the worst a step off)")).or_insert((0, 0.0));
        entry.0 += count;
        entry.1 = entry.1.max(worst);
        self.0.entry(format!("{kind} (float32 numbers not bit-equal)")).or_insert((0, 0.0)).0 += differing;
    }

    fn report(&self) {
        for (kind, (count, worst)) in &self.0 {
            println!("{kind}: {count}, the worst off by {worst:.1e}");
        }
    }
}

fn uniform_wanted(v: &Value) -> Uniform {
    match v.as_str() {
        Some("mixed") => Uniform::Mixed,
        Some("uncut") => Uniform::Uncut,
        _ => Uniform::Color(v3(v)),
    }
}

fn side_wanted(name: &str) -> plan::Side {
    match name {
        "inside" => plan::Side::Inside,
        "outside" => plan::Side::Outside,
        _ => plan::Side::Partly,
    }
}

#[test]
fn constants_and_motif() {
    let all = vectors();
    let c = &all["constants"];
    assert_eq!(plan::FINE_LEVELS, c["FINE_LEVELS"].as_i64().unwrap());
    assert_eq!(plan::MAX_LEVELS as u64, c["MAX_LEVELS"].as_u64().unwrap());
    assert_eq!(plan::COARSE.to_bits(), c["COARSE"].as_u64().unwrap());
    assert_eq!(plan::GPU_NEWTON as u64, c["GPU_NEWTON"].as_u64().unwrap());
    assert_eq!(plan::GPU_TERMS as u64, c["GPU_TERMS"].as_u64().unwrap());
    assert_eq!(plan::NEWTON_ERROR.to_bits(), c["NEWTON_ERROR"].as_u64().unwrap());
    assert_eq!(LEVEL_ROWS as u64, c["LEVEL_ROWS"].as_u64().unwrap());
    assert_eq!(plan::FINEST_PIXELS.to_bits(), c["FINEST_PIXELS"].as_u64().unwrap());
    assert_eq!(plan::CubeStars::FINEST_FOOTPRINT.to_bits(), c["finest_footprint"].as_u64().unwrap());
    assert_eq!(plan::CubeStars::FIRST_LEVEL, c["first_level"].as_i64().unwrap());
    assert_eq!(plan::CubeStars::NAME, c["name"].as_str().unwrap());
    assert_eq!(plan::CubeStars::LAYOUT, c["layout"].as_str().unwrap());
    // (plain arithmetic in the add-on's order: the same to the last bit)
    assert_eq!(plan::CubeStars::base().map(f64::to_bits).to_vec(), c["base"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap()).collect::<Vec<_>>());
    let names: Vec<&str> = c["sphere_rows"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
    assert_eq!(names, plan::SPHERE_ROWS.to_vec());
    let d = plan::defines();
    for (name, got) in [
        ("STAR", d.star),
        ("S_HALF", d.s_half),
        ("LINE", d.line),
        ("GAP", d.gap),
        ("RING", d.ring),
        ("RING_DIAGONAL", d.ring_diagonal),
        ("SUN_OUTER", d.sun_outer),
        ("SUN_INNER", d.sun_inner),
        ("FINEST_PIXELS", d.finest_pixels),
    ] {
        assert_eq!(got.to_bits(), c["defines"][name].as_u64().unwrap(), "the define {name}");
    }
    assert_eq!(d.half_ring.to_bits(), c["half_ring"].as_u64().unwrap());
    assert_eq!(d.star_half_width.to_bits(), c["star_half_width"].as_u64().unwrap());
    assert_eq!(d.sun_points.to_bits(), c["sun_points"].as_u64().unwrap());
    // The colors, linear: the sRGB curve's power is the math library's (a last bit)
    let mut tally = Tally::default();
    for p in 0..4 {
        tally.close("square color", &p.to_string(), &d.square[p], &floats(&c["square"][p]));
        tally.close("tip color", &p.to_string(), &d.tip[p], &floats(&c["tip"][p]));
    }
    tally.close("gold color", "", &d.gold, &floats(&c["gold"]));
    tally.close("sun color", "", &d.sun, &floats(&c["sun"]));
    for want in c["corner_level_data"].as_array().unwrap() {
        let level = want[0].as_u64().unwrap() as usize;
        let got = plan::corner_level_data(level);
        let words: Vec<u32> = got.words.iter().map(|w| w.to_bits()).collect();
        assert_eq!(words, want.as_array().unwrap()[1..13].iter().map(|x| x.as_u64().unwrap() as u32).collect::<Vec<_>>(), "the corner's words at level {level}");
        assert_eq!(got.parity.to_vec(), ints(&serde_json::Value::Array(want.as_array().unwrap()[13..16].to_vec())), "the corner's parities at level {level}");
        assert_eq!(got.corner, [0.0, 0.0]);
        assert_eq!(got.cell, None);
    }
    for want in c["sides"].as_array().unwrap() {
        assert_eq!(plan::interval_side(&fraction(&want[0]), &fraction(&want[1])), side_wanted(want[2].as_str().unwrap()), "the side of {want}");
    }
    tally.report();
}

#[test]
fn levels_uniforms_and_newton_steps() {
    let all = vectors();
    let (mut levels, mut uniforms, mut newtons, mut colors) = (0, 0, 0, 0);
    for case in all["worlds"].as_array().unwrap() {
        let at = at_of(case);
        let mut world = world_of(case);
        // The levels' data, exactly
        for (level, want) in case["level_data"].as_object().unwrap() {
            let level: usize = level.parse().unwrap();
            let got = plan::level_data_exact(&world, level);
            assert_eq!(got.words.to_vec(), hex32(&want["words"]), "{at}: the words of level {level}");
            assert_eq!(got.parity.to_vec(), ints(&want["parity"]), "{at}: the parities of level {level}");
            assert_eq!(got.corner.map(f64::to_bits).to_vec(), want["corner"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap()).collect::<Vec<_>>(), "{at}: the corner of level {level}");
            assert_eq!(got.cell, Some(world.cell(level)), "{at}: the cells of level {level}");
            levels += 1;
        }
        // Whether a level is one color over a view
        for want in case["uniform"].as_array().unwrap() {
            let level = want[0].as_u64().unwrap() as usize;
            let extent = float(&want[1]);
            let got = plan::uniform(&world, level, extent).expect("an answer");
            let wanted = uniform_wanted(&want[2]);
            assert_eq!(got, wanted, "{at}: level {level} over {extent:e}");
            uniforms += 1;
            colors += usize::from(matches!(wanted, Uniform::Color(_)));
        }
        // The fewest Newton steps for the samples of a view
        for want in case["newton"].as_array().unwrap() {
            let m: Vec<V3> = floats(&want["m"]).chunks(3).map(|c| [c[0], c[1], c[2]]).collect();
            let found = sphere::inverse_from_guess(&mut world, &m, float(&want["guess"]), false, false).expect("charts");
            let anchor: Vec<V3> = found.folded.iter().zip(&found.corner).filter(|(_, c)| !**c).map(|(mf, _)| *mf).collect();
            assert_eq!(plan::newton_steps(&found.charts.anchor, &anchor) as u64, want["anchor"].as_u64().unwrap(), "{at}: the anchor's Newton steps");
            if !want["corner"].is_null() {
                let corner: Vec<V3> = found.folded.iter().zip(&found.corner).filter(|(_, c)| **c).map(|(mf, _)| [0, 1, 2].map(|i| mf[i] - found.charts.m_corner[i])).collect();
                assert_eq!(plan::newton_steps(&found.charts.corner, &corner) as u64, want["corner"].as_u64().unwrap(), "{at}: the corner's Newton steps");
            }
            newtons += 1;
        }
    }
    println!("{levels} levels' data, {uniforms} uniform answers ({colors} of them a color), {newtons} Newton steps' views");
    assert!(colors > 50 && levels > 100);
}

/// A lattice point from a float offset D: got is want, or as near it as D's rounding. Next to a cube's corner the
/// lattice pinches (a map unit is up to N^(1/4) units of it), so a point some way off is more units from the anchor
/// than a float has digits for, and the nearest lattice point is then only as good as D, which both sides round:
/// within the tolerance of its distance from the anchor, where that is more than 2^40 steps (D's rounding, 1e-13 of it, is then
/// a good part of a step). Where it is fewer, it must be the same.
fn same_lattice_point(at: &str, got: &RBig, want: &RBig, step: &RBig) -> bool {
    if got == want {
        return true;
    }
    let size = quotient(want.numerator(), &IBig::from(want.denominator().clone())).abs();
    let off = {
        let off = got - want;
        quotient(off.numerator(), &IBig::from(off.denominator().clone())).abs()
    };
    let steps = size / quotient(step.numerator(), &IBig::from(step.denominator().clone()));
    assert!(steps > 1099511627776.0 && off <= size * TOLERANCE, "{at}: {got} where {want} is wanted");
    false
}

#[test]
fn the_point_below() {
    let all = vectors();
    let mut tally = Tally::default();
    let (mut points, mut inexact) = (0, 0);
    for case in all["worlds"].as_array().unwrap() {
        let at = at_of(case);
        let mut world = world_of(case);
        for want in case["below"].as_array().unwrap() {
            let below = plan::Below::new(&mut world, v3(&want["p"])).expect("a point below");
            tally.close("D", &at, &[below.d.re, below.d.im], &floats(&want["D"]));
            let unfold: Vec<Vec<i64>> = want["unfold"].as_array().unwrap().iter().map(ints).collect();
            assert_eq!(below.unfold.iter().map(|r| r.to_vec()).collect::<Vec<_>>(), unfold, "{at}: the fold's way back");
            for step in want["points"].as_array().unwrap() {
                let got = below.lattice_point(&fraction(&step[0])).expect("a lattice point");
                for k in 0..3 {
                    let from_anchor = &got[k] - RBig::from(world.anchor[k].clone());
                    inexact += usize::from(!same_lattice_point(&at, &from_anchor, &fraction(&step[1][k]), &fraction(&step[0])));
                    points += 1;
                }
            }
        }
    }
    println!("{points} lattice point coordinates, {inexact} of them rounded from a float D as far off as it is");
    tally.report();
}

fn lists(v: &Value) -> Vec<f64> {
    floats(v)
}

#[test]
fn plans_and_buffers() {
    let all = vectors();
    let mut tally = Tally::default();
    let (mut plans, mut nones, mut frames) = (0, 0, 0);
    for case in all["worlds"].as_array().unwrap() {
        let at = at_of(case);
        let mut world = world_of(case);
        for want in case["plans"].as_array().unwrap() {
            let at = format!("{at}, camera {:?}", v3(&want["camera"]));
            let got = Plan::new(&mut world, v3(&want["camera"]), float(&want["pixel_angle"]), float(&want["clip_end"]));
            if want.get("none").is_some() {
                assert!(got.is_none(), "{at}: the add-on raises");
                nones += 1;
                continue;
            }
            let got = got.unwrap_or_else(|| panic!("{at}: no plan"));
            plans += 1;
            // Whole numbers, flags and the levels drawn: exactly
            assert_eq!(got.finest, want["finest"].as_i64().unwrap(), "{at}: the finest level");
            assert_eq!(got.fine_from, want["fine_from"].as_i64().unwrap(), "{at}: the first fine level");
            assert_eq!(got.first, want["first"].as_i64().unwrap(), "{at}: the first level");
            assert_eq!(got.levels.iter().map(|l| *l as i64).collect::<Vec<_>>(), ints(&want["levels"]), "{at}: the levels");
            assert_eq!(got.base_cuts, want["base_cuts"].as_i64().unwrap(), "{at}: the base's cuts");
            assert_eq!(got.on_planet, want["on_planet"].as_bool().unwrap(), "{at}: on the planet");
            assert_eq!(vec![got.newton.0 as i64, got.newton.1 as i64], ints(&want["newton"]), "{at}: the Newton steps");
            assert_eq!(vec![got.charts.anchor.e_delta, got.charts.corner.e_delta], ints(&want["e_delta"]), "{at}: the references' views");
            // (the base is the floor's color or a piece's: a color of the add-on's palette, to the last bit)
            assert_eq!(got.base.map(f64::to_bits).to_vec(), want["base"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap()).collect::<Vec<_>>(), "{at}: the base color");
            assert_eq!(got.data, got.levels.iter().map(|l| plan::level_data(&world, *l)).collect::<Vec<_>>(), "{at}: the levels' data");
            // Floats, from the chart's and the sphere's arithmetic
            tally.close("height", &at, &[got.height], &[float(&want["height"])]);
            tally.close("extent", &at, &[got.extent], &[float(&want["extent"])]);
            tally.close("walls", &at, &got.walls, &floats(&want["walls"]));
            tally.close("corner offset", &at, &got.charts.m_corner, &floats(&want["m_corner"]));
            // (the cameras that are no good have brief plans: the numbers above, no rows)
            if want.get("level_heads").is_none() {
                continue;
            }
            let flat = |rows: [[f64; 4]; 5]| rows.iter().flatten().copied().collect::<Vec<f64>>();
            for (name, reference, steps) in [("reference_anchor", &got.charts.anchor, got.newton.0), ("reference_corner", &got.charts.corner, got.newton.1)] {
                let rows = flat(plan::reference_rows(reference, steps));
                let wanted = lists(&want[name]);
                // (a row's own size: its parts are different powers of the view's size, which a flat norm would swamp)
                for (k, (g, w)) in rows.chunks(4).zip(wanted.chunks(4)).enumerate() {
                    tally.close(name, &format!("{at}, row {k}"), g, w);
                }
            }
            // The level buffer: each level's first row from the plan, the rest from the world's data of the level
            let buffer = plan::level_buffer(&got).expect("a level buffer");
            assert_eq!(buffer.len(), got.levels.len() * LEVEL_ROWS);
            let heads = hex32(&want["level_heads"]);
            for (i, level) in got.levels.iter().enumerate() {
                let rows = &buffer[i * LEVEL_ROWS..(i + 1) * LEVEL_ROWS];
                assert_eq!(rows[0].to_vec(), heads[4 * i..4 * i + 4].to_vec(), "{at}: level {level}'s first row");
                let data = &case["level_data"][level.to_string()];
                let words = hex32(&data["words"]);
                for k in 0..3 {
                    assert_eq!(rows[1 + k].to_vec(), words[4 * k..4 * k + 4].to_vec(), "{at}: level {level}'s words");
                }
                let parity = ints(&data["parity"]);
                let corner = floats(&data["corner"]);
                assert_eq!(rows[4].to_vec(), vec![parity[0] as f32, parity[1] as f32, corner[0] as f32, corner[1] as f32], "{at}: level {level}'s last row");
                assert_eq!(rows[5], [0.0; 4]);
            }
            // The sphere buffer's rows for the frames recorded
            for frame in want["frames"].as_array().unwrap() {
                let fog = floats(&frame["fog"]);
                let tiles = floats(&frame["tiles"]);
                let size = floats(&frame["pixel_size"]);
                let input = Frame {
                    camera: v3(&want["camera"]),
                    pixel_size: [size[0], size[1]],
                    fog: [0, 1, 2, 3, 4].map(|r| [fog[4 * r], fog[4 * r + 1], fog[4 * r + 2], fog[4 * r + 3]]),
                    sun_direction: v3(&frame["sun"]),
                    tiles: [tiles[0], tiles[1], tiles[2], tiles[3]],
                    behind: frame["behind"].as_bool().unwrap(),
                };
                let rows = plan::sphere_rows(&got, &input);
                assert_eq!(rows.len(), plan::SPHERE_ROWS.len());
                let flat: Vec<f32> = rows.iter().flatten().copied().collect();
                tally.close32("sphere rows", &at, &flat, &hex32(&frame["rows"]));
                frames += 1;
            }
        }
    }
    println!("{plans} plans, {nones} the add-on raises for, {frames} frames' rows");
    tally.report();
    assert!(plans > 50 && frames > 20);
}

#[test]
fn the_fixtures_views() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../godot/tests/sphere_shader_fixture.json");
    let fixture: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))).unwrap();
    let mut tally = Tally::default();
    for view in fixture["views"].as_array().unwrap() {
        let name = view["name"].as_str().unwrap();
        let p = &view["plan"];
        let anchor = [whole(&p["anchor"][0]), whole(&p["anchor"][1]), whole(&p["anchor"][2])];
        let mut world = World::new(p["n"].as_i64().unwrap(), anchor, p["rho"].as_f64().unwrap()).expect("a world");
        let camera: Vec<f64> = view["camera"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
        let camera = [camera[0], camera[1], camera[2]];
        let height = view["height"].as_f64().unwrap();
        let pixel_angle = 2.0 * (view["fov"].as_f64().unwrap().to_radians() / 2.0).tan() / height;
        let got = Plan::new(&mut world, camera, pixel_angle, view["far"].as_f64().unwrap()).expect("a plan");
        let levels: Vec<usize> = p["levels"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as usize).collect();
        assert_eq!(got.levels, levels, "{name}: the levels");
        assert_eq!(got.finest, p["finest"].as_i64().unwrap(), "{name}: the finest level");
        assert_eq!(got.fine_from, p["fine_from"].as_i64().unwrap(), "{name}: the first fine level");
        assert_eq!(vec![got.newton.0 as i64, got.newton.1 as i64], ints(&p["newton"]), "{name}: the Newton steps");
        // The fixture's rows: its camera, a sun, the picture's pixels and no tile pass, no fog
        let (width, tall) = ((height as i64 * 16 / 9) as f64, height);
        let sun = [0.35f64, -0.45, 0.82];
        let length = (sun[0] * sun[0] + sun[1] * sun[1] + sun[2] * sun[2]).sqrt();
        let input = Frame {
            camera,
            pixel_size: [2.0 / width, 2.0 / tall],
            fog: [[0.0; 4]; 5],
            sun_direction: sun.map(|x| x / length),
            tiles: [width, tall, 0.0, 0.0],
            behind: false,
        };
        let rows: Vec<f32> = plan::sphere_rows(&got, &input).iter().flatten().copied().collect();
        let wanted = |rows: &Value| -> Vec<f32> { rows.as_array().unwrap().iter().flat_map(|r| r.as_array().unwrap().iter().map(|x| x.as_f64().unwrap() as f32)).collect() };
        tally.close32(&format!("{name}: sphere rows"), name, &rows, &wanted(&view["rows"]));
        let buffer: Vec<f32> = plan::level_buffer(&got).expect("levels").iter().flatten().copied().collect();
        let want_levels: Vec<f32> = view["levels"].as_array().unwrap().iter().flat_map(|r| r.as_array().unwrap().iter().map(|x| x.as_f64().unwrap() as f32)).collect();
        assert_eq!(buffer.len(), want_levels.len(), "{name}: the levels' rows");
        assert_eq!(buffer, want_levels, "{name}: the levels' rows");
        let fold: Vec<f64> = view["fold"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
        let mine = plan::fold_matrix(&got.fold);
        for r in 0..3 {
            for c in 0..3 {
                assert_eq!(f64::from(mine[4 * c + r]), fold[3 * r + c], "{name}: the fold");
            }
        }
    }
    tally.report();
}
