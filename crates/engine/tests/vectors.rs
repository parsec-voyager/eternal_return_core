//! The golden vectors of `vectors/engine/`: what the engine's builds gave for inputs taken from real flights, to
//! the bit. The same vectors check the Python binding (`python/tests/test_engine.py`).

mod common;

use eternal_return_engine::tiling::{Polygons, clip_half_planes, split_near};
use serde_json::Value;

fn vectors(name: &str) -> Vec<Value> {
    let path = common::vectors(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let whole: Value = serde_json::from_str(&text).unwrap();
    whole["cases"].as_array().unwrap().clone()
}

/// Numbers written as their 64 bits.
fn floats(value: &Value) -> Vec<f64> {
    value.as_array().unwrap().iter().map(|bits| f64::from_bits(bits.as_u64().unwrap())).collect()
}

fn float(value: &Value) -> f64 {
    f64::from_bits(value.as_u64().unwrap())
}

fn ints(value: &Value) -> Vec<i64> {
    value.as_array().unwrap().iter().map(|x| x.as_i64().unwrap()).collect()
}

/// The same number: the same bits, or equal (a zero of either sign).
fn same(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits() || a == b
}

#[test]
fn split_near_matches_the_recorded_builds() {
    let cases = vectors("split_near.json");
    assert!(cases.len() >= 10);
    for (number, case) in cases.iter().enumerate() {
        let polygons = Polygons {
            points: floats(&case["points"]),
            counts: ints(&case["counts"]),
            width: case["width"].as_u64().unwrap() as usize,
            d: case["d"].as_u64().unwrap() as usize,
        };
        let middle = floats(&case["middle"]);
        let (pieces, rows) =
            split_near(&polygons, [middle[0], middle[1], middle[2]], float(&case["tile"]), float(&case["ratio"])).unwrap();
        let from = &case["from"];
        assert_eq!(pieces.width as u64, case["out_width"].as_u64().unwrap(), "case {number} ({from}): width");
        assert_eq!(pieces.counts, ints(&case["out_counts"]), "case {number} ({from}): counts");
        assert_eq!(rows, ints(&case["out_rows"]), "case {number} ({from}): rows");
        let wanted = floats(&case["out_points"]);
        assert_eq!(pieces.points.len(), wanted.len(), "case {number} ({from}): how many numbers");
        let off = pieces.points.iter().zip(&wanted).filter(|&(&a, &b)| !same(a, b)).count();
        assert_eq!(off, 0, "case {number} ({from}): {off} of {} numbers differ", wanted.len());
    }
}

#[test]
fn clip_half_planes_matches_the_python() {
    let cases = vectors("clip.json");
    assert!(cases.len() >= 40);
    for (number, case) in cases.iter().enumerate() {
        let polygons = Polygons {
            points: floats(&case["points"]),
            counts: ints(&case["counts"]),
            width: case["width"].as_u64().unwrap() as usize,
            d: case["d"].as_u64().unwrap() as usize,
        };
        let pieces = clip_half_planes(&polygons, &floats(&case["normals"]), &floats(&case["offsets"])).unwrap();
        assert_eq!(pieces.width as u64, case["out_width"].as_u64().unwrap(), "case {number}: width");
        assert_eq!(pieces.counts, ints(&case["out_counts"]), "case {number}: counts");
        let wanted = floats(&case["out_points"]);
        assert_eq!(pieces.points.len(), wanted.len(), "case {number}: how many numbers");
        let off = pieces.points.iter().zip(&wanted).filter(|&(&a, &b)| !same(a, b)).count();
        assert_eq!(off, 0, "case {number}: {off} of {} numbers differ", wanted.len());
    }
}

// ----- numbers.json: whole numbers in decimal, floats as their 64 bits, fractions as [numerator, denominator] -----

mod numbers {
    use super::{float, floats, same};
    use dashu::integer::{IBig, UBig};
    use dashu::rational::RBig;
    use eternal_return_engine::numbers::*;
    use serde_json::Value;

    fn cases(name: &str) -> Vec<Value> {
        let path = crate::common::vectors("numbers.json");
        let all: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let found = all["cases"][name].as_array().unwrap_or_else(|| panic!("no cases of {name}")).clone();
        assert!(!found.is_empty(), "no cases of {name}");
        found
    }

    fn big(value: &Value) -> IBig {
        value.as_str().unwrap().parse().unwrap()
    }

    fn bigs(value: &Value) -> Vec<IBig> {
        value.as_array().unwrap().iter().map(big).collect()
    }

    fn element(value: &Value) -> Element {
        bigs(value).try_into().unwrap()
    }

    fn fraction(value: &Value) -> RBig {
        let denominator: UBig = value[1].as_str().unwrap().parse().unwrap();
        RBig::from_parts(big(&value[0]), denominator)
    }

    fn q5(value: &Value) -> Q5 {
        Q5::new(fraction(&value[0]), fraction(&value[1]))
    }

    fn point(value: &Value) -> ExactPoint {
        ExactPoint { x: bigs(&value[0]), d: big(&value[1]) }
    }

    fn ring(case: &Value) -> Ring {
        Ring::new(case["n"].as_u64().unwrap() as u32).unwrap()
    }

    /// One float against the recorded one, to the bit.
    fn check(name: &str, number: usize, got: f64, wanted: &Value) {
        let wanted = float(wanted);
        assert!(same(got, wanted) || (got.is_nan() && wanted.is_nan()), "{name} case {number}: {got:e} for {wanted:e}");
    }

    #[test]
    fn quotients_round_as_python_divides() {
        for (number, case) in cases("quotient").iter().enumerate() {
            check("quotient", number, quotient(&big(&case["a"]), &big(&case["b"])), &case["out"]);
        }
    }

    #[test]
    fn sums_with_a_square_root_come_out_to_the_last_bit() {
        for (number, case) in cases("sqrt_quotient").iter().enumerate() {
            let got = sqrt_quotient(&big(&case["p"]), &big(&case["q"]), case["d"].as_u64().unwrap() as u32, &big(&case["den"]), 64);
            check("sqrt_quotient", number, got, &case["out"]);
        }
        for (number, case) in cases("float_sqrt").iter().enumerate() {
            let got = float_sqrt(&fraction(&case["a"]), &fraction(&case["b"]), case["d"].as_u64().unwrap() as u32, 64);
            check("float_sqrt", number, got, &case["out"]);
        }
    }

    #[test]
    fn the_rings_multiply_turn_and_mirror() {
        for (number, case) in cases("ring_mul").iter().enumerate() {
            let got = ring(case).mul(&element(&case["a"]), &element(&case["b"]));
            assert_eq!(got, element(&case["out"]), "ring_mul case {number}");
        }
        for (number, case) in cases("ring_rot").iter().enumerate() {
            let got = ring(case).rot(&element(&case["a"]), case["k"].as_i64().unwrap());
            assert_eq!(got, element(&case["out"]), "ring_rot case {number}");
        }
        for (number, case) in cases("ring_conj").iter().enumerate() {
            assert_eq!(ring(case).conj(&element(&case["a"])), element(&case["out"]), "ring_conj case {number}");
        }
        for (number, case) in cases("unit_index").iter().enumerate() {
            let got = ring(case).unit_index(&element(&case["a"]));
            assert_eq!(got.map(u64::from), case["out"].as_u64(), "unit_index case {number}");
        }
    }

    #[test]
    fn ring_points_come_out_as_floats() {
        for (number, case) in cases("xy_float").iter().enumerate() {
            let (x, y) = ring(case).xy_float(&element(&case["a"]));
            check("xy_float x", number, x, &case["out"][0]);
            check("xy_float y", number, y, &case["out"][1]);
        }
        for (number, case) in cases("xy_small").iter().enumerate() {
            let (x, y) = ring(case).xy_small(&element(&case["a"]));
            check("xy_small x", number, x, &case["out"][0]);
            check("xy_small y", number, y, &case["out"][1]);
        }
    }

    #[test]
    fn q5_arithmetic_and_the_golden_ratios_powers() {
        for (number, case) in cases("q_mul").iter().enumerate() {
            assert_eq!(q5(&case["x"]).mul(&q5(&case["y"])), q5(&case["out"]), "q_mul case {number}");
        }
        for (number, case) in cases("q_div").iter().enumerate() {
            assert_eq!(q5(&case["x"]).div(&q5(&case["y"])).unwrap(), q5(&case["out"]), "q_div case {number}");
        }
        for (number, case) in cases("q_float").iter().enumerate() {
            check("q_float", number, q5(&case["x"]).float(), &case["out"]);
        }
        for (number, case) in cases("q_fraction").iter().enumerate() {
            let got = q5(&case["x"]).fraction(case["bits"].as_u64().unwrap() as usize);
            assert_eq!(got, fraction(&case["out"]), "q_fraction case {number}");
        }
        for (number, case) in cases("q_phi").iter().enumerate() {
            assert_eq!(q_phi(case["d"].as_i64().unwrap()), q5(&case["out"]), "q_phi case {number}");
        }
        for (number, case) in cases("phi_power_float").iter().enumerate() {
            let (d, shift) = (case["d"].as_i64().unwrap(), case["shift"].as_i64().unwrap());
            check(&format!("phi_power_float({d}, {shift})"), number, phi_power_float(d, shift), &case["out"]);
        }
    }

    #[test]
    fn exact_points_add_subtract_and_round() {
        for (number, case) in cases("d_sub").iter().enumerate() {
            assert_eq!(point(&case["a"]).sub(&point(&case["b"])), point(&case["out"]), "d_sub case {number}");
        }
        for (number, case) in cases("d_add").iter().enumerate() {
            assert_eq!(point(&case["a"]).add(&point(&case["b"])), point(&case["out"]), "d_add case {number}");
        }
        for (number, case) in cases("d_float").iter().enumerate() {
            let got = point(&case["a"]).float(&big(&case["scale"]));
            let wanted = floats(&case["out"]);
            assert!(got.len() == wanted.len() && got.iter().zip(&wanted).all(|(&a, &b)| same(a, b)), "d_float case {number}");
        }
        for (number, case) in cases("d_of").iter().enumerate() {
            let got = ExactPoint::of(&floats(&case["values"]), &big(&case["scale"])).unwrap();
            assert_eq!(got, point(&case["out"]), "d_of case {number}");
        }
    }

    /// The platform's own pow and log2 (as Python's are): the recorded Mac's values, give or take the last place.
    #[test]
    fn powers_and_logs_are_the_platforms() {
        let near = |a: f64, b: f64| same(a, b) || (a.to_bits() as i64 - b.to_bits() as i64).abs() <= 1;
        for (number, case) in cases("power").iter().enumerate() {
            let got = power(case["k"].as_u64().unwrap() as u32, case["e"].as_i64().unwrap());
            assert!(near(got, float(&case["out"])), "power case {number}: {got:e}");
        }
        for (number, case) in cases("log_k").iter().enumerate() {
            let got = log_k(float(&case["x"]), case["k"].as_u64().unwrap() as u32);
            assert!(near(got, float(&case["out"])), "log_k case {number}: {got:e}");
        }
    }
}

// ----- chart_bilinear.json: a mesh, what the chart makes of it, and calls of its methods -----

mod chart_bilinear {
    use super::{float, floats, same, vectors};
    use dashu::integer::{IBig, UBig};
    use dashu::rational::RBig;
    use eternal_return_engine::chart::{Bilinear, V3};
    use eternal_return_engine::numbers::Q5;
    use serde_json::Value;

    fn big(value: &Value) -> IBig {
        value.as_str().unwrap().parse().unwrap()
    }

    fn triples(value: &Value) -> Vec<V3> {
        floats(value).chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect()
    }

    fn triple(value: &Value) -> V3 {
        triples(value)[0]
    }

    fn fraction(value: &Value) -> RBig {
        let denominator: UBig = value[1].as_str().unwrap().parse().unwrap();
        RBig::from_parts(big(&value[0]), denominator)
    }

    fn q5(value: &Value) -> Q5 {
        Q5::new(fraction(&value[0]), fraction(&value[1]))
    }

    fn chart(case: &Value) -> Bilinear {
        let faces: Vec<Vec<usize>> = case["faces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f.as_array().unwrap().iter().map(|c| c.as_u64().unwrap() as usize).collect())
            .collect();
        Bilinear::new(&triples(&case["positions"]), &faces).unwrap()
    }

    fn same3(got: V3, wanted: V3) -> bool {
        (0..3).all(|k| same(got[k], wanted[k]))
    }

    fn all_same(got: &[f64], wanted: &Value) -> bool {
        let wanted = floats(wanted);
        got.len() == wanted.len() && got.iter().zip(&wanted).all(|(&a, &b)| same(a, b))
    }

    fn flat(rows: &[V3]) -> Vec<f64> {
        rows.iter().flatten().copied().collect()
    }

    #[test]
    fn a_mesh_is_charted_as_python_charts_it() {
        for case in vectors("chart_bilinear.json") {
            let (name, chart) = (&case["name"], chart(&case));
            assert!(all_same(&flat(&chart.p0), &case["p0"]), "{name}: p0");
            assert!(all_same(&flat(&chart.eu), &case["eu"]), "{name}: eu");
            assert!(all_same(&flat(&chart.ev), &case["ev"]), "{name}: ev");
            assert!(all_same(&flat(&chart.w), &case["w"]), "{name}: w");
            assert!(all_same(&flat(&chart.middle), &case["middle"]), "{name}: middle");
            assert!(all_same(&chart.radius, &case["radius"]), "{name}: radius");
            assert!(all_same(&chart.sigma_lo, &case["sigma_lo"]), "{name}: sigma_lo");
            assert!(all_same(&chart.sigma_hi, &case["sigma_hi"]), "{name}: sigma_hi");
            assert_eq!(chart.e as u64, case["e"].as_u64().unwrap(), "{name}: e");
            let corners: Vec<f64> = (0..chart.len()).flat_map(|f| flat(&chart.corners(f))).collect();
            assert!(all_same(&corners, &case["corners"]), "{name}: corners");
            let sizes: Vec<f64> = (0..chart.len()).map(|f| chart.edge_size(f)).collect();
            assert!(all_same(&sizes, &case["edge_sizes"]), "{name}: edge sizes");
            let twists: Vec<f64> = (0..chart.len()).map(|f| chart.twist_norm(f)).collect();
            assert!(all_same(&twists, &case["twist_norms"]), "{name}: twist norms");
        }
    }

    #[test]
    fn points_jacobians_normals_and_steps_match_to_the_bit() {
        for case in vectors("chart_bilinear.json") {
            let (name, chart) = (&case["name"], chart(&case));
            for (number, call) in case["points"].as_array().unwrap().iter().enumerate() {
                let (f, u, v) = (call["f"].as_u64().unwrap() as usize, float(&call["u"]), float(&call["v"]));
                assert!(same3(chart.point(f, u, v), triple(&call["point"])), "{name}: point {number}");
                let (ju, jv) = chart.jacobian(f, u, v);
                assert!(same3(ju, triple(&call["ju"])) && same3(jv, triple(&call["jv"])), "{name}: jacobian {number}");
                assert!(same3(chart.normal(f, u, v), triple(&call["normal"])), "{name}: normal {number}");
            }
            for (number, call) in case["steps"].as_array().unwrap().iter().enumerate() {
                let get = |key: &str| float(&call[key]);
                let got = chart.step(call["f"].as_u64().unwrap() as usize, get("ur"), get("vr"), get("du"), get("dv"), get("small"));
                assert!(same3(got, triple(&call["step"])), "{name}: step {number}");
            }
        }
    }

    #[test]
    fn frames_and_exact_points_take_lattice_points_of_any_size() {
        for case in vectors("chart_bilinear.json") {
            let (name, chart) = (&case["name"], chart(&case));
            for (number, call) in case["frames"].as_array().unwrap().iter().enumerate() {
                let (f, i, j, m) = (call["f"].as_u64().unwrap() as usize, big(&call["i"]), big(&call["j"]), big(&call["m"]));
                let (a, b, w) = chart.frame(f, &i, &j, &m);
                assert!(same3(a, triple(&call["a"])) && same3(b, triple(&call["b"])) && same3(w, triple(&call["w"])), "{name}: frame {number}");
                let offset = chart.grid_offset(f, &i, &j, &m, float(&call["gi"]), float(&call["gj"]));
                assert!(same3(offset, triple(&call["offset"])), "{name}: grid offset {number}");
            }
            for (number, call) in case["exact_points"].as_array().unwrap().iter().enumerate() {
                let got = chart.exact_point(call["f"].as_u64().unwrap() as usize, &big(&call["i"]), &big(&call["j"]), &big(&call["m"]));
                let wanted: Vec<IBig> = call["x"].as_array().unwrap().iter().map(big).collect();
                assert!(got.x == wanted && got.d == big(&call["d"]), "{name}: exact point {number}");
            }
            for (number, call) in case["q5_points"].as_array().unwrap().iter().enumerate() {
                let got = chart.point_q5(call["f"].as_u64().unwrap() as usize, &q5(&call["u"]), &q5(&call["v"]));
                for k in 0..3 {
                    assert_eq!(got[k], q5(&call["point"][k]), "{name}: Q(sqrt 5) point {number}, coordinate {k}");
                }
            }
        }
    }

    /// The Python solves its least squares with LAPACK: the same point, not the same bits.
    #[test]
    fn the_nearest_point_on_a_face_is_the_same_point() {
        let mut calls = 0;
        for case in vectors("chart_bilinear.json") {
            let (name, chart) = (&case["name"], chart(&case));
            for (number, call) in case["nearest"].as_array().unwrap().iter().enumerate() {
                let (f, i, j, n) = (call["f"].as_u64().unwrap() as usize, big(&call["i"]), big(&call["j"]), big(&call["n"]));
                let got = chart.nearest(f, &i, &j, &n, triple(&call["r"]));
                let cells = n.to_f64().value();
                let close = |a: f64, b: f64, size: f64| (a - b).abs() <= 1e-9 * size || same(a, b);
                let (d, free, place) = (floats(&call["d"]), floats(&call["free"]), triple(&call["place"]));
                let past: Vec<usize> = call["past"].as_array().unwrap().iter().map(|s| s.as_u64().unwrap() as usize).collect();
                let reach = cells * chart.edge_size(f);
                assert!((0..2).all(|k| close(got.d[k], d[k], cells)), "{name}: nearest {number}: d {:?} for {d:?}", got.d);
                assert!((0..2).all(|k| close(got.free[k], free[k], cells)), "{name}: nearest {number}: free {:?} for {free:?}", got.free);
                assert!((0..3).all(|k| close(got.place[k], place[k], reach)), "{name}: nearest {number}: place");
                assert_eq!(got.past, past, "{name}: nearest {number}: the sides it's past");
                calls += 1;
            }
        }
        assert!(calls > 50);
    }
}

// ----- patch.json: the patch kernels against numpy's, to a share of the result's size -----

mod patch_kernels {
    use super::{float, floats};
    use eternal_return_engine::patch;
    use serde_json::Value;

    fn cases(name: &str) -> Vec<Value> {
        let path = crate::common::vectors("patch.json");
        let all: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let found = all["cases"][name].as_array().unwrap().clone();
        assert!(found.len() >= 12, "too few cases of {name}");
        found
    }

    fn order(case: &Value) -> usize {
        case["n"].as_u64().unwrap() as usize
    }

    /// Points (three numbers each) the same to within `share` of each point's biggest coordinate.
    fn close(name: &str, number: usize, got: &[f64], wanted: &[f64], share: f64) {
        assert_eq!(got.len(), wanted.len(), "{name} case {number}: how many numbers");
        for (q, (g, w)) in got.chunks(3).zip(wanted.chunks(3)).enumerate() {
            let size = g.iter().chain(w).fold(0.0f64, |m, x| m.max(x.abs()));
            for k in 0..g.len() {
                let same = g[k] == w[k] || (g[k].is_nan() && w[k].is_nan());
                assert!(same || (g[k] - w[k]).abs() <= share * size, "{name} case {number}, point {q}: {:?} for {:?}", g, w);
            }
        }
    }

    #[test]
    fn values_and_taylor_steps_match_numpys() {
        for (number, case) in cases("values").iter().enumerate() {
            let (a, b) = (case["a"].as_u64().unwrap() as usize, case["b"].as_u64().unwrap() as usize);
            let got = patch::values(&floats(&case["c"]), order(case), &floats(&case["u"]), &floats(&case["v"]), a, b).unwrap();
            close("values", number, &got, &floats(&case["out"]), 1e-12);
        }
        for (number, case) in cases("taylor_steps").iter().enumerate() {
            let got = patch::taylor_steps(
                &floats(&case["c"]), order(case), &floats(&case["ur"]), &floats(&case["vr"]), &floats(&case["du"]),
                &floats(&case["dv"]), case["per"].as_u64().unwrap() as usize, float(&case["small"]),
            )
            .unwrap();
            close("taylor_steps", number, &got, &floats(&case["out"]), 1e-12);
        }
    }

    #[test]
    fn expansions_and_their_derivatives_match_numpys() {
        for (number, case) in cases("derivatives").iter().enumerate() {
            let d = floats(&case["d"]);
            let got = patch::derivatives(&floats(&case["e"]), order(case), [d[0], d[1]]).unwrap();
            let flat: Vec<f64> = got.iter().flatten().flatten().copied().collect();
            close("derivatives", number, &flat, &floats(&case["out"]), 1e-12);
        }
        for (number, case) in cases("evaluate").iter().enumerate() {
            let d = floats(&case["d"]);
            let (du, dv) = (case["du"].as_u64().unwrap() as usize, case["dv"].as_u64().unwrap() as usize);
            let got = patch::evaluate(&floats(&case["e"]), order(case), [d[0], d[1]], du, dv).unwrap();
            close("evaluate", number, &got, &floats(&case["out"]), 1e-12);
        }
    }

    #[test]
    fn nearest_points_are_the_same_points() {
        for (number, case) in cases("newton").iter().enumerate() {
            let (r, d, wanted) = (floats(&case["r"]), floats(&case["d"]), floats(&case["out"]));
            let got = patch::newton(&floats(&case["e"]), order(case), [r[0], r[1], r[2]], [d[0], d[1]]).unwrap();
            assert!((0..2).all(|k| (got[k] - wanted[k]).abs() <= 1e-9), "newton case {number}: {got:?} for {wanted:?}");
        }
        for (number, case) in cases("side_newton").iter().enumerate() {
            let (r, origin, direction) = (floats(&case["r"]), floats(&case["origin"]), floats(&case["direction"]));
            let got = patch::side_newton(
                &floats(&case["e"]), order(case), [r[0], r[1], r[2]], [origin[0], origin[1]], [direction[0], direction[1]],
                float(&case["low"]), float(&case["high"]), float(&case["t"]),
            )
            .unwrap();
            let wanted = float(&case["out"]);
            assert!((got - wanted).abs() <= 1e-9, "side_newton case {number}: {got} for {wanted}");
        }
    }
}

// ----- rules.json: what a Rule makes of its data, and calls of its functions -----

mod rules {
    use super::{float, floats, same};
    use dashu::integer::{IBig, UBig};
    use dashu::rational::RBig;
    use eternal_return_engine::numbers::Q5;
    use eternal_return_engine::rule::{Rule, Scaled, Tile};
    use serde_json::Value;

    fn each(test: impl Fn(&str, &Rule, &Value)) {
        let path = crate::common::vectors("rules.json");
        let all: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let rules = all["rules"].as_object().unwrap();
        assert!(rules.len() >= 2);
        for (name, made) in rules {
            test(name, &Rule::named(name).unwrap(), made);
        }
    }

    fn big(value: &Value) -> IBig {
        value.as_str().unwrap().parse().unwrap()
    }

    fn tile(value: &Value) -> Tile {
        let tau: Vec<IBig> = value["tau"].as_array().unwrap().iter().map(big).collect();
        Tile {
            kind: value["kind"].as_u64().unwrap() as usize,
            rot: value["rot"].as_u64().unwrap() as u8,
            mirror: value["mirror"].as_bool().unwrap(),
            tau: tau.try_into().unwrap(),
        }
    }

    fn fraction(value: &Value) -> RBig {
        let denominator: UBig = value[1].as_str().unwrap().parse().unwrap();
        RBig::from_parts(big(&value[0]), denominator)
    }

    fn all_same(got: &[f64], wanted: &Value) -> bool {
        let wanted = floats(wanted);
        got.len() == wanted.len() && got.iter().zip(&wanted).all(|(&a, &b)| same(a, b))
    }

    #[test]
    fn a_rules_tables_are_pythons() {
        each(|name, rule, made| {
            assert!(all_same(&rule.basis_x, &made["basis_x"]) && all_same(&rule.basis_y, &made["basis_y"]), "{name}: basis");
            let matrix: Vec<i64> = rule.lambda_matrix.iter().flatten().copied().collect();
            let wanted: Vec<i64> = made["lambda_matrix"].as_array().unwrap().iter().map(|v| v.as_i64().unwrap()).collect();
            assert_eq!(matrix, wanted, "{name}: lambda matrix");
            assert!(same(rule.log_loop, float(&made["log_loop"])), "{name}: log loop");
            assert_eq!(rule.most_children as u64, made["most_children"].as_u64().unwrap(), "{name}: most children");
            let middles: Vec<f64> = rule.middles.iter().flatten().copied().collect();
            assert!(all_same(&middles, &made["middles"]), "{name}: middles");
            assert!(all_same(&rule.radii, &made["radii"]), "{name}: radii");
            for kind in 0..rule.kinds {
                let corners: Vec<f64> = rule.padded_corners[kind].iter().flatten().copied().collect();
                assert!(all_same(&corners, &made["padded_corners"][kind]), "{name}: kind {kind}'s corners");
                // offset is (N, 2, slots, 2) and box (N, 2, slots, 4), as Python lays them out
                // (their first numbers, and all of them summed as bits, which any one bit off changes)
                let summed = |values: &[f64]| values.iter().fold(0u64, |sum, v| sum.wrapping_add((v + 0.0).to_bits()));
                let offsets: Vec<f64> = rule.offset[kind].iter().flatten().flatten().flatten().copied().collect();
                let first = floats(&made["offset"][kind]).len();
                assert!(all_same(&offsets[..first], &made["offset"][kind]), "{name}: kind {kind}'s offsets");
                assert_eq!(summed(&offsets), made["offset_sum"][kind].as_u64().unwrap(), "{name}: kind {kind}'s offsets, all");
                let boxes: Vec<f64> = rule.boxes[kind].iter().flatten().flatten().flatten().copied().collect();
                let first = floats(&made["box"][kind]).len();
                assert!(all_same(&boxes[..first], &made["box"][kind]), "{name}: kind {kind}'s boxes");
                assert_eq!(summed(&boxes), made["box_sum"][kind].as_u64().unwrap(), "{name}: kind {kind}'s boxes, all");
            }
        });
    }

    #[test]
    fn sizes_and_powers_of_the_loop_factor() {
        each(|name, rule, made| {
            // (size() is the platform's exp: the recording give or take the last place)
            for case in made["size"].as_array().unwrap() {
                let (got, wanted) = (rule.size(case["k"].as_i64().unwrap()), float(&case["out"]));
                assert!(same(got, wanted) || (got.to_bits() as i64 - wanted.to_bits() as i64).abs() <= 1, "{name}: size({})", case["k"]);
            }
            for case in made["shrink_float"].as_array().unwrap() {
                let (d, shift) = (case["d"].as_i64().unwrap(), case["shift"].as_i64().unwrap());
                assert!(same(rule.shrink_float(d, shift), float(&case["out"])), "{name}: shrink_float({d}, {shift})");
            }
            for case in made["log_shrink"].as_array().unwrap() {
                let (d, shift) = (case["d"].as_i64().unwrap(), case["shift"].as_i64().unwrap());
                assert!(same(rule.log_shrink(d, shift), float(&case["out"])), "{name}: log_shrink({d}, {shift})");
            }
            for case in made["q_grow"].as_array().unwrap() {
                let wanted = Q5::new(fraction(&case["out"][0]), fraction(&case["out"][1]));
                assert_eq!(rule.q_grow(case["d"].as_i64().unwrap()), wanted, "{name}: q_grow({})", case["d"]);
            }
            for case in made["power"].as_array().unwrap() {
                let c: Vec<IBig> = case["out"]["c"].as_array().unwrap().iter().map(big).collect();
                let wanted = Scaled { c: c.try_into().unwrap(), shift: case["out"]["shift"].as_u64().unwrap() as usize };
                assert_eq!(rule.power(case["k"].as_i64().unwrap()), wanted, "{name}: power({})", case["k"]);
            }
        });
    }

    #[test]
    fn tiles_corners_and_the_children_that_meet_a_square() {
        each(|name, rule, made| {
            for (number, case) in made["corners_float"].as_array().unwrap().iter().enumerate() {
                let got: Vec<f64> = rule.corners_float(&tile(&case["tile"])).into_iter().flatten().collect();
                assert!(all_same(&got, &case["out"]), "{name}: corners_float {number}");
            }
            let center = |case: &Value| {
                let c = floats(&case["center"]);
                [c[0], c[1]]
            };
            for (number, case) in made["meets_square"].as_array().unwrap().iter().enumerate() {
                let got = rule.meets_square(&tile(&case["tile"]), float(&case["h"]), center(case));
                assert_eq!(got, case["out"].as_bool().unwrap(), "{name}: meets_square {number}");
            }
            let mut children = 0;
            for (number, case) in made["children_near"].as_array().unwrap().iter().enumerate() {
                let got = rule.children_near(&tile(&case["tile"]), float(&case["h"]), center(case));
                let wanted: Vec<(usize, Tile)> =
                    case["out"].as_array().unwrap().iter().map(|pair| (pair[0].as_u64().unwrap() as usize, tile(&pair[1]))).collect();
                assert_eq!(got.len(), wanted.len(), "{name}: children_near {number}: how many");
                assert!(got == wanted, "{name}: children_near {number}");
                children += got.len();
            }
            assert!(children > 100, "{name}: too few children in the cases ({children})");
            for (number, case) in made["cut"].as_array().unwrap().iter().enumerate() {
                let tiles: Vec<Tile> = case["tiles"].as_array().unwrap().iter().map(tile).collect();
                let got = rule.cut(&tiles, float(&case["h"]), center(case));
                let wanted: Vec<Tile> = case["out"].as_array().unwrap().iter().map(tile).collect();
                assert!(got == wanted, "{name}: cut {number}: {} children for {}", got.len(), wanted.len());
            }
        });
    }
}

// ----- level.json: a level's tiles and the next level's made from them -----

mod level_tiles {
    use super::vectors;
    use eternal_return_engine::level::{Tiles, children};
    use eternal_return_engine::rule::Rule;
    use serde_json::Value;

    fn tiles(value: &Value) -> Tiles {
        let ints = |key: &str| value[key].as_array().unwrap().iter().map(|v| v.as_i64().unwrap()).collect::<Vec<i64>>();
        Tiles {
            face: ints("face"),
            kind: ints("kind").into_iter().map(|k| k as i8).collect(),
            rot: ints("rot").into_iter().map(|r| r as i8).collect(),
            mirror: value["mirror"].as_array().unwrap().iter().map(|m| m.as_bool().unwrap()).collect(),
            coef: ints("coef"),
        }
    }

    #[test]
    fn the_next_levels_tiles_are_pythons_in_its_order() {
        let cases = vectors("level.json");
        assert!(cases.len() >= 10);
        let mut made = 0;
        for (number, case) in cases.iter().enumerate() {
            let rule = Rule::shared(case["rule"].as_str().unwrap()).unwrap();
            let got = children(rule, &tiles(&case["parent"])).unwrap();
            let wanted = tiles(&case["child"]);
            assert_eq!(got.len(), wanted.len(), "case {number} ({}): how many tiles", case["from"]);
            assert!(got == wanted, "case {number} ({}): the tiles", case["from"]);
            made += got.len();
        }
        assert!(made > 2000);
    }
}

// ----- keep.json: which of a level's tiles are near the drone -----

mod keep_near {
    use super::{float, floats, same, vectors};
    use dashu::integer::{IBig, UBig};
    use dashu::rational::RBig;
    use eternal_return_engine::chart::Bilinear;
    use eternal_return_engine::keep::{Center, Frames, Level, Root, World, from_point, keep_near, place_roots, side_offsets};
    use eternal_return_engine::level::Tiles;
    use eternal_return_engine::numbers::{ExactPoint, Q5};
    use eternal_return_engine::rule::Rule;
    use serde_json::Value;
    use std::collections::BTreeMap;

    pub(super) fn big(value: &Value) -> IBig {
        value.as_str().unwrap().parse().unwrap()
    }

    pub(super) fn q5(value: &Value) -> Q5 {
        let fraction = |v: &Value| RBig::from_parts(big(&v[0]), v[1].as_str().unwrap().parse::<UBig>().unwrap());
        Q5::new(fraction(&value[0]), fraction(&value[1]))
    }

    pub(super) fn ints(value: &Value) -> Vec<i64> {
        value.as_array().unwrap().iter().map(|v| v.as_i64().unwrap()).collect()
    }

    pub(super) fn element(value: &Value) -> [IBig; 4] {
        let parts: Vec<IBig> = value.as_array().unwrap().iter().map(big).collect();
        parts.try_into().unwrap()
    }

    /// A case's surface: its chart, and the rule's frame on each face.
    pub(super) fn surface_of(surface: &Value) -> (Bilinear, Frames) {
    let positions: Vec<[f64; 3]> = floats(&surface["positions"]).chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
    let faces: Vec<Vec<usize>> =
        surface["faces"].as_array().unwrap().iter().map(|f| ints(f).into_iter().map(|v| v as usize).collect()).collect();
    let chart = Bilinear::new(&positions, &faces).unwrap();
    let clip = surface["clip"].as_bool().unwrap();
    let frames = Frames {
        clip,
        ev_x: floats(&surface["ev_x"]),
        ev_y: floats(&surface["ev_y"]),
        q_ev_x: surface["q_ev_x"].as_array().unwrap().iter().map(q5).collect(),
        q_ev_y: surface["q_ev_y"].as_array().unwrap().iter().map(q5).collect(),
        sigma: floats(&surface["sigma"]),
        sigma_hi: floats(&surface["sigma_hi"]),
        polygon: if clip {
            surface["polygon"].as_array().unwrap().iter().map(|f| f.as_array().unwrap().iter().map(element).collect()).collect()
        } else {
            Vec::new()
        },
        side_normals: if clip {
            floats(&surface["side_normals"]).chunks_exact(8).map(|n| [[n[0], n[1]], [n[2], n[3]], [n[4], n[5]], [n[6], n[7]]]).collect()
        } else {
            Vec::new()
        },
        side_lengths: if clip { floats(&surface["side_lengths"]).chunks_exact(4).map(|l| [l[0], l[1], l[2], l[3]]).collect() } else { Vec::new() },
    };
        (chart, frames)
    }

    #[test]
    fn the_tiles_kept_are_pythons_shallow_and_deep() {
        let cases = vectors("keep.json");
        assert!(cases.len() >= 8);
        let (mut shallow, mut deep, mut clipped) = (0, 0, 0);
        for (number, case) in cases.iter().enumerate() {
            let name = format!("case {number} ({}, n {})", case["from"], case["world"]["n"]);
            let rule = Rule::shared(case["rule"].as_str().unwrap()).unwrap();
            let (chart, frames) = surface_of(&case["surface"]);
            let clip = frames.clip;
            let level = &case["level"];
            let tiles = Tiles {
                face: ints(&level["face"]),
                kind: ints(&level["kind"]).into_iter().map(|k| k as i8).collect(),
                rot: ints(&level["rot"]).into_iter().map(|r| r as i8).collect(),
                mirror: level["mirror"].as_array().unwrap().iter().map(|m| m.as_bool().unwrap()).collect(),
                coef: ints(&level["coef"]),
            };
            let rel: Vec<[f64; 2]> = floats(&level["rel"]).chunks_exact(2).map(|p| [p[0], p[1]]).collect();
            let mut roots = BTreeMap::new();
            for root in case["roots"].as_array().unwrap() {
                let placed = if root[2].is_null() {
                    None
                } else {
                    let p = floats(&root[2]);
                    Some(([p[0], p[1], p[2]], p[3], p[4]))
                };
                roots.insert(root[0].as_i64().unwrap(), Root { tau: element(&root[1]), placed });
            }
            let world = World {
                n: case["world"]["n"].as_i64().unwrap(),
                rho: float(&case["world"]["rho"]),
                anchor: ExactPoint { x: case["world"]["anchor"][0].as_array().unwrap().iter().map(big).collect(), d: big(&case["world"]["anchor"][1]) },
            };
            let mut centers = BTreeMap::new();
            for seen in case["centers"].as_array().unwrap() {
                centers.insert(seen[0].as_i64().unwrap(), Center { x: q5(&seen[1]), y: q5(&seen[2]), extra: float(&seen[3]) });
            }
            let center = floats(&case["center"]);
            let mut state = Level { d: level["d"].as_i64().unwrap(), scale: float(&level["scale"]), tiles: &tiles, rel: &rel, roots };
            let kept = keep_near(rule, &eternal_return_engine::chart::Chart::Flat(&chart), &frames, &world, &mut state, &centers, float(&case["window"]), [center[0], center[1], center[2]]).unwrap();
            let wanted = &case["out"];
            let rows: Vec<i64> = kept.rows.iter().map(|&r| r as i64).collect();
            assert_eq!(rows, ints(&wanted["rows"]), "{name}: the tiles kept");
            assert!(same(kept.window, float(&wanted["window"])), "{name}: the window covered: {} for {}", kept.window, float(&wanted["window"]));
            assert_eq!(kept.none_its_own, wanted["none"].as_bool().unwrap(), "{name}: none its own");
            // The roots placed on the way: the same faces, at the same places
            let mut placed: Vec<i64> = kept.placed.clone();
            placed.sort_unstable();
            let wanted_placed = wanted["placed"].as_array().unwrap();
            assert_eq!(placed, wanted_placed.iter().map(|p| p[0].as_i64().unwrap()).collect::<Vec<i64>>(), "{name}: which roots were placed");
            for entry in wanted_placed {
                let (place, ur, vr) = state.roots[&entry[0].as_i64().unwrap()].placed.unwrap();
                let got = [place[0], place[1], place[2], ur, vr];
                let wanted = floats(&entry[1]);
                assert!((0..5).all(|k| same(got[k], wanted[k])), "{name}: root {}'s place: {got:?} for {wanted:?}", entry[0]);
            }
            // The level's exact steps on their own: every root placed anew, its faces' sides, a camera from its tiles
            let exact = &case["exact"];
            let taus: BTreeMap<i64, [IBig; 4]> = case["roots"].as_array().unwrap().iter().map(|r| (r[0].as_i64().unwrap(), element(&r[1]))).collect();
            let listed = |name: &str| -> Vec<(i64, [IBig; 4])> {
                exact[name].as_array().unwrap().iter().map(|e| (e[0].as_i64().unwrap(), taus[&e[0].as_i64().unwrap()].clone())).collect()
            };
            let d = level["d"].as_i64().unwrap();
            let places = place_roots(rule, &chart, &frames, &world, d, &listed("places")).unwrap();
            assert!(!places.is_empty(), "{name}: no roots to place");
            for (entry, (place, ur, vr)) in exact["places"].as_array().unwrap().iter().zip(&places) {
                let (got, wanted) = ([place[0], place[1], place[2], *ur, *vr], floats(&entry[1]));
                assert!((0..5).all(|k| same(got[k], wanted[k])), "{name}: root {} placed anew: {got:?} for {wanted:?}", entry[0]);
            }
            if clip {
                let sides = side_offsets(rule, &frames, d, &listed("sides")).unwrap();
                assert!(!sides.is_empty(), "{name}: no sides");
                // (To a few last bits: shallow, the Python's are sums of four products by numpy's library for them,
                // which adds them in an order of its own)
                for (entry, got) in exact["sides"].as_array().unwrap().iter().zip(&sides) {
                    let wanted = floats(&entry[1]);
                    let near = |a: f64, b: f64| same(a, b) || (a - b).abs() <= 4.0 * f64::EPSILON * b.abs().max(1.0);
                    assert!((0..4).all(|k| near(got[k], wanted[k])), "{name}: face {}'s sides: {got:?} for {wanted:?}", entry[0]);
                }
            }
            let fraction = |v: &Value| RBig::from_parts(big(&v[0]), v[1].as_str().unwrap().parse::<UBig>().unwrap());
            let camera = [fraction(&exact["camera"][0]), fraction(&exact["camera"][1]), fraction(&exact["camera"][2])];
            for entry in exact["from"].as_array().unwrap() {
                let got = from_point(rule, &chart, &frames, d, entry[0].as_i64().unwrap(), &element(&entry[1]), &camera).unwrap();
                let wanted = floats(&entry[2]);
                assert!((0..3).all(|k| same(got[k], wanted[k])), "{name}: the camera from face {}: {got:?} for {wanted:?}", entry[0]);
            }
            if world.n < eternal_return_engine::keep::FLOAT_N { shallow += 1 } else { deep += 1 }
            clipped += clip as usize;
        }
        assert!(shallow >= 2 && deep >= 3 && clipped >= 2, "the cases cover {shallow} shallow, {deep} deep, {clipped} clipped");
    }
}

// ----- near.json: a level's corners and edges near a point -----

mod lattice_near {
    use super::keep_near::{big, element, ints, surface_of};
    use super::{float, floats, same, vectors};
    use eternal_return_engine::keep::{Level, Root, World};
    use eternal_return_engine::level::Tiles;
    use eternal_return_engine::near::{Girih, Mesh, Near, Rhombs, copies_placed, lattice_given, lattice_near};
    use eternal_return_engine::numbers::ExactPoint;
    use eternal_return_engine::rule::Rule;
    use serde_json::Value;
    use std::collections::{BTreeMap, HashMap};

    fn bools(value: &Value) -> Vec<bool> {
        value.as_array().unwrap().iter().map(|b| b.as_bool().unwrap()).collect()
    }

    fn rows<const N: usize>(value: &Value) -> Vec<[i64; N]> {
        ints(value).chunks_exact(N).map(|row| std::array::from_fn(|i| row[i])).collect()
    }

    fn mesh_of(mesh: &Value, quick: bool) -> Mesh {
        if mesh["kind"] == "rhombs" {
            Mesh::Rhombs(Rhombs {
                corners: rows::<12>(&mesh["corners"]).iter().map(|c| [[c[0], c[1], c[2], c[3]], [c[4], c[5], c[6], c[7]], [c[8], c[9], c[10], c[11]]]).collect(),
                legs: rows::<2>(&mesh["legs"]),
                side_edge: rows::<4>(&mesh["side_edge"]),
                side_forward: bools(&mesh["side_forward"]).chunks_exact(4).map(|f| [f[0], f[1], f[2], f[3]]).collect(),
                edges: rows::<2>(&mesh["edges"]),
                edge_home: ints(&mesh["edge_home"]),
                vertex_home: ints(&mesh["vertex_home"]),
                k2: ints(&mesh["k2"]),
                quick,
            })
        } else {
            let width = mesh["width"].as_u64().unwrap() as usize;
            let mut crossing = HashMap::new();
            for item in mesh["crossing"].as_array().unwrap() {
                crossing.insert((item[0].as_i64().unwrap(), item[1].as_u64().unwrap() as usize), (item[2].as_i64().unwrap(), item[3].as_i64().unwrap(), element(&item[4])));
            }
            Mesh::Girih(Girih {
                width,
                corners: rows::<4>(&mesh["corners"]).chunks(width).map(|pose| pose.to_vec()).collect(),
                directions: ints(&mesh["directions"]).chunks(width).map(|pose| pose.to_vec()).collect(),
                count: ints(&mesh["count"]).into_iter().map(|c| c as usize).collect(),
                group: ints(&mesh["group"]),
                turn: ints(&mesh["turn"]),
                label: mesh["labels"].as_array().unwrap().iter().map(element).collect(),
                crossing,
                glued: bools(&mesh["glued"]),
                sides: ints(&mesh["sides"]).into_iter().map(|s| s as usize).collect(),
            })
        }
    }

    /// Floats the same to a few last bits (the Python's are sums of products by numpy's library for them).
    fn near(a: &[f64], b: &[f64]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(&x, &y)| same(x, y) || (x - y).abs() <= 1e-11 * y.abs().max(1.0))
    }

    fn check(name: &str, found: &Near, wanted: &Value) {
        assert_eq!(found.copy_face, ints(&wanted["copy_face"]), "{name}: the faces the corners are placed from");
        assert_eq!(found.copy_rel.concat(), ints(&wanted["copy_rel"]), "{name}: the corners' ring points");
        assert_eq!(found.home, ints(&wanted["home"]), "{name}: the corners' homes");
        assert_eq!(found.edges.concat(), ints(&wanted["edges"]), "{name}: the edges");
        assert_eq!(found.width as u64, wanted["width"].as_u64().unwrap(), "{name}: the most neighbors");
        assert_eq!(found.neighbors, ints(&wanted["neighbors"]), "{name}: the neighbors");
        assert!(near(&found.places.concat(), &floats(&wanted["places"])), "{name}: the places");
        assert!(near(&found.normals.concat(), &floats(&wanted["normals"])), "{name}: the normals");
        assert!(near(&found.slopes, &floats(&wanted["slopes"])), "{name}: the slopes");
    }

    #[test]
    fn the_corners_and_edges_are_pythons_on_rhomb_and_girih_meshes() {
        let cases = vectors("near.json");
        let (mut rhombs, mut girih, mut glued, mut slow, mut deep) = (0, 0, 0, 0, 0);
        for (number, case) in cases.iter().enumerate() {
            let rule = Rule::shared(case["rule"].as_str().unwrap()).unwrap();
            let (chart, frames) = surface_of(&case["surface"]);
            let level = &case["level"];
            let tiles = Tiles {
                face: ints(&level["face"]),
                kind: ints(&level["kind"]).into_iter().map(|k| k as i8).collect(),
                rot: ints(&level["rot"]).into_iter().map(|r| r as i8).collect(),
                mirror: bools(&level["mirror"]),
                coef: ints(&level["coef"]),
            };
            let rel: Vec<[f64; 2]> = floats(&level["rel"]).chunks_exact(2).map(|p| [p[0], p[1]]).collect();
            let roots: BTreeMap<i64, Root> =
                case["roots"].as_array().unwrap().iter().map(|r| (r[0].as_i64().unwrap(), Root { tau: element(&r[1]), placed: None })).collect();
            let world = World {
                n: case["world"]["n"].as_i64().unwrap(),
                rho: float(&case["world"]["rho"]),
                anchor: ExactPoint { x: case["world"]["anchor"][0].as_array().unwrap().iter().map(big).collect(), d: big(&case["world"]["anchor"][1]) },
            };
            let center = floats(&case["center"]);
            let center = [center[0], center[1], center[2]];
            for answer in case["answers"].as_array().unwrap() {
                let reach = answer["reach"].as_f64().unwrap_or(f64::INFINITY);
                let name = format!("case {number} ({}, n {}, reach {reach})", case["from"], world.n);
                let mut state = Level { d: level["d"].as_i64().unwrap(), scale: float(&level["scale"]), tiles: &tiles, rel: &rel, roots: roots.clone() };
                let found = lattice_near(rule, &eternal_return_engine::chart::Chart::Flat(&chart), &frames, &mesh_of(&case["mesh"], true), &world, &mut state, center, reach).unwrap();
                check(&name, &found, answer);
                // The roots placed on the way: every face's with tiles, at the Python's places
                let wanted = answer["placed"].as_array().unwrap();
                assert_eq!(found.placed.len(), wanted.len(), "{name}: how many roots were placed");
                for entry in wanted {
                    let (place, ur, vr) = state.roots[&entry[0].as_i64().unwrap()].placed.unwrap();
                    assert!(near(&[place[0], place[1], place[2], ur, vr], &floats(&entry[1])), "{name}: root {}'s place", entry[0]);
                }
                if answer["reach"].is_null() {
                    // The same from the copies' places and normals given (a map whose chart isn't worked out here)
                    let every: Vec<usize> = (0..tiles.len()).collect();
                    let mesh = mesh_of(&case["mesh"], true);
                    let mut state = Level { d: level["d"].as_i64().unwrap(), scale: float(&level["scale"]), tiles: &tiles, rel: &rel, roots: roots.clone() };
                    let (places, normals) = copies_placed(rule, &chart, &frames, &mesh, &world, &mut state, &every).unwrap();
                    let mut given = lattice_given(rule, &frames, &mesh, &state, &every, &places, &normals).unwrap();
                    given.placed = found.placed.clone();
                    assert_eq!(given, found, "{name}: from the copies' places and normals given");
                    assert!(lattice_given(rule, &frames, &mesh, &state, &every, &places[1..], &normals).is_err(), "{name}: a place short");
                }
                if !answer["slow"].is_null() {
                    // Every corner on a side taken one at a time, in whole numbers of any size
                    let mut state = Level { d: level["d"].as_i64().unwrap(), scale: float(&level["scale"]), tiles: &tiles, rel: &rel, roots: roots.clone() };
                    let found = lattice_near(rule, &eternal_return_engine::chart::Chart::Flat(&chart), &frames, &mesh_of(&case["mesh"], false), &world, &mut state, center, reach).unwrap();
                    check(&format!("{name}, one at a time"), &found, &answer["slow"]);
                    slow += (answer["slow"]["copy_rel"] != answer["copy_rel"]) as usize;
                }
            }
            let mesh = &case["mesh"];
            if mesh["kind"] == "rhombs" { rhombs += 1 } else { girih += 1 }
            glued += (mesh["kind"] == "girih" && !mesh["crossing"].as_array().unwrap().is_empty()) as usize;
            deep += (world.n >= eternal_return_engine::keep::FLOAT_N) as usize;
        }
        assert!(rhombs >= 3 && girih >= 4 && glued >= 1 && slow >= 1 && deep >= 4, "the cases cover {rhombs} rhomb meshes, {girih} girih, {glued} glued, {slow} told apart one at a time, {deep} deep");
    }
}

// ----- smooth.json: a smooth chart's points in floats -----

mod smooth_chart {
    use super::keep_near::big;
    use super::{float, floats, ints, vectors};
    use dashu::integer::{IBig, UBig};
    use dashu::rational::RBig;
    use eternal_return_engine::numbers::Q5;
    use eternal_return_engine::smooth::{Kind, Need, Number, Patch, Sides, Smooth, Stop};
    use serde_json::Value;

    fn fraction(value: &Value) -> RBig {
        RBig::from_parts(big(&value[0]), value[1].as_str().unwrap().parse::<UBig>().unwrap())
    }

    fn bigs(value: &Value) -> Vec<IBig> {
        value.as_array().unwrap().iter().map(big).collect()
    }

    fn path_of(value: &Value) -> Vec<u8> {
        ints(value).into_iter().map(|c| c as u8).collect()
    }

    /// What a chart's exact trees ask for, given from the case: false if the case hasn't it.
    fn give_exact(chart: &Smooth, case: &Value, need: &Need) -> bool {
        let exact = &case["exact"];
        match need {
            Need::Patch(face) => {
                let Some(found) = exact["patches"].as_array().unwrap().iter().find(|p| p[0].as_u64() == Some(*face as u64)) else { return false };
                chart.set_patch(*face, big(&found[1]), bigs(&found[2])).unwrap();
            }
            Need::Node(face, path) => {
                let Some(found) = exact["nodes"].as_array().unwrap().iter().find(|n| n[0].as_u64() == Some(*face as u64) && &path_of(&n[1]) == path) else { return false };
                let leaf = if found[2].is_null() { None } else { Some((big(&found[2]), bigs(&found[3]))) };
                let corner = if found[4].is_null() { None } else { Some((found[4].as_u64().unwrap() as usize, [fraction(&found[5][0]), fraction(&found[5][1]), fraction(&found[5][2])])) };
                chart.set_node(*face, path, leaf, corner).unwrap();
            }
            Need::Corner(face, path, corner) => {
                let Some(found) = exact["corners"].as_array().unwrap().iter().find(|c| c[0].as_u64() == Some(*face as u64) && &path_of(&c[1]) == path && c[2].as_u64() == Some(*corner as u64))
                else {
                    return false;
                };
                chart.set_corner(*face, path, *corner, [fraction(&found[3][0]), fraction(&found[3][1]), fraction(&found[3][2])]).unwrap();
            }
            _ => return false,
        }
        true
    }

    /// An exact question asked until it's answered, what it needs given from the case.
    fn asked<T>(chart: &Smooth, case: &Value, name: &str, ask: impl Fn() -> Result<T, Stop>) -> Result<T, String> {
        loop {
            match ask() {
                Ok(found) => return Ok(found),
                Err(Stop::Need(need)) => assert!(give_exact(chart, case, &need) || give(chart, case, &need), "{name}: the chart asked for {need:?}, which the Python never needed"),
                Err(Stop::Bad(text)) => return Err(text),
                Err(Stop::NotHere) => return Err("not worked out here".into()),
            }
        }
    }

    #[test]
    fn exact_points_and_lattice_steps_are_pythons() {
        let cases = vectors("smooth.json");
        let (mut points, mut q5s, mut steps, mut corners, mut tiles, mut nearest) = (0, 0, 0, 0, 0, 0);
        for case in &cases {
            let name = case["name"].as_str().unwrap();
            let chart = chart_of(case);
            for shape in case["shapes"].as_array().unwrap() {
                let control = if shape["control"].is_null() { None } else { Some(ints(&shape["control"]).into_iter().map(|x| x as usize).collect()) };
                chart.add_shape(shape["n"].as_u64().unwrap() as usize, control).unwrap();
            }
            for ask in case["exact"]["asks"].as_array().unwrap() {
                if ask["kind"] == "step" {
                    // Tiles' steps: floats, within the call's allowance of its biggest
                    let (faces, ur, vr, du, dv) = (ints(&ask["faces"]), floats(&ask["ur"]), floats(&ask["vr"]), floats(&ask["du"]), floats(&ask["dv"]));
                    let (per, small, within) = (ask["per"].as_u64().unwrap() as usize, float(&ask["small"]), float(&ask["within"]));
                    let found = asked(&chart, case, name, || chart.step(&faces, &ur, &vr, &du, &dv, per, small, None)).unwrap();
                    let wanted = floats(&ask["out"]);
                    let most = wanted.iter().fold(0.0f64, |m, x| m.max(x.abs()));
                    assert!(found.len() == wanted.len() && found.iter().zip(&wanted).all(|(a, b)| (a - b).abs() <= within * most), "{name}: tiles' steps of {small}");
                    tiles += 1;
                    continue;
                }
                if ask["kind"] == "nearest" {
                    // The nearest point of a face: the same sides past, the numbers within the call's allowance
                    let face = ask["face"].as_u64().unwrap() as usize;
                    let (i, j, n) = (big(&ask["I"]), big(&ask["J"]), big(&ask["N"]));
                    let r = floats(&ask["r"]);
                    let found = asked(&chart, case, name, || chart.nearest(face, &i, &j, &n, [r[0], r[1], r[2]])).unwrap();
                    let (within, out) = (float(&ask["within"]), &ask["out"]);
                    let near = |got: &[f64], want: &[f64]| {
                        let size = want.iter().fold(1.0f64, |m, x| m.max(x.abs()));
                        got.len() == want.len() && got.iter().zip(want).all(|(a, b)| (a - b).abs() <= within * size)
                    };
                    assert_eq!(found.past, ints(&out["order"]).into_iter().map(|s| s as usize).collect::<Vec<_>>(), "{name}: face {face}'s sides past, from ({i}, {j}) of {n}");
                    assert!(near(&found.d, &floats(&out["d"])) && near(&found.free, &floats(&out["free"])) && near(&found.place, &floats(&out["place"])), "{name}: face {face}'s nearest point from ({i}, {j}) of {n}");
                    nearest += 1;
                    continue;
                }
                let face = ask["face"].as_u64().unwrap() as usize;
                match ask["kind"].as_str().unwrap() {
                    "point" => {
                        let (u, v) = (fraction(&ask["u"]), fraction(&ask["v"]));
                        let found = asked(&chart, case, name, || chart.exact_point(face, &u, &v));
                        let wanted: Vec<RBig> = ask["out"].as_array().unwrap().iter().map(fraction).collect();
                        assert_eq!(found.unwrap().to_vec(), wanted, "{name}: face {face}'s point at ({u}, {v})");
                        points += 1;
                    }
                    "q5" => {
                        let pair = |value: &Value| Q5::new(fraction(&value[0]), fraction(&value[1]));
                        let (u, v) = (pair(&ask["u"]), pair(&ask["v"]));
                        let found = asked(&chart, case, name, || chart.exact_point(face, &u, &v));
                        let wanted: Vec<Q5> = ask["out"].as_array().unwrap().iter().map(pair).collect();
                        assert_eq!(found.unwrap().to_vec(), wanted, "{name}: face {face}'s point at {u:?}, {v:?}");
                        q5s += 1;
                    }
                    _ => {
                        let (u, v, h) = (fraction(&ask["u"]), fraction(&ask["v"]), fraction(&ask["h"]));
                        let (gi, gj) = (floats(&ask["gi"]), floats(&ask["gj"]));
                        let found = asked(&chart, case, name, || chart.offsets(face, &u, &v, &h, &gi, &gj)).unwrap().concat();
                        let wanted = floats(&ask["out"]);
                        let most = wanted.iter().fold(0.0f64, |m, x| m.max(x.abs()));
                        assert!(found.len() == wanted.len() && found.iter().zip(&wanted).all(|(a, b)| (a - b).abs() <= 1e-9 * most), "{name}: face {face}'s steps from ({u}, {v}) by {h}");
                        steps += 1;
                    }
                }
            }
            corners += case["exact"]["corners"].as_array().unwrap().len();
        }
        assert!(
            points >= 60 && q5s >= 60 && steps >= 20 && corners >= 1 && tiles >= 9 && nearest >= 40,
            "the cases ask {points} points, {q5s} in Q(sqrt 5), {steps} lattices' steps, {tiles} sets of tiles' steps and {nearest} nearest points, and give {corners} corners by borders"
        );
    }

    #[test]
    fn exact_numbers_compare_and_a_point_off_an_open_rim_has_no_answer() {
        // a + b sqrt 5 in order: 1 - sqrt 5 / 2 < 0 < 9/4 - sqrt 5 (0.0139...)
        let q = |a: (i64, u64), b: (i64, u64)| Q5::new(RBig::from_parts(IBig::from(a.0), UBig::from(a.1)), RBig::from_parts(IBig::from(b.0), UBig::from(b.1)));
        let zero = q((0, 1), (0, 1));
        assert!(q((1, 1), (-1, 2)).less(&zero) && zero.less(&q((9, 4), (-1, 1))) && !zero.less(&zero));
        assert_eq!(q((3, 8), (1, 64)).den_bits(), 7);
        // A torus has no rim: a point far past a face's sides is still on the mesh, a few faces on
        let cases = vectors("smooth.json");
        let case = cases.iter().find(|c| c["name"] == "torus of quads").unwrap();
        let chart = chart_of(case);
        let (u, v) = (RBig::from_parts(IBig::from(9), UBig::from(4u8)), RBig::from_parts(IBig::from(-5), UBig::from(4u8)));
        match chart.relocated_exactly(0, &u, &v) {
            Ok((face, s, t)) => assert!(face != 0 && s >= RBig::ZERO && s <= RBig::ONE && t >= RBig::ZERO && t <= RBig::ONE),
            Err(stop) => panic!("{stop:?}"),
        }
        assert!(matches!(chart.exact_point(99, &u, &v), Err(Stop::Bad(_))));
        assert!(matches!(chart.offsets(0, &u, &v, &RBig::ZERO, &[0.0], &[0.0]), Err(Stop::Bad(_))));
    }

    fn chart_of(case: &Value) -> Smooth {
        let kinds: Vec<Kind> = ints(&case["sides"]).into_iter().map(|s| if s == 4 { Kind::Quad } else { Kind::Triangle }).collect();
        let pairs = |value: &Value| -> Vec<[[f64; 2]; 4]> { floats(value).chunks_exact(8).map(|s| [[s[0], s[1]], [s[2], s[3]], [s[4], s[5]], [s[6], s[7]]]).collect() };
        let order = case["order"].as_u64().unwrap() as usize;
        let sides = Sides {
            normal: pairs(&case["side_normal"]),
            point: pairs(&case["side_point"]),
            beyond: ints(&case["beyond"]).chunks_exact(4).map(|b| [b[0], b[1], b[2], b[3]]).collect(),
            beyond_side: ints(&case["beyond_side"]).chunks_exact(4).map(|b| [b[0], b[1], b[2], b[3]]).collect(),
            map: floats(&case["beyond_map"])
                .chunks_exact(24)
                .map(|m| std::array::from_fn(|k| [[m[6 * k], m[6 * k + 1], m[6 * k + 2]], [m[6 * k + 3], m[6 * k + 4], m[6 * k + 5]]]))
                .collect(),
        };
        let scheme = |value: &Value| -> Option<Patch> {
            if value.is_null() {
                return None;
            }
            let m = floats(&value[0]);
            let controls = m.len() / (order * order);
            Some(Patch { m, d: float(&value[1]), controls })
        };
        let regular = case["regular"].as_array().unwrap().iter().map(|r| r.as_bool().unwrap()).collect();
        Smooth::new(order, case["border"].as_bool().unwrap(), kinds, regular, floats(&case["patches"]), sides, scheme(&case["quad"]), scheme(&case["triangle"])).unwrap()
    }

    /// What a chart's trees ask for, given from the case: false if the case hasn't it (the Python never needed it).
    fn give(chart: &Smooth, case: &Value, need: &Need) -> bool {
        match need {
            Need::Root(face) => {
                let Some(root) = case["roots"].as_array().unwrap().iter().find(|r| r[0].as_u64() == Some(*face as u64)) else { return false };
                let points = floats(&root[2]).chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
                let regular = root[3].as_array().unwrap().iter().map(|r| r.as_bool().unwrap()).collect();
                chart.set_root(*face, root[1].as_u64().unwrap() as usize, points, regular).unwrap();
            }
            Need::Child(shape, child) => {
                let Some(found) = case["children"].get(format!("{shape},{child}")) else { return false };
                if found.is_null() {
                    chart.set_child(*shape, *child, None).unwrap();
                } else {
                    let to = found[0].as_u64().unwrap() as usize;
                    let (rows, columns) = (case["shapes"][to]["n"].as_u64().unwrap() as usize, case["shapes"][*shape]["n"].as_u64().unwrap() as usize);
                    let weights = floats(&case["weights"]);
                    let mut matrix = vec![0.0; rows * columns];
                    for entry in ints(&found[1]).chunks_exact(3) {
                        matrix[entry[0] as usize * columns + entry[1] as usize] = weights[entry[2] as usize];
                    }
                    chart.set_child(*shape, *child, Some((to, matrix))).unwrap();
                }
            }
            Need::Limits(shape) => {
                let Some(limits) = case["limits"].get(shape.to_string()) else { return false };
                chart.set_limits(*shape, floats(limits)).unwrap();
            }
            // (the exact trees': give_exact())
            _ => return false,
        }
        true
    }

    #[test]
    fn normals_are_taken_off_extraordinary_corners() {
        // A face's corner 0 extraordinary (nudge 1/8), its others regular: a point within the nudge of corner 0 is
        // moved that far from it the way it lies (right at it: toward the face's middle); others stay
        let cases = vectors("smooth.json");
        let mut chart = chart_of(&cases[0]);
        let faces = chart.len();
        chart.off_corners = Some(eternal_return_engine::smooth::OffCorners {
            corner: vec![[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]; faces],
            middle: vec![[0.5, 0.5]; faces],
            nudge: vec![[0.125, 0.0, 0.0, 0.0]; faces],
        });
        assert_eq!(chart.off_corner(0, 0.0, 0.0), (0.125, 0.125), "right at the corner: toward the middle");
        assert_eq!(chart.off_corner(0, 0.05, 0.025), (0.125, 0.0625), "near it: along the way it lies");
        assert_eq!(chart.off_corner(0, 0.5, 0.25), (0.5, 0.25), "far from it: left alone");
        assert_eq!(chart.off_corner(0, 1.0, 1.0), (1.0, 1.0), "at a regular corner: left alone");
        chart.off_corners = None;
        assert_eq!(chart.off_corner(0, 0.0, 0.0), (0.0, 0.0), "without the tables: left alone");
    }

    #[test]
    fn points_and_derivatives_are_pythons_on_every_kind_of_mesh() {
        let cases = vectors("smooth.json");
        let (mut borders, mut triangles, mut regular, mut given, mut past) = (0, 0, 0, 0, 0);
        for case in &cases {
            let name = case["name"].as_str().unwrap();
            let chart = chart_of(case);
            for shape in case["shapes"].as_array().unwrap() {
                let control = if shape["control"].is_null() { None } else { Some(ints(&shape["control"]).into_iter().map(|x| x as usize).collect()) };
                chart.add_shape(shape["n"].as_u64().unwrap() as usize, control).unwrap();
            }
            for ask in case["asks"].as_array().unwrap() {
                let (faces, u, v) = (ints(&ask["faces"]), floats(&ask["u"]), floats(&ask["v"]));
                let wanted: Vec<(usize, usize)> = ask["wanted"].as_array().unwrap().iter().map(|o| (o[0].as_u64().unwrap() as usize, o[1].as_u64().unwrap() as usize)).collect();
                let depth = ask["depth"].as_u64().map(|d| d as usize);
                let found = loop {
                    match chart.evaluate(&faces, &u, &v, &wanted, depth) {
                        Ok(found) => break found,
                        Err(Stop::Need(need)) => {
                            assert!(give(&chart, case, &need), "{name}: the chart asked for {need:?}, which the Python never needed");
                            given += 1;
                        }
                        Err(Stop::Bad(text)) => panic!("{name}, {}: {text}", ask["points"]),
                        Err(Stop::NotHere) => panic!("{name}, {}: not worked out here", ask["points"]),
                    }
                };
                for (k, order) in wanted.iter().enumerate() {
                    let (want, slack) = (floats(&ask["out"][k]), floats(&ask["slack"][k]));
                    assert_eq!(found[k].len(), want.len(), "{name}: how many values");
                    for (i, (&got, &was)) in found[k].iter().zip(&want).enumerate() {
                        assert!(
                            got == was || (got - was).abs() <= 1e-9 * was.abs() + slack[i / 3],
                            "{name}, {}, d{order:?}, depth {depth:?}: face {} at ({}, {}): {got} for {was}",
                            ask["points"], faces[i / 3], u[i / 3], v[i / 3]
                        );
                    }
                }
                past += (ask["points"] == "past sides") as usize;
            }
            borders += case["border"].as_bool().unwrap() as usize;
            triangles += ints(&case["sides"]).contains(&3) as usize;
            regular += case["regular"].as_array().unwrap().iter().all(|r| r.as_bool().unwrap()) as usize;
        }
        assert!(borders >= 1 && triangles >= 2 && regular >= 1 && given >= 50 && past >= 4, "the cases cover {borders} with borders, {triangles} with triangles, {regular} all regular; {given} parts of trees given, {past} asks past sides");
    }

    #[test]
    fn a_chart_says_what_its_trees_lack_and_refuses_what_doesnt_fit() {
        let cases = vectors("smooth.json");
        let case = cases.iter().find(|c| c["name"] == "cube").unwrap();
        let chart = chart_of(case);
        // An irregular face's point with nothing given: its root is asked for
        assert_eq!(chart.evaluate(&[0], &[0.3], &[0.6], &[(0, 0)], None), Err(Stop::Need(Need::Root(0))));
        assert!(matches!(chart.evaluate(&[99], &[0.3], &[0.6], &[(0, 0)], None), Err(Stop::Bad(_))));
        assert!(matches!(chart.evaluate(&[0], &[0.3], &[], &[(0, 0)], None), Err(Stop::Bad(_))));
        assert!(matches!(chart.set_child(0, 0, None), Err(Stop::Bad(_))));
        assert!(matches!(chart.add_shape(4, Some(vec![7])), Err(Stop::Bad(_))));
        // Third derivatives past a face's sides aren't worked out
        let torus = chart_of(cases.iter().find(|c| c["name"] == "torus of quads").unwrap());
        assert!(matches!(torus.evaluate(&[0], &[1.2], &[0.5], &[(2, 1)], None), Err(Stop::Bad(_))));
        assert!(torus.evaluate(&[0], &[0.2], &[0.5], &[(2, 1)], None).is_ok());
    }
}

// ----- bars.json: a floor level's bars, plain and coarse, from the Python on recorded builds (flat charts) -----

mod level_bars {
    use super::keep_near::surface_of;
    use super::{float, floats, ints, vectors};
    use eternal_return_engine::bars::{self, Bars, Chart, Level, Measures, Tables, Tiles, View};
    use serde_json::Value;

    struct Owned {
        kind: i64,
        mirror: bool,
        polygons: Vec<f64>,
        counts: Vec<i64>,
        codes: Vec<i8>,
        width: usize,
        span: f64,
        probe: Vec<usize>,
    }

    fn motif(value: &Value) -> Vec<Owned> {
        value
            .as_array()
            .unwrap()
            .iter()
            .map(|b| Owned {
                kind: b["kind"].as_i64().unwrap(),
                mirror: b["mirror"].as_bool().unwrap(),
                polygons: floats(&b["polygons"]),
                counts: ints(&b["counts"]),
                codes: ints(&b["codes"]).iter().map(|&c| c as i8).collect(),
                width: b["width"].as_u64().unwrap() as usize,
                span: float(&b["span"]),
                probe: ints(&b["probe"]).iter().map(|&q| q as usize).collect(),
            })
            .collect()
    }

    fn borrowed(motif: &[Owned]) -> Vec<Bars<'_>> {
        motif
            .iter()
            .map(|b| Bars { kind: b.kind, mirror: b.mirror, polygons: &b.polygons, counts: &b.counts, codes: &b.codes, width: b.width, span: b.span, probe: &b.probe })
            .collect()
    }

    /// A build's polygons: (corners' count, code, corners).
    fn polygons(corners: &[f64], sizes: &[i64], codes: &[i8]) -> Vec<(i64, i8, Vec<f64>)> {
        let mut at = 0;
        sizes
            .iter()
            .zip(codes)
            .map(|(&size, &code)| {
                let own = corners[at..at + 3 * size as usize].to_vec();
                at += 3 * size as usize;
                (size, code, own)
            })
            .collect()
    }

    #[test]
    fn a_levels_bars_are_pythons_plain_and_coarse() {
        let cases = vectors("bars.json");
        assert!(cases.len() >= 10);
        let (mut cut, mut clipped, mut boxed, mut covered) = (0, 0, 0, 0);
        for (number, case) in cases.iter().enumerate() {
            let from = &case["from"];
            let (chart, _frames) = surface_of(&case["surface"]);
            let t = &case["tiles"];
            let (face, kind, rot) = (ints(&t["face"]), ints(&t["kind"]), ints(&t["rot"]));
            let mirror: Vec<u8> = ints(&t["mirror"]).iter().map(|&m| m as u8).collect();
            let (rel, place, ur, vr) = (floats(&t["rel"]), floats(&t["place"]), floats(&t["ur"]), floats(&t["vr"]));
            let (ev_x, ev_y, sigma, sigma_hi, twist) = (floats(&t["ev_x"]), floats(&t["ev_y"]), floats(&t["sigma"]), floats(&t["sigma_hi"]), floats(&t["twist"]));
            let sides = if t["sides"].is_null() { None } else { Some((floats(&t["sides"][0]), floats(&t["sides"][1]))) };
            let tiles = Tiles {
                face: &face, kind: &kind, rot: &rot, mirror: &mirror, rel: &rel, place: &place, ur: &ur, vr: &vr, ev_x: &ev_x, ev_y: &ev_y,
                sigma: &sigma, sigma_hi: &sigma_hi, twist: &twist, sides: sides.as_ref().map(|(normals, offsets)| (normals.as_slice(), offsets.as_slice())),
            };
            let (kinds, orient, middles, radii) = (ints(&case["tables"]["kinds"]), floats(&case["tables"]["orient"]), floats(&case["tables"]["middles"]), floats(&case["tables"]["radii"]));
            let tables = Tables { kinds: &kinds, rots: orient.len() / 8, orient: &orient, middles: &middles, radii: &radii };
            let level = Level { scale: float(&case["level"]["scale"]), small: float(&case["level"]["small"]), unit: Some(float(&case["level"]["unit"])) };
            let outlined = motif(&case["outlined"]);
            let cores = if case["cores"].is_null() { None } else { Some(motif(&case["cores"])) };
            let (outlined, cores) = (borrowed(&outlined), cores.as_deref().map(borrowed));
            let v = &case["view"];
            let triple = |value: &Value| -> [f64; 3] { floats(value).try_into().unwrap() };
            let view = View {
                center: triple(&v["center"]),
                window: float(&v["window"]),
                boxed: v["boxed"].as_bool().unwrap(),
                cover_reach: if v["cover_reach"].is_null() { None } else { Some(float(&v["cover_reach"])) },
                camera: if v["camera"].is_null() { None } else { Some(triple(&v["camera"])) },
                outline_within: float(&v["outline_within"]),
                height: float(&v["height"]),
            };
            let m = floats(&case["measures"]);
            let measures = Measures { bar_flatness: m[0], push_share: m[1], push_step: m[2], push_least_height: m[3], push_least_sin: m[4], split_ahead: m[5] };
            let found = bars::level_bars(&Chart::Flat(&chart), &tiles, &tables, &level, &outlined, cores.as_deref(), &view, &measures)
                .unwrap_or_else(|_| panic!("case {number} ({from}): not drawn"));
            let out = &case["out"];
            assert!(found.left.is_empty(), "case {number} ({from}): tiles left");
            assert_eq!(found.split, out["split"].as_bool().unwrap(), "case {number} ({from}): whether a bar was cut");
            assert_eq!(found.cover.map(i64::from), out["cover"].as_i64(), "case {number} ({from}): the bar that holds the view");
            let (lift, wanted_lift) = (found.lift, float(&out["lift"]));
            assert!(lift == wanted_lift || (lift - wanted_lift).abs() <= 1e-9 * wanted_lift.abs(), "case {number} ({from}): lift {lift} against {wanted_lift}");
            // The same polygons, in any order: each of the Python's is one of these, its corners within a billionth
            // of their size
            let wanted_codes: Vec<i8> = ints(&out["codes"]).iter().map(|&c| c as i8).collect();
            let wanted = polygons(&floats(&out["corners"]), &ints(&out["sizes"]), &wanted_codes);
            let got = polygons(&found.corners, &found.sizes, &found.codes);
            assert_eq!(got.len(), wanted.len(), "case {number} ({from}): how many polygons");
            let mut taken = vec![false; got.len()];
            for (size, code, corners) in &wanted {
                let scale = corners.iter().fold(1.0f64, |most, x| most.max(x.abs()));
                let same = (0..got.len()).find(|&i| {
                    !taken[i] && got[i].0 == *size && got[i].1 == *code && got[i].2.iter().zip(corners).all(|(a, b)| (a - b).abs() <= 1e-9 * scale)
                });
                let i = same.unwrap_or_else(|| panic!("case {number} ({from}): a polygon of {size} corners, code {code}, isn't among those drawn"));
                taken[i] = true;
            }
            cut += found.split as usize;
            clipped += sides.is_some() as usize;
            boxed += view.boxed as usize;
            covered += found.cover.is_some() as usize;
        }
        // (the cases cover what the module does: bars cut into pieces, tiles cut to their faces, coarse levels cut
        // to their box, and a bar that holds the view)
        assert!(cut >= 1 && clipped >= 1 && boxed >= 1 && covered >= 1);
    }
}

