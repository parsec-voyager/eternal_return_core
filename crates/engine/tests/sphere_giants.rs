//! sphere_giants.json: the cube sphere map's giant frames levels ([`eternal_return_engine::sphere_giants`]) against the
//! add-on's own (tools/record_engine_sphere_giants.py: parts_sphere.add_levels(), parts.exact_piece() and
//! parts.exact_build() on worlds from the globe down past 2^1024, the drone at its height and far below it, and by the
//! wall of a coarse level's post, so that pieces are worked out exactly as well as in floats): the pieces' measures
//! (parts.Shape), the pieces picked for each level's window (how many, their kinds, which were worked out exactly, and
//! their keys, in order, by a hash) and the faces cut to it (as many, as many corners, their sum and a sample), and a
//! post and a beam worked out in both ways at the same camera.

mod common;

use dashu::integer::IBig;
use eternal_return_engine::mesh::Key;
use eternal_return_engine::mesh_giants::GiantShape;
use eternal_return_engine::solids::Piece;
use eternal_return_engine::sphere_giants::{self as giants, Faces};
use eternal_return_engine::sphere_pieces::{self as sp, Cube, LazyPlacer};
use eternal_return_engine::sphere_plan::Below;
use eternal_return_engine::sphere_world::World;
use serde_json::Value;

/// How far a corner may be off, as a share of the drone's height: the add-on's own accuracy for a piece worked out in
/// floats (EXACT_SHARE: it works one out exactly where float64's rounding of its place could take it further). The two
/// do the same arithmetic, in numpy's order and in this one's, so the corners of the pieces it picks are far nearer than
/// that (within 4e-14 of the window, measured: the printed worst of them); only a piece forced into floats where the add-on would work it
/// exactly (the last cases), a coarse level's, has float64's own error, which the order of the sums moves by a share of
/// its bound: those are held to the bound itself.
const CORNER_TOLERANCE: f64 = giants::EXACT_SHARE;
/// And the pieces the add-on picks, each worked out as it works it out
const PICKED_TOLERANCE: f64 = 1e-8;
/// Whatever the share of the drone's height, a corner is a float of the window's size: a few of float64's steps of it (a
/// drone a hundred thousandth of a window high has its corners 1e-8 of its height off at one step)
const FLOAT_STEPS: f64 = 1e-15;

fn float(v: &Value) -> f64 {
    f64::from_bits(v.as_u64().expect("a float's bits"))
}

fn floats(v: &Value) -> Vec<f64> {
    v.as_array().expect("floats").iter().map(float).collect()
}

fn big(v: &Value) -> IBig {
    v.as_str().expect("a whole number in decimal").parse().expect("a whole number")
}

fn key_text(key: &Key) -> String {
    match key {
        Key::Vertex(v) => format!("0/{v}/0/0"),
        Key::Edge(e, t) => format!("1/{e}/{t}/0"),
        Key::Face(f, i, j) => format!("2/{f}/{i}/{j}"),
    }
}

/// FNV-1a, 64 bits, of the pieces' kinds and keys as the recorder writes them
fn pick_hash(picks: &[giants::Piece]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for p in picks {
        let keys: Vec<String> = p.keys.iter().map(key_text).collect();
        for byte in format!("{}:{};", p.kind, keys.join(",")).bytes() {
            h = (h ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        }
    }
    h
}

/// The pieces as the map's settings give them (parts.py's "pieces")
fn pieces(v: &Value) -> Vec<Piece> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let axes = p.get("axes").and_then(|a| a.as_str()).unwrap_or("xy");
            let axis = |c: char| "xyz".find(c).unwrap();
            Piece {
                kind: usize::from(p.get("on").and_then(|o| o.as_str()) == Some("edge")),
                a: axis(axes.chars().next().unwrap()),
                b: axis(axes.chars().nth(1).unwrap()),
                polygon: p["polygon"].as_array().unwrap().iter().map(|c| [c[0].as_f64().unwrap(), c[1].as_f64().unwrap()]).collect(),
                low: p.get("low").and_then(|x| x.as_f64()).unwrap_or(0.0),
                high: p.get("high").and_then(|x| x.as_f64()).unwrap_or(1.0),
                open: p.get("open").and_then(|o| o.as_array()).map(|o| o.iter().map(|x| x.as_str().unwrap().to_string()).collect()).unwrap_or_default(),
            }
        })
        .collect()
}

