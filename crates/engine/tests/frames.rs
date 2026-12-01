//! The 3D frames' builds due in a tick ([`eternal_return_engine::frames`]) on a few levels worked out by hand: one
//! never built, one built early, one the drone has moved on from, one it hasn't; and asks recorded in flight on every
//! kind of map with frames, with the add-on's own answers (vectors/engine/frames.json).

use eternal_return_engine::frames::{Built, Level, Tick, Tunables, due};

fn tunables() -> Tunables {
    Tunables { ink: 1.0, refresh: 0.001, view_reach: 8.0, urgency_time: 1.0, lead_most: 1.0, loops_stale: 9 }
}

/// A drone 1 high over the origin, flying along x at 2 a second, a build out to 4 cells ("build"), moved on from
/// after 1 ("margin"), no view's reach; a build's wait 0.1 s, costing 1 a cell squared
fn tick() -> Tick {
    Tick {
        h: 1.0,
        q: [0.0; 3],
        soon: [0.0; 3],
        velocity: [2.0, 0.0, 0.0],
        speed: 2.0,
        facing: 0.0,
        descent: 0.0,
        n: 10,
        margin: 1.0,
        build: 4.0,
        ahead: 8.0,
        first: 0,
        in_view: false,
        wait: 0.1,
        cost_cells: 1.0,
        cost_whole: 1.0,
    }
}

/// A build of level round a point x along, its cells of 1/2^level, at the identity
fn built(level: i64, x: f64) -> Built {
    Built {
        level,
        n: 10,
        radius: 4.0,
        center: [x, 0.0, 0.0],
        up: [0.0, 0.0, 1.0],
        cell: 0.5f64.powi(level as i32),
        offset: [0.0; 3],
        scale: 1.0,
    }
}

fn level(level: i64, built: Option<Built>, early: Option<f64>) -> Level {
    Level { level, size: 0.5f64.powi(level as i32), early, first_radius: 0.0, built }
}

#[test]
fn the_builds_due_and_their_order() {
    let levels = vec![
        // Never built: wanted now, worth its disc (4 cells of 1/2: a radius of 2, a quarter of the view 8 out)
        level(1, None, None),
        // Built round where the drone is: nothing due
        level(2, Some(built(2, 0.0)), None),
        // Built round a point 3 of its cells back (0.75 at 1/4): past "margin", due, worth what it adds
        level(3, Some(built(3, -0.375)), None),
        // Early, wanted in 0.25 s: built out to "build" round where the drone will be then (2 a second: 0.5 along)
        level(4, None, Some(0.25)),
    ];
    let found = due(&tick(), &tunables(), &levels);
    let got: Vec<(i64, f64, f64)> = found.iter().map(|d| (d.level, d.radius, d.led)).collect();
    let share = |radius_units: f64| (radius_units / 8.0) * (radius_units / 8.0);
    // Level 1: a quarter of the view at a cost of 16 (4 cells squared), wanted now
    assert_eq!(found.iter().find(|d| d.level == 1).unwrap().priority, -(share(2.0) / 1.0 / 16.0));
    // Level 4: early, round where the drone will be, its lead "margin"
    let early = found.iter().find(|d| d.level == 4).unwrap();
    assert_eq!(early.at, Some([0.5, 0.0, 0.0]));
    assert_eq!((early.radius, early.led), (4.0, 1.0));
    // Level 3: moved 3 cells of its 4 out, so it's worth its whole disc less the ring of 1 cell left in reach
    let moved = 3.0;
    let size = 0.125;
    let stake = share(4.0 * size) - share((4.0 - moved) * size);
    let needed_in = 0.0f64.max((4.0 - 1.0 - moved) * size / 2.0);
    assert_eq!(found.iter().find(|d| d.level == 3).unwrap().priority, -(stake / (1.0 + (needed_in - 0.1f64).max(0.0) / 1.0) / 16.0));
    // Level 2's not due; the rest in priority order, the most worth first
    assert!(got.iter().all(|&(level, _, _)| level != 2));
    assert_eq!(found.len(), 3);
    assert!(found.windows(2).all(|w| w[0].priority <= w[1].priority));
}

#[test]
fn a_build_from_too_many_loops_ago_or_of_another_level_is_built_again() {
    let mut old = built(2, 0.0);
    old.n = 0;
    let other = built(5, 0.0);
    let found = due(&tick(), &tunables(), &[level(2, Some(old), None), level(3, Some(other), None)]);
    assert_eq!(found.iter().map(|d| d.level).collect::<Vec<_>>().len(), 2);
}