mod giant_pieces {
    use super::{float, floats, ints, vectors};
    use dashu::integer::{IBig, UBig};
    use dashu::rational::RBig;
    use eternal_return_engine::pieces::{self, Cameras, Given, Kind, Prism, Shape};
    use serde_json::Value;

    fn big(value: &Value) -> IBig {
        value.as_str().unwrap().parse().unwrap()
    }

    fn fraction(value: &Value) -> RBig {
        let denominator: UBig = big(&value[1]).try_into().unwrap();
        RBig::from_parts(big(&value[0]), denominator)
    }

    fn shape(value: &Value) -> Shape {
        let mut shape = Shape { meet: float(&value["meet"]), top: float(&value["top"]), kinds: [Kind::default(), Kind::default()], bend: false };
        for face in value["faces"].as_array().unwrap() {
            let kind = &mut shape.kinds[face[0].as_u64().unwrap() as usize];
            kind.index.push(face[1].as_i64().unwrap());
            kind.faces.push(floats(&face[2]).chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect());
        }
        for prism in value["prisms"].as_array().unwrap() {
            let (a, b) = (prism[1].as_u64().unwrap() as usize, prism[2].as_u64().unwrap() as usize);
            shape.kinds[prism[0].as_u64().unwrap() as usize].prisms.push(Prism {
                a,
                b,
                k: 3 - a - b,
                polygon: floats(&prism[3]).chunks_exact(2).map(|p| [p[0], p[1]]).collect(),
                low: float(&prism[4]),
                high: float(&prism[5]),
            });
        }
        shape
    }

