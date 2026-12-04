//! sub_pieces.json: a substitution map's 3D frames level built round the lattice point below the drone in one call
//! (sub_pieces::build) against the add-on's Python (parts_substitution's SubstitutionPieces on surface_substitution's
//! tiles()), on the arguments of builds recorded in flight on whole maps (a Penrose plane and sphere, a Darb-i Imam
//! torus), shallow and deep worlds, whole levels and levels out to 10, 14 and 32 cells (tools/record_engine_sub_pieces.py).
//!
//! The lattice tables the engine makes of a map's file (a girih mesh's frames and gluings, a rhomb mesh's sides) are the
//! Python's, by a hash of every number. The level a build starts from is the engine's own (cut by the kept levels from
//! the faces down), checked against the Python's before the build. Then, exactly: how many posts and beams, the lattice
//! rows they stand on (a hash in order), the lattice itself (its edges, neighbors, faces and ring offsets), the corner
//! built round. Within the tolerances below: its place in the map, the pieces' places, ups, sizes, frames, tops and the
//! points their distances are measured from (sampled, and summed).
//!
//! Tolerances. The recorded Python runs the same kernels (the core's lattice_near and lay-out: held to the Python's own by
//! near.json and layout.json); what these vectors hold is what joins them: which tiles the level starts from, the
//! corner nearest the point, the step, the inner corners and edges, the lay-out's arrays put together. Every sampled number
//! (533 of them over 23 builds) is the Python's to the bit, so the tolerances are only for another platform's numpy, which
//! may sum a column in another order: the sums are held to a billionth of the sum of absolute values, each sampled
//! number to a trillionth of 1 and its own size.
//!
//! sub_pieces_smooth.json: the same on the smooth monkey (a Penrose map on a subdivision surface: its chart made from the
//! mesh by the supplier, each call made again whole at a `Stop::Need`): the 8 builds recorded in flight (worlds n 0 to 42,
//! two of them deep) and two whole levels, held by the same checks and tolerances.

mod common;
#[path = "common/sub_map.rs"]
mod sub_map;

use eternal_return_engine::below::World;
use eternal_return_engine::layout::Solids;
use eternal_return_engine::levels::{Here, Levels, Map};
use eternal_return_engine::near::Mesh;
use eternal_return_engine::sub_pieces::{self, lattice};
use serde_json::Value;
use std::collections::BTreeMap;
use sub_map::{SubMap, float, floats, hash_words, ints, labels_of, lattice_of, point, read, sub_map, summary};

/// Each sum to this share of the sum of the numbers' absolute values (numpy sums a column pairwise)
const SUM_SHARE: f64 = 1e-9;
/// Each sampled number to this much of 1 and its own size (the lattice's places are sums of products, in numpy's order
/// in the Python's)
const SAMPLE_SHARE: f64 = 1e-12;

fn words(values: impl IntoIterator<Item = i64>) -> Vec<u64> {
    values.into_iter().map(|v| v as u64).collect()
}

/// The lattice's tables each as a hash, as the recorder's
fn lattice_hashes(mesh: &Mesh) -> (&'static str, BTreeMap<&'static str, u64>) {
    let mut out = BTreeMap::new();
    let mut put = |name: &'static str, values: Vec<i64>| {
        out.insert(name, hash_words(&words(values)));
    };
    let kind = match mesh {
        Mesh::Rhombs(m) => {
            put("corners", m.corners.iter().flatten().flatten().copied().collect());
            put("legs", m.legs.iter().flatten().copied().collect());
            put("side_edge", m.side_edge.iter().flatten().copied().collect());
            put("side_forward", m.side_forward.iter().flatten().map(|&b| b as i64).collect());
            put("edges", m.edges.iter().flatten().copied().collect());
            put("edge_home", m.edge_home.clone());
            put("vertex_home", m.vertex_home.clone());
            put("k2", m.k2.clone());
            "rhombs"
        }
        Mesh::Girih(m) => {
            put("corners", m.corners.iter().flatten().flatten().copied().collect());
            put("directions", m.directions.iter().flatten().copied().collect());
            put("count", m.count.iter().map(|&c| c as i64).collect());
            put("group", m.group.clone());
            put("turn", m.turn.clone());
            put("sides", m.sides.iter().map(|&s| s as i64).collect());
            put("labels", m.label.iter().flat_map(|z| z.iter().map(|c| i64::try_from(c).unwrap())).collect());
            put("glued", m.glued.iter().map(|&b| b as i64).collect());
            let mut crossing: Vec<_> = m.crossing.iter().collect();
            crossing.sort_by_key(|(key, _)| **key);
            let mut all = Vec::new();
            for ((f, s), (g, k, c)) in crossing {
                all.extend([*f, *s as i64, *g, *k]);
                all.extend(c.iter().map(|x| i64::try_from(x).unwrap()));
            }
            put("crossing", all);
            "girih"
        }
    };
    (kind, out)
}

