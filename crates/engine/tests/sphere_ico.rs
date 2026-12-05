//! sphere_ico.json: an icosahedron sphere map's world, stars and plan against the add-on's own (its sphere_ico.py on
//! sphere.py, recorded by tools/record_engine_sphere_ico.py): the anchors' canonical form, the rosette's distance, the
//! hexagonal rounding, the worlds' texts, folds and moves, the surface's offset, height and rays, the chart backward,
//! the nearest lattice point, each level's data and rows exactly, the uniform answers, and for cameras over each world
//! the plan and the rows of the two buffers.

mod common;

use dashu::integer::{IBig, UBig};
use dashu::rational::RBig;
use eternal_return_engine::numbers::int_float;
use eternal_return_engine::sphere_chart::{self as chart, Complex, V3};
use eternal_return_engine::sphere_ico::{self as ico, Anchor, IcoBelow, IcoPlan, IcoStars, IcoWorld};
use eternal_return_engine::sphere_plan::{self as plan, Frame};
use eternal_return_engine::sphere_sierpinski::Uniform;
use serde_json::Value;
use std::collections::BTreeMap;

/// Rounding only: the Python and the port do the same arithmetic in the same order but for the math libraries' powers,
/// roots and trigonometry (a last bit each) and numpy's sums of products (and, for the fold, an SVD against the port's
/// Newton steps for the nearest rotation), and no step cancels (that is what the world's formulas are for), so a
/// value's error is a few dozen roundings (1e-13 at most, measured: see the tallies printed). A value is compared by
/// its size as a whole (a vector's length), and no less than the size of what it was worked out from where a part of
/// it is a difference (a point straight over the anchor has no offset along the surface but its rounding).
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

fn ints(v: &Value) -> Vec<i64> {
    v.as_array().expect("whole numbers").iter().map(|x| x.as_i64().expect("a whole number")).collect()
}

fn face(v: &Value) -> [usize; 3] {
    let f = ints(v);
    [f[0] as usize, f[1] as usize, f[2] as usize]
}

/// A face and weights as the add-on's JSON has them ("face" and "weights").
fn anchor_of(v: &Value) -> Anchor {
    (face(&v["face"]), [whole(&v["weights"][0]), whole(&v["weights"][1]), whole(&v["weights"][2])])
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

fn bits(v: &Value) -> Vec<u64> {
    v.as_array().expect("bits").iter().map(|x| x.as_u64().expect("bits")).collect()
}

fn vectors() -> Value {
    let path = common::vectors("sphere_ico.json");
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))).unwrap()
}

fn world_of(case: &Value) -> IcoWorld {
    IcoWorld::new(case["n"].as_i64().unwrap(), &anchor_of(&case["A_in"]), float(&case["rho"])).expect("a world")
}

fn at_of(case: &Value) -> String {
    format!("the world 2^{} at {}, rho {}", case["n"], case["text"], float(&case["rho"]))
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
            println!("{kind}: {count}, the worst off by {worst:.1e} of its size (of its tolerance's, where that is wider)");
        }
    }
}

/// A lattice point found from a float offset D: got is want, or as near it as D's rounding. Next to an icosahedron's
/// corner the lattice pinches (a map unit is up to N^(1/6) units of it), so a point some way off is more units from the
/// anchor than a float has digits for, and the nearest lattice point is then only as good as D, which both sides
/// round: within the tolerance of its step from `from` (on the same face: a point across an edge is a rounding of D
/// too, but is far from `from` only in the face's own weights). Where the step fits a float's digits, it must be the
/// same. Returns whether it's the same.
fn same_anchor(at: &str, got: &Anchor, want: &Anchor, from: &Anchor) -> bool {
    if got == want {
        return true;
    }
    assert!(got.0 == want.0 && want.0 == from.0, "{at}: {got:?} where {want:?} is wanted, from {from:?}");
    let size = (0..3).map(|i| int_float(&(&want.1[i] - &from.1[i])).abs()).fold(0.0, f64::max);
    let off = (0..3).map(|i| int_float(&(&got.1[i] - &want.1[i])).abs()).fold(0.0, f64::max);
    assert!(size > 9007199254740992.0 && off <= size * TOLERANCE, "{at}: {got:?} where {want:?} is wanted, from {from:?}");
    false
}