fn vectors() -> Value {
    let path = common::vectors("sphere_giants.json");
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))).unwrap()
}

fn giant_shape(all: &Value) -> GiantShape {
    let giant = GiantShape::of(&pieces(&all["pieces"]));
    // The pieces' measures, as parts.Shape has them
    let s = &all["shape"];
    let close = |a: f64, b: f64| (a - b).abs() <= 1e-12 * (1.0 + b.abs());
    let (plan, floor) = (floats(&s["plan"]), floats(&s["floor"]));
    assert!(close(giant.plan[0], plan[0]) && close(giant.plan[1], plan[1]), "plan {:?} against {plan:?}", giant.plan);
    assert!(close(giant.floor[0], floor[0]) && close(giant.floor[1], floor[1]), "floor");
    assert!(close(giant.past, float(&s["past"])) && close(giant.solids.meet, float(&s["meet"])), "past and meet");
    match (giant.core, s["core"].is_null()) {
        (None, true) => {}
        (Some((r, low, high)), false) => {
            let c = floats(&s["core"]);
            assert!(close(r, c[0]) && close(low, c[1]) && close(high, c[2]), "core {:?} against {c:?}", giant.core);
        }
        other => panic!("core: {other:?}"),
    }
    giant
}

fn world_of(w: &Value) -> World {
    let anchor = [big(&w["A"][0]), big(&w["A"][1]), big(&w["A"][2])];
    World::new(w["n"].as_i64().unwrap(), anchor, float(&w["rho"])).expect("a world")
}

/// The largest error met, as a share of the window it was measured in, and how many were compared
#[derive(Default)]
struct Worst {
    corners: (usize, f64),
    forced: f64,
    sums: (usize, f64),
}

/// How far a corner is from the recorded one at most, in drone heights, over every corner compared
const NO_WORSE: f64 = 0.0;

/// A face's corners (a flat list from the camera) against the recorded ones: within the drone's height's share
fn close_corners(at: &str, got: &[f64], want: &[f64], h: f64, window: f64, tolerance: f64, worst: &mut f64) {
    assert_eq!(got.len(), want.len(), "{at}: how many corners");
    let off = got.iter().zip(want).fold(NO_WORSE, |m, (g, w)| m.max((g - w).abs()));
    // (what a piece forced into floats is off by is what its float64 place's rounding makes of it: in drone heights)
    *worst = worst.max(if tolerance == CORNER_TOLERANCE { off / h } else { off / window });
    assert!(off <= tolerance * h + FLOAT_STEPS * window, "{at}: corners {got:?} where {want:?} is wanted (off {off:e}, the drone {h:e} high, the window {window:e})");
}

/// Faces (as found) against the recorded count, corners, sum, sample and indices
fn check_faces(at: &str, faces: Option<(&[f64], &[i64], &[i64])>, want: Option<&Value>, h: f64, window: f64, forced: bool, worst: &mut Worst) {
    let (Some((corners, sizes, index)), Some(w)) = (faces, want) else {
        assert!(faces.is_none() && want.is_none(), "{at}: faces where {} are wanted", want.map_or(0, |w| w["count"].as_u64().unwrap()));
        return;
    };
    assert_eq!(sizes.len() as u64, w["count"].as_u64().unwrap(), "{at}: how many faces");
    assert_eq!(sizes.iter().sum::<i64>() as u64, w["corners"].as_u64().unwrap(), "{at}: how many corners");
    assert_eq!(index.iter().sum::<i64>(), w["index_sum"].as_i64().unwrap(), "{at}: the pieces the faces are of");
    let starts: Vec<usize> = sizes.iter().scan(0usize, |s, &n| { let at = *s; *s += n as usize; Some(at) }).collect();
    for (k, row) in w["rows"].as_array().unwrap().iter().enumerate() {
        let r = row.as_u64().unwrap() as usize;
        let n = sizes[r] as usize;
        let (tolerance, worst_of) = if forced { (CORNER_TOLERANCE, &mut worst.forced) } else { (PICKED_TOLERANCE, &mut worst.corners.1) };
        close_corners(&format!("{at}, face {r}"), &corners[3 * starts[r]..3 * (starts[r] + n)], &floats(&w["sample"][k]), h, window, tolerance, worst_of);
        worst.corners.0 += 1;
        assert_eq!(index[r], w["index"][k].as_i64().unwrap(), "{at}, face {r}: its piece");
    }
    // The sum of every corner, each coordinate: (the Python's sums run in another order)
    let sum = floats(&w["sum"]);
    for i in 0..3 {
        let got: f64 = corners.chunks_exact(3).map(|c| c[i]).sum();
        let scale: f64 = corners.chunks_exact(3).map(|c| c[i].abs()).sum::<f64>().max(1e-300);
        worst.sums.0 += 1;
        worst.sums.1 = worst.sums.1.max((got - sum[i]).abs() / scale);
        assert!((got - sum[i]).abs() <= 1e-9 * scale, "{at}: the sum of the corners' coordinate {i}: {got:e} where {:e} is wanted", sum[i]);
    }
}