fn solids(value: &Value) -> Solids {
    Solids {
        vertex_top: float(&value["vertex_top"]),
        vertex_low: float(&value["vertex_low"]),
        vertex_plan: float(&value["vertex_plan"]),
        edge_top: float(&value["edge_top"]),
        meet: float(&value["meet"]),
    }
}

#[test]
fn a_maps_lattice_tables_are_pythons() {
    let kinds = lattice_tables("sub_pieces.json");
    assert!(kinds.contains(&"rhombs") && kinds.contains(&"girih"), "both kinds of mesh: {kinds:?}");
    // A girih mesh without its labels, or with ones that don't fit, is refused
    let map = sub_map("darb_torus");
    assert!(lattice(map.rule, &map.mesh, &map.faces, None).is_err());
    let mut short = labels_of(&map).unwrap();
    short.turn.pop();
    assert!(lattice(map.rule, &map.mesh, &map.faces, Some(&short)).is_err());
}

#[test]
fn the_smooth_monkeys_lattice_tables_are_pythons() {
    assert_eq!(lattice_tables("sub_pieces_smooth.json"), vec!["rhombs"]);
}

/// sub_pieces_smooth_darb.json: the same on the smooth Darb torus (Loop's chart on triangles, tiles cut to the faces: a girih
/// mesh with labels, which the add-on's own frames fly on it): the 6 builds of a flight (n 0 to 18) and the whole first level
#[test]
fn the_smooth_darb_toruss_lattice_tables_are_pythons() {
    assert_eq!(lattice_tables("sub_pieces_smooth_darb.json"), vec!["girih"]);
}

#[test]
fn the_smooth_darb_toruss_first_radius_and_cell_sizes_are_pythons() {
    assert!(first_radii("sub_pieces_smooth_darb.json") >= 1, "whole levels asked");
}

#[test]
fn the_smooth_darb_toruss_pieces_are_pythons_shallow_and_deep_whole_and_out_to_a_radius() {
    let (whole, shallow, deep) = pieces("sub_pieces_smooth_darb.json");
    assert!(whole >= 1 && shallow >= 3 && deep >= 2, "{whole} whole levels, {shallow} shallow, {deep} deep");
}

/// The tables the engine makes of each map of a file, against the Python's: the kinds of mesh they are
fn lattice_tables(file: &str) -> Vec<&'static str> {
    let data = read(file);
    let mut kinds = Vec::new();
    for (name, wanted) in data["maps"].as_object().unwrap() {
        let map = sub_map(name);
        let made = lattice_of(&map);
        let (kind, hashes) = lattice_hashes(&made);
        assert_eq!(kind, wanted["kind"].as_str().unwrap(), "{name}: the kind of mesh");
        for (table, hash) in &hashes {
            assert_eq!(*hash, wanted["hashes"][table].as_u64().unwrap(), "{name}: the {table} table");
        }
        assert_eq!(hashes.len(), wanted["hashes"].as_object().unwrap().len(), "{name}: the tables");
        assert_eq!(sub_pieces::level_step(map.rule), wanted["step"].as_i64().unwrap(), "{name}: the levels with frames");
        kinds.push(kind);
    }
    kinds
}

#[test]
fn the_first_radius_and_cell_sizes_are_pythons() {
    assert!(first_radii("sub_pieces.json") >= 3, "whole levels asked");
}

#[test]
fn the_smooth_monkeys_first_radius_and_cell_sizes_are_pythons() {
    assert!(first_radii("sub_pieces_smooth.json") >= 1, "whole levels asked");
}