/// A recorded move of an anchor: its weights as differences from `from` where it stayed on the face.
fn moved(v: &Value, from: &Anchor) -> Anchor {
    let face = face(&v["face"]);
    let weights = [0, 1, 2].map(|i| {
        let w = whole(&v["weights"][i]);
        if v["same_face"].as_bool().unwrap() { &from.1[i] + w } else { w }
    });
    (face, weights)
}

#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "held to a Mac's recorded numbers to the last bit: see tests/built.rs")]
fn constants_and_helpers() {
    let all = vectors();
    let c = &all["constants"];
    assert_eq!(ico::LAYOUT, c["layout"].as_str().unwrap());
    assert_eq!(IcoStars::LAYOUT, c["stars_layout"].as_str().unwrap());
    assert_eq!(ico::LEVEL_SHIFT, c["level_shift"].as_i64().unwrap());
    assert_eq!(ico::CHART_SIGN, c["chart_sign"].as_i64().unwrap());
    assert_eq!(ico::UNIT_ANGLE.to_bits(), c["unit_angle"].as_u64().unwrap());
    assert_eq!(ico::UNIT_ANGLE, 2.0f64.atan());
    assert_eq!(chart::ICO_FOLD_STEPS as u64, c["fold_steps"].as_u64().unwrap());
    assert_eq!(ico::ROSETTE_POINTS, c["ROSETTE_POINTS"].as_i64().unwrap());
    for (name, got) in [("ROSETTE_OUTER", ico::ROSETTE_OUTER), ("ROSETTE_INNER", ico::ROSETTE_INNER), ("BAR_SKEW", ico::BAR_SKEW), ("BAR_FROM", ico::BAR_FROM)] {
        assert_eq!(got.to_bits(), c[name].as_u64().unwrap(), "{name}");
    }
    assert_eq!(ico::LEVEL_ROWS as u64, c["LEVEL_ROWS"].as_u64().unwrap());
    assert_eq!(IcoStars::NAME, c["name"].as_str().unwrap());
    assert_eq!(IcoStars::FIRST_LEVEL, c["first_level"].as_i64().unwrap());
    assert_eq!(IcoStars::FINEST_FOOTPRINT.to_bits(), c["finest_footprint"].as_u64().unwrap());
    assert_eq!(IcoStars::base().map(f64::to_bits).to_vec(), bits(&c["base"]));
    assert_eq!(chart::ROOT3_HALF.to_bits(), c["ROOT3_HALF"].as_u64().unwrap());
    // The icosahedron's faces, in the add-on's order and turn
    let faces: Vec<[usize; 3]> = c["faces"].as_array().unwrap().iter().map(face).collect();
    assert_eq!(chart::ico_geometry().faces.to_vec(), faces);

    // The defines' numbers (the sRGB curve's power is the math library's: a last bit in the colors)
    let defines = IcoStars::defines();
    let chart_defines = ico::chart_defines();
    let d = &c["chart_defines"];
    assert_eq!(chart_defines.series_table.iter().map(|x| x.to_bits()).collect::<Vec<_>>(), bits(&d["SERIES_TABLE"]));
    assert_eq!(chart_defines.terms as u64, d["TERMS"].as_u64().unwrap());
    assert_eq!(chart_defines.fold_steps as u64, d["FOLD_STEPS"].as_u64().unwrap());
    assert_eq!(chart_defines.root3_half.to_bits(), d["ROOT3_HALF"][0].as_u64().unwrap());
    assert_eq!(chart_defines.inv_root3.to_bits(), d["INV_ROOT3"][0].as_u64().unwrap());
    for k in 0..3 {
        assert_eq!(chart_defines.walls[k].map(f64::to_bits).to_vec(), bits(&d[format!("WALL{k}")]), "wall {k}");
    }
    let mut tally = Tally::default();
    let own = &c["star_defines"];
    let same = |name: &str, got: &[f64]| assert_eq!(got.iter().map(|x| x.to_bits()).collect::<Vec<_>>(), bits(&own[name]), "the define {name}");
    same("ROSETTE_OUTER", &[defines.rosette_outer]);
    same("ROSETTE_INNER", &[defines.rosette_inner]);
    same("BAR_SKEW", &[defines.bar_skew]);
    same("BAR_FROM", &[defines.bar_from]);
    same("TILE_REACH", &[defines.tile_reach]);
    for k in 0..3 {
        same(&format!("V_DOMAIN{k}"), &defines.v_domain[k]);
    }
    // (sin and cos of 15 degrees: the math library's)
    tally.close("N15", "", &defines.n15, &floats(&own["N15"]), 1.0, TOLERANCE);
    tally.close("INNER15", "", &defines.inner15, &floats(&own["INNER15"]), 1.0, TOLERANCE);
    let shared = &c["shared_star_defines"];
    let s = &defines.shared;
    for (name, got) in [
        ("STAR", s.star),
        ("S_HALF", s.s_half),
        ("LINE", s.line),
        ("GAP", s.gap),
        ("RING", s.ring),
        ("RING_DIAGONAL", s.ring_diagonal),
        ("SUN_OUTER", s.sun_outer),
        ("SUN_INNER", s.sun_inner),
        ("FINEST_PIXELS", s.finest_pixels),
        ("HALF_RING", s.half_ring),
        ("STAR_HALF_WIDTH", s.star_half_width),
        ("SUN_POINTS", s.sun_points),
    ] {
        assert_eq!(got.to_bits(), bits(&shared[name])[0], "the define {name}");
    }
    for p in 0..4 {
        tally.close("square color", &p.to_string(), &s.square[p], &floats(&shared[format!("SQUARE{p}")]), 1.0, TOLERANCE);
        tally.close("tip color", &p.to_string(), &s.tip[p], &floats(&shared[format!("TIP{p}")]), 1.0, TOLERANCE);
    }
    tally.close("gold color", "", &s.gold, &floats(&shared["GOLD"]), 1.0, TOLERANCE);
    tally.close("sun color", "", &s.sun, &floats(&shared["SUN"]), 1.0, TOLERANCE);
    for (level, cuts) in [0usize, 1, 9].iter().zip(ints(&c["cuts"])) {
        let world = IcoWorld::new(0, &([0, 1, 2], [IBig::ONE, IBig::ZERO, IBig::ZERO]), 1.0).expect("a world");
        assert_eq!(i64::from(IcoStars::cuts(&world, *level)), cuts);
    }

    // canonical(): the same anchor however it is named, and what isn't one
    let mut none = 0;
    for case in all["canonical"].as_array().unwrap() {
        let vertices = face(&case["vertices"]);
        let weights = [whole(&case["weights"][0]), whole(&case["weights"][1]), whole(&case["weights"][2])];
        let got = ico::canonical(&vertices, &weights);
        if case.get("none").is_some() {
            assert_eq!(got, None, "canonical of {vertices:?} {weights:?}");
            none += 1;
        } else {
            let want = (face(&case["face"]), [whole(&case["w"][0]), whole(&case["w"][1]), whole(&case["w"][2])]);
            assert_eq!(got, Some(want), "canonical of {vertices:?} {weights:?}");
        }
    }
    assert!(none > 5);
    // The rosette: its distance and sector, by the rounding of a few trigonometric values
    let mut rosettes = 0;
    for case in all["rosette"].as_array().unwrap() {
        let (qx, qy) = (float(&case[0]), float(&case[1]));
        let (distance, sector) = ico::rosette_distance(qx, qy);
        assert_eq!(sector, case[3].as_i64().unwrap(), "the rosette's sector at {qx} {qy}");
        tally.close("rosette_distance", &format!("{qx} {qy}"), &[distance], &[float(&case[2])], 1.0, TOLERANCE);
        rosettes += 1;
    }
    // The hexagonal rounding, in fractions
    for case in all["nearest_corner"].as_array().unwrap() {
        let got = ico::nearest_corner(&fraction(&case[0]), &fraction(&case[1]));
        assert_eq!(got, (whole(&case[2]), whole(&case[3])), "the corner nearest {} {}", case[0], case[1]);
    }
    println!("{} canonical anchors, {rosettes} rosette distances, {} corners", all["canonical"].as_array().unwrap().len(), all["nearest_corner"].as_array().unwrap().len());
    tally.report();
}