    /// Faces in a row as (corner count, the piece of the shape it's of, corners).
    fn faces(corners: &[f64], sizes: &[i64], index: &[i64]) -> Vec<(i64, i64, Vec<f64>)> {
        let mut at = 0;
        sizes
            .iter()
            .zip(index)
            .map(|(&size, &index)| {
                let own = corners[at..at + 3 * size as usize].to_vec();
                at += 3 * size as usize;
                (size, index, own)
            })
            .collect()
    }

    #[test]
    fn a_levels_giant_pieces_are_pythons_in_floats_and_exactly() {
        let cases = vectors("pieces.json");
        assert!(cases.len() >= 10);
        let (mut float_cases, mut exact_cases, mut edges) = (0, 0, 0);
        for (number, case) in cases.iter().enumerate() {
            let from = &case["from"];
            let shape = shape(&case["shape"]);
            let p = &case["pieces"];
            let (kind, counts) = (ints(&p["kind"]), ints(&p["counts"]));
            let (points, normals, stretch, scales) = (floats(&p["points"]), floats(&p["normals"]), floats(&p["stretch"]), floats(&p["scales"]));
            let given = Given { kind: &kind, counts: &counts, points: &points, normals: &normals, stretch: &stretch, scales: &scales };
            let c = &case["camera"];
            let window = float(&case["window"]);
            let found = if c["exact"].is_null() {
                float_cases += 1;
                pieces::giant_pieces(&shape, &given, &Cameras::Float { relative: &floats(&c["relative"]), scale: float(&c["scale"]) }, window)
            } else {
                exact_cases += 1;
                let relative: Vec<[RBig; 3]> = c["exact"].as_array().unwrap().iter().map(|r| [fraction(&r[0]), fraction(&r[1]), fraction(&r[2])]).collect();
                let (unit, n) = (fraction(&c["unit"]), big(&c["n"]));
                pieces::giant_pieces(&shape, &given, &Cameras::Exact { relative: &relative, unit: &unit, rho: float(&c["rho"]), n: &n }, window)
            }
            .unwrap_or_else(|error| panic!("case {number} ({from}): {error:?}"));
            edges += kind.contains(&1) as usize;
            // The same faces, in any order: each of the Python's is one of these, its corners within a billionth of
            // the window
            let out = &case["out"];
            let wanted = faces(&floats(&out["corners"]), &ints(&out["sizes"]), &ints(&out["index"]));
            let got = faces(&found.corners, &found.sizes, &found.index);
            assert_eq!(got.len(), wanted.len(), "case {number} ({from}): how many faces");
            let mut taken = vec![false; got.len()];
            for (size, index, corners) in &wanted {
                let same = (0..got.len()).find(|&i| {
                    !taken[i] && got[i].0 == *size && got[i].1 == *index && got[i].2.iter().zip(corners).all(|(a, b)| (a - b).abs() <= 1e-9 * window)
                });
                let i = same.unwrap_or_else(|| panic!("case {number} ({from}): a face of {size} corners, of piece {index}, isn't among those cut"));
                taken[i] = true;
            }
        }
        // (the cases cover both ways of placing the camera, and edge pieces as well as vertex pieces)
        assert!(float_cases >= 1 && exact_cases >= 1 && edges >= 1);
    }
}

