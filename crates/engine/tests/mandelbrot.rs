//! mandelbrot.json: a Mandelbrot floor's exact numbers (mandelbrot.rs) against values worked out apart from it
//! (tools/record_engine_mandelbrot.py: Python's fractions, orbits at 600 bits, the add-on's bla_tables()), and what
//! they're for: a floor that keeps every point's c through its loops, jumps that land where plain steps do.

mod common;

use dashu::integer::IBig;
use eternal_return_engine::mandelbrot::{
    CENTER_MARGIN, Fixed, Mapping, Orbit, SKIP_WIDTH, decimal, float_parts, frexp, needed_bits, shifted, skip_tables, to_float,
};
use serde_json::Value;

fn vectors() -> Value {
    let text = std::fs::read_to_string(common::vectors("mandelbrot.json")).expect("vectors/engine/mandelbrot.json");
    serde_json::from_str(&text).unwrap()
}

fn float(value: &Value) -> f64 {
    f64::from_bits(value.as_u64().unwrap())
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

/// A whole number as Python's hex() writes it
fn hex(value: &Value) -> IBig {
    let (negative, digits) = match text(value).strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text(value)),
    };
    let whole = IBig::from_str_radix(digits.trim_start_matches("0x"), 16).expect("hex");
    if negative { -whole } else { whole }
}

fn times(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] * b[0] - a[1] * b[1], a[0] * b[1] + a[1] * b[0]]
}

#[test]
fn decimals_round_to_nearest() {
    let cases = vectors()["decimals"].as_array().unwrap().clone();
    assert!(cases.len() >= 10);
    for case in cases {
        let bits = case[1].as_i64().unwrap();
        assert_eq!(decimal(text(&case[0]), bits).expect("a decimal"), hex(&case[2]), "{} at {bits} bits", case[0]);
    }
    for bad in ["1.2.3", "", "0x10", "-", "1e", "1e99999"] {
        assert!(decimal(bad, 64).is_err(), "{bad:?}");
    }
}

#[test]
fn frexp_is_c_frexp() {
    for case in vectors()["frexps"].as_array().unwrap() {
        let x = float(&case[0]);
        assert_eq!(frexp(x), (float(&case[1]), case[2].as_i64().unwrap()), "frexp({x:e})");
    }
    assert_eq!(frexp(0.0), (0.0, 0));
}

#[test]
fn floats_come_apart_exactly() {
    for x in [1.0, -0.001, 123.456, 5e-324, 2.2250738585072014e-308, -1.7976931348623157e308] {
        let (mantissa, power) = float_parts(x);
        assert_eq!(to_float(&mantissa, -power), x);
    }
    // Past 60 bits a float keeps the top ones
    assert_eq!(to_float(&(IBig::ONE << 200), 190), 1024.0);
    assert_eq!(to_float(&-(IBig::ONE << 200), 210), -1.0 / 1024.0);
    // Cut bits round to nearest, halves up
    assert_eq!(shifted(&IBig::from(5), -1), IBig::from(3));
    assert_eq!(shifted(&IBig::from(-5), -1), IBig::from(-2));
    assert_eq!(shifted(&IBig::from(-7), -2), IBig::from(-2));
    assert_eq!(shifted(&IBig::from(3), 4), IBig::from(48));
    assert_eq!((needed_bits(0.0), needed_bits(-99.5), needed_bits(3.0)), (10, 110, 10));
}

#[test]
fn mapping_is_exact() {
    let cases = vectors()["mappings"].as_array().unwrap().clone();
    assert_eq!(cases.len(), 3);
    for case in cases {
        let bits = case["bits"].as_i64().unwrap();
        let pair = |name: &str| [float(&case[name][0]), float(&case[name][1])];
        let mapping = Mapping {
            center: Fixed { re: hex(&case["center"][0]), im: hex(&case["center"][1]), bits },
            anchor: pair("anchor"),
            mantissa: float(&case["mantissa"]),
            exponent: case["exponent"].as_i64().unwrap(),
        };
        let c = mapping.c_at(pair("p"));
        assert_eq!((c.re, c.im, c.bits), (hex(&case["c"][0]), hex(&case["c"][1]), bits));
    }
}

