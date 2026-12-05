//! built.json: a substitution map's floor level built in one call (sub_floor::build) against the add-on's Python
//! (surface_substitution's tiles() and built_level()), on the arguments of builds recorded in flight, on whole maps (a
//! Penrose plane a thousand levels down, a Penrose sphere, a Darb-i Imam torus): plain and coarse builds, shallow and
//! deep. The level each build starts from is the engine's own (cut by the kept levels from the faces down), checked
//! against the Python's before the build.
//!
//! The bars' count, each one's corner count and code are the Python's exactly (their hashes in order, and a sample of
//! bars one by one); so are the record's flags and its center, camera and heights (the window to a rounding, when it is
//! the level's own). Their corners are float32 from the build's middle: bit for bit the Python's in 28 of the 32
//! builds, and in the other four a float32 step off in a few of them (39 of 10,689 sampled), within CORNER_SHARE of the
//! build's reach (worst seen 9e-8). The reason: a corner's float64 place is far bigger than the reach (map coordinates
//! up to 1e7 times it, deep down a bent face), and where the engine's arithmetic and the add-on's differ in a last bit
//! there (a face's sides' offsets are the exact ones rounded once by each: kept.rs holds them to 4 last bits) the
//! float32 from the middle moves by a step or two.
//!
//! What the build is given matters to the last bit, and this test says what it learned: a tile's place from its face's
//! root is its four coefficients times the ring's basis, and the add-on's numpy sums them in an order of its own (two
//! interleaved fused sums: kept::places, the engine's one order). A Darb-i Imam bar lies along its face's side to the
//! last digit, and whether its clip keeps a corner twice there depends on that last bit: with the sum left to right,
//! 16 bars of the first torus build had a corner more. (The numbers above are the same as when the build had its own
//! sum and the kept levels' was left to right: the build took its places from the coefficients either way.)
//!
//! built_smooth.json: the same on the smooth monkey (its chart made from the mesh by the supplier, each call made again
//! at a `Stop::Need`): the 13 builds recorded in flight (worlds n 0 to 99; plain, coarse, empty) and four of levels kept
//! wider first (none of them trims: the capped shallow level's window isn't four times what the build wants), held by the same
//! checks, the record's heights within SMOOTH_RECORD of their size.

//!
//! On a Mac only. The add-on's numbers were recorded on one, and a build turns on the last bit of a tangent (a motif's
//! angles) and of a hypotenuse (a bar's length): macOS's math library rounds a few of those another way than Linux's
//! and Windows's do (found by giving the build musl's for each in turn, the `libm` crate's: with its `tan` and
//! `hypot` a Mac fails these as the others do, with its `sin`, `cos` and `pow` alone it passes). A bar that lies along
//! its face's side to the last digit is then clipped with a corner more or less: 19 bars in 160,000, 36 corners in
//! 115,950. The levels a build starts from are the same on every platform (checked here before each build, and by the
//! kept levels' own tests everywhere), so elsewhere a build is the add-on's but for those few bars at a clip's edge,
//! and these tests, which hold it to the bar, are left out there (every push's CI failed on them from 4 December
//! 2026, when they came in).
//!
//! The same goes for every test that holds a number to the add-on's last bit where a system's math library is in
//! it (an angle by an arc tangent, a clearance, a Mandelbrot search's candidate, a tick's sight ahead: 1.1071487177940906
//! for 1.1071487177940904 on Linux): cold_chart, mandelbrot_search, rule_giants, sphere_ico's constants,
//! sphere_ico_pieces, sphere_pieces's instanced levels and sub_tick are marked the same way, 16 tests in all. The
//! other platforms run the rest (some 240): the same engine, held to the Mac's numbers wherever no last bit is the
//! system's to round.

mod common;
#[path = "common/sub_map.rs"]
mod sub_map;

