//! A floor's tick in flight ([`eternal_return_engine::settle`]): its decisions on small floors worked out by hand, on
//! ticks recorded in flight (vectors/engine/settle.json: the add-on's own decisions, recorded by its
//! tools/probes/floor_decide_check.py with DECIDE_VECTORS), and math.dist to the bit.

mod common;

use eternal_return_engine::settle::{Action, Record, Tick, Tunables, decide, py_dist};
use serde_json::Value;

fn tunables() -> Tunables {
    Tunables {
        fade_steps: 8.0,
        fade_grain: 32.0,
        fade_hold: 0.25,
        ink: 1.0,
        urgent_share: 0.5,
        refresh: 0.001,
        view_reach: 8.0,
        urgency_time: 1.0,
        build_slack: 1.5,
        overbuilt: 4.0,
        split_follow: 0.5,
        write_faces: 1000,
        dive_lead: 0.0,
    }
}

/// A drone hovering 1 over the point below (the origin), levels drawable to finest, level d's tiles 1/2^d (radius 4 of
/// them: level d's window 4/2^d), no fade band (every level shows all its colors), outlines only far below
fn tick(drawable: i64, plain: i64, finest: i64) -> Tick {
    let levels = drawable..=finest;
    Tick {
        height: 1.0,
        foot: [0.0; 3],
        foot_soon: [0.0; 3],
        camera_soon: [0.0, 0.0, 1.0],
        velocity: [0.0; 3],
        speed: 0.0,
        flown: 0.0,
        descent: 0.0,
        floor_wait: 0.1,
        sight: 100.0,
        sight_ahead: 100.0,
        radius: 4.0,
        tile0: 1.0,
        px0: 50.0,
        finest,
        plain,
        drawable,
        first_level: drawable,
        shrink: levels.clone().map(|d| 0.5f64.powi(d as i32)).collect(),
        outline_within: levels.map(|d| 0.5 * 0.5f64.powi(d as i32)).collect(),
        fade: vec![],
        min_bar_px: 1.0,
        cost_coarse: 1.0,
        cost_plain: 1.0,
    }
}

/// A build centered under the drone, its window wide, showing shown
fn record(window: f64, shown: f64, coarse: bool, cover: bool) -> Record {
    Record {
        center: [0.0; 3],
        camera: None,
        scale: 1.0,
        window,
        shown,
        coarse,
        cover,
        empty: false,
        split_height: None,
        holds: None,
        urgent: None,
        faces: 10,
    }
}

#[test]
fn a_tick_writes_what_is_short_steps_the_fade_furthest_behind_asks_for_what_is_missing_and_lets_go() {
    // Level 2 (the finest) drawn showing half its colors, level 1 not drawn but its build finished, level 0 (coarse)
    // missing, level 3 drawn from before (too fine now); builds of levels 3, 2 and 5 under way
    let drawn = vec![(2, true, record(1.5, 0.5, false, false)), (3, true, record(1.0, 1.0, false, false))];
    let ready = vec![(1, record(3.0, 1.0, false, false))];
    let decided = decide(&tick(0, 1, 2), &tunables(), drawn, ready, &[3, 2, 5]);
    // Level 0's build: worth its disc's share of the view (window 4, the drone 1 high, VIEW_REACH 8: a quarter), wanted
    // now (missing: not late), at a cost of 1; centered under the drone, reaching its window and slack (BUILD_SLACK
    // 1.5: 6)
    let priority = -0.25;
    assert_eq!(
        decided.actions,
        vec![
            // Written first: drawn short of the drone (not at all)
            Action::Write { d: 1, shown: 1.0 },
            // The level furthest behind its colors, a step: every level shows all of them (no fade band)
            Action::Recolor { d: 2, shown: 1.0 },
            Action::Ask { d: 0, shown: 1.0, coarse: true, priority, urgent: true, center: [0.0; 3], reach: 6.0 },
            Action::Free { d: 3 },
            Action::Cancel { d: 3 },
            Action::Cancel { d: 5 },
        ]
    );
    assert_eq!(decided.wanted, vec![(2, 1.0, false), (1, 1.0, false), (0, 1.0, true)]);
    assert!(!decided.covered);
}