/// A dive of 60 loops (to a zoom of 1e180) and the climb back: every point of the floor keeps its c
#[test]
fn scaling_keeps_every_point() {
    let bits = CENTER_MARGIN + 10;
    let mut mapping = Mapping {
        center: Fixed { re: decimal("-0.5", bits).unwrap(), im: IBig::ZERO, bits },
        anchor: [0.0, 0.0],
        mantissa: 0.512,
        exponent: -9,
    };
    // The drone's place and a second point a meter from it, followed through every scaling
    let (mut drone, mut beside) = ([137.25, -842.5], [138.0, -841.75]);
    let (c_drone, c_beside) = (mapping.c_at(drone), mapping.c_at(beside));
    let land = |p: [f64; 2], k: f64, pivot: [f64; 2]| [k * (p[0] - pivot[0]), k * (p[1] - pivot[1])];
    let mut factors = vec![1024.0; 60];
    factors.extend(vec![1.0 / 1024.0; 60]);
    let mut deepest = 0;
    for (i, k) in factors.into_iter().enumerate() {
        let pivot = drone;
        (drone, beside) = (land(drone, k, pivot), land(beside, k, pivot));
        mapping.scale(k, pivot, [0.0, 0.0]);
        deepest = deepest.max(mapping.center.bits);
        // Both where they were, within a millionth of their distance from each other (in the mapping's meters)
        let apart = beside[0] - drone[0];
        for (now, before) in [(mapping.c_at(drone), &c_drone), (mapping.c_at(beside), &c_beside)] {
            let off = now.minus_scaled(before, mapping.exponent);
            assert!(off.iter().all(|x| x.abs() / mapping.mantissa < 1e-6 * apart), "loop {i}: off by {off:?}");
        }
        let between = mapping.c_at(beside).minus_scaled(&mapping.c_at(drone), mapping.exponent);
        assert!((between[0] / mapping.mantissa - apart).abs() < 1e-9 * apart, "loop {i}");
    }
    assert_eq!((mapping.mantissa, mapping.exponent), (0.512, -9));
    assert_eq!(deepest, CENTER_MARGIN + 610);
    assert_eq!(mapping.center.bits, bits);
}

/// c = i's orbit is exact in fixed point: 0, i, -1 + i, -i, -1 + i, ...
#[test]
fn orbit_of_i() {
    let mut orbit = Orbit::new(&Fixed { re: IBig::ZERO, im: IBig::ONE, bits: 0 }, 300, 1000);
    assert!(!orbit.step(500));
    assert!(orbit.step(5000));
    assert!(!orbit.escaped);
    assert_eq!(orbit.values.len(), 1001);
    assert_eq!(&orbit.values[..4], &[[0.0, 0.0], [0.0, 1.0], [-1.0, 1.0], [0.0, -1.0]]);
    assert_eq!(orbit.values[999], [0.0, -1.0]);
    assert_eq!(orbit.values[1000], [-1.0, 1.0]);
}

/// Orbits against ones iterated with far more bits: the values to float64's last digits, however the fixed point
/// rounds, and where they escape
#[test]
fn orbits_match_many_more_bits() {
    let cases = vectors()["orbits"].as_array().unwrap().clone();
    let mut compared = 0;
    for case in cases {
        let (re, im) = (text(&case["c"][0]), text(&case["c"][1]));
        let bits = 4 * re.len().max(im.len()) as i64 + 64;
        let c = Fixed { re: decimal(re, bits).unwrap(), im: decimal(im, bits).unwrap(), bits };
        let mut orbit = Orbit::new(&c, case["precision"].as_i64().unwrap(), case["limit"].as_u64().unwrap() as usize);
        // In chunks, as a host iterates it
        while !orbit.step(7) {}
        assert_eq!(orbit.escaped, case["escaped"].as_bool().unwrap(), "{re} {im}");
        assert_eq!(orbit.values.len(), case["length"].as_u64().unwrap() as usize, "{re} {im}");
        for value in case["values"].as_array().unwrap() {
            let (index, want) = (value[0].as_u64().unwrap() as usize, [float(&value[1]), float(&value[2])]);
            let got = orbit.values[index];
            assert!((got[0] - want[0]).abs() < 1e-13 && (got[1] - want[1]).abs() < 1e-13, "{re} {im} at {index}: {got:?} for {want:?}");
            compared += 1;
        }
    }
    assert!(compared > 400, "{compared} values compared");
}