// ----- centers.json: the faces a shallow level 0 takes -----

mod faces_near {
    use super::keep_near::{big, ints, surface_of};
    use super::{float, floats};
    use dashu::integer::IBig;
    use dashu::rational::RBig;
    use eternal_return_engine::below;
    use eternal_return_engine::chart::Chart;
    use eternal_return_engine::faces::Faces;
    use eternal_return_engine::keep::World;
    use serde_json::Value;

    pub(super) fn block(name: &str) -> Vec<Value> {
        let path = super::common::vectors("centers.json");
        let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let whole: Value = serde_json::from_str(&text).unwrap();
        whole[name].as_array().unwrap().clone()
    }

    /// A case's world as the tick has it, bridged to the levels' (keep::World::of()): its anchor's exact point is the
    /// Python's
    pub(super) fn world_of(case: &Value, chart: &Chart) -> World {
        let world = &case["world"];
        let n = world["n"].as_i64().unwrap();
        let ticked = below::World::new(IBig::ONE << n as usize, float(&world["rho"]), world["face"].as_u64().unwrap() as usize, big(&world["U"]), big(&world["V"]));
        let found = World::of(&ticked, chart, n).unwrap();
        let d = RBig::from(big(&world["anchor"][1]));
        for k in 0..3 {
            let wanted = RBig::from(big(&world["anchor"][0][k])) / &d;
            assert_eq!(RBig::from(found.anchor.x[k].clone()) / RBig::from(found.anchor.d.clone()), wanted, "the anchor's coordinate {k}");
        }
        assert_eq!((found.n, found.rho.to_bits()), (n, float(&world["rho"]).to_bits()));
        found
    }