fn as_slices(f: &Faces) -> (&[f64], &[i64], &[i64]) {
    (&f.corners, &f.sizes, &f.index)
}

#[test]
fn giant_levels_match_the_add_on() {
    let all = vectors();
    let c = &all["constants"];
    assert_eq!(giants::EXACT_SHARE.to_bits(), c["EXACT_SHARE"].as_u64().unwrap());
    assert_eq!(sp::DISTORTION_LIMIT.to_bits(), c["DISTORTION_LIMIT"].as_u64().unwrap());
    assert_eq!(sp::SAG.to_bits(), c["SAG"].as_u64().unwrap());
    let giant = giant_shape(&all);
    let cube = Cube::new();
    let mut worst = Worst::default();
    let (mut levels_seen, mut with_faces, mut exact_seen, mut pieces_seen) = (0, 0, 0, 0);
    for w in all["worlds"].as_array().unwrap() {
        let mut world = world_of(w);
        for (n, case) in w["cases"].as_array().unwrap().iter().enumerate() {
            let camera: [f64; 3] = floats(&case["camera"]).try_into().unwrap();
            let (h, view) = (float(&case["h"]), float(&case["view"]));
            let wanted: Vec<&Value> = case["levels"].as_array().unwrap().iter().collect();
            let levels: Vec<(i64, f64, f64)> = wanted.iter().map(|l| (l["level"].as_i64().unwrap(), float(&l["window"]), float(&l["size"]))).collect();
            let windows: Vec<(i64, f64)> = levels.iter().map(|&(level, window, _)| (level, window)).collect();
            let at = format!("the world 2^{} {} at {}, case {n}", w["n"], w["kind"].as_str().unwrap(), w["text"].as_str().unwrap());
            let mut placer = LazyPlacer::new(world.n, world.rho, h);
            let found = giants::add_levels(&cube, &mut world, camera, camera, h, &windows, &giant, &mut placer).unwrap_or_else(|e| panic!("{at}: {e:?}"));
            let built = giants::levels_of(&found, &levels, view).unwrap_or_else(|e| panic!("{at}: {e:?}"));
            for (l, level) in wanted.iter().zip(&built) {
                let at = format!("{at}, level {}", level.level);
                levels_seen += 1;
                let mine: Vec<&giants::Piece> = found.iter().filter(|p| p.level == level.level).collect();
                let picks = &l["picks"];
                assert_eq!(mine.len() as u64, picks["count"].as_u64().unwrap(), "{at}: how many pieces were picked");
                let kinds: String = mine.iter().map(|p| p.kind.to_string()).collect();
                let exact: String = mine.iter().map(|p| if p.exact { "1" } else { "0" }).collect();
                assert_eq!(kinds, picks["kinds"].as_str().unwrap(), "{at}: the pieces' kinds");
                assert_eq!(exact, picks["exact"].as_str().unwrap(), "{at}: which were worked out exactly");
                let own: Vec<giants::Piece> = mine.iter().map(|p| (*p).clone()).collect();
                assert_eq!(pick_hash(&own), picks["hash"].as_u64().unwrap(), "{at}: the pieces' keys, in order");
                pieces_seen += mine.len();
                exact_seen += mine.iter().filter(|p| p.exact).count();
                assert_eq!(level.reach.to_bits(), l["window"].as_u64().unwrap());
                assert_eq!(level.size.to_bits(), l["size"].as_u64().unwrap());
                let got = level.faces.as_ref().map(|(c, s, i)| (c.as_slice(), s.as_slice(), i.as_slice()));
                with_faces += usize::from(got.is_some());
                check_faces(&at, got, l.get("faces"), h, level.reach, false, &mut worst);
            }
        }
        // A post and a beam each way, at the camera of the world's case
        if let Some(forced) = w.get("forced") {
            let camera: [f64; 3] = floats(&forced["camera"]).try_into().unwrap();
            let h = float(&forced["h"]);
            let level = forced["level"].as_i64().unwrap();
            let at = format!("the world 2^{} {} at {}, forced level {level}", w["n"], w["kind"].as_str().unwrap(), w["text"].as_str().unwrap());
            let below = Below::new(&mut world, camera).expect("a point below");
            let center = cube.center(&world, &below, level).expect("a key");
            let mut placer = LazyPlacer::new(world.n, world.rho, h);
            let radius = float(&forced["radius"]);
            let p = sp::build(&cube, &mut world, level, &center, radius, &giant.solids, true, true, &mut placer).expect("pieces");
            let (local, _rounding) = p.camera(&world, camera, &mut placer).expect("a camera");
            for f in forced["pieces"].as_array().unwrap() {
                let row = f["row"].as_u64().unwrap() as usize;
                assert_eq!(p.built.kinds[row] as u64, f["kind"].as_u64().unwrap(), "{at}: row {row}'s kind");
                let exact = f["exact"].as_bool().unwrap();
                let window = float(&f["window"]);
                let at = format!("{at}, kind {} {}", f["kind"], if exact { "exactly" } else { "in floats" });
                let faces = giants::exact_piece(&cube, &world, &p, row, camera, local, window, &giant.shape, exact.then_some(&mut placer)).unwrap_or_else(|e| panic!("{at}: {e:?}"));
                check_faces(&at, faces.as_ref().map(as_slices), f.get("faces"), h, window, !exact, &mut worst);
            }
        }
    }
    println!("{levels_seen} levels ({with_faces} with faces), {pieces_seen} pieces picked ({exact_seen} worked out exactly)");
    println!(
        "corners: {} compared, the worst off by {:.1e} of its window ({:.1e} of the drone's height for pieces forced into floats); sums: {}, the worst off by {:.1e}",
        worst.corners.0, worst.corners.1, worst.forced, worst.sums.0, worst.sums.1
    );
    assert!(exact_seen >= 8 && with_faces > 100, "both ways of working a piece out are covered");
}