/// The orbit a table's case is made from
fn case_orbit(case: &Value) -> Orbit {
    let c = Fixed { re: decimal(text(&case["c"][0]), 200).unwrap(), im: decimal(text(&case["c"][1]), 200).unwrap(), bits: 200 };
    let mut orbit = Orbit::new(&c, 200, case["limit"].as_u64().unwrap() as usize);
    orbit.step(1000000);
    orbit
}

/// The tables against the add-on's bla_tables() on the same orbits
#[test]
fn skip_tables_match_the_add_on() {
    let cases = vectors()["tables"].as_array().unwrap().clone();
    let mut compared = 0;
    for case in cases {
        let orbit = case_orbit(&case);
        let tables = skip_tables(&orbit.values, float(&case["c_max"])).expect("tables");
        let count = |name: &str| case[name].as_u64().unwrap() as usize;
        assert_eq!((tables.count, tables.span, tables.levels, tables.rows), (count("count"), count("span"), count("levels"), count("rows")));
        assert_eq!((tables.ab.len(), tables.log_r.len()), (4 * tables.rows * SKIP_WIDTH, tables.rows * SKIP_WIDTH));
        assert!((tables.max_log_r - float(&case["max_log_r"])).abs() < 1e-9);
        // As many entries hold a jump (or a single step) as the add-on's
        let filled = (0..tables.log_r.len()).filter(|i| tables.log_r[*i] > -1.0e29 || tables.ab[4 * i..4 * i + 4].iter().any(|x| *x != 0.0)).count();
        assert_eq!(filled, count("filled"));
        let close = |a: f32, b: f64, size: f64| (a as f64 - b).abs() <= 2e-6 * size.max(1e-30);
        for entry in case["entries"].as_array().unwrap() {
            let index = entry[0].as_u64().unwrap() as usize;
            let (got, want): (&[f32], Vec<f64>) = (&tables.ab[4 * index..4 * index + 4], (1..5).map(|i| float(&entry[i])).collect());
            // A factor's parts next to its size (one part may be what's left of a cancellation)
            let sizes = [want[0].hypot(want[1]), want[2].hypot(want[3])];
            assert!((0..4).all(|i| close(got[i], want[i], sizes[i / 2])), "entry {index}: {got:?} for {want:?}");
            let log_r = float(&entry[5]);
            assert!(close(tables.log_r[index], log_r, log_r.abs()), "entry {index}: {} for {log_r}", tables.log_r[index]);
            compared += 1;
        }
        assert!(skip_tables(&orbit.values[..3], 1.0).is_none());
    }
    assert!(compared > 1000, "{compared} entries compared");
}

/// What the tables are for: a jump taken within its radius lands where the plain steps do
#[test]
fn jumps_land_where_steps_do() {
    let cases = vectors()["tables"].as_array().unwrap().clone();
    let orbit = case_orbit(&cases[0]);
    let c_max = 1e-12;
    let tables = skip_tables(&orbit.values, c_max).expect("tables");
    let dc = [0.6e-12, -0.5e-12];
    let (mut taken, mut longest) = (0, 0);
    for level in 1..tables.levels {
        for entry in 0..(tables.count >> level) {
            let index = tables.span - (tables.span >> level) + entry;
            let radius = 2f64.powf(tables.log_r[index] as f64);
            if !(radius > 1e-11) {
                continue;
            }
            // An offset of half the radius, stepped plainly and jumped
            let start = 1 + (entry << level);
            let d0 = [0.3 * radius, 0.4 * radius];
            let mut d = d0;
            for m in start..start + (1 << level) {
                let (twice, square) = (times([2.0 * orbit.values[m][0], 2.0 * orbit.values[m][1]], d), times(d, d));
                d = [twice[0] + square[0] + dc[0], twice[1] + square[1] + dc[1]];
            }
            let ab: Vec<f64> = tables.ab[4 * index..4 * index + 4].iter().map(|x| *x as f64).collect();
            let (a, b) = (times([ab[0], ab[1]], d0), times([ab[2], ab[3]], dc));
            let off = (a[0] + b[0] - d[0]).hypot(a[1] + b[1] - d[1]);
            assert!(off <= 1e-5 * d[0].hypot(d[1]), "level {level} entry {entry}: off by {off} of {d:?}");
            (taken, longest) = (taken + 1, longest.max(1 << level));
        }
    }
    assert!(taken > 50 && longest >= 8, "{taken} jumps tried, the longest {longest} steps");
}