#[test]
fn a_coarse_level_whose_bar_holds_the_view_ends_the_walk() {
    // Levels 0 and 1 coarse, both drawn and up to date; level 1's bar holds the whole view: level 0 isn't wanted
    let drawn = vec![
        (0, true, record(6.0, 1.0, true, false)),
        (1, true, record(3.0, 1.0, true, true)),
        (2, true, record(1.5, 1.0, false, false)),
    ];
    let decided = decide(&tick(0, 2, 2), &tunables(), drawn, vec![], &[]);
    assert_eq!(decided.actions, vec![Action::Free { d: 0 }]);
    assert_eq!(decided.wanted, vec![(2, 1.0, false), (1, 1.0, true)]);
    assert!(decided.covered);
}

#[test]
fn math_dist_to_the_bit() {
    // CPython 3.13's math.dist (its vector_norm(), compensated) on points where a plain square root of the sum of
    // squares comes out a bit off, as bits
    let cases: [([u64; 3], [u64; 3], u64); 6] = [
        ([13814570889743902982, 13809596957344515043, 4650368752495614016], [4593348409472805372, 13843996446009793157, 13776715360244006555], 4650369092019439870),
        ([4608476599592046807, 13917779099438342515, 4737934335405659690], [4730017968573370992, 13851857475164274116, 4633482863080063210], 4738150820249758262),
        ([4753629128407201414, 13853363358319469256, 4612281764620726272], [4708330998533099850, 4631948642591876276, 13976459220116147542], 4755940753396388212),
        ([13982992372771946214, 13813357719754995006, 4512480164322779281], [4604891088166412339, 4581914970292025551, 13977037431581160005], 4760301595445899005),
        ([4729749511778077420, 4609661073293424436, 4645716972284991148], [4620949745119800699, 4589564333936111139, 13923283670896994593], 4729749797521166513),
        ([4636280524777480344, 4572338123931509879, 13969693676795454552], [13857818189860189352, 13947688171968423261, 4711566674883416723], 4746367786172530642),
    ];
    for (p, q, want) in cases {
        let (p, q) = (p.map(f64::from_bits), q.map(f64::from_bits));
        assert_eq!(py_dist(p, q).to_bits(), want, "math.dist({p:?}, {q:?})");
        let naive = (0..3).map(|k| (p[k] - q[k]) * (p[k] - q[k])).sum::<f64>().sqrt();
        assert_ne!(naive.to_bits(), want);
    }
}

/// A float written as its 64 bits, a point as three, a list as many; None for null
fn float(value: &Value) -> f64 {
    f64::from_bits(value.as_u64().unwrap())
}

fn point(value: &Value) -> [f64; 3] {
    [float(&value[0]), float(&value[1]), float(&value[2])]
}

fn floats(value: &Value) -> Vec<f64> {
    value.as_array().unwrap().iter().map(float).collect()
}

fn maybe<T>(value: &Value, of: impl Fn(&Value) -> T) -> Option<T> {
    if value.is_null() { None } else { Some(of(value)) }
}

fn int(value: &Value) -> i64 {
    value.as_i64().unwrap()
}

/// A record as the binding takes it: (center, camera or None, scale, window, shown, coarse, cover, empty,
/// split_height, holds, urgent, faces)
fn recorded(v: &Value) -> Record {
    Record {
        center: point(&v[0]),
        camera: maybe(&v[1], point),
        scale: float(&v[2]),
        window: float(&v[3]),
        shown: float(&v[4]),
        coarse: v[5].as_bool().unwrap(),
        cover: v[6].as_bool().unwrap(),
        empty: v[7].as_bool().unwrap(),
        split_height: maybe(&v[8], float),
        holds: maybe(&v[9], float),
        urgent: maybe(&v[10], float),
        faces: int(&v[11]),
    }
}

