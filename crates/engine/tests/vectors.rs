//! The golden vectors of `vectors/engine/`: what the engine's builds gave for inputs taken from real flights, to
//! the bit. The same vectors check the Python binding (`python/tests/test_engine.py`).

use eternal_return_engine::tiling::{Polygons, split_near};
use serde_json::Value;

fn vectors(name: &str) -> Vec<Value> {
    let path = format!("{}/../../vectors/engine/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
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

// ----- numbers.json: whole numbers in decimal, floats as their 64 bits, fractions as [numerator, denominator] -----

mod numbers {
    use super::{float, floats, same};
    use dashu::integer::{IBig, UBig};
    use dashu::rational::RBig;
    use eternal_return_engine::numbers::*;
    use serde_json::Value;

    fn cases(name: &str) -> Vec<Value> {
        let path = format!("{}/../../vectors/engine/numbers.json", env!("CARGO_MANIFEST_DIR"));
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