#[test]
fn worlds_and_texts() {
    let all = vectors();
    let mut tally = Tally::default();
    let worlds = all["worlds"].as_array().unwrap();
    for case in worlds {
        let at = at_of(case);
        let world = world_of(case);
        let n = case["n"].as_u64().unwrap() as usize;
        assert_eq!(world.anchor, anchor_of(&case["A"]), "{at}: the canonical anchor");
        assert_eq!(world.text(), case["text"].as_str().unwrap(), "{at}: its text");
        let read = IcoWorld::from_text(case["text"].as_str().unwrap(), world.rho).expect("a world from its text");
        assert_eq!((read.n, &read.anchor), (world.n, &world.anchor), "{at}: read back from its text");
        assert_eq!(world.folded, [0, 1, 2].map(|i| whole(&case["A_f"][i])), "{at}: the folded anchor");
        assert_eq!(world.corners.to_vec(), ints(&case["corners"]).iter().map(|c| *c as usize).collect::<Vec<_>>(), "{at}: the fold's corners");
        assert_eq!(world.big_n(), IBig::ONE << n);
        assert_eq!(world.kappa().to_bits(), case["kappa"].as_u64().unwrap(), "{at}: kappa");
        tally.close("a world's fold", &at, &world.g.concat(), &floats(&case["G"]), 1.0, TOLERANCE);
        // The normal is the anchor's reference's direction, as good as the chart's own (its roots and powers)
        tally.close("a world's normal", &at, &world.normal(), &floats(&case["normal"]), 1.0, TOLERANCE);
        if !case["to_corner"].is_null() {
            let got = world.to_corner();
            assert_eq!([got.re.to_bits(), got.im.to_bits()], [case["to_corner"][0].as_u64().unwrap(), case["to_corner"][1].as_u64().unwrap()], "{at}: to its corner");
        }
        for cell in case["cells"].as_array().unwrap() {
            assert_eq!(world.cell(cell[0].as_u64().unwrap() as usize), fraction(&cell[1]), "{at}: the cell of level {}", cell[0]);
        }
        for cell in case["level_cells"].as_array().unwrap() {
            let (c, [(ki, ri), (kj, rj)]) = world.level_cell(cell[0].as_u64().unwrap() as usize).expect("a level's cell");
            assert_eq!((c, ki, ri, kj, rj), (fraction(&cell[1]), whole(&cell[2]), fraction(&cell[3]), whole(&cell[4]), fraction(&cell[5])), "{at}: level {}'s place", cell[0]);
        }
        assert_eq!(world.dived_anchor(7), anchor_of(&case["dived"]), "{at}: dived");
        assert_eq!(IcoWorld::climbed_anchor(&world.anchor, n.min(2)), anchor_of(&case["climbed"]), "{at}: climbed");
    }
    // What isn't a world: weights that don't sum to N, a negative depth, the cube's text, a broken one
    let anchor = |face: [usize; 3], w: [i64; 3]| (face, w.map(IBig::from));
    assert!(IcoWorld::new(3, &anchor([0, 1, 2], [4, 3, 0]), 1.0).is_none() && IcoWorld::new(3, &anchor([0, 1, 2], [9, 0, 0]), 1.0).is_none());
    assert!(IcoWorld::new(3, &anchor([0, 1, 2], [9, -1, 0]), 1.0).is_none() && IcoWorld::new(3, &anchor([0, 1, 2], [5, 3, 0]), 1.0).is_some());
    assert!(IcoWorld::new(-1, &anchor([0, 1, 2], [1, 0, 0]), 1.0).is_none() && IcoWorld::new(0, &anchor([0, 1, 2], [0, 0, 1]), 1.0).is_some());
    // (corner 0 and the one across the sphere from it share no face)
    let vertices = &chart::ico_geometry().vertices;
    let across = (1..12).find(|k| (0..3).map(|i| vertices[0][i] * vertices[*k][i]).sum::<f64>() < -0.9).expect("a corner across");
    assert!(IcoWorld::new(3, &anchor([0, across, 1], [4, 4, 0]), 1.0).is_none(), "corners no face holds");
    assert!(IcoWorld::new(3, &anchor([0, 1, 12], [0, 0, 8]), 1.0).is_none(), "a corner that is none of the 12");
    assert!(IcoWorld::new(3, &anchor([0, 1, 12], [8, 0, 0]), 1.0).is_some(), "(a corner without weight is none: it is not asked)");
    assert!(IcoWorld::new(1 << 40, &anchor([0, 1, 2], [8, 0, 0]), 1.0).is_none(), "2^n of any size is not made to be refused");
    assert!(IcoWorld::from_text("3 8 0 -8", 1.0).is_none() && IcoWorld::from_text("ico 3 0 1 2 8 0", 1.0).is_none());
    assert!(IcoWorld::from_text("ico 3 0 1 2 8 0 0 0", 1.0).is_none() && IcoWorld::from_text("ico 3 0 1 2 8 0 0", 1.0).is_some());
    assert!(IcoWorld::from_text("ico 3 0 1 two 8 0 0", 1.0).is_none() && IcoWorld::from_text("", 1.0).is_none());
    tally.report();
    println!("{} worlds", worlds.len());
}

