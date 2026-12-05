//! mandelbrot_search.json: a Mandelbrot floor's reference search (mandelbrot.rs: Fixed::plus(), Search, References)
//! against the add-on's own (tools/record_engine_mandelbrot_search.py: its exact_plus(), Search and
//! Floor.update_reference() on its OrbitJob's orbits). All to the bit: the orbits are the same fixed point, the
//! search's products numpy's fused multiply-adds, so every candidate escapes where the add-on's does, the same one
//! wins, and every frame of a recorded flight does what the add-on's did.

mod common;

use dashu::integer::IBig;
use eternal_return_engine::mandelbrot::{
    Fixed, Handover, ORBIT_STEPS, Orbit, References, SEARCH_CANDIDATES, SEARCH_STEPS, Search,
};
use serde_json::Value;

fn vectors() -> Value {
    let text = std::fs::read_to_string(common::vectors("mandelbrot_search.json")).expect("vectors/engine/mandelbrot_search.json");
    serde_json::from_str(&text).unwrap()
}

fn float(value: &Value) -> f64 {
    f64::from_bits(value.as_u64().unwrap())
}

fn pair(value: &Value) -> [f64; 2] {
    [float(&value[0]), float(&value[1])]
}

fn whole(value: &Value) -> usize {
    value.as_u64().unwrap() as usize
}

/// A whole number as Python's hex() writes it
fn hex(value: &Value) -> IBig {
    let text = value.as_str().unwrap();
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let magnitude = IBig::from_str_radix(digits.trim_start_matches("0x"), 16).expect("hex");
    if negative { -magnitude } else { magnitude }
}

/// [re, im, bits] as the recorder writes an exact c
fn fixed(value: &Value) -> Fixed {
    Fixed { re: hex(&value[0]), im: hex(&value[1]), bits: value[2].as_i64().unwrap() }
}

/// The same float: the same bits, or equal (a zero of either sign)
fn same(a: [f64; 2], b: [f64; 2]) -> bool {
    (0..2).all(|i| a[i].to_bits() == b[i].to_bits() || a[i] == b[i])
}

/// Every value's bits summed, mod 2^64 (the recorder's checksum of an orbit)
fn checksum(values: &[[f64; 2]]) -> String {
    values.iter().fold(0u64, |sum, z| sum.wrapping_add(z[0].to_bits()).wrapping_add(z[1].to_bits())).to_string()
}

/// An orbit held as the recorder holds it (its length, whether it escaped, the sum of its bits, and a search's its first
/// values) against the engine's
fn check_orbit(orbit: &Orbit, record: &Value, what: &str) {
    assert_eq!((orbit.values.len(), orbit.escaped), (whole(&record["length"]), record["escaped"].as_bool().unwrap()), "{what}");
    for (i, z) in record["first"].as_array().into_iter().flatten().enumerate() {
        assert!(same(orbit.values[i], pair(z)), "{what}: value {i}, {:?} for {:?}", orbit.values[i], pair(z));
    }
    assert_eq!(checksum(&orbit.values), record["checksum"].as_str().unwrap(), "{what}: the values' bits");
}

/// The orbit a search's record is of: the engine's, which is the add-on's to the bit
fn orbit(record: &Value) -> Orbit {
    let c = fixed(&record["c"]);
    let mut orbit = Orbit::new(&c, c.bits, whole(&record["limit"]));
    while !orbit.step(ORBIT_STEPS) {}
    check_orbit(&orbit, record, "an orbit");
    orbit
}

#[test]
fn plus_rounds_as_python() {
    let cases = vectors()["plus"].as_array().unwrap().clone();
    assert!(cases.len() > 60);
    for (i, case) in cases.iter().enumerate() {
        let a = Fixed { re: hex(&case[0]), im: hex(&case[1]), bits: case[2].as_i64().unwrap() };
        let sum = a.plus(pair(&case[3]));
        assert_eq!((&sum.re, &sum.im, sum.bits), (&hex(&case[4]), &hex(&case[5]), a.bits), "{case}");
        // The first 20 are ties, an odd number of halves of the last bit: each to the even neighbor
        if i < 20 {
            for added in [&sum.re - &a.re, &sum.im - &a.im] {
                assert_eq!(added % IBig::from(2), IBig::ZERO, "{case}");
            }
        }
    }
}