/// A float written as its 64 bits, a point as three; None for null
fn float(value: &serde_json::Value) -> f64 {
    f64::from_bits(value.as_u64().unwrap())
}

fn point(value: &serde_json::Value) -> [f64; 3] {
    [float(&value[0]), float(&value[1]), float(&value[2])]
}

#[test]
fn asks_recorded_in_flight_come_out_as_the_add_on_rated_them() {
    // vectors/engine/frames.json: asks of the add-on's parts.rated_builds() recorded in flight on every kind of map
    // with frames (its tools/probes/frames_due_check.py, DUE_VECTORS), with its answers
    let path = format!("{}/../../vectors/engine/frames.json", env!("CARGO_MANIFEST_DIR"));
    let whole: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let cases = whole["cases"].as_array().unwrap();
    assert!(cases.len() >= 40);
    let int = |v: &serde_json::Value| v.as_i64().unwrap();
    for (number, case) in cases.iter().enumerate() {
        let t = &case["tick"];
        let tick = Tick {
            h: float(&t[0]),
            q: point(&t[1]),
            soon: point(&t[2]),
            velocity: point(&t[3]),
            speed: float(&t[4]),
            facing: float(&t[5]),
            descent: float(&t[6]),
            n: int(&t[7]),
            margin: float(&t[8]),
            build: float(&t[9]),
            ahead: float(&t[10]),
            first: int(&t[11]),
            in_view: t[12].as_bool().unwrap(),
            wait: float(&t[13]),
            cost_cells: float(&t[14]),
            cost_whole: float(&t[15]),
        };
        let u = &case["tunables"];
        let tunables = Tunables {
            ink: float(&u[0]),
            refresh: float(&u[1]),
            view_reach: float(&u[2]),
            urgency_time: float(&u[3]),
            lead_most: float(&u[4]),
            loops_stale: int(&u[5]),
        };
        let levels: Vec<Level> = case["levels"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| Level {
                level: int(&l[0]),
                size: float(&l[1]),
                early: if l[2].is_null() { None } else { Some(float(&l[2])) },
                first_radius: float(&l[3]),
                built: if l[4].is_null() {
                    None
                } else {
                    let b = &l[4];
                    Some(Built {
                        level: int(&b[0]),
                        n: int(&b[1]),
                        radius: float(&b[2]),
                        center: point(&b[3]),
                        up: point(&b[4]),
                        cell: float(&b[5]),
                        offset: point(&b[6]),
                        scale: float(&b[7]),
                    })
                },
            })
            .collect();
        let found = due(&tick, &tunables, &levels);
        let wanted: Vec<(u64, i64, u64, u64, Option<[u64; 3]>)> = case["due"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| {
                let at = if d[4].is_null() { None } else { Some([0, 1, 2].map(|k| d[4][k].as_u64().unwrap())) };
                (d[0].as_u64().unwrap(), int(&d[1]), d[2].as_u64().unwrap(), d[3].as_u64().unwrap(), at)
            })
            .collect();
        let got: Vec<(u64, i64, u64, u64, Option<[u64; 3]>)> = found
            .iter()
            .map(|d| (d.priority.to_bits(), d.level, d.radius.to_bits(), d.led.to_bits(), d.at.map(|a| a.map(f64::to_bits))))
            .collect();
        // The same builds in the same order, each number the same to the last place but one: recorded on macOS, whose
        // expm1 and pow are a last bit off other platforms' now and then (as numbers::power()'s vectors)
        let near = |a: u64, b: u64| (a as i64 - b as i64).abs() <= 1;
        let points = |a: Option<[u64; 3]>, b: Option<[u64; 3]>| match (a, b) {
            (Some(a), Some(b)) => (0..3).all(|k| near(a[k], b[k])),
            (a, b) => a.is_none() && b.is_none(),
        };
        let same = got.len() == wanted.len()
            && got.iter().zip(&wanted).all(|(g, w)| {
                g.1 == w.1 && near(g.0, w.0) && near(g.2, w.2) && near(g.3, w.3) && points(g.4, w.4)
            });
        assert!(same, "case {number}:\n got {got:?}\nwant {wanted:?}");
    }
}