/// The first radius and the cells' sizes of each map of a file, against the Python's: how many whole levels were asked
fn first_radii(file: &str) -> usize {
    let data = read(file);
    let mut inf = 0;
    for (name, wanted) in data["first_radius"].as_object().unwrap() {
        let map = sub_map(name);
        let faces = wanted["faces"].as_u64().unwrap() as usize;
        assert_eq!(faces, map.mesh.len());
        let levels = wanted["levels"].as_i64().unwrap();
        for ask in wanted["asks"].as_array().unwrap() {
            let (level, build, asked) = (ask[0].as_i64().unwrap(), float(&ask[1]), float(&ask[2]));
            let found = sub_pieces::first_radius(map.rule, levels, faces, level, build, asked, float(&wanted["first_reach"]));
            let said = if ask[3] == "inf" { f64::INFINITY } else { float(&ask[3]) };
            assert_eq!(found, said, "{name}: level {level}, build {build}, wanted {asked}");
            inf += found.is_infinite() as usize;
        }
        // (a level's cells' size, from the world's face's tile edge: a smooth chart's is its limit surface's, not the mesh's)
        let edge = map.asked(|| map.chart().edge_size(wanted["face"].as_u64().unwrap() as usize)).unwrap();
        assert_eq!(edge, float(&wanted["edge"]), "{name}: the face's tile edge");
    }
    inf
}

#[test]
fn a_levels_pieces_are_pythons_shallow_and_deep_whole_and_out_to_a_radius() {
    let (whole, shallow, deep) = pieces("sub_pieces.json");
    assert!(whole >= 4 && shallow >= 5 && deep >= 10, "{whole} whole levels, {shallow} shallow, {deep} deep");
}

#[test]
fn the_smooth_monkeys_pieces_are_pythons_shallow_and_deep_whole_and_out_to_a_radius() {
    let (whole, shallow, deep) = pieces("sub_pieces_smooth.json");
    assert!(whole >= 3 && shallow >= 4 && deep >= 2, "{whole} whole levels, {shallow} shallow, {deep} deep");
}

