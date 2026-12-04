//! levels.json: a substitution map's kept levels (levels::Levels) against the add-on's Python store, ask by ask on
//! whole maps (a Penrose plane a thousand levels down, a Penrose sphere, a Darb-i Imam torus), in two worlds each:
//! what each ask returns and which of the store's levels it changes, to the last tile and bit. And what the vectors
//! can't show: two builds that want a level not kept yet cut it once.
//!
//! levels_smooth.json: the same asks on the smooth monkey (a Penrose map on a subdivision surface: its chart made from
//! the mesh, each ask made again at a `Stop::Need` with the supplier's answer given), checked the same way, to the
//! last tile and bit: nothing in a level's tiles, roots or window came out a float apart on a smooth chart.

mod common;
#[path = "common/sub_map.rs"]
mod sub_map;

use eternal_return_engine::below::{Below, World, below};
use eternal_return_engine::chart::Chart;
use eternal_return_engine::keep::MAX_TILES;
use eternal_return_engine::levels::{Here, Levels, Map, Taken};
use serde_json::Value;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::Arc;
use sub_map::{SubMap, big, float, floats, level_hash, point, read, sub_map, summary, summary_of};

/// What the Python's builds are due by (its schedule.OVERBUILT)
const OVERBUILT: f64 = 4.0;

fn map_of<'a>(map: &'a SubMap, chart: &'a Chart<'a>) -> Map<'a> {
    Map { rule: map.rule, mesh: &map.mesh, chart, search: &map.search, faces: &map.faces, corner_edges: &map.corner_edges, overbuilt: OVERBUILT }
}

/// A store's level as the recorder lists it: its world, tiles, window, hash, and hash whatever its tiles' order
type Row = (String, usize, u64, u64, u64);

/// Windows are the Python's to the bit, in a run that has had a level of MAX_TILES too.
///
/// A level that keeps MAX_TILES keeps the nearest, sorted by how far they are, and says it covers as far as the
/// nearest left out: distances worked out from each tile's place from its root, the sum of four coefficients times
/// the ring's basis. Before a level is re-rooted its coefficients are up to COEF_LIMIT times the loop factor (some
/// 1e13 on the Darb-i Imam torus), the four terms cancel down to the hundreds of tiles the window is across, and
/// what's left is good to a few thousandths of a tile: the last bit of the sum's order shows (a window was a few
/// millionths off the Python's when the places were summed left to right). With the places summed in numpy's order
/// (kept.rs) every window is the Python's to the bit; what still differs, in about 1 of 5,000 places (kept.rs's
/// test), is the order a few capped levels' tiles come in (the same tiles, held by a hash that doesn't mind their
/// order), and the levels cut from them are the same again, in their order, holding no further than it does. Levels
/// whose tiles come in another order are held to at most one in REORDERED_SHARE (10 in 46,623 now).
const REORDERED_SHARE: usize = 1000;

/// What's been held so far: windows to the bit (or, on a smooth chart, within `tolerance` of their size), levels' tiles
/// in the Python's order and in another, and whether this run has had a level of MAX_TILES
#[derive(Default)]
struct Held {
    tolerance: f64,
    worst_window: Cell<f64>,
    exact: Cell<usize>,
    ordered: Cell<usize>,
    reordered: Cell<usize>,
    capped: Cell<bool>,
}

impl Held {
    /// Whether a window is the Python's: to the bit, or within the tolerance (a smooth chart's: a deep level's window
    /// is cut by how far its faces' points are seen from the point below, which are the add-on's to the rounding of
    /// its chart's steps, SMOOTH_WINDOW)
    fn window_same(&self, got: u64, wanted: u64) -> bool {
        self.exact.set(self.exact.get() + 1);
        if got == wanted {
            return true;
        }
        let (a, b) = (f64::from_bits(got), f64::from_bits(wanted));
        let off = (a - b).abs() / a.abs().max(b.abs());
        self.worst_window.set(self.worst_window.get().max(off));
        off <= self.tolerance
    }

