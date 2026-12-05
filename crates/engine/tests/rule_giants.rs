//! giants.json: a substitution map's giant levels (rule_giants, with giants::Giants' walk on it) against the add-on's
//! Python (inside_bar(), giant_answer(), the edge loop of FloorTick._take() and giant_tint()), on whole maps (a Penrose
//! plane a thousand levels down, a Penrose sphere, a Darb-i Imam torus), each a store walked through ticks in two
//! worlds: the kept levels the tint reads, the edge (a level not kept kept first), the tint's walk from a top level
//! (kept while it holds, taken from the last walk where it still does, placed in another world after a loop), and
//! single answers. What's held: every answer worked out (which level, whether it found a bar and which kind, the
//! clearance, in the Python's order: so which answers were kept and which asked again), and what each call returns.
//!
//! giants_smooth.json: the same script on the smooth monkey (a Penrose map on a subdivision surface: its chart made from
//! the mesh by the supplier, and each call made again whole at a `Stop::Need` with the supplier's answer given, the
//! answers worked out so far still logged once: a call that stops keeps what it worked out). Held the same way, the
//! clearances within the same slack of the places they come from.

mod common;
#[path = "common/sub_map.rs"]
mod sub_map;

use eternal_return_engine::below::{Below, Places, World};
use eternal_return_engine::giants::{Found, Giants, Here as GiantHere, Source};
use eternal_return_engine::inside::CellMotif;
use eternal_return_engine::levels::{Here, Levels, Map};
use eternal_return_engine::motif::rule_motifs;
use eternal_return_engine::rule_giants::RuleSource;
use eternal_return_engine::smooth::Stop;
use serde_json::Value;
use std::collections::BTreeMap;
use sub_map::{SubMap, big, float, floats, point, read, sub_map};

/// What the Python's builds are due by (its schedule.OVERBUILT)
const OVERBUILT: f64 = 4.0;
/// How far an answer's clearance may be off the Python's where it isn't the same to the bit: the clearance is worked out
/// from the point's place in the level's own units from its face's root, against the places of the level's tiles from
/// the same root, which deep down are as big as 1e10 or more (a level's tiles are re-rooted only at 2^40 steps). A
/// last bit of a place that big is a thousandth of a unit of the tile edge, and in about 1 of 5,000 places numpy's own
/// BLAS rounds the sum of a tile's four coefficients times the ring's basis another way than the order the engine has
/// (kept.rs's `places`). So a clearance is held to ROUNDING last bits of the places' size times the map units a level
/// unit is (both the Python's, logged with the answer). Measured on these vectors: 233 of 1,209 answers are not the
/// bit, the worst 0.08 of the 16 last bits this was held to before the sum had numpy's order, so 2 now (the 16 were
/// there because the sum went left to right; capped levels, whose window is the nearest tile left out, needed 1e-4 of
/// it, and are now exact). The answers' levels, what they find and every order are exact.
const ROUNDING: f64 = 2.0 * f64::EPSILON;

/// A source that remembers each answer it works out: the level, 0 for none or 1 for an outline strip or 2 for another
/// bar, and the clearance
struct Logged<'a, S: Source> {
    inner: S,
    calls: &'a mut Vec<(i64, i64, f64)>,
}

impl<S: Source> Source for Logged<'_, S> {
    fn ensure(&mut self, d: i64) -> Result<(), Stop> {
        self.inner.ensure(d)
    }

    fn answer(&mut self, d: i64) -> Result<(Found, f64), Stop> {
        let (found, clearance) = self.inner.answer(d)?;
        self.calls.push((d, found.map_or(0, |(strip, _)| if strip { 1 } else { 2 }), clearance));
        Ok((found, clearance))
    }
}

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

/// The calls the Python logged, as (level, found, clearance, the rounding it's good to)
fn logged(value: &Value) -> Vec<(i64, i64, f64, f64)> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c[0].as_i64().unwrap(), c[1].as_i64().unwrap(), float(&c[2]), ROUNDING * float(&c[3]).abs().max(float(&c[4]).abs()) * float(&c[5])))
        .collect()
}

/// Two numbers the same, to the bit or within `slack` of the Python's (counted: how many were not the bit)
fn near(got: f64, wanted: f64, slack: f64, apart: &mut usize) -> bool {
    if got.to_bits() == wanted.to_bits() {
        return true;
    }
    *apart += 1;
    (got - wanted).abs() <= slack
}

/// The answers worked out are the Python's; how far each was allowed to be off (a bar's clearance) is kept by level
fn same_calls(got: &[(i64, i64, f64)], wanted: &[(i64, i64, f64, f64)], what: &str, held: &mut BTreeMap<i64, f64>, apart: &mut usize) {
    assert_eq!(got.len(), wanted.len(), "{what}: how many answers were worked out: {got:?} for {wanted:?}");
    for (i, (g, w)) in got.iter().zip(wanted).enumerate() {
        assert_eq!((g.0, g.1), (w.0, w.1), "{what}: answer {i}'s level and what it found");
        assert!(near(g.2, w.2, w.3, apart), "{what}: answer {i}'s clearance: {} for {} (good to {:e})", g.2, w.2, w.3);
        held.insert(g.0, w.3);
    }
}