use eternal_return_engine::below::{Below, World, below};
use eternal_return_engine::cell_floor::{BuildAsk, BuildConstants};
use eternal_return_engine::levels::{Here, Levels, Map, SLACK, TRIM_MIN};
use eternal_return_engine::keep::MAX_TILES;
use eternal_return_engine::motif::rule_motifs;
use eternal_return_engine::sub_floor::{BuildMap, Drawing, build};
use serde_json::Value;
use std::collections::BTreeMap;
use sub_map::{SubMap, big, float, floats, hash_words, point, read, sub_map, summary};

/// How far a corner may be from the Python's, as a share of the build's reach (see the module's notes)
const CORNER_SHARE: f64 = 1e-6;
/// The sums of corners (float32 each, summed in float64): as a share of the sum of their absolute values
const SUM_SHARE: f64 = 1e-6;
/// The smooth Darb torus's (built_smooth_darb.json): 13 of its 19 builds are the Python's to CORNER_SHARE and SUM_SHARE (most to
/// the bit), build 0141 (world n 210, level 68) is not: its bars lie up to 30 reaches from the build's middle, where a float32
/// step is 3.1e-6 of the reach, and its sampled corners are 1, 2 or 4 steps off (the worst 1.2e-5 of the reach, the sum
/// 1.6e-6 of the absolute sum): the same count, sizes and codes, the float64 places a few 1e-7 apart before the cast. The
/// Darb torus's Loop patches are singular at its irregular vertices (a Jacobian whose two singular values are 1e-7 and 1e-12
/// there: see smooth_centers.rs), and a bar's place from a face's root through such a Jacobian is only as good as the two
/// charts' evaluation of it, which agree to 1e-12 and are multiplied by the conditioning. The allowance is twice the worst.
const DARB_CORNER_SHARE: f64 = 2.5e-5;
const DARB_SUM_SHARE: f64 = 4e-6;
/// A smooth chart's record heights (see its use): the supplier's chart and the add-on's are the same surface to the
/// rounding of their coefficients, and a height over the surface carries that rounding times how small the tiles are
/// against their face (the worst seen, a level 98 deep, is 5e-12; the tolerance is twenty times that)
const SMOOTH_RECORD: f64 = 1e-10;

fn ints_of(value: &Value) -> Vec<u64> {
    value.as_array().unwrap().iter().map(|v| v.as_u64().unwrap()).collect()
}

fn constants(c: &Value) -> BuildConstants {
    let m: [f64; 6] = floats(&c["measures"]).try_into().unwrap();
    BuildConstants {
        cell_reach: 0,
        coarse_coef: c["coarse_coef"].as_i64().unwrap(),
        box_corner: float(&c["box_corner"]),
        cover_share: float(&c["cover_share"]),
        measures: m,
        split_ahead: float(&c["split_ahead"]),
        split_tile: float(&c["split_tile"]),
        split_ratio: float(&c["split_ratio"]),
        stale_height: float(&c["stale_height"]),
    }
}

fn optional(value: &Value) -> Option<f64> {
    (!value.is_null()).then(|| float(value))
}

#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "held to a Mac's recorded numbers to the bar: see the file's head")]
fn a_levels_build_is_pythons_plain_and_coarse() {
    let found = replay("built.json", 12, (CORNER_SHARE, SUM_SHARE, false));
    assert!(found.coarse >= 4 && found.coarse < found.builds, "plain and coarse builds both");
    assert!(found.sampled >= 100 && found.trimmed >= 2, "builds that trim a level first, shallow and deep");
}

#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "held to a Mac's recorded numbers to the bar: see the file's head")]
fn a_levels_build_on_a_smooth_chart_is_pythons_plain_and_coarse() {
    let found = replay("built_smooth.json", 17, (CORNER_SHARE, SUM_SHARE, false));
    assert!(found.coarse >= 5 && found.coarse < found.builds, "plain and coarse builds both");
    assert!(found.sampled >= 100, "bars one by one");
}