    #[test]
    fn the_faces_a_shallow_level_zero_takes_are_pythons() {
        let cases = block("near");
        assert!(cases.len() >= 6);
        let (mut asked, mut taken, mut left) = (0, 0, 0);
        for (number, case) in cases.iter().enumerate() {
            let name = format!("case {number} ({}, n {})", case["from"], case["world"]["n"]);
            let (chart, frames) = surface_of(&case["surface"]);
            let world = world_of(case, &Chart::Flat(&chart));
            let middle: Vec<[f64; 3]> = floats(&case["middle"]).chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
            let faces = Faces { frames, tiles: Vec::new(), radius: floats(&case["radius"]), middle };
            let center = floats(&case["center"]);
            for ask in case["asks"].as_array().unwrap() {
                let found = faces.near(&world, [center[0], center[1], center[2]], float(&ask[0]));
                assert_eq!(found, ints(&ask[1]), "{name}: the faces within {}", float(&ask[0]));
                asked += 1;
                taken += found.len();
                left += faces.radius.len() - found.len();
            }
        }
        // (faces taken and faces left out both: a recording of all or none would pass a test that always says so)
        assert!(asked >= 24 && taken >= 500 && left >= 2000, "{asked} asks took {taken} faces and left {left}");
    }

    #[test]
    fn a_faces_ideal_point_of_exact_parameters_is_pythons() {
        // (the Python's (u, v) of the faces its Centers placed, and their ideal points)
        let mut asked = 0;
        for case in block("cases") {
            let (chart, frames) = surface_of(&case["surface"]);
            let faces = Faces { frames, tiles: Vec::new(), middle: chart.middle.clone(), radius: chart.radius.clone() };
            for row in case["out"].as_array().unwrap() {
                let f = row[0].as_u64().unwrap() as usize;
                let ideal = faces.ideal_exact(f, &fraction(&row[1]), &fraction(&row[2])).unwrap();
                assert_eq!(ideal, (super::keep_near::q5(&row[4]), super::keep_near::q5(&row[5])), "{}: face {f}", case["from"]);
                asked += 1;
            }
            assert!(faces.ideal_exact(faces.frames.q_ev_x.len(), &RBig::ZERO, &RBig::ZERO).is_none());
        }
        assert!(asked >= 250, "{asked} points");
    }

