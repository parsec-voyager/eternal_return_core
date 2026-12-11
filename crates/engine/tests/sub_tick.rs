//! sub_tick.json: a substitution map's floor tick ([`eternal_return_engine::sub_tick`]) against the add-on's Python
//! (FloorTick._take(), floor_decide(given()), carry_out() and the tint of finish()), tick by tick on whole maps (a
//! Penrose plane a thousand levels down, a Penrose sphere, a Darb-i Imam torus): a dive over the surface with a drift
//! along it, a climb back, and the same flight in the next world. Each run is one fresh floor, and each tick is given
//! what the Python was: the point below, the camera, the sight, the clock and the builds that landed since the last
//! (their records, as the Python made them up: tools/record_engine_sub_tick.py says how). What's held, to the bit:
//! the tick as measured (r, tile0, px0, height, foot, speed, foot_soon, camera_soon, the sight ahead, finest, plain
//! and the coarsest drawable after the giant levels' edge), the kept levels it leaves (how many, the finest and
//! coarsest, and one hash of every level's tiles, roots, window and scale), the decisions (the actions in order, the
//! levels wanted, whether a bar holds the view), what each build asked would need of its level's tiles, and what
//! finish() hands the host (each level placed, the tint, the levels with objects). Between ticks the test does what the
//! host does with the decisions: asks its workers (a build still waiting is rated again if its middle hasn't moved
//! FRESH of its reach, else asked again in its place).
//!
//! sub_tick_smooth.json: the same script on the smooth monkey (a Penrose map on a subdivision surface: its chart made from
//! the mesh by the supplier, each call of the tick made again whole at a `Stop::Need`), four runs (a shallow world, and deep
//! ones n 27 to 93, 56 ticks), held the same way, to the bit: not a float of the tick came out apart (the measures, the
//! decisions, the kept levels' windows too: the recorder lists them beside the hash, which leaves them out, so a
//! tolerance could be used; none was needed). The tick is given the point below the drone the Python found; what it asks
//! of the chart itself (a tile's place, the faces' places across sides) came out the same to the bit on these flights.
//!
//! Not held: a tick that draws a giant level by the edge (no flight here comes within a sight of a giant level's bar:
//! rule_giants.rs holds the edge on 8 ticks that do, and this tick calls it as the add-on does), and the builds
//! themselves (built.rs holds them).

mod common;
#[path = "common/sub_map.rs"]
mod sub_map;

use eternal_return_engine::below::{Below, World};
use eternal_return_engine::cell_floor::{Finished, Job, Ticked};
use eternal_return_engine::levels::{Here, Levels, Map};
use eternal_return_engine::motif::rule_motifs;
use eternal_return_engine::motion::Motion;
use eternal_return_engine::records::Built;
use eternal_return_engine::settle::{Action, Tunables};
use eternal_return_engine::sub_tick::{SubFloor, SubMap};
use eternal_return_engine::tick::Settings;
use serde_json::Value;
use sub_map::{big, float, floats, hash_words, level_hash, point, read, sub_map};

fn below_of(b: &Value) -> Below {
    let d = floats(&b["d"]);
    Below {
        face: b["face"].as_u64().unwrap() as usize,
        base: (big(&b["base"][0]), big(&b["base"][1])),
        d: [d[0], d[1]],
        base_offset: point(&b["base_offset"]),
        foot: point(&b["foot"]),
        normal: None,
        height: float(&b["height"]),
    }
}

fn tunables(c: &Value) -> Tunables {
    Tunables {
        fade_steps: c["fade_steps"].as_f64().unwrap(),
        fade_grain: c["fade_grain"].as_f64().unwrap(),
        fade_hold: float(&c["fade_hold"]),
        ink: float(&c["ink"]),
        urgent_share: float(&c["urgent_share"]),
        refresh: float(&c["refresh"]),
        view_reach: float(&c["view_reach"]),
        urgency_time: float(&c["urgency_time"]),
        build_slack: float(&c["build_slack"]),
        overbuilt: float(&c["overbuilt"]),
        split_follow: float(&c["split_follow"]),
        write_faces: c["write_faces"].as_i64().unwrap(),
        dive_lead: 0.0,
    }
}

fn settings(s: &Value, sight: f64, fade_steps: f64, fade_grain: f64) -> Settings {
    Settings {
        focal: float(&s["focal"]),
        bar: 2.0 * float(&s["half_width"]),
        outline: float(&s["outline"]),
        radius: float(&s["radius"]),
        min_bar_px: float(&s["min_bar_px"]),
        sight,
        fade: floats(&s["fade"]),
        fade_grain,
        fade_steps,
    }
}