#[test]
fn surface_rays_and_nearest_points() {
    let all = vectors();
    let mut tally = Tally::default();
    let (mut lattice_points, mut same, mut belows) = (0, 0, 0);
    for case in all["worlds"].as_array().unwrap() {
        let at = at_of(case);
        let mut world = world_of(case);
        for point in case["points"].as_array().unwrap() {
            let p = v3(&point["p"]);
            let at = format!("{at}, the point {p:?}");
            let size = chart::length(p);
            // The offset along the surface is the point's less its lift along the normal: by the point's size, in
            // units
            tally.close("surface_offset", &at, &ico::surface_offset(&world, p), &floats(&point["offset"]), size / world.rho, TOLERANCE);
            tally.close("height", &at, &[ico::height(&world, p)], &[float(&point["height"])], size, TOLERANCE);
            tally.close("down", &at, &ico::down(&world, p), &floats(&point["down"]), 1.0, TOLERANCE);
            let below = IcoBelow::new(&mut world, p);
            for nearest in point["nearest"].as_array().unwrap() {
                let k = nearest[0].as_u64().unwrap() as usize;
                let step = IBig::ONE << k;
                let (anchor, offset) = ico::nearest_vertex(&mut world, p, &step).expect("a lattice point");
                let want = moved(&nearest[1], &world.anchor);
                let at = format!("{at}: the nearest point of the lattice of 2^{k} units");
                lattice_points += 1;
                same += same_anchor(&at, &anchor, &want, &world.anchor) as usize;
                // Its place is the point's along the surface and a step of the lattice: by the larger
                let floor = size.max(world.rho * (1u64 << k) as f64);
                tally.close("nearest_vertex's offset", &at, &offset, &floats(&nearest[2]), floor, TOLERANCE);
                // The point below, rounded to the same lattice, is the same point (the one inverse, split)
                assert_eq!(below.as_ref().expect("a point below").lattice_point(&step), Some(anchor), "{at}: from the point below");
                belows += 1;
            }
        }
        for ray in case["rays"].as_array().unwrap() {
            let (c, r) = (v3(&ray[0]), v3(&ray[1]));
            let got = ico::ray_hit(&world, c, r);
            tally.close("ray_hit", &format!("{at}, the ray from {c:?} along {r:?}"), &[got], &[float(&ray[2])], 0.0, TOLERANCE);
        }
    }
    tally.report();
    println!("{lattice_points} nearest lattice points ({belows} again from the point below), {same} the same and the rest within D's rounding");
    assert!(lattice_points > 50);
}