/// A tick as the binding takes it (floor_decide's tick)
fn recorded_tick(v: &Value) -> Tick {
    Tick {
        height: float(&v[0]),
        foot: point(&v[1]),
        foot_soon: point(&v[2]),
        camera_soon: point(&v[3]),
        velocity: point(&v[4]),
        speed: float(&v[5]),
        flown: float(&v[6]),
        descent: float(&v[7]),
        floor_wait: float(&v[8]),
        sight: float(&v[9]),
        sight_ahead: float(&v[10]),
        radius: float(&v[11]),
        tile0: float(&v[12]),
        px0: float(&v[13]),
        finest: int(&v[14]),
        plain: int(&v[15]),
        drawable: int(&v[16]),
        first_level: int(&v[16]),
        shrink: floats(&v[17]),
        outline_within: floats(&v[18]),
        fade: floats(&v[19]),
        min_bar_px: float(&v[20]),
        cost_coarse: float(&v[21]),
        cost_plain: float(&v[22]),
    }
}

fn recorded_tunables(v: &Value) -> Tunables {
    Tunables {
        fade_steps: float(&v[0]),
        fade_grain: float(&v[1]),
        fade_hold: float(&v[2]),
        ink: float(&v[3]),
        urgent_share: float(&v[4]),
        refresh: float(&v[5]),
        view_reach: float(&v[6]),
        urgency_time: float(&v[7]),
        build_slack: float(&v[8]),
        overbuilt: float(&v[9]),
        split_follow: float(&v[10]),
        write_faces: int(&v[11]),
        dive_lead: 0.0,
    }
}

#[test]
fn ticks_recorded_in_flight_decide_as_the_add_on_did() {
    let path = common::vectors("settle.json");
    let whole: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let cases = whole["cases"].as_array().unwrap();
    assert!(cases.len() >= 40);
    let mut asks = 0;
    for (number, case) in cases.iter().enumerate() {
        let drawn = case["drawn"].as_array().unwrap().iter().map(|e| (int(&e[0]), e[1].as_bool().unwrap(), recorded(&e[2]))).collect();
        let ready = case["ready"].as_array().unwrap().iter().map(|e| (int(&e[0]), recorded(&e[1]))).collect();
        let jobs: Vec<i64> = case["jobs"].as_array().unwrap().iter().map(int).collect();
        let decided = decide(&recorded_tick(&case["tick"]), &recorded_tunables(&case["tunables"]), drawn, ready, &jobs);
        // The add-on's: its writes, recolors and requests in order, the rest as sets
        let ordered: Vec<Action> = case["ordered"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| match a[0].as_str().unwrap() {
                "write" => Action::Write { d: int(&a[1]), shown: float(&a[2]) },
                "recolor" => Action::Recolor { d: int(&a[1]), shown: float(&a[2]) },
                _ => Action::Ask {
                    d: int(&a[1]),
                    shown: float(&a[2]),
                    coarse: a[3].as_bool().unwrap(),
                    priority: float(&a[4]),
                    urgent: a[5].as_bool().unwrap(),
                    center: point(&a[6]),
                    reach: float(&a[7]),
                },
            })
            .collect();
        asks += ordered.iter().filter(|a| matches!(a, Action::Ask { .. })).count();
        let got: Vec<Action> = decided.actions.iter().filter(|a| matches!(a, Action::Write { .. } | Action::Recolor { .. } | Action::Ask { .. })).cloned().collect();
        assert_eq!(got, ordered, "case {number}: writes, recolors and requests");
        let set = |kind: fn(&Action) -> Option<i64>| {
            let mut found: Vec<i64> = decided.actions.iter().filter_map(kind).collect();
            found.sort();
            found
        };
        let want = |key: &str| case[key].as_array().unwrap().iter().map(int).collect::<Vec<i64>>();
        assert_eq!(set(|a| if let Action::Cancel { d } = a { Some(*d) } else { None }), want("cancel"), "case {number}: cancels");
        assert_eq!(set(|a| if let Action::Drop { d } = a { Some(*d) } else { None }), want("drop"), "case {number}: drops");
        assert_eq!(set(|a| if let Action::Free { d } = a { Some(*d) } else { None }), want("free"), "case {number}: frees");
        assert_eq!(decided.covered, case["covered"].as_bool().unwrap(), "case {number}: covered");
    }
    assert!(asks > 100, "the recorded ticks ask for builds");
}