#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "held to a Mac's recorded numbers to the last bit: see tests/built.rs")]
fn the_giant_levels_answers_are_pythons_edge_tint_and_all() {
    let counted = replay("giants.json", 4);
    assert!(counted.ticks >= 30 && counted.tints >= 10 && counted.strips >= 3 && counted.bars >= 3);
}

#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "held to a Mac's recorded numbers to the last bit: see tests/built.rs")]
fn the_giant_levels_answers_on_a_smooth_chart_are_pythons_edge_tint_and_all() {
    let counted = replay("giants_smooth.json", 3);
    assert!(counted.ticks >= 20 && counted.tints >= 10 && counted.strips >= 3 && counted.bars >= 3);
}

/// giants_smooth_darb.json: the same script on the smooth Darb torus (Loop's chart on triangles, tiles cut to the faces; 4 runs,
/// n 30 to 204)
#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "held to a Mac's recorded numbers to the last bit: see tests/built.rs")]
fn the_giant_levels_answers_on_the_smooth_darb_torus_are_pythons_edge_tint_and_all() {
    let counted = replay("giants_smooth_darb.json", 4);
    assert!(counted.ticks >= 20 && counted.tints >= 4 && counted.strips >= 1 && counted.bars >= 3);
}

struct Counted {
    ticks: usize,
    tints: usize,
    strips: usize,
    bars: usize,
}

