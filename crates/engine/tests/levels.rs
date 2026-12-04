//! levels.json: a substitution map's kept levels (levels::Levels) against the add-on's Python store, ask by ask on
//! whole maps (a Penrose plane a thousand levels down, a Penrose sphere, a Darb-i Imam torus), in two worlds each:
//! what each ask returns and which of the store's levels it changes, to the last tile and bit. And what the vectors
//! can't show: two builds that want a level not kept yet cut it once.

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

/// How far a window may be off the Python's where it isn't its to the bit (a share of it), in a run that has had a
/// level of MAX_TILES and before.
///
/// A level that keeps MAX_TILES keeps the nearest, sorted by how far they are, and says it covers as far as the
/// nearest left out: distances worked out from each tile's place from its root, the sum of four coefficients times
/// the ring's basis. Before a level is re-rooted its coefficients are up to COEF_LIMIT times the loop factor (some
/// 1e13 on the Darb-i Imam torus), the four terms cancel down to the hundreds of tiles the window is across, and
/// what's left is good to a few thousandths of a tile, in the Python (numpy's product, its BLAS's order) and here
/// (left to right) alike, each with its own rounding. So such a level's window is a few millionths off the
/// Python's (the Python's own kernel, given places summed left to right, says this one's to the bit), tiles as far
/// as each other to that rounding come in another order (the same tiles: held by a hash that doesn't mind their
/// order), and the levels cut from it are the same again, in its order, holding no further than it does.
const WINDOW_NEAR: f64 = 1e-12;
const WINDOW_CAPPED: f64 = 1e-4;

/// What's been held so far: windows to the bit and within WINDOW_NEAR, levels' tiles in the Python's order and in
/// another, and whether this run has had a level of MAX_TILES
#[derive(Default)]
struct Held {
    exact: Cell<usize>,
    near: Cell<usize>,
    ordered: Cell<usize>,
    reordered: Cell<usize>,
    capped: Cell<bool>,
    worst: Cell<f64>,
}

impl Held {
    /// Whether a window is the Python's: to the bit, or as near as the run allows
    fn window_same(&self, got: u64, wanted: u64) -> bool {
        if got == wanted {
            self.exact.set(self.exact.get() + 1);
            return true;
        }
        let (got, wanted) = (f64::from_bits(got), f64::from_bits(wanted));
        self.near.set(self.near.get() + 1);
        self.worst.set(self.worst.get().max((got - wanted).abs() / wanted.abs()));
        (got - wanted).abs() <= if self.capped.get() { WINDOW_CAPPED } else { WINDOW_NEAR } * wanted.abs()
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
    let data = read("levels.json");
    let runs = data["runs"].as_array().unwrap();
    assert!(runs.len() >= 6);
    let mut maps: BTreeMap<String, SubMap> = BTreeMap::new();
    let (mut asks, mut cut, mut rebased, mut kept_copies, mut deep, mut shallow, mut points) = (0, 0, 0, 0, 0, 0, 0);
    let held = Held::default();
    for (number, run) in runs.iter().enumerate() {
        let name = run["map"].as_str().unwrap();
        let map = maps.entry(name.to_owned()).or_insert_with(|| sub_map(name));
        let chart = Chart::Flat(&map.chart);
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
                    let found = below(&map.mesh, &chart, &map.search, h.world, point(&op["center"]), None).unwrap();
                    let d = floats(&b["d"]);
                    assert_eq!((found.face as u64, found.base.clone()), (b["face"].as_u64().unwrap(), (big(&b["base"][0]), big(&b["base"][1]))), "{what}: the point below's face and base");
                    assert_eq!([found.d[0], found.d[1], found.height].map(f64::to_bits), [d[0], d[1], float(&b["height"])].map(f64::to_bits), "{what}: the point below");
                    points += 1;
                    let taken = store.tiles(&of, &here(op), op["d"].as_i64().unwrap(), point(&op["center"]), float(&op["window"]), float(&op["now"])).unwrap();
                    same(&taken.level, &op["out"]);
                    slots.push(Some(taken));
                }
                "kept" => {
                    let found = store.kept(&of, &here(op), op["d"].as_i64().unwrap(), point(&op["center"]), float(&op["window"])).unwrap();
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
                    store.kept_levels(&of, &here, &below, op["finest"].as_i64().unwrap(), point(&op["center"]), &need, op["lowest"].as_i64()).unwrap();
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
    println!(
        "{asks} asks, {cut} levels cut or changed, {rebased} made another world's, {kept_copies} copies kept; kept_levels {shallow} shallow, {deep} deep; {points} points below; windows {} to the bit, {} near (worst {:e}); levels' tiles {} in the Python's order, {} in another",
        held.exact.get(),
        held.near.get(),
        held.worst.get(),
        held.ordered.get(),
        held.reordered.get()
    );
    assert!(held.reordered.get() * 100 <= held.ordered.get(), "{} levels' tiles in another order", held.reordered.get());
    assert!(asks >= 150 && cut >= 2000 && rebased >= 6 && kept_copies >= 6 && shallow >= 4 && deep >= 12);
    assert!(held.near.get() * 100 <= held.exact.get(), "{} windows a rounding off, {} to the bit", held.near.get(), held.exact.get());
    assert!(points >= 30);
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