/// A build that landed, as the recorder made its record up
fn finished(f: &Value, texts: &[&str]) -> Finished {
    let b = &f["built"];
    let opt = |v: &Value| if v.is_null() { None } else { Some(float(v)) };
    let built = Built {
        center: point(&b[1]),
        camera: if b[2].is_null() { None } else { Some(point(&b[2])) },
        window: float(&b[3]),
        shown: 1.0,
        coarse: b[4].as_bool().unwrap(),
        cover: b[5].as_bool().unwrap(),
        empty: b[6].as_bool().unwrap(),
        split_height: opt(&b[7]),
        holds: opt(&b[8]),
        urgent: opt(&b[9]),
        faces: b[10].as_i64().unwrap(),
    };
    Finished::Built { d: f["d"].as_i64().unwrap(), world: texts[b[0].as_u64().unwrap() as usize].to_owned(), built, ran: Some(float(&f["ran"])) }
}

/// Whether two floats are the same to the bit (NaN with NaN)
fn same(got: f64, wanted: &Value) -> bool {
    got.to_bits() == float(wanted).to_bits()
}

/// Whether two points are, coordinate by coordinate
fn points(got: [f64; 3], want: [f64; 3]) -> bool {
    (0..3).all(|k| got[k].to_bits() == want[k].to_bits())
}

#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "held to a Mac's recorded numbers to the last bit: see tests/built.rs")]
fn a_substitution_floors_tick_is_pythons() {
    let found = replay("sub_tick.json", 3, false);
    assert!(found.ticks >= 40 && found.asks >= 200 && found.writes >= 100 && found.recolors >= 1 && found.covered >= 1 && found.tints >= 5 && found.landed >= 100);
}

#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "held to a Mac's recorded numbers to the last bit: see tests/built.rs")]
fn a_substitution_floors_tick_on_a_smooth_chart_is_pythons() {
    let found = replay("sub_tick_smooth.json", 4, true);
    assert!(found.ticks >= 50 && found.asks >= 500 && found.writes >= 50 && found.recolors >= 1 && found.tints >= 5 && found.landed >= 100);
}

/// sub_tick_smooth_darb.json: the same script on the smooth Darb torus (Loop's chart on triangles, tiles cut to the faces; 4
/// runs, n 0 to 117)
#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "held to a Mac's recorded numbers to the last bit: see tests/built.rs")]
fn a_substitution_floors_tick_on_the_smooth_darb_torus_is_pythons() {
    let found = replay("sub_tick_smooth_darb.json", 4, true);
    // (these runs recolor nothing and tint nothing; what they hold is the asks, writes and builds landed)
    assert!(found.ticks >= 50 && found.asks >= 300 && found.writes >= 100 && found.landed >= 100, "{} ticks, {} asks, {} writes, {} landed", found.ticks, found.asks, found.writes, found.landed);
}

struct Counted {
    ticks: usize,
    asks: usize,
    writes: usize,
    recolors: usize,
    covered: usize,
    tints: usize,
    landed: usize,
}

