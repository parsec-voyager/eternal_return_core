//! sphere_exact.json: the sphere's exact placement against the add-on's own (its sphere_exact.py on Python's decimal
//! module, recorded by tools/record_engine_sphere_exact.py): the decimal arithmetic, the roots, the chart's
//! directions and the placers' offsets, points and normals, digit for digit.

mod common;

use dashu::integer::{IBig, UBig};
use dashu::rational::RBig;
use eternal_return_engine::sphere_chart::{self as chart, Complex};
use eternal_return_engine::sphere_exact::{self as exact, Constants, Decimal, Digits, Placer, C, D3};
use serde_json::Value;
use std::cmp::Ordering;

/// Whether what starts from a float root must come out the same to the last digit. The arithmetic itself always
/// does: every step is the exact result rounded once, as Python's. But a root's Newton steps start from the float
/// root (a power, an arctangent, a sine and a cosine of the machine's math library), and its last digits are the
/// rounding of the steps taken from there. The vectors were recorded on macOS, so there the starts are the same
/// bits and every digit must match; under another math library a start may differ in its last bit, and the roots
/// then agree to the precision but for the last digits' rounding ([`LOOSE_DIGITS`]).
const SAME_STARTS: bool = cfg!(target_os = "macos");

/// Under another math library: within 10^LOOSE_DIGITS last digits of the value's size. A root is a few rounded
/// steps (well under 10 last digits), a direction a few dozen operations on it, and an offset is N times a
/// difference of directions, compared at N's size.
const LOOSE_DIGITS: i64 = 4;

fn float(v: &Value) -> f64 {
    f64::from_bits(v.as_u64().expect("a float's bits"))
}

fn whole(v: &Value) -> IBig {
    v.as_str().expect("a whole number in decimal").parse().expect("a whole number")
}

fn fraction(v: &Value) -> RBig {
    RBig::from_parts(whole(&v[0]), UBig::try_from(whole(&v[1])).unwrap())
}

fn decimal(v: &Value) -> Decimal {
    Decimal { digits: whole(&v[0]), exponent: v[1].as_i64().unwrap(), nan: false }
}

fn complex(v: &Value) -> C {
    C::new(decimal(&v[0]), decimal(&v[1]))
}

fn parts(v: &Value) -> (String, i64) {
    (v[0].as_str().unwrap().to_string(), v[1].as_i64().unwrap())
}

/// got is want, to the last digit.
fn same(what: &str, got: &Decimal, want: &Value) {
    assert_eq!(got.text(), Some(parts(want)), "{what}");
}

/// How many values were compared, and how many of them to the last digit.
#[derive(Default)]
struct Tally {
    compared: usize,
    exact: usize,
}

impl Tally {
    /// got is want: to the last digit where the float starts are the recording's, and anyway within
    /// 10^(top + LOOSE_DIGITS - digits), top the power of 10 of the value's size.
    fn close(&mut self, what: &str, got: &Decimal, want: &Value, top: i64, digits: usize) {
        self.compared += 1;
        if got.text() == Some(parts(want)) {
            self.exact += 1;
            return;
        }
        assert!(!SAME_STARTS, "{what}: {:?} where {want} is wanted", got.text());
        let off = Digits(4 * digits).sub(got, &decimal(want));
        let most = Decimal { digits: IBig::ONE, exponent: top + LOOSE_DIGITS - digits as i64, nan: false };
        let size = if off.compare(&Decimal::ZERO) == Some(Ordering::Less) { off.neg() } else { off };
        assert_eq!(size.compare(&most), Some(Ordering::Less), "{what}: {:?} where {want} is wanted", got.text());
    }

    fn vector(&mut self, what: &str, got: &D3, want: &Value, top: i64, digits: usize) {
        for i in 0..3 {
            self.close(&format!("{what} [{i}]"), &got[i], &want[i], top, digits);
        }
    }
}

/// The power of 10 past a recorded decimal's first digit.
fn top(v: &Value) -> i64 {
    let (digits, exponent) = parts(v);
    if digits == "0" { i64::MIN / 2 } else { digits.trim_start_matches('-').len() as i64 + exponent }
}

fn vectors() -> Value {
    let path = common::vectors("sphere_exact.json");
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))).unwrap()
}