#[test]
fn inverse_from_guesses() {
    let all = vectors();
    let mut tally = Tally::default();
    let mut count = 0;
    for case in all["worlds"].as_array().unwrap() {
        let mut world = world_of(case);
        for (k, inverse) in case["inverse"].as_array().unwrap().iter().enumerate() {
            let at = format!("{}, inverse {k}", at_of(case));
            let ms = points(&inverse["m"]);
            let jacobian = inverse["jacobian"].as_bool().unwrap();
            let found = ico::inverse_from_guess(&mut world, &ms, float(&inverse["guess"]), jacobian, inverse["estimate"].as_bool().unwrap()).expect("charts");
            // The charts it settled on: the same views
            let views = [found.charts.anchor.e_delta, found.charts.corner.e_delta];
            assert_eq!(views.to_vec(), ints(&inverse["e_delta"]), "{at}: its views");
            let corners: Vec<bool> = inverse["corner"].as_array().unwrap().iter().map(|c| c.as_bool().unwrap()).collect();
            assert_eq!(found.corner, corners, "{at}: which reference");
            let folded = points(&inverse["mf"]);
            let reflections = floats(&inverse["R"]);
            let to_corner = world.to_corner();
            for (i, m) in ms.iter().enumerate() {
                let at = format!("{at}, point {i}");
                tally.close("a folded offset", &at, &found.folded[i], &folded[i], chart::length(*m), TOLERANCE);
                tally.close("a fold's reflection", &at, &found.reflections[i].concat(), &reflections[9 * i..9 * i + 9], 1.0, TOLERANCE);
                // The way back loses digits next to V (see tests/sphere_chart.rs): a point measured from the anchor
                // keeps the anchor's digits, (|z0| / |z1|)^5 fewer than its own (z the distances from V, the
                // series' 6th root and its fifth power); one measured from V, as many fewer as it's nearer V than
                // the anchor, whose offset from V the two sides round apart
                let want = complex(&inverse["D"][i]);
                let loss = if corners[i] {
                    let corner = found.charts.m_corner;
                    let from_corner = [0, 1, 2].map(|j| found.folded[i][j] - corner[j]);
                    (chart::length(corner) / chart::length(from_corner)).max(1.0)
                } else if to_corner.abs().is_finite() {
                    (to_corner.abs() / (to_corner - want).abs()).powi(5).max(1.0)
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
                count += 1;
            }
        }
    }
    tally.report();
    println!("{count} points taken back through the chart");
}

#[test]
fn moves() {
    let all = vectors();
    let mut tally = Tally::default();
    let (mut count, mut same, mut moved_by) = (0, 0, 0);
    for case in all["worlds"].as_array().unwrap() {
        let mut world = world_of(case);
        for (k, step) in case["moves"].as_array().unwrap().iter().enumerate() {
            let at = format!("{}, move {k} ({})", at_of(case), step["move"]);
            count += 1;
            let before = (world.n, world.anchor.clone());
            let offset = match step["move"].as_str().unwrap() {
                "recenter" => ico::recenter(&mut world, v3(&step["p"]), float(&step["reach"])),
                "dive" => {
                    ico::dive(&mut world, step["k"].as_u64().unwrap() as usize);
                    tally.close("a dived world's normal", &at, &world.normal(), &floats(&step["normal"]), 1.0, TOLERANCE);
                    None
                }
                _ => {
                    let depth = step["k"].as_u64().unwrap() as usize;
                    assert_eq!(ico::can_climb(&world, depth), step["can"].as_bool().unwrap(), "{at}: whether it can");
                    ico::climb(&mut world, depth, v3(&step["p"]))
                }
            };
            // The world after it: the recorded one, its anchor to D's rounding where the move is longer than a
            // float's digits (measured from where the anchor was, at the new depth). The next move starts from the
            // recorded one, so that a rounding apart here isn't one there
            let want = IcoWorld::from_text(step["text"].as_str().unwrap(), world.rho).expect("a recorded world");
            assert_eq!(world.n, want.n, "{at}: the depth after it");
            let from = if want.n >= before.0 {
                (before.1 .0, before.1 .1.clone().map(|c| c << (want.n - before.0) as usize))
            } else {
                IcoWorld::climbed_anchor(&before.1, (before.0 - want.n) as usize)
            };
            same += same_anchor(&format!("{at}: the anchor after it"), &world.anchor, &want.anchor, &from) as usize;
            world = want;
            match step.get("offset") {
                Some(want) if !want.is_null() => {
                    let p = v3(&step["p"]);
                    let floor = chart::length(p).max(world.rho);
                    tally.close("a move's offset", &at, &offset.expect("a move"), &floats(want), floor, TOLERANCE);
                    moved_by += 1;
                }
                _ => assert!(offset.is_none(), "{at}: no move"),
            }
        }
    }
    tally.report();
    println!("{count} moves ({moved_by} that move the map's origin), {same} to the same anchor and the rest within D's rounding");
    assert!(moved_by > 20);
}

fn uniform_wanted(v: &Value) -> Uniform {
    match v.as_str() {
        Some("mixed") => Uniform::Mixed,
        Some("uncut") => Uniform::Uncut,
        _ => Uniform::Color(v3(v)),
    }
}

#[test]
fn levels_rows_and_uniforms() {
    let all = vectors();
    let (mut levels, mut uniforms, mut rosettes, mut golds) = (0, 0, 0, 0);
    let gold = plan::palette().gold;
    for case in all["worlds"].as_array().unwrap() {
        let at = at_of(case);
        let world = world_of(case);
        // The levels' data, exactly
        for (level, want) in case["level_data"].as_object().unwrap() {
            let level: usize = level.parse().unwrap();
            let got = IcoStars::level_data_exact(&world, level).expect("a level's data");
            assert_eq!(got.words.to_vec(), hex32(&want["words"]), "{at}: the words of level {level}");
            assert_eq!(got.modulo.to_vec(), ints(&want["mod"]), "{at}: the indices mod 4 of level {level}");
            assert_eq!(got.to_corner.to_bits(), want["to_corner"].as_u64().unwrap(), "{at}: the cells from V of level {level}");
            assert_eq!(got.cell, Some(fraction(&want["cell"])), "{at}: the cells of level {level}");
            levels += 1;
        }
        // The shader's rows of a level, and the corner's data
        for want in case["rows"].as_array().unwrap() {
            let level = want["level"].as_u64().unwrap() as usize;
            let data = IcoStars::level_data_exact(&world, level).expect("a level's data");
            let rows = IcoStars::level_rows(&data, 0.25 * (level + 1) as f64, -0.5, level % 2 == 1);
            let wanted: Vec<Vec<u64>> = want["rows"].as_array().unwrap().iter().map(bits).collect();
            assert_eq!(rows.iter().map(|r| r.iter().map(|x| x.to_bits()).collect::<Vec<_>>()).collect::<Vec<_>>(), wanted, "{at}: the rows of level {level}");
            let corner = IcoStars::corner_level_data(level);
            assert_eq!(corner.words.to_vec(), hex32(&want["corner_words"]), "{at}: the corner's words at level {level}");
            assert_eq!(corner.modulo.to_vec(), ints(&want["corner_mod"]), "{at}: the corner's indices at level {level}");
            assert_eq!(corner.to_corner.to_bits(), want["corner_to_corner"].as_u64().unwrap());
            assert_eq!(corner.cell, None);
        }
        // Whether a level is one color over a view
        for want in case["uniform"].as_array().unwrap() {
            let level = want[0].as_u64().unwrap() as usize;
            let extent = float(&want[1]);
            let got = ico::uniform(&world, level, extent).expect("an answer");
            let wanted = uniform_wanted(&want[2]);
            assert_eq!(got, wanted, "{at}: level {level} over {extent:e}");
            uniforms += 1;
            if let Uniform::Color(color) = wanted {
                if color == gold { golds += 1 } else { rosettes += 1 }
            }
        }
    }
    println!("{levels} levels' data, {uniforms} uniform answers ({golds} gold, {rosettes} a rosette's color)");
    // (the vectors have worlds whose anchors sit on a rosette's outline: its colors, from both sectors, are met)
    assert!(rosettes > 5 && golds > 5 && levels > 80);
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
            let got = IcoPlan::new(&mut world, v3(&want["camera"]), float(&want["pixel_angle"]), float(&want["clip_end"]));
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
            assert_eq!(got.base.map(f64::to_bits).to_vec(), bits(&want["base"]), "{at}: the base color");
            let data: Vec<_> = got.levels.iter().map(|l| ico::level_data_exact(&world, *l).expect("a level's data")).collect();
            assert_eq!(got.data, data, "{at}: the levels' data");
            assert_eq!(got.corner_data, got.levels.iter().map(|l| ico::corner_level_data(*l)).collect::<Vec<_>>());
            // Floats, from the chart's and the sphere's arithmetic
            tally.close("height", &at, &[got.height], &[float(&want["height"])], 0.0, TOLERANCE);
            tally.close("extent", &at, &[got.extent], &[float(&want["extent"])], 0.0, TOLERANCE);
            tally.close("walls", &at, &got.walls, &floats(&want["walls"]), 0.0, TOLERANCE);
            tally.close("corner offset", &at, &got.charts.m_corner, &floats(&want["m_corner"]), 0.0, TOLERANCE);
            for (name, reference, steps) in [("reference_anchor", &got.charts.anchor, got.newton.0), ("reference_corner", &got.charts.corner, got.newton.1)] {
                let Some(wanted) = want.get(name) else { continue };
                let rows: Vec<f64> = ico::reference_rows(reference, steps).iter().flatten().copied().collect();
                // (a row's own size: its parts are different powers of the view's size, which a flat norm would swamp)
                for (k, (g, w)) in rows.chunks(4).zip(floats(wanted).chunks(4)).enumerate() {
                    tally.close(name, &format!("{at}, row {k}"), g, w, 0.0, TOLERANCE);
                }
            }
            // The level buffer: each level's first row from the plan (the recorded float32s), the rest from the data
            let buffer = ico::level_buffer(&got).expect("a level buffer");
            assert_eq!(buffer.len(), got.levels.len() * ico::LEVEL_ROWS);
            let heads = hex32(&want["level_heads"]);
            for (i, level) in got.levels.iter().enumerate() {
                let rows = &buffer[i * ico::LEVEL_ROWS..(i + 1) * ico::LEVEL_ROWS];
                assert_eq!(rows[0].to_vec(), heads[4 * i..4 * i + 4].to_vec(), "{at}: level {level}'s first row");
                let d = &got.data[i];
                for k in 0..4 {
                    assert_eq!(rows[1 + k].to_vec(), d.words[4 * k..4 * k + 4].to_vec(), "{at}: level {level}'s words");
                }
                assert_eq!(rows[5].to_vec(), vec![d.words[16], d.words[17], d.modulo[0] as f32, d.modulo[1] as f32], "{at}: level {level}'s last row");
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
                let rows = ico::sphere_rows(&got, &input);
                assert_eq!(rows.len(), plan::SPHERE_ROWS.len());
                let flat: Vec<f32> = rows.iter().flatten().copied().collect();
                tally.close32("sphere rows", &at, &flat, &hex32(&frame["rows"]));
                tally.close32("the fold's matrix", &at, &ico::fold_matrix(&got.fold), &hex32(&frame["matrix"]));
                frames += 1;
            }
        }
    }
    println!("{plans} plans, {nones} the add-on raises for, {frames} frames' rows");
    tally.report();
    assert!(plans > 50 && frames > 10);
}