/// A file of runs, each one fresh floor flown tick by tick, every tick held to the Python's
fn replay(file: &str, least_runs: usize, smooth: bool) -> Counted {
    let data = read(file);
    let runs = data["runs"].as_array().unwrap();
    assert!(runs.len() >= least_runs);
    let c = &data["constants"];
    let (fade_steps, fade_grain) = (c["fade_steps"].as_f64().unwrap(), c["fade_grain"].as_f64().unwrap());
    let tunables = tunables(c);
    let (fresh, box_corner) = (float(&c["fresh"]), float(&c["box_corner"]));
    let (mut ticks, mut starts, mut asks, mut writes, mut recolors, mut frees, mut cancels, mut landed, mut covered, mut tints, mut worlds_placed) = (0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0);
    for (number, run) in runs.iter().enumerate() {
        let name = run["map"].as_str().unwrap();
        let map = sub_map(name);
        let chart = map.chart();
        let of = Map { rule: map.rule, mesh: &map.mesh, chart: &chart, search: &map.search, faces: &map.faces, corner_edges: &map.corner_edges, overbuilt: tunables.overbuilt };
        let hankin = &data["hankin"];
        let (outlined, _cores) = rule_motifs(map.rule, hankin["style"].as_str().unwrap(), float(&hankin["half_width"]), float(&hankin["outline"])).unwrap();
        let bar_sets = outlined.inside();
        let texts: Vec<&str> = run["worlds"].as_array().unwrap().iter().map(|t| t.as_str().unwrap()).collect();
        let worlds: Vec<(i64, World)> = texts.iter().map(|text| World::from_text(text, map.rho, 2, &map.mesh).unwrap()).collect();
        let levels = Levels::default();
        let mut floor = SubFloor::default();
        let mut motion = Motion::default();
        for (at, tick) in run["ticks"].as_array().unwrap().iter().enumerate() {
            let what = format!("run {number} ({name}, n {}), tick {at}", run["n"]);
            let w = tick["world"].as_u64().unwrap() as usize;
            assert_eq!(worlds[w].0, tick["levels"].as_i64().unwrap(), "{what}: the world's levels");
            let here = Here { text: texts[w], world: &worlds[w].1, levels: worlds[w].0 };
            let below = below_of(&tick["below"]);
            let sub = SubMap { map: &of, rule: map.rule, here, below: &below, bars: &bar_sets, box_corner };
            let now = float(&tick["now"]);
            let lands: Vec<Finished> = tick["finished"].as_array().unwrap().iter().map(|f| finished(f, &texts)).collect();
            landed += lands.len();
            let start = tick["start"].as_bool().unwrap();
            let sight = float(&tick["sight"]);
            let ticked = map
                .asked(|| floor.tick(&mut motion, &sub, &levels, point(&tick["camera"]), settings(&data["settings"], sight, fade_steps, fade_grain), &tunables, now, now, start, true, lands.clone()))
                .unwrap_or_else(|stop| panic!("{what}: {stop:?}"));

            // The tick as measured
            let m = floor.measured().expect("a tick measured");
            let wanted = &tick["measured"];
            assert_eq!((m.r, m.finest, m.plain), (wanted["r"].as_i64().unwrap(), wanted["finest"].as_i64().unwrap(), wanted["plain"].as_i64().unwrap()), "{what}: r, finest, plain");
            let drawable = floor.drawable().expect("a tick measured");
            assert_eq!(drawable, wanted["drawable"].as_i64().unwrap(), "{what}: the coarsest drawable after the edge");
            for (field, got) in [("tile0", m.tile0), ("px0", m.px0), ("height", m.height), ("speed", m.speed), ("sight_ahead", m.sight_ahead)] {
                assert!(same(got, &wanted[field]), "{what}: {field}: {got:e} for {:e}", float(&wanted[field]));
            }
            for (field, got) in [("foot", m.foot), ("foot_soon", m.foot_soon), ("camera_soon", m.camera_soon)] {
                let want = point(&wanted[field]);
                assert!(points(got, want), "{what}: {field}: {got:?} for {want:?}");
            }

            // The kept levels it leaves
            let kept = levels.all();
            let mut words = Vec::new();
            for (d, level) in &kept {
                // (on a smooth chart the windows are listed beside the hash, which leaves them out)
                words.extend([*d as u64, level.tiles.len() as u64, level.roots.len() as u64]);
                if !smooth {
                    words.push(level.window.to_bits());
                }
                words.extend([level.scale.to_bits(), level_hash(level, false)]);
            }
            let wanted = &tick["kept"];
            assert_eq!(kept.len() as u64, wanted["count"].as_u64().unwrap(), "{what}: how many levels are kept");
            assert_eq!((kept.keys().next().copied().unwrap_or(0), kept.keys().next_back().copied().unwrap_or(0)), (wanted["lo"].as_i64().unwrap(), wanted["hi"].as_i64().unwrap()), "{what}: the kept levels' range");
            assert_eq!(if words.is_empty() { 0 } else { hash_words(&words) }, wanted["hash"].as_u64().unwrap(), "{what}: the kept levels' tiles, roots, windows and scales");
            if smooth {
                let windows = wanted["windows"].as_array().unwrap();
                assert_eq!(kept.len(), windows.len(), "{what}: the kept levels' windows");
                for ((d, level), window) in kept.iter().zip(windows) {
                    assert!(same(level.window, window), "{what}: level {d}'s window: {} for {}", level.window, float(window));
                }
            }
            ticks += 1;
            assert_eq!(start, tick["first"].as_bool().unwrap(), "{what}: whether it's a start");
            if start {
                assert!(matches!(ticked, Ticked::Start), "{what}: a start is the host's");
                starts += 1;
                continue;
            }
            let Ticked::Flight(decided) = ticked else { panic!("{what}: a start") };

            // The decisions, in order
            let actions = tick["actions"].as_array().unwrap();
            assert_eq!(decided.actions.len(), actions.len(), "{what}: how many actions: {:?}", decided.actions);
            for (i, (got, want)) in decided.actions.iter().zip(actions).enumerate() {
                let (kind, d) = (want[0].as_str().unwrap(), want[1].as_i64().unwrap());
                let ok = match (got, kind) {
                    (Action::Write { d: g, shown }, "write") => *g == d && same(*shown, &want[2]),
                    (Action::Drop { d: g }, "drop") => *g == d,
                    (Action::Recolor { d: g, shown }, "recolor") => *g == d && same(*shown, &want[2]),
                    (Action::Free { d: g }, "free") => *g == d,
                    (Action::Cancel { d: g }, "cancel") => *g == d,
                    (Action::Ask { d: g, shown, coarse, priority, urgent, center, reach }, "ask") => {
                        let at = point(&want[6]);
                        *g == d
                            && same(*shown, &want[2])
                            && *coarse == want[3].as_bool().unwrap()
                            && same(*priority, &want[4])
                            && *urgent == want[5].as_bool().unwrap()
                            && points(*center, at)
                            && same(*reach, &want[7])
                    }
                    _ => false,
                };
                assert!(ok, "{what}: action {i}: {got:?} for {want}");
            }
            let wanted_levels = tick["wanted"].as_array().unwrap();
            assert_eq!(decided.wanted.len(), wanted_levels.len(), "{what}: how many levels wanted");
            for (got, want) in decided.wanted.iter().zip(wanted_levels) {
                assert!(got.0 == want[0].as_i64().unwrap() && same(got.1, &want[1]) && got.2 == want[2].as_bool().unwrap(), "{what}: a level wanted: {got:?} for {want}");
            }
            assert_eq!(decided.covered, tick["covered"].as_bool().unwrap(), "{what}: whether a bar holds the view");
            covered += decided.covered as usize;

            // What each build asked would need of its level's tiles (registered with the kept levels by the tick), and
            // the host asking its workers
            let asked = tick["asked"].as_array().unwrap();
            let mut ask_at = 0;
            for action in &decided.actions {
                match *action {
                    Action::Ask { d, coarse, priority, urgent, center, reach, .. } => {
                        let want = &asked[ask_at];
                        ask_at += 1;
                        assert_eq!(d, want[0].as_i64().unwrap(), "{what}: the level asked");
                        let got = map.asked(|| levels.wanted_window(&of, &here, d, center, 0.25 * reach, now)).unwrap();
                        assert!(same(got, &want[1]), "{what}: level {d}'s tiles wanted out to {got:e} for {:e}", float(&want[1]));
                        let near = floor.floor.jobs.iter().find(|(e, _)| *e == d).map(|(_, job)| job.center);
                        let norm = |a: [f64; 3], b: [f64; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
                        if near.is_some_and(|at| norm(center, at) < fresh * reach) {
                            floor.floor.rerated(d, priority, urgent);
                        } else {
                            floor.floor.submitted(d, Job { asked: now, priority, center, world: texts[w].to_owned(), coarse, urgent });
                        }
                        asks += 1;
                    }
                    Action::Write { .. } => writes += 1,
                    Action::Recolor { .. } => recolors += 1,
                    Action::Free { .. } => frees += 1,
                    Action::Cancel { .. } => cancels += 1,
                    Action::Drop { .. } => {}
                }
            }
            assert_eq!(ask_at, asked.len(), "{what}: how many levels asked");

            // finish(): each level placed, the tint, the levels with objects
            let finish = map.asked(|| floor.finish(&sub, &levels, &decided.wanted, decided.covered)).unwrap_or_else(|stop| panic!("{what}: {stop:?}"));
            let wanted = &tick["finish"];
            let places = wanted["places"].as_array().unwrap();
            assert_eq!(finish.places.len(), places.len(), "{what}: how many levels placed");
            for (got, want) in finish.places.iter().zip(places) {
                let at = point(&want[1]);
                assert!(got.0 == want[0].as_i64().unwrap() && points(got.1, at) && same(got.2, &want[2]), "{what}: a level placed: {got:?} for {want}");
            }
            let tint = if wanted["tint"].is_null() { None } else { Some((wanted["tint"][0].as_i64().unwrap(), wanted["tint"][1].as_bool().unwrap())) };
            assert_eq!(finish.tint.map(|(d, (strip, _))| (d, strip)), tint, "{what}: the tint");
            tints += tint.is_some() as usize;
            let pushed: Vec<i64> = wanted["pushed"].as_array().unwrap().iter().map(|d| d.as_i64().unwrap()).collect();
            assert_eq!(finish.pushed, pushed, "{what}: the levels with objects");
            worlds_placed += (w > 0) as usize;
        }
    }
    println!(
        "{} runs, {ticks} ticks ({starts} starts, {worlds_placed} in the second world, {covered} with a bar holding the view, {tints} tinted): {asks} asks, {writes} writes, {recolors} recolors, {frees} levels let go, {cancels} builds cancelled, {landed} builds landed",
        runs.len()
    );
    Counted { ticks, asks, writes, recolors, covered, tints, landed }
}