    /// Whether a level's tiles are the Python's: by the hash of them in order, or once the run has had a level of
    /// MAX_TILES, by the hash whatever their order
    fn tiles_same(&self, got: (u64, u64), wanted: (u64, u64)) -> bool {
        let count = if got.0 == wanted.0 { &self.ordered } else { &self.reordered };
        count.set(count.get() + 1);
        got.0 == wanted.0 || (self.capped.get() && got.1 == wanted.1)
    }
}


#[test]
fn the_kept_levels_are_pythons_ask_by_ask() {
    let counts = replay("levels.json", 6, 0.0);
    assert!(counts.asks >= 150 && counts.cut >= 2000 && counts.rebased >= 6 && counts.kept_copies >= 6 && counts.shallow >= 4 && counts.deep >= 12);
    assert!(counts.points >= 30);
}

#[test]
fn the_kept_levels_on_a_smooth_chart_are_pythons_ask_by_ask() {
    let counts = replay("levels_smooth.json", 5, SMOOTH_WINDOW);
    assert!(counts.asks >= 100 && counts.cut >= 400 && counts.rebased >= 5 && counts.kept_copies >= 4 && counts.shallow >= 1 && counts.deep >= 8);
    assert!(counts.points >= 15);
}

/// levels_smooth_darb.json: the same asks on the smooth Darb torus (Loop's chart on 1,980 triangles, tiles cut to the
/// faces; 5 runs, n 0 to 204): the tolerances are the monkey's
#[test]
fn the_kept_levels_on_the_smooth_darb_torus_are_pythons_ask_by_ask() {
    let counts = replay("levels_smooth_darb.json", 5, DARB_WINDOW);
    assert!(counts.asks >= 100 && counts.cut >= 100 && counts.rebased >= 5 && counts.kept_copies >= 2 && counts.shallow >= 1 && counts.deep >= 8);
    assert!(counts.points >= 15);
}

/// What a smooth chart's point below may be off the add-on's (see its use), as a share of its own size or of 1: the
/// worst seen is 2.2e-16 (a last bit), the two charts' patches differing by the rounding of their coefficients (the
/// supplier's and the add-on's are 6e-13 of a face apart at worst, supply_bounds.rs, on the search's fitted
/// polynomials, and the search's last steps are on the exact chart); the tolerance is forty times that
const SMOOTH_POINT: f64 = 1e-14;
/// What a smooth chart's levels' windows may be off the add-on's, as a share of their size: a deep level's window is
/// cut by the faces' places as the point below sees them, which smooth_centers.rs holds to 1.4e-14 of the window at
/// worst; the levels' windows are 3.7e-16 off at worst (two last bits), the tolerance leaves for another platform's
const SMOOTH_WINDOW: f64 = 1e-14;
/// The smooth Darb torus's: its deep levels' windows are cut by the places of faces reached through corners where Loop's
/// parametrization is singular (smooth_centers.rs), which the two charts agree on to a millionth of their own size and no
/// better; the windows come out 6e-13 of their size apart at worst, and the tiles in them the same
const DARB_WINDOW: f64 = 1e-11;

struct Counts {
    asks: usize,
    cut: usize,
    rebased: usize,
    kept_copies: usize,
    deep: usize,
    shallow: usize,
    points: usize,
}