    pub(super) fn fraction(value: &Value) -> RBig {
        RBig::from_parts(big(&value[0]), value[1].as_str().unwrap().parse::<dashu::integer::UBig>().unwrap())
    }
}

// ----- centers.json: the point below as each face near it sees it -----

mod centers_seen {
    use super::faces_near::{block, fraction, world_of};
    use super::keep_near::{big, ints, surface_of};
    use super::{float, floats};
    use dashu::integer::{IBig, UBig};
    use dashu::rational::RBig;
    use eternal_return_engine::centers::{centers, side_t, side_uv};
    use eternal_return_engine::chart::Chart;
    use eternal_return_engine::faces::Faces;
    use eternal_return_engine::mesh::Mesh;
    use eternal_return_engine::numbers::quotient;
    use eternal_return_engine::tick::Under;

    fn as_float(x: &RBig) -> f64 {
        quotient(x.numerator(), &IBig::from(x.denominator().clone()))
    }

    #[test]
    fn the_point_below_as_the_faces_near_see_it_is_pythons() {
        let cases = block("cases");
        assert!(cases.len() >= 15);
        let (mut placed, mut across, mut triangles, mut quads, mut worst_uv, mut worst_extra) = (0, 0, 0, 0, 0.0f64, 0.0f64);
        for (number, case) in cases.iter().enumerate() {
            let name = format!("case {number} ({}, n {}, window {})", case["from"], case["world"]["n"], float(&case["window"]));
            let (chart, frames) = surface_of(&case["surface"]);
            let corners: Vec<Vec<usize>> = case["surface"]["faces"].as_array().unwrap().iter().map(|f| ints(f).into_iter().map(|v| v as usize).collect()).collect();
            let count = corners.len();
            let mesh = Mesh::new(corners, chart.sigma_lo.clone(), chart.sigma_hi.clone(), vec![0.0; count]).unwrap();
            let flat = Chart::Flat(&chart);
            let world = world_of(case, &flat);
            let faces = Faces { frames, tiles: vec![Vec::new(); count], middle: chart.middle.clone(), radius: chart.radius.clone() };
            let (base, d) = ((big(&case["below"]["base"][0]), big(&case["below"]["base"][1])), floats(&case["below"]["d"]));
            let foot = floats(&case["foot"]);
            let foot = [foot[0], foot[1], foot[2]];
            let under = Under { face: case["below"]["face"].as_u64().unwrap() as usize, base: (&base.0, &base.1), d: [d[0], d[1]], height: 0.0, foot };
            let window = float(&case["window"]);
            let found = centers(&mesh, &flat, &faces, &world, &under, foot, window).unwrap();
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
                    assert_eq!((&seen.x, &seen.y), (&super::keep_near::q5(&row[4]), &super::keep_near::q5(&row[5])), "{name}: its ideal point");
                    assert_eq!(seen.extra.to_bits(), 0f64.to_bits(), "{name}: nothing left over in its own face");
                } else {
                    // A face across a side: a float step (the Python's by a library's SVD), in map units against the
                    // window it was placed within
                    let off = (as_float(&(got_u - &u)).abs().max(as_float(&(got_v - &v)).abs()) * unit) / window;
                    let off_extra = (seen.extra - extra).abs() / window;
                    worst_uv = worst_uv.max(off);
                    worst_extra = worst_extra.max(off_extra);
                    assert!(off <= 1e-12, "{name}: face {f}'s (u, v) is {off} windows off");
                    assert!(off_extra <= 1e-12, "{name}: face {f}'s left over is {off_extra} windows off: {} for {extra}", seen.extra);
                    assert_eq!(faces.ideal_exact(f as usize, got_u, got_v).unwrap(), (seen.x.clone(), seen.y.clone()), "{name}: face {f}'s ideal point");
                    across += 1;
                }
                placed += 1;
                if mesh.sides(f as usize) == 3 { triangles += 1 } else { quads += 1 }
            }
        }
        println!("{placed} faces placed, {across} across sides; worst (u, v) {worst_uv:e} windows, worst left over {worst_extra:e} windows");
        assert!(across >= 200 && triangles >= 100 && quads >= 50, "{across} faces across sides, {triangles} triangles, {quads} quads");
    }

    #[test]
    fn a_sides_points_are_counted_both_ways() {
        let third = RBig::from_parts(IBig::from(1), UBig::from(3u8));
        for sides in [3, 4] {
            for s in 0..sides {
                let (u, v) = side_uv(s, &third, sides);
                assert_eq!(side_t(&u, &v, s, sides), third, "side {s} of {sides}");
            }
        }
    }
}