/// Searches on five reference orbits (shallow, inside the set, all escaping at once, deep at 1e-20 and 1e-30), a
/// frame's SEARCH_STEPS at a time: the same candidates, the same state after the first frame, the same frame finding
/// the same candidate, every candidate escaping at the same iteration
#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "held to a Mac's recorded numbers to the last bit: see tests/built.rs")]
fn searches_find_what_the_add_on_finds() {
    let cases = vectors()["searches"].as_array().unwrap().clone();
    assert_eq!(cases.len(), 5);
    for (n, case) in cases.iter().enumerate() {
        let reference = orbit(&case["orbit"]);
        let mut search = Search::new(pair(&case["center"]), float(&case["radius"]), whole(&case["iterations"]));
        for (i, offset) in case["offsets"].as_array().unwrap().iter().enumerate() {
            assert!(same(search.offsets[i], pair(offset)), "case {n}: candidate {i} at {:?}, not {:?}", search.offsets[i], pair(offset));
        }
        let steps = case["steps"].as_array().unwrap();
        for (frame, want) in steps.iter().enumerate() {
            let found = search.step(&reference.values, SEARCH_STEPS);
            if frame == 0 {
                let state = &case["state"];
                for i in 0..SEARCH_CANDIDATES {
                    assert!(same(search.d[i], pair(&state["d"][i])), "case {n}: candidate {i}'s offset after a frame");
                    assert_eq!((search.m[i], search.alive[i]), (whole(&state["m"][i]), state["alive"][i].as_bool().unwrap()), "case {n}: candidate {i}");
                }
            }
            match (found, want.is_null()) {
                (None, true) => {}
                (Some(found), false) => assert!(same(found, pair(want)), "case {n}: found {found:?}, not {:?}", pair(want)),
                _ => panic!("case {n}, frame {frame}: found {found:?}, the add-on {want}"),
            }
        }
        let count: Vec<usize> = case["count"].as_array().unwrap().iter().map(whole).collect();
        assert_eq!(search.count, count, "case {n}: where each escaped");
    }
}

/// What the search is for: a reference that escapes after 33 iterations gives way to a candidate beside it that
/// outlives the search's 600
#[test]
fn search_outlives_a_short_reference() {
    let case = vectors()["searches"][0].clone();
    let reference = orbit(&case["orbit"]);
    let mut search = Search::new(pair(&case["center"]), float(&case["radius"]), whole(&case["iterations"]));
    let found = loop {
        if let Some(found) = search.step(&reference.values, SEARCH_STEPS) {
            break found;
        }
    };
    let best = search.offsets.iter().position(|o| *o == found).expect("one of the candidates");
    assert!(reference.escaped && reference.values.len() < 40);
    assert_eq!(search.count[best], 600);
    assert!(search.count.iter().all(|n| *n <= search.count[best]));
}

/// A recorded flight, a frame at a time (still, drifting across the floor, a dive to a zoom of 1e30 with a jump too far
/// for the reference, a climb): each frame replaces the reference at once, takes or drops a finished orbit, finds the
/// search's candidate, searches, iterates or waits as the add-on's did, and every reference and orbit is the add-on's
#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "held to a Mac's recorded numbers to the last bit: see tests/built.rs")]
fn a_flight_does_what_the_add_on_did() {
    let dive = vectors()["dive"].clone();
    let start = fixed(&dive["start"]);
    let states: Vec<char> = dive["states"].as_str().unwrap().chars().collect();
    let mut events = dive["references"].as_array().unwrap().iter();
    let mut references = References::default();
    let mut seen = String::new();
    for (f, frame) in dive["frames"].as_array().unwrap().iter().enumerate() {
        let below = start.plus([float(&frame[0]), float(&frame[1])]);
        let (had_job, had_search) = (references.job.is_some(), references.search.is_some());
        let change = references.update(&below, float(&frame[2]), whole(&frame[3]));
        let state = match change {
            Some(Handover::Replaced) => 'R',
            Some(Handover::Taken) => 'H',
            None if had_job && references.job.is_none() => 'D',
            None if !had_job && references.job.is_some() => 'F',
            None if references.search.is_some() => 'S',
            None if references.job.is_some() => 'J',
            None => '.',
        };
        assert_eq!(state, states[f], "frame {f} (a search before: {had_search}, an orbit: {had_job})");
        seen.push(state);
        if "RHF".contains(state) {
            let event = events.next().expect("an event");
            assert_eq!(whole(&event["frame"]), f);
            if state == 'F' {
                let job = references.job.as_ref().expect("the next orbit");
                assert_eq!((&job.c, job.limit), (&fixed(&event["job"]), whole(&event["limit"])), "frame {f}: the candidate found");
            } else {
                let reference = references.reference.as_ref().expect("a reference");
                assert_eq!(reference.c, fixed(&event["c"]), "frame {f}: the reference");
                check_orbit(reference, event, &format!("frame {f}'s reference"));
            }
        }
    }
    assert!(events.next().is_none());
    // Each kind of frame came up
    for state in "RHDFSJ.".chars() {
        assert!(seen.contains(state), "no frame did {state}");
    }
}