/// The asks of a file of runs, each on a fresh store, every answer and every change of the store held to the Python's
fn replay(file: &str, least_runs: usize, window_tolerance: f64) -> Counts {
    let data = read(file);
    let runs = data["runs"].as_array().unwrap();
    assert!(runs.len() >= least_runs);
    let mut maps: BTreeMap<String, SubMap> = BTreeMap::new();
    let (mut asks, mut cut, mut rebased, mut kept_copies, mut deep, mut shallow, mut points) = (0, 0, 0, 0, 0, 0, 0);
    let held = Held { tolerance: window_tolerance, ..Held::default() };
    let worst_point = Cell::new(0.0f64);
    for (number, run) in runs.iter().enumerate() {
        let name = run["map"].as_str().unwrap();
        let map = maps.entry(name.to_owned()).or_insert_with(|| sub_map(name));
        let chart = map.chart();
        let of = map_of(map, &chart);
        let texts: Vec<&str> = run["worlds"].as_array().unwrap().iter().map(|t| t.as_str().unwrap()).collect();
        let worlds: Vec<(i64, World)> = texts.iter().map(|text| World::from_text(text, map.rho, 2, &map.mesh).unwrap()).collect();
        let store = Levels::default();
        let mut before: BTreeMap<i64, Row> = BTreeMap::new();
        let mut python: BTreeMap<i64, Row> = BTreeMap::new();
        let mut slots: Vec<Option<Taken>> = Vec::new();
        held.capped.set(false);
        for (at, op) in run["ops"].as_array().unwrap().iter().enumerate() {
            let kind = op["op"].as_str().unwrap();
            let what = format!("run {number} ({name}, {}), ask {at} ({kind})", run["from"]);
            let here = |op: &Value| -> Here {
                let w = op["world"].as_u64().unwrap() as usize;
                assert_eq!(worlds[w].0, op["levels"].as_i64().unwrap(), "{what}: the world's levels");
                Here { text: texts[w], world: &worlds[w].1, levels: worlds[w].0 }
            };
            let same = |level: &eternal_return_engine::kept::Kept, wanted: &Value| {
                let (world, row) = summary_of(wanted);
                let got = summary(level);
                held.capped.set(held.capped.get() || got.1 == MAX_TILES);
                assert!(held.window_same(got.3, row.3), "{what}: the level returned's window: {} for {}", level.window, f64::from_bits(row.3));
                assert_eq!((level.world.as_str(), (got.0, got.1, got.2, got.4, got.5)), (texts[world], (row.0, row.1, row.2, row.4, row.5)), "{what}: the level returned");
                assert!(held.tiles_same((got.6, got.7), (row.6, row.7)), "{what}: the level returned's tiles");
            };
            match kind {
                "tiles" => {
                    // The point below the ask's middle, which a cut finds for itself: the Python's
                    let (b, h) = (&op["below"], here(op));
                    let found = map.asked(|| below(&map.mesh, &chart, &map.search, h.world, point(&op["center"]), None)).unwrap();
                    let d = floats(&b["d"]);
                    assert_eq!((found.face as u64, found.base.clone()), (b["face"].as_u64().unwrap(), (big(&b["base"][0]), big(&b["base"][1]))), "{what}: the point below's face and base");
                    let (got, wanted) = ([found.d[0], found.d[1], found.height], [d[0], d[1], float(&b["height"])]);
                    if map.smooth.is_none() {
                        assert_eq!(got.map(f64::to_bits), wanted.map(f64::to_bits), "{what}: the point below");
                    } else {
                        // A smooth chart's point is made from the mesh here (the supplier) and from the add-on's chart there:
                        // the same surface to the rounding of its coefficients (1e-13 of a face), which the search's last steps
                        // show: its offset in the face's parameters (a step of the level's base) and its height, to SMOOTH_POINT
                        for (g, w) in got.iter().zip(&wanted) {
                            let off = (g - w).abs() / w.abs().max(1.0);
                            worst_point.set(worst_point.get().max(off));
                            assert!(off <= SMOOTH_POINT, "{what}: the point below: {got:?} for {wanted:?}");
                        }
                    }
                    points += 1;
                    let taken = map.asked(|| store.tiles(&of, &here(op), op["d"].as_i64().unwrap(), point(&op["center"]), float(&op["window"]), float(&op["now"]))).unwrap();
                    same(&taken.level, &op["out"]);
                    slots.push(Some(taken));
                }
                "kept" => {
                    let found = map.asked(|| store.kept(&of, &here(op), op["d"].as_i64().unwrap(), point(&op["center"]), float(&op["window"]))).unwrap();
                    match (&found, op["out"].is_null()) {
                        (None, true) => {}
                        (Some(level), false) => same(level, &op["out"]),
                        _ => panic!("{what}: kept {} where the Python's {}", found.is_some(), !op["out"].is_null()),
                    }
                }
                "want" => store.want_tiles(op["engine"].as_str().unwrap(), op["d"].as_i64().unwrap(), here(op).text, point(&op["center"]), float(&op["window"]), float(&op["now"])),
                "reroot" => {
                    let taken = slots[op["slot"].as_u64().unwrap() as usize].as_mut().unwrap();
                    taken.level.reroot(map.rule, op["limit"].as_i64().unwrap());
                    same(&taken.level, &op["out"]);
                }
                "thin" => {
                    let taken = slots[op["slot"].as_u64().unwrap() as usize].as_mut().unwrap();
                    let every = op["every"].as_i64().unwrap();
                    let rows: Vec<usize> = (0..taken.level.tiles.len()).filter(|&t| taken.level.tiles.coef[4 * t].rem_euclid(every) == 0).collect();
                    taken.level.take(&rows).unwrap();
                    same(&taken.level, &op["out"]);
                }
                "keep_copy" => store.keep_copy(slots[op["slot"].as_u64().unwrap() as usize].take().unwrap()),
                "kept_levels" => {
                    let b = &op["below"];
                    let d = floats(&b["d"]);
                    let below = Below { face: b["face"].as_u64().unwrap() as usize, base: (big(&b["base"][0]), big(&b["base"][1])), d: [d[0], d[1]], base_offset: [0.0; 3], foot: point(&b["foot"]), normal: None, height: float(&b["height"]) };
                    let (cap, share, d_ref) = (float(&op["need"][0]), float(&op["need"][1]), op["need"][2].as_i64().unwrap());
                    let need = |k: i64| {
                        let wanted = share * map.rule.shrink_float(k - d_ref, 0);
                        if wanted < cap { wanted } else { cap }
                    };
                    let here = here(op);
                    if here.levels >= eternal_return_engine::keep::FLOAT_N { deep += 1 } else { shallow += 1 }
                    map.asked(|| store.kept_levels(&of, &here, &below, op["finest"].as_i64().unwrap(), point(&op["center"]), &need, op["lowest"].as_i64())).unwrap();
                }
                "let_go" => store.let_go(op["finest"].as_i64().unwrap()),
                other => panic!("{what}: an ask the test doesn't know: {other}"),
            }
            // The store after: the same levels changed, to the same, and the same gone
            let now: BTreeMap<i64, Row> = store.all().iter().map(|(&d, level)| (d, (level.world.clone(), level.tiles.len(), level.window.to_bits(), level_hash(level, true), level_hash(level, false)))).collect();
            held.capped.set(held.capped.get() || now.values().any(|row| row.1 == MAX_TILES));
            let changed: Vec<(i64, Row)> = now.iter().filter(|(d, row)| before.get(d) != Some(row)).map(|(&d, row)| (d, row.clone())).collect();
            let python_before = python.clone();
            let gone: Vec<i64> = before.keys().filter(|d| !now.contains_key(d)).copied().collect();
            let wanted = &op["store"];
            let wanted_changed: Vec<(i64, Row)> = wanted["changed"]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| (row[0].as_i64().unwrap(), (texts[row[1].as_u64().unwrap() as usize].to_owned(), row[2].as_u64().unwrap() as usize, row[3].as_u64().unwrap(), row[4].as_u64().unwrap(), row[5].as_u64().unwrap())))
                .collect();
            // (the Python's store as it stands, for a window a rounding off its own: such a level is changed here
            // when it's changed there, whatever the bits)
            for (d, row) in &wanted_changed {
                python.insert(*d, row.clone());
            }
            python.retain(|d, _| !sub_map::ints(&wanted["gone"]).contains(d));
            for (d, row) in &now {
                let theirs = python.get(d).unwrap_or_else(|| panic!("{what}: level {d} is kept, and isn't in the Python's store"));
                assert!(held.window_same(row.2, theirs.2), "{what}: level {d}'s window: {} for {}", f64::from_bits(row.2), f64::from_bits(theirs.2));
                assert_eq!((&row.0, row.1), (&theirs.0, theirs.1), "{what}: level {d} as kept (world, how many tiles)");
                assert!(held.tiles_same((row.3, row.4), (theirs.3, theirs.4)), "{what}: level {d}'s tiles as kept");
            }
            let theirs_changed: Vec<i64> = python.iter().filter(|(d, row)| python_before.get(d) != Some(row)).map(|(&d, _)| d).collect();
            assert_eq!(changed.iter().map(|(d, _)| *d).collect::<Vec<_>>(), theirs_changed, "{what}: which levels changed");
            assert_eq!(gone, sub_map::ints(&wanted["gone"]), "{what}: the levels let go");
            assert_eq!(now.len() as u64, wanted["count"].as_u64().unwrap(), "{what}: how many levels are kept");
            asks += 1;
            cut += changed.len();
            rebased += (kind == "kept" && !changed.is_empty()) as usize;
            kept_copies += (kind == "keep_copy" && !changed.is_empty()) as usize;
            before = now;
        }
    }
    println!("the point below, worst off the Python's: {:e}; windows not to the bit, worst off: {:e}", worst_point.get(), held.worst_window.get());
    println!(
        "{asks} asks, {cut} levels cut or changed, {rebased} made another world's, {kept_copies} copies kept; kept_levels {shallow} shallow, {deep} deep; {points} points below; windows {} to the bit; levels' tiles {} in the Python's order, {} in another",
        held.exact.get(),
        held.ordered.get(),
        held.reordered.get()
    );
    assert!(held.reordered.get() * REORDERED_SHARE <= held.ordered.get(), "{} levels' tiles in another order", held.reordered.get());
    Counts { asks, cut, rebased, kept_copies, deep, shallow, points }
}