/// The builds of a file against the Python's: how many whole levels, shallow and deep ones
fn pieces(file: &str) -> (usize, usize, usize) {
    let data = read(file);
    let texts: Vec<&str> = data["worlds"].as_array().unwrap().iter().map(|t| t.as_str().unwrap()).collect();
    let overbuilt = float(&data["overbuilt"]);
    let mut maps: BTreeMap<String, SubMap> = BTreeMap::new();
    let (mut whole, mut deep, mut shallow, mut posts, mut beams, mut sampled) = (0, 0, 0, 0, 0, 0);
    let worst = std::cell::Cell::new(0.0f64);
    for (number, case) in data["cases"].as_array().unwrap().iter().enumerate() {
        let name = case["map"].as_str().unwrap();
        let what = format!("case {number} ({name}, {})", case["from"].as_str().unwrap());
        let map = maps.entry(name.to_owned()).or_insert_with(|| sub_map(name));
        let spec = &data["maps"][name];
        let chart = map.chart();
        let text = texts[case["world"].as_u64().unwrap() as usize];
        let (levels_n, world) = World::from_text(text, map.rho, 2, &map.mesh).unwrap();
        assert_eq!(levels_n, case["levels"].as_i64().unwrap(), "{what}: the world's levels");
        let here = Here { text, world: &world, levels: levels_n };
        let of = Map { rule: map.rule, mesh: &map.mesh, chart: &chart, search: &map.search, faces: &map.faces, corner_edges: &map.corner_edges, overbuilt };
        let mesh = lattice_of(map);
        let d = case["d"].as_i64().unwrap();
        let center = point(&case["center"]);
        let radius = if case["radius"] == "inf" { f64::INFINITY } else { float(&case["radius"]) };
        let edge = map.asked(|| chart.edge_size(world.face)).unwrap();
        let cell = sub_pieces::cell_size(map.rule, map.rho, edge, levels_n, d);
        assert_eq!(cell, float(&case["cell"]), "{what}: the level's cells' size");
        let window = sub_pieces::tiles_window(radius, cell);
        assert_eq!(window, if case["window"] == "inf" { f64::INFINITY } else { float(&case["window"]) }, "{what}: the tiles' window");
        let store = Levels::default();

        // The level the build starts from is the Python's (its tiles, roots, center and scale; the window as far as it's a number)
        sub_pieces::want(&store, &here, d, center, radius, cell, 0.0);
        let keep_world = map.asked(|| eternal_return_engine::keep::World::of(&world, &chart, levels_n)).unwrap();
        let level = if radius.is_finite() {
            map.asked(|| store.tiles(&of, &here, d, center, window, 0.0)).unwrap().level
        } else {
            map.asked(|| sub_pieces::whole_level(&of, &here, &keep_world, d, center)).unwrap()
        };
        let got = summary(&level);
        let w = case["went_in"].as_array().unwrap();
        let wanted = (w[0].as_i64().unwrap(), w[1].as_u64().unwrap() as usize, w[2].as_u64().unwrap() as usize, [w[4][0].as_u64().unwrap(), w[4][1].as_u64().unwrap(), w[4][2].as_u64().unwrap()], w[5].as_u64().unwrap(), w[6].as_u64().unwrap(), w[7].as_u64().unwrap());
        assert_eq!((got.0, got.1, got.2, got.4, got.5, got.6, got.7), wanted, "{what}: the level it starts from");
        let (wf, gf) = (f64::from_bits(w[3].as_u64().unwrap()), level.window);
        assert!(wf == gf || (wf - gf).abs() <= 1e-12 * wf.abs(), "{what}: that level's window: {gf} for {wf}");
        drop(level);

        let built = map
            .asked(|| sub_pieces::build(&of, &mesh, &store, &here, &solids(&spec["solids"]), case["posts"].as_bool().unwrap(), case["beams"].as_bool().unwrap(), d, center, radius, cell, 0.0))
            .unwrap();
        let a = &case["answer"];
        let (pieces, laid) = (&built.pieces, &built.laid);
        let made_posts = pieces.kinds.iter().filter(|&&k| k == 0).count();
        let made_beams = pieces.kinds.iter().filter(|&&k| k == 1).count();
        assert_eq!(made_posts as u64, a["posts"].as_u64().unwrap(), "{what}: how many posts");
        assert_eq!(made_beams as u64, a["beams"].as_u64().unwrap(), "{what}: how many beams");
        assert!(pieces.kinds.windows(2).all(|k| k[0] <= k[1]), "{what}: posts first, then beams");
        assert_eq!(laid.near.places.len() as u64, a["corners"].as_u64().unwrap(), "{what}: how many corners");
        assert_eq!(laid.near.edges.len() as u64, a["edges"].as_u64().unwrap(), "{what}: how many edges");
        assert_eq!(laid.inner.len() as u64, a["inner"].as_u64().unwrap(), "{what}: how many inner corners");
        let rows: Vec<u64> = laid.inner.iter().map(|&r| r as u64).chain(laid.edges.iter().flatten().map(|&r| r as u64)).collect();
        assert_eq!(hash_words(&rows), a["rows_hash"].as_u64().unwrap(), "{what}: the lattice rows the pieces stand on, in order");
        let n = &laid.near;
        let lattice_words: Vec<u64> = n.edges.iter().flatten().chain(n.neighbors.iter()).chain(n.copy_face.iter()).chain(n.copy_rel.iter().flatten()).chain(n.home.iter()).map(|&v| v as u64).collect();
        assert_eq!(hash_words(&lattice_words), a["lattice_hash"].as_u64().unwrap(), "{what}: the lattice");
        // The corner built round (the lattice point below)
        let m = &a["middle"];
        assert_eq!(laid.middle as u64, m["row"].as_u64().unwrap(), "{what}: the corner's row");
        assert_eq!((built.corner.0, built.corner.1.to_vec()), (m["face"].as_i64().unwrap(), ints(&m["rel"])), "{what}: the corner's face and ring offset");
        let close = |got: f64, wanted: f64, scale: f64| {
            let off = (got - wanted).abs() / (1.0 + wanted.abs()).max(scale);
            worst.set(worst.get().max(off));
            off <= SAMPLE_SHARE
        };
        let origin = floats(&a["origin"]);
        assert!((0..3).all(|k| close(pieces.origin[k], origin[k], 0.0)), "{what}: the corner's place in the map {:?} for {origin:?}", pieces.origin);
        assert_eq!(pieces.scale, float(&a["scale"]), "{what}: the level's scale");
        assert_eq!(pieces.level, d);
        let c = &a["center"];
        let (cp, cu) = (floats(&c["point"]), floats(&c["up"]));
        assert!((0..3).all(|k| close(pieces.center.0[k], cp[k], 0.0) && close(pieces.center.1[k], cu[k], 0.0)), "{what}: the corner's own frame");
        assert!(close(pieces.center.2, float(&c["cell"]), 0.0), "{what}: the corner's cell");

        // Sums, against the sums of absolute values
        let s = &a["sums"];
        let abs = floats(&s["abs"]);
        let sum3 = |values: &mut dyn Iterator<Item = [f64; 3]>| {
            let mut sum = [0.0; 3];
            values.for_each(|v| (0..3).for_each(|k| sum[k] += v[k]));
            sum
        };
        let check3 = |got: [f64; 3], key: &str, abs: f64| {
            let wanted = floats(&s[key]);
            for k in 0..3 {
                assert!((got[k] - wanted[k]).abs() <= SUM_SHARE * abs, "{what}: the sum of {key}, axis {k}: {} for {}", got[k], wanted[k]);
            }
        };
        check3(sum3(&mut pieces.places.iter().copied()), "places", abs[0]);
        check3(sum3(&mut pieces.ups.iter().copied()), "ups", abs[1]);
        check3(sum3(&mut pieces.distance_points.iter().copied()), "distance_points", abs[5]);
        let size_sum: f64 = pieces.sizes.iter().sum();
        assert!((size_sum - float(&s["sizes"])).abs() <= SUM_SHARE * abs[2], "{what}: the sizes' sum");
        let top_sum: f64 = pieces.tops.iter().sum();
        assert!((top_sum - float(&s["tops"])).abs() <= SUM_SHARE * abs[4], "{what}: the tops' sum");
        let mut frame_sum = [0.0; 9];
        pieces.frames.iter().for_each(|f| (0..9).for_each(|k| frame_sum[k] += f[k]));
        let wanted_frames = floats(&s["frames"]);
        for k in 0..9 {
            // (the frames' sum is per column of the 3 x 3: the recorder's np.sum(axis=0) of (n, 3, 3) is 9 numbers)
            assert!((frame_sum[k] - wanted_frames[k]).abs() <= SUM_SHARE * abs[3], "{what}: the frames' sum, entry {k}");
        }

        // The sample, piece by piece
        let sample = &a["sample"];
        let at: Vec<usize> = sample["rows"].as_array().unwrap().iter().map(|r| r.as_u64().unwrap() as usize).collect();
        let (sp, su, ss, sf, st, sd) = (floats(&sample["places"]), floats(&sample["ups"]), floats(&sample["sizes"]), floats(&sample["frames"]), floats(&sample["tops"]), floats(&sample["distance_points"]));
        let sk = ints(&sample["kinds"]);
        for (i, &row) in at.iter().enumerate() {
            assert_eq!(pieces.kinds[row] as i64, sk[i], "{what}: piece {row}'s kind");
            for k in 0..3 {
                assert!(close(pieces.places[row][k], sp[3 * i + k], pieces.sizes[row]), "{what}: piece {row}'s place {k}: {} for {}", pieces.places[row][k], sp[3 * i + k]);
                assert!(close(pieces.ups[row][k], su[3 * i + k], 0.0), "{what}: piece {row}'s up");
                assert!(close(pieces.distance_points[row][k], sd[3 * i + k], pieces.sizes[row]), "{what}: piece {row}'s distance point");
            }
            for k in 0..9 {
                assert!(close(pieces.frames[row][k], sf[9 * i + k], 0.0), "{what}: piece {row}'s frame {k}: {} for {}", pieces.frames[row][k], sf[9 * i + k]);
            }
            assert!(close(pieces.sizes[row], ss[i], 0.0), "{what}: piece {row}'s size");
            assert!(close(pieces.tops[row], st[i], 0.0), "{what}: piece {row}'s top");
            sampled += 1;
        }
        posts += made_posts;
        beams += made_beams;
        if radius.is_infinite() { whole += 1 } else if levels_n < eternal_return_engine::keep::FLOAT_N { shallow += 1 } else { deep += 1 }
    }
    println!("{posts} posts and {beams} beams, {sampled} sampled, worst {:e}", worst.get());
    (whole, shallow, deep)
}