/// built_smooth_darb.json: the same builds on the smooth Darb torus (Loop's chart on triangles, tiles cut to the faces: a
/// flight with the build processes on, n 0 to 246)
#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "held to a Mac's recorded numbers to the bar: see the file's head")]
fn a_levels_build_on_the_smooth_darb_torus_is_pythons_plain_and_coarse() {
    let found = replay("built_smooth_darb.json", 19, (DARB_CORNER_SHARE, DARB_SUM_SHARE, true));
    assert!(found.coarse >= 4 && found.coarse < found.builds, "plain and coarse builds both");
    assert!(found.sampled >= 100, "bars one by one");
}

struct Found {
    builds: usize,
    coarse: usize,
    sampled: usize,
    trimmed: usize,
}

/// A file of builds, each against the Python's answer
fn replay(file: &str, least: usize, (corner_share, sum_share, capped_any_order): (f64, f64, bool)) -> Found {
    let data = read(file);
    let builds = data["builds"].as_array().unwrap();
    assert!(builds.len() >= least);
    let constants = constants(&data["constants"]);
    let overbuilt = float(&data["constants"]["overbuilt"]);
    let texts: Vec<&str> = data["worlds"].as_array().unwrap().iter().map(|t| t.as_str().unwrap()).collect();
    let mut maps: BTreeMap<String, SubMap> = BTreeMap::new();
    let (mut bars, mut sampled, mut coarse, mut covered, mut empty, mut split, mut worst) = (0, 0, 0, 0, 0, 0, 0.0f64);
    let (mut apart, mut corners, mut trimmed) = (0, 0, 0);
    let worst_record = std::cell::Cell::new(0.0f64);
    for (number, b) in builds.iter().enumerate() {
        let name = b["map"].as_str().unwrap();
        let what = format!("build {number} ({name}, {})", b["from"].as_str().unwrap());
        let map = maps.entry(name.to_owned()).or_insert_with(|| sub_map(name));
        let chart = map.chart();
        let text = texts[b["world"].as_u64().unwrap() as usize];
        let (levels_n, world) = World::from_text(text, map.rho, 2, &map.mesh).unwrap();
        assert_eq!(levels_n, b["levels"].as_i64().unwrap(), "{what}: the world's levels");
        let here = Here { text, world: &world, levels: levels_n };
        let of = Map { rule: map.rule, mesh: &map.mesh, chart: &chart, search: &map.search, faces: &map.faces, corner_edges: &map.corner_edges, overbuilt };
        let (outlined, cores) = rule_motifs(map.rule, b["style"].as_str().unwrap(), float(&b["half_width"]), float(&b["outline"])).unwrap();
        let drawing = Drawing::of(map.rule, &outlined, cores.as_ref());
        let build_map = BuildMap { levels: &of, twist: &map.bend, drawing: &drawing, constants: &constants };
        let ask = BuildAsk {
            d: b["d"].as_i64().unwrap(),
            coarse: b["coarse"].as_bool().unwrap(),
            center: point(&b["center"]),
            reach: float(&b["reach"]),
            height: float(&b["height"]),
            foot: point(&b["foot"]),
            camera: point(&b["camera"]),
            outline_within: float(&b["outline_within"]),
        };
        let reach_of_tiles = ask.reach * if ask.coarse { constants.box_corner } else { 1.0 };
        let store = Levels::default();

        // (A level kept wider than the build wants is asked for first, and kept)
        if let Some(wide) = optional(&b["wide"]) {
            map.asked(|| store.tiles(&of, &here, ask.d, ask.center, wide * reach_of_tiles, 0.0)).unwrap();
        }
        // The level the build starts from is the Python's (its tiles and roots: the window may differ where the level
        // is capped, as levels.json says, and no build here is)
        let went_in = map.asked(|| store.tiles(&of, &here, ask.d, ask.center, reach_of_tiles, 0.0)).unwrap();
        let got = summary(&went_in.level);
        let w = b["went_in"].as_array().unwrap();
        let wanted = (w[0].as_i64().unwrap(), w[1].as_u64().unwrap() as usize, w[2].as_u64().unwrap() as usize, [w[4][0].as_u64().unwrap(), w[4][1].as_u64().unwrap(), w[4][2].as_u64().unwrap()], w[5].as_u64().unwrap(), w[6].as_u64().unwrap(), w[7].as_u64().unwrap());
        // (a level that kept MAX_TILES may come in another order: the same tiles, which the unordered hash holds; where the file
        // says so, as the kept levels' tests do)
        let mut wanted = wanted;
        if capped_any_order && got.1 == MAX_TILES {
            wanted.5 = got.6;
        }
        assert_eq!((got.0, got.1, got.2, got.4, got.5, got.6, got.7), wanted, "{what}: the level it starts from (d, tiles, roots, center, scale, hash, unordered hash)");
        let (wf, gf) = (f64::from_bits(w[3].as_u64().unwrap()), went_in.level.window);
        assert!((wf - gf).abs() <= 1e-12 * wf.abs(), "{what}: that level's window: {gf} for {wf}");
        // (a level kept wider than the build wants, and many tiles: the build trims it first. Only the Darb-i Imam
        // torus's: a Penrose level is capped at MAX_TILES before it's four times wider than a build wants)
        let keep = (ask.reach + ((0..3).map(|k| (ask.center[k] - ask.foot[k]).powi(2)).sum::<f64>()).sqrt()) * SLACK;
        let trims = went_in.level.window > overbuilt * keep && went_in.level.tiles.len() > TRIM_MIN;
        assert!(!trims || !b["wide"].is_null(), "{what}: only a build of a wide level trims");
        trimmed += trims as usize;
        drop(went_in);

        let bl = &b["below"];
        let under = Below {
            face: bl["face"].as_u64().unwrap() as usize,
            base: (big(&bl["base"][0]), big(&bl["base"][1])),
            d: floats(&bl["d"]).try_into().unwrap(),
            base_offset: point(&bl["base_offset"]),
            foot: point(&bl["foot"]),
            normal: None,
            height: float(&bl["height"]),
        };
        // (the point below is the one the Python's tick had: and the one the engine finds is the same face)
        let found = map.asked(|| below(&map.mesh, &chart, &map.search, &world, ask.foot, None)).unwrap();
        assert_eq!(found.face, under.face, "{what}: the point below the foot");

        let (floor, built) = map.asked(|| build(&build_map, &store, &here, &under, &ask, 0.0)).unwrap();
        let a = &b["answer"];
        let faces = a["faces"].as_u64().unwrap() as usize;
        assert_eq!(floor.sizes.len(), faces, "{what}: how many bars");
        assert_eq!(floor.codes.len(), faces, "{what}: how many codes");
        assert_eq!(floor.corners.len(), 3 * a["corners"].as_u64().unwrap() as usize, "{what}: how many corners");
        assert_eq!(hash_words(&floor.sizes.iter().map(|&s| s as u64).collect::<Vec<_>>()), a["sizes_hash"].as_u64().unwrap(), "{what}: the bars' sizes");
        assert_eq!(hash_words(&floor.codes.iter().map(|&c| c as i64 as u64).collect::<Vec<_>>()), a["codes_hash"].as_u64().unwrap(), "{what}: the bars' codes");
        assert_eq!(floor.codes.iter().map(|&c| c as i64).sum::<i64>(), a["codes_sum"].as_i64().unwrap(), "{what}: the codes' sum");

        // Each coordinate's sum, against its sum of absolute values
        let (mut sum, mut sum_abs) = ([0.0f64; 3], [0.0f64; 3]);
        for p in floor.corners.chunks_exact(3) {
            for k in 0..3 {
                sum[k] += p[k] as f64;
                sum_abs[k] += (p[k] as f64).abs();
            }
        }
        let (want_sum, want_abs) = (floats(&a["sum"]), floats(&a["sum_abs"]));
        for k in 0..3 {
            assert!((sum[k] - want_sum[k]).abs() <= sum_share * want_abs[k], "{what}: the corners' sum of axis {k}: {} for {}", sum[k], want_sum[k]);
            assert!((sum_abs[k] - want_abs[k]).abs() <= sum_share * want_abs[k], "{what}: the corners' sum of axis {k}, absolute");
        }

        // The sample of bars, one by one
        let starts: Vec<usize> = floor.sizes.iter().scan(0usize, |at, &s| { let from = *at; *at += s as usize; Some(from) }).collect();
        for s in a["sample"].as_array().unwrap() {
            let at = s["at"].as_u64().unwrap() as usize;
            assert_eq!(floor.sizes[at], s["size"].as_i64().unwrap(), "{what}: bar {at}'s corners");
            assert_eq!(floor.codes[at] as i64, s["code"].as_i64().unwrap(), "{what}: bar {at}'s code");
            let wanted = ints_of(&s["corners"]);
            let mine = &floor.corners[3 * starts[at]..3 * (starts[at] + floor.sizes[at] as usize)];
            assert_eq!(wanted.len(), mine.len(), "{what}: bar {at}'s corners");
            for (x, y) in mine.iter().zip(&wanted) {
                let y = f32::from_bits(*y as u32);
                let off = (*x as f64 - y as f64).abs() / ask.reach;
                worst = worst.max(off);
                apart += (*x != y) as usize;
                corners += 1;
                assert!(off <= corner_share, "{what}: bar {at}'s corner: {x} for {y} (reach {})", ask.reach);
            }
            sampled += 1;
        }

        // The record
        let r = &a["record"];
        let same = |got: Option<f64>, wanted: Option<f64>, field: &str| match (got, wanted) {
            (Some(g), Some(w)) if map.smooth.is_some() => {
                // (as a share of the larger of the number and the drone's height: `holds` is that height and how far the floor
                // is lifted, nearly equal numbers, whose difference carries the rounding of the height's size)
                let off = (g - w).abs() / w.abs().max(ask.height.abs());
                worst_record.set(worst_record.get().max(off));
                assert!(off <= SMOOTH_RECORD, "{what}: record {field}: {g} for {w}");
            }
            (Some(g), Some(w)) => assert!((g - w).abs() <= 1e-12 * w.abs(), "{what}: record {field}: {g} for {w}"),
            (g, w) => assert_eq!(g.is_some(), w.is_some(), "{what}: record {field}: {g:?} for {w:?}"),
        };
        assert_eq!(built.center, point(&r["center"]), "{what}: record center");
        assert_eq!(built.camera, if r["camera"].is_null() { None } else { Some(point(&r["camera"])) }, "{what}: record camera");
        same(Some(built.window), optional(&r["window"]), "window");
        assert_eq!(built.shown, float(&r["shown"]));
        assert_eq!(built.coarse, r["coarse"].as_bool().unwrap(), "{what}: record coarse");
        assert_eq!(built.cover, r["cover"].as_bool().unwrap(), "{what}: record cover");
        assert_eq!(built.empty, r["empty"].as_bool().unwrap(), "{what}: record empty");
        assert_eq!(built.faces as usize, faces, "{what}: record faces");
        same(built.split_height, optional(&r["split_height"]), "split_height");
        same(built.holds, optional(&r["holds"]), "holds");
        same(built.urgent, optional(&r["urgent"]), "urgent");

        bars += faces;
        coarse += ask.coarse as usize;
        covered += built.cover as usize;
        empty += built.empty as usize;
        split += built.split_height.is_some() as usize;
    }
    println!("{} builds ({coarse} coarse, {covered} covering, {empty} empty, {split} cut into pieces): {bars} bars, {sampled} one by one; {trimmed} trimmed first, {corners} sampled corners, {apart} a float32 step off, at worst {worst:.2e} of the reach", builds.len());
    if worst_record.get() > 0.0 {
        println!("the record's heights, worst off the Python's: {:e} of their size or the drone's height", worst_record.get());
    }
    Found { builds: builds.len(), coarse, sampled, trimmed }
}