#[test]
fn two_builds_cut_a_level_once() {
    let map = sub_map("sphere_penrose");
    let chart = Chart::Flat(&map.chart);
    let of = map_of(&map, &chart);
    let run = &read("levels.json")["runs"].as_array().unwrap().iter().find(|run| run["map"] == "sphere_penrose").unwrap().clone();
    let text = run["worlds"][0].as_str().unwrap();
    let (levels, world) = World::from_text(text, map.rho, 2, &map.mesh).unwrap();
    let here = Here { text, world: &world, levels };
    let ask = run["ops"].as_array().unwrap().iter().find(|op| op["op"] == "tiles").unwrap();
    let (d, center, window) = (ask["d"].as_i64().unwrap(), point(&ask["center"]), float(&ask["window"]));
    let store = Levels::default();
    let taken: Vec<Taken> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..4).map(|_| scope.spawn(|| store.tiles(&of, &here, d, center, window, 0.0).unwrap())).collect();
        threads.into_iter().map(|thread| thread.join().unwrap()).collect()
    });
    // Every build has the level, each a level of its own; they share the one cut's tiles, and the store keeps it
    let kept = store.get(d).unwrap();
    for one in &taken {
        assert_eq!(one.level, *kept);
        assert!(one.level.same_tiles(&kept), "a build cut the level again");
    }
    assert_eq!(store.all().len() as i64, d + 1);
    // A build's copy kept in its place is the level every later build gets; a second copy of the old one isn't kept
    let mut copies = taken.into_iter();
    let (mut first, mut second) = (copies.next().unwrap(), copies.next().unwrap());
    first.level.reroot(map.rule, 16);
    second.level.reroot(map.rule, 4);
    let rerooted = first.level.clone();
    store.keep_copy(first);
    store.keep_copy(second);
    assert_eq!(*store.get(d).unwrap(), rerooted);
    assert_ne!(*store.get(d).unwrap(), *kept);
    assert!(Arc::ptr_eq(&store.get(d).unwrap(), &store.kept(&of, &here, d, center, window).unwrap().unwrap()));
    // A level that isn't there, and a world that isn't one
    assert!(store.tiles(&of, &here, -1, center, window, 0.0).is_err());
    let lost = eternal_return_engine::kept::Kept::of(0, "nowhere", center, window, 1.0, BTreeMap::new(), Default::default(), Vec::new());
    assert!(store.covers(&of, &here, &lost, center, window).is_err());
    store.let_go(-1);
    assert!(store.all().is_empty());
}