#[test]
fn decimal_arithmetic() {
    let all = vectors();
    let cases = all["arithmetic"].as_array().unwrap();
    for case in cases {
        let k = Digits(case["prec"].as_u64().unwrap() as usize);
        let (a, b) = (decimal(&case["a"]), decimal(&case["b"]));
        let at = format!("at {} digits, of {} and {}", k.0, case["a"], case["b"]);
        same(&format!("the sum {at}"), &k.add(&a, &b), &case["add"]);
        same(&format!("the difference {at}"), &k.sub(&a, &b), &case["sub"]);
        same(&format!("the product {at}"), &k.mul(&a, &b), &case["mul"]);
        if case["div"].is_null() {
            assert!(k.div(&a, &b).nan, "the quotient {at}: by 0");
        } else {
            same(&format!("the quotient {at}"), &k.div(&a, &b), &case["div"]);
        }
        let size = if a.compare(&Decimal::ZERO) == Some(Ordering::Less) { a.neg() } else { a.clone() };
        same(&format!("the square root {at}"), &k.sqrt(&size), &case["sqrt"]);
        // Comparing: by the difference's sign
        let sign = parts(&case["sub"]).0;
        let want = if sign == "0" { Ordering::Equal } else if sign.starts_with('-') { Ordering::Less } else { Ordering::Greater };
        // (a difference that rounds to 0 is 0: decimal sums never underflow to it)
        assert_eq!(a.compare(&b), Some(want), "comparing {at}");
    }
    let powers = all["powers"].as_array().unwrap();
    for case in powers {
        let k = Digits(case[0].as_u64().unwrap() as usize);
        same(&format!("2^{} at {} digits", case[1], k.0), &k.power_of_two(case[1].as_i64().unwrap()), &case[2]);
    }
    for case in all["floats"]["from"].as_array().unwrap() {
        same(&format!("the float {:e}", float(&case[0])), &Decimal::of_float(float(&case[0])), &case[1]);
    }
    for case in all["floats"]["to"].as_array().unwrap() {
        let got = decimal(&case[0]).float();
        assert_eq!(got.to_bits(), case[1].as_u64().unwrap(), "the float of {}: {got:e}", case[0]);
    }
    assert!(Decimal::of_float(f64::INFINITY).nan && Decimal::of_float(f64::NAN).nan);
    assert!(Digits(16).sqrt(&Decimal::small(-1)).nan && Digits(16).add(&Decimal::NAN, &Decimal::small(1)).nan);
    let fractions = all["fractions"].as_array().unwrap();
    for case in fractions {
        let k = Digits(case[0].as_u64().unwrap() as usize);
        same(&format!("the fraction {} at {} digits", case[1], k.0), &k.fraction(&fraction(&case[1])), &case[2]);
    }
    for case in all["digits_for"].as_array().unwrap() {
        let got = exact::digits_for(case[0].as_i64().unwrap(), float(&case[1]));
        assert_eq!(got as u64, case[2].as_u64().unwrap(), "digits_for({}, {:e})", case[0], float(&case[1]));
    }
    let constants = &all["constants"];
    assert_eq!(exact::DIGITS_BASE, constants[0].as_f64().unwrap());
    assert_eq!(exact::DIGITS_PER_BIT.to_bits(), constants[1].as_u64().unwrap());
    assert_eq!(exact::DIGITS_STEP, constants[2].as_f64().unwrap());
    assert_eq!(chart::FOLD_STEPS as u64, all["fold_steps"].as_u64().unwrap());
    println!("{} sums, differences, products, quotients and square roots, {} powers, {} fractions: every digit", cases.len(), powers.len(), fractions.len());
}

/// The icosahedron's fifth root's start (the add-on's parts_ico._fifth_root()): the argument in (-90, 270] degrees.
fn fifth_first(z: Complex) -> Complex {
    let mut angle = z.im.atan2(z.re);
    if angle <= -std::f64::consts::PI / 2.0 {
        angle += 2.0 * std::f64::consts::PI;
    }
    let size = z.abs().powf(0.2);
    Complex::new(size * (angle / 5.0).cos(), size * (angle / 5.0).sin())
}