/// A coarse level asked alone, far past a float's range of the drone (a host's window build of only the coarsest
/// levels, deeper than 2^1024): add_levels() measured the cells of the level above the finest it's asked, which then
/// had no size in floats ("a cell that can't be measured": 30 to 54 window builds failed in a dive of the cube
/// sphere's Sierpinski map to 2^1200, 10 December 2026). Each recorded world past 2^1040, its first case's camera: the
/// level 1045 levels over the drone's alone, and with the case's own levels after it.
#[test]
fn a_coarse_level_alone_past_a_floats_range() {
    let all = vectors();
    let giant = giant_shape(&all);
    let cube = Cube::new();
    let mut asked = 0;
    for w in all["worlds"].as_array().unwrap() {
        let mut world = world_of(w);
        if world.n < 1046 {
            continue;
        }
        let case = &w["cases"][0];
        let camera: [f64; 3] = floats(&case["camera"]).try_into().unwrap();
        let h = float(&case["h"]);
        let own: Vec<(i64, f64)> =
            case["levels"].as_array().unwrap().iter().map(|l| (l["level"].as_i64().unwrap(), float(&l["window"]))).collect();
        let window = own.first().expect("a level").1;
        let coarse = world.n - 1045;
        for levels in [vec![(coarse, window)], [vec![(coarse, window)], own.clone()].concat()] {
            let mut placer = LazyPlacer::new(world.n, world.rho, h);
            let found = giants::add_levels(&cube, &mut world, camera, camera, h, &levels, &giant, &mut placer)
                .unwrap_or_else(|e| panic!("the world 2^{}, levels from {coarse}: {e:?}", world.n));
            asked += 1;
            // (the levels after it as they are without it: the coarse one changes nothing of theirs)
            if levels.len() > 1 {
                let mut placer = LazyPlacer::new(world.n, world.rho, h);
                let alone = giants::add_levels(&cube, &mut world, camera, camera, h, &own, &giant, &mut placer).unwrap();
                let finer = found.iter().filter(|p| p.level != coarse).count();
                assert_eq!(finer, alone.len(), "the world 2^{}: the case's own levels' pieces", world.n);
            }
        }
    }
    assert!(asked > 0, "no recorded world past 2^1046");
    println!("{asked} builds with a level 1045 over the drone's");
}