/// A file of runs, each a fresh store walked through ticks in two worlds of a map, every answer held to the Python's
fn replay(file: &str, least_runs: usize) -> Counted {
    let data = read(file);
    let runs = data["runs"].as_array().unwrap();
    assert!(runs.len() >= least_runs);
    let style = data["hankin"]["style"].as_str().unwrap();
    let mut maps: BTreeMap<String, SubMap> = BTreeMap::new();
    let (mut worked, mut strips, mut bars, mut ticks, mut tints, mut edges, mut answers, mut apart) = (0, 0, 0, 0, 0, 0, 0, 0usize);
    for (number, run) in runs.iter().enumerate() {
        let name = run["map"].as_str().unwrap();
        let map: &SubMap = maps.entry(name.to_owned()).or_insert_with(|| sub_map(name));
        let chart = map.chart();
        let of = Map { rule: map.rule, mesh: &map.mesh, chart: &chart, search: &map.search, faces: &map.faces, corner_edges: &map.corner_edges, overbuilt: OVERBUILT };
        let (outlined, _cores) = rule_motifs(map.rule, style, float(&data["hankin"]["half_width"]), float(&data["hankin"]["outline"])).unwrap();
        let bar_sets = outlined.inside();
        let texts: Vec<&str> = run["worlds"].as_array().unwrap().iter().map(|t| t.as_str().unwrap()).collect();
        let worlds: Vec<(i64, World)> = texts.iter().map(|text| World::from_text(text, map.rho, 2, &map.mesh).unwrap()).collect();
        let store = Levels::default();
        let mut giants = Giants::default();
        let mut places = Places::default();
        let no_cells = CellMotif::default();
        // (how far each level's answer worked out last may be off, map units: a later ask of it, kept, is that far off too)
        let mut held: BTreeMap<i64, f64> = BTreeMap::new();
        for (at, op) in run["ops"].as_array().unwrap().iter().enumerate() {
            let kind = op["op"].as_str().unwrap();
            let what = format!("run {number} ({name}, n {}), op {at} ({kind})", run["n"]);
            let w = op["world"].as_u64().unwrap() as usize;
            assert_eq!(worlds[w].0, op["levels"].as_i64().unwrap(), "{what}: the world's levels");
            let here = Here { text: texts[w], world: &worlds[w].1, levels: worlds[w].0 };
            let below = below_of(&op["below"]);
            let rule = map.rule;
            let need_of = |need: &Value| {
                let (cap, share, d_ref) = (float(&need[0]), float(&need[1]), need[2].as_i64().unwrap());
                move |k: i64| {
                    let wanted = share * rule.shrink_float(k - d_ref, 0);
                    if wanted < cap { wanted } else { cap }
                }
            };
            if kind == "levels" {
                let need = need_of(&op["need"]);
                map.asked(|| store.kept_levels(&of, &here, &below, op["finest"].as_i64().unwrap(), point(&op["center"]), &need, op["lowest"].as_i64())).unwrap();
                continue;
            }
            let (foot, sight) = (point(&op["foot"]), float(&op["sight"]));
            let gh = GiantHere {
                text: texts[w],
                world: &worlds[w].1,
                levels: worlds[w].0,
                k: 2,
                mesh: &map.mesh,
                chart: &chart,
                face: below.face,
                sides: map.mesh.sides(below.face),
                sigma: map.faces.frames.sigma[below.face],
                base: (&below.base.0, &below.base.1),
                d: below.d,
                foot,
                sight,
                motif: &no_cells,
            };
            match kind {
                "answer" => {
                    let mut calls = Vec::new();
                    let nothing = |_: i64| 0.0;
                    let (found, left) = map
                        .asked(|| {
                            let mut source = Logged { inner: RuleSource::new(&of, &store, here, &below, &bar_sets, foot, sight, foot, &nothing), calls: &mut calls };
                            giants.answer_with(&mut places, &gh, op["d"].as_i64().unwrap(), &mut source)
                        })
                        .unwrap();
                    same_calls(&calls, &logged(&op["calls"]), &what, &mut held, &mut apart);
                    // (the level it was asked of is the Python's: its tiles, and its window as near as the run allows)
                    let level = store.get(op["d"].as_i64().unwrap());
                    match (&op["level"], level) {
                        (Value::Null, None) => {}
                        (wanted, Some(level)) => {
                            assert_eq!(level.tiles.len() as u64, wanted[0].as_u64().unwrap(), "{what}: the level asked: its tiles");
                            assert!(near(level.window, f64::from_bits(wanted[1].as_u64().unwrap()), 0.0, &mut apart), "{what}: the level asked: its window {} for {}", level.window, f64::from_bits(wanted[1].as_u64().unwrap()));
                            assert_eq!(sub_map::level_hash(&level, false) , wanted[2].as_u64().unwrap(), "{what}: the level asked: its tiles' hash");
                        }
                        (wanted, level) => panic!("{what}: the level asked: {wanted} for {}", level.is_some()),
                    }
                    let out = &op["out"];
                    assert_eq!(found.map_or(0, |(strip, _)| if strip { 1 } else { 2 }), out[0].as_i64().unwrap(), "{what}: what the answer found");
                    assert!(near(left, float(&out[1]), held.get(&op["d"].as_i64().unwrap()).copied().unwrap_or(0.0), &mut apart), "{what}: how far the answer holds: {left} for {}", float(&out[1]));
                    answers += 1;
                    worked += calls.len();
                    strips += calls.iter().filter(|c| c.1 == 1).count();
                    bars += calls.iter().filter(|c| c.1 == 2).count();
                }
                "tick" => {
                    let need = need_of(&op["need"]);
                    let drawn: Vec<i64> = op["drawn"].as_array().unwrap().iter().map(|d| d.as_i64().unwrap()).collect();
                    let mut edge_calls = Vec::new();
                    let edge_out = map
                        .asked(|| {
                            let mut source = Logged { inner: RuleSource::new(&of, &store, here, &below, &bar_sets, foot, sight, point(&op["foot_soon"]), &need), calls: &mut edge_calls };
                            giants.edge_with(&mut places, &gh, op["drawable"].as_i64().unwrap(), |d| drawn.contains(&d), &mut source)
                        })
                        .unwrap();
                    same_calls(&edge_calls, &logged(&op["edge_calls"]), &format!("{what}, the edge"), &mut held, &mut apart);
                    assert_eq!(edge_out, op["edge_out"].as_i64().unwrap(), "{what}: the coarsest level drawn");
                    let mut tint_calls = Vec::new();
                    let tint = map
                        .asked(|| {
                            let mut source = Logged { inner: RuleSource::new(&of, &store, here, &below, &bar_sets, foot, sight, point(&op["foot_soon"]), &need), calls: &mut tint_calls };
                            giants.tint_with(&mut places, &gh, op["top"].as_i64().unwrap(), &mut source)
                        })
                        .unwrap();
                    same_calls(&tint_calls, &logged(&op["tint_calls"]), &format!("{what}, the tint"), &mut held, &mut apart);
                    let wanted = &op["tint_out"];
                    let wanted = if wanted.is_null() { None } else { Some((wanted[0].as_i64().unwrap(), (wanted[1].as_bool().unwrap(), 0))) };
                    assert_eq!(tint, wanted, "{what}: the tint");
                    ticks += 1;
                    tints += tint.is_some() as usize;
                    edges += (edge_out != op["drawable"].as_i64().unwrap()) as usize;
                    for c in edge_calls.iter().chain(&tint_calls) {
                        worked += 1;
                        strips += (c.1 == 1) as usize;
                        bars += (c.1 == 2) as usize;
                    }
                }
                other => panic!("{what}: an op the test doesn't know: {other}"),
            }
        }
    }
    println!("{} runs: {ticks} ticks ({tints} with a tint, {edges} drawing a giant level), {answers} single answers; {worked} answers worked out ({strips} in an outline strip, {bars} in another bar); {apart} not to the bit", runs.len());
    Counted { ticks, tints, strips, bars }
}