#[test]
fn roots_and_directions() {
    let all = vectors();
    let mut tally = Tally::default();
    for case in all["roots"].as_array().unwrap() {
        let digits = case["prec"].as_u64().unwrap() as usize;
        let k = Digits(digits);
        let x = complex(&case["x"]);
        for (name, got) in [("cube", exact::cube_root(&x, k)), ("fifth", exact::root(&x, 5, fifth_first, k))] {
            let want = &case[name];
            let size = top(&want[0]).max(top(&want[1]));
            let at = format!("the {name} root of {} at {digits} digits", case["x"]);
            tally.close(&at, &got.re, &want[0], size, digits);
            tally.close(&at, &got.im, &want[1], size, digits);
        }
    }
    println!("roots: {} numbers, {} to the last digit", tally.compared, tally.exact);
    let mut tally = Tally::default();
    for case in all["directions"].as_array().unwrap() {
        let digits = case["prec"].as_u64().unwrap() as usize;
        let n = case["n"].as_u64().unwrap() as usize;
        let got = Constants::new(Digits(digits)).direction(&(IBig::ONE << n), &fraction(&case["a"]), &fraction(&case["b"]));
        let at = format!("the direction of ({}, {}) of 2^{n} at {digits} digits", case["a"], case["b"]);
        tally.vector(&at, &got, &case["direction"], 1, digits);
    }
    println!("directions: {} numbers, {} to the last digit", tally.compared, tally.exact);
}

#[test]
fn placers() {
    let all = vectors();
    let mut tally = Tally::default();
    let mut points = 0;
    let cases = all["placers"].as_array().unwrap();
    for case in cases {
        let n = case["n"].as_i64().unwrap();
        let digits = case["digits"].as_u64().unwrap() as usize;
        let anchor: Vec<IBig> = case["A"].as_array().unwrap().iter().map(whole).collect();
        let anchor = [anchor[0].clone(), anchor[1].clone(), anchor[2].clone()];
        let rho = float(&case["rho"]);
        let at = format!("the world 2^{n} at {:?}, {digits} digits", case["A"]);
        // The anchor's fold is the chart's
        let (folded, g) = chart::fold_point(&anchor);
        assert_eq!((&folded[1], &folded[2]), (&whole(&case["a"]), &whole(&case["b"])), "{at}: the folded anchor");
        let rows: Vec<Vec<i64>> = case["G"].as_array().unwrap().iter().map(|r| r.as_array().unwrap().iter().map(|x| x.as_i64().unwrap()).collect()).collect();
        assert_eq!(g.iter().map(|r| r.to_vec()).collect::<Vec<_>>(), rows, "{at}: the fold");
        let mut placer = Placer::new(n, &folded[1], &folded[2], g, rho, digits).expect("a placer");
        // Sizes: a direction's is 1, an offset's N's (N times a difference of directions), a point's rho N's
        let size_n = (n as f64 * 2f64.log10()).floor() as i64 + 2;
        let size_rho = size_n + rho.log10().ceil() as i64;
        tally.vector(&format!("{at}: n0"), &placer.n0, &case["n0"], 1, digits);
        tally.vector(&format!("{at}: nA"), &placer.n_a, &case["nA"], 1, digits);
        tally.vector(&format!("{at}: the walls"), &placer.walls, &case["walls"], size_n, digits);
        let deltas: Vec<[RBig; 3]> = case["deltas"].as_array().unwrap().iter().map(|d| [fraction(&d[0]), fraction(&d[1]), fraction(&d[2])]).collect();
        let offsets = placer.offsets(&deltas);
        let (placed, normals) = placer.placed(&deltas);
        assert_eq!(offsets.len(), deltas.len());
        for (i, delta) in case["deltas"].as_array().unwrap().iter().enumerate() {
            let at = format!("{at}, the point {delta} off");
            if !case["offsets"][i].is_null() {
                tally.vector(&format!("{at}: its offset"), &offsets[i], &case["offsets"][i], size_n, digits);
            }
            tally.vector(&format!("{at}: its place"), &placed[i], &case["points"][i], size_rho, digits);
            tally.vector(&format!("{at}: its normal"), &normals[i], &case["normals"][i], 1, digits);
            points += 1;
        }
    }
    assert!(Placer::new(3, &IBig::from(9), &IBig::from(1), [[1, 0, 0], [0, 1, 0], [0, 0, 1]], 1.0, 32).is_none());
    assert!(Placer::new(3, &IBig::from(8), &IBig::from(1), [[1, 0, 0], [0, 1, 0], [0, 0, 1]], 1.0, 0).is_none());
    println!("{} placers, {points} points: {} numbers, {} to the last digit", cases.len(), tally.compared, tally.exact);
}