// ----- keep.json again: a kept level trimmed to the tiles near (Kept::keep_near) -----

mod kept_near {
    use super::keep_near::{big, element, ints, q5, surface_of};
    use super::{float, floats, same, vectors};
    use eternal_return_engine::chart::Chart;
    use eternal_return_engine::faces::Faces;
    use eternal_return_engine::keep::{Center, Root, World};
    use eternal_return_engine::kept::{COEF_LIMIT, Kept};
    use eternal_return_engine::level::Tiles;
    use eternal_return_engine::numbers::ExactPoint;
    use eternal_return_engine::rule::Rule;
    use std::collections::BTreeMap;

    #[test]
    fn a_kept_level_trimmed_is_what_python_keeps() {
        let cases = vectors("keep.json");
        let (mut trimmed, mut emptied, mut dropped, mut placed_tiles, mut sided_tiles) = (0, 0, 0, 0, 0);
        for (number, case) in cases.iter().enumerate() {
            let name = format!("case {number} ({}, n {})", case["from"], case["world"]["n"]);
            let rule = Rule::shared(case["rule"].as_str().unwrap()).unwrap();
            let (chart, frames) = surface_of(&case["surface"]);
            let faces = Faces { frames, tiles: Vec::new(), middle: chart.middle.clone(), radius: chart.radius.clone() };
            let level = &case["level"];
            let tiles = Tiles {
                face: ints(&level["face"]),
                kind: ints(&level["kind"]).into_iter().map(|k| k as i8).collect(),
                rot: ints(&level["rot"]).into_iter().map(|r| r as i8).collect(),
                mirror: level["mirror"].as_array().unwrap().iter().map(|m| m.as_bool().unwrap()).collect(),
                coef: ints(&level["coef"]),
            };
            let mut roots = BTreeMap::new();
            for root in case["roots"].as_array().unwrap() {
                let placed = if root[2].is_null() { None } else { Some(floats(&root[2])).map(|p| ([p[0], p[1], p[2]], p[3], p[4])) };
                roots.insert(root[0].as_i64().unwrap(), Root { tau: element(&root[1]), placed });
            }
            let world = World {
                n: case["world"]["n"].as_i64().unwrap(),
                rho: float(&case["world"]["rho"]),
                anchor: ExactPoint { x: case["world"]["anchor"][0].as_array().unwrap().iter().map(big).collect(), d: big(&case["world"]["anchor"][1]) },
            };
            let seen: BTreeMap<i64, Center> =
                case["centers"].as_array().unwrap().iter().map(|s| (s[0].as_i64().unwrap(), Center { x: q5(&s[1]), y: q5(&s[2]), extra: float(&s[3]) })).collect();
            let center = floats(&case["center"]);
            let center = [center[0], center[1], center[2]];
            // (a level kept somewhere else, covering something else: both are set by what's kept)
            let rel = floats(&level["rel"]).chunks_exact(2).map(|p| [p[0], p[1]]).collect();
            let before = Kept::of(level["d"].as_i64().unwrap(), "w", [9.0, 8.0, 7.0], 123.0, float(&level["scale"]), roots, tiles, rel);
            let mut kept = before.clone();
            kept.keep_near(rule, &Chart::Flat(&chart), &faces, &world, &seen, float(&case["window"]), center).unwrap();
            // What the Python's level is after: the rows it kept, round the center, the roots it placed on the way,
            // the roots of faces left without tiles gone, re-rooted (Kept::take and reroot are kept.json's)
            let wanted = &case["out"];
            let rows: Vec<usize> = ints(&wanted["rows"]).into_iter().map(|r| r as usize).collect();
            let mut after = before.clone();
            for entry in wanted["placed"].as_array().unwrap() {
                let p = floats(&entry[1]);
                after.roots.get_mut(&entry[0].as_i64().unwrap()).unwrap().placed = Some(([p[0], p[1], p[2]], p[3], p[4]));
            }
            after.take(&rows).unwrap();
            if wanted["none"].as_bool().unwrap() {
                after.window = 0.0;
                emptied += 1;
            } else {
                after.center = center;
                after.window = float(&wanted["window"]);
                let had = after.roots.len();
                let faces_left = after.tiles.face.clone();
                after.roots.retain(|f, _| faces_left.contains(f));
                dropped += had - after.roots.len();
                after.reroot(rule, COEF_LIMIT);
                trimmed += (rows.len() < before.tiles.len()) as usize;
            }
            assert_eq!(kept, after, "{name}");
            // What a build takes of the level as it went in: each tile's face's root placed (every root anew) and,
            // cut to its faces, each tile's face's sides: the Python's own, a tile at a time
            let exact = &case["exact"];
            let by_face = |name: &str| -> BTreeMap<i64, Vec<f64>> {
                exact[name].as_array().unwrap().iter().map(|e| (e[0].as_i64().unwrap(), floats(&e[1]))).collect()
            };
            let mut whole = before.clone();
            for root in whole.roots.values_mut() {
                root.placed = None;
            }
            let params = whole.face_params(rule, &Chart::Flat(&chart), &faces, &world).unwrap();
            let wanted = by_face("places");
            assert_eq!((params.place.len(), params.ur.len(), params.vr.len()), (3 * whole.tiles.len(), whole.tiles.len(), whole.tiles.len()), "{name}: params' sizes");
            for (t, f) in whole.tiles.face.iter().enumerate() {
                let (got, wanted) = ([params.place[3 * t], params.place[3 * t + 1], params.place[3 * t + 2], params.ur[t], params.vr[t]], &wanted[f]);
                assert!((0..5).all(|k| same(got[k], wanted[k])), "{name}: tile {t}'s root's place: {got:?} for {wanted:?}");
                placed_tiles += 1;
            }
            // (only the tiles' faces' roots are placed, and asking again places nothing more and says the same)
            let faces_with: std::collections::BTreeSet<i64> = whole.tiles.face.iter().copied().collect();
            assert!(whole.roots.iter().all(|(f, root)| root.placed.is_some() == faces_with.contains(f)), "{name}: which roots were placed");
            assert_eq!(whole.face_params(rule, &Chart::Flat(&chart), &faces, &world).unwrap(), params, "{name}: asked again");
            assert!(whole.same_tiles(&before), "{name}: placing roots copied the tiles");
            if faces.frames.clip {
                let (normals, offsets) = whole.face_sides(rule, &faces).unwrap();
                let wanted = by_face("sides");
                assert_eq!((normals.len(), offsets.len()), (8 * whole.tiles.len(), 4 * whole.tiles.len()), "{name}: sides' sizes");
                for (t, f) in whole.tiles.face.iter().enumerate() {
                    let near = |a: f64, b: f64| same(a, b) || (a - b).abs() <= 4.0 * f64::EPSILON * b.abs().max(1.0);
                    assert!((0..4).all(|k| near(offsets[4 * t + k], wanted[f][k])), "{name}: tile {t}'s face's sides: {:?} for {:?}", &offsets[4 * t..4 * t + 4], wanted[f]);
                    let own: Vec<f64> = faces.frames.side_normals[*f as usize].iter().flatten().copied().collect();
                    assert_eq!(&normals[8 * t..8 * t + 8], &own[..], "{name}: tile {t}'s face's normals");
                    sided_tiles += 1;
                }
            } else {
                assert!(whole.face_sides(rule, &faces).is_err() || whole.tiles.is_empty(), "{name}: sides of a map that has none");
            }
        }
        assert!(trimmed >= 4, "{trimmed} levels trimmed, {emptied} emptied, {dropped} roots dropped");
        assert!(placed_tiles >= 1000 && sided_tiles >= 500, "{placed_tiles} tiles' roots placed, {sided_tiles} tiles' sides");
        println!("{trimmed} levels trimmed, {emptied} emptied, {dropped} roots dropped; {placed_tiles} tiles' roots placed, {sided_tiles} tiles' sides");
    }
}
