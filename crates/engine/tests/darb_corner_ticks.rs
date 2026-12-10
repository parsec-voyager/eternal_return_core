//! The point below near (not on) a corner of the smooth Darb torus past 2^CORNER_BITS cells across a face, with the
//! vertex fix. darb_surface_deep.rs's many-places test runs under CORNER_BITS, and its vertex tests only exactly over
//! the vertex; a review (10 December 2026) found what that left: the corner block measured a foot near a corner from the
//! corner's own level point, up to 1e-2 of a face off, where floats don't hold a height any more (2.66 to 3.61 for 3
//! at 2^50 cells and up), took the other faces' looks in the walk's answer's place every other tick (a host starts
//! each below() from the last foot's face and base), or a far point its search ended on. Now a foot near a corner is
//! searched for from the level's point nearest it.

mod common;
#[path = "common/sub_map.rs"]
mod sub_map;

use dashu::base::BitTest;
use dashu::integer::IBig;
use eternal_return_engine::below::{World, below};

#[test]
fn ticks_near_a_corner_past_corner_bits() {
    let mut map = sub_map::sub_map("darb_torus_smooth");
    map.smooth.as_mut().unwrap().chart.vertex_fix = true;
    let chart = map.chart();
    let (mut off, mut tried) = (Vec::new(), 0);
    // (extraordinary vertices' faces among them: 1363, 594, 1648)
    for face in [1363usize, 1131, 319, 0, 594, 1648] {
        for levels in [24usize, 30, 50, 100] {
            for (u, v) in [(1e-3f64, 1e-3f64), (2e-4, 5e-4), (3e-3, 1e-3)] {
                let n = IBig::from(488) * IBig::from(2).pow(levels);
                // (a whole number of cells: u of the face's 488 * 2^levels)
                let cells = |x: f64| IBig::from((x * 488.0 * 1e6).round() as i64) * IBig::from(2).pow(levels) / IBig::from(1_000_000);
                let (ui, vi) = (cells(u), cells(v));
                let world = World::new(n.clone(), map.rho, face, ui.clone(), vi.clone());
                let Ok(normal) = map.asked(|| chart.normal(face, u, v)) else { continue };
                let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
                let camera = [3.0 * normal[0] / length, 3.0 * normal[1] / length, 3.0 * normal[2] / length];
                // tick 0 from the anchor, then each from the last foot
                let mut start: Option<(usize, IBig, IBig)> = None;
                let mut line = format!("face {face} depth {levels} at ({u}, {v}):");
                let mut bad = false;
                for _tick in 0..4 {
                    tried += 1;
                    match map.asked(|| below(&map.mesh, &chart, &map.search, &world, camera, start.clone())) {
                        Ok(b) => {
                            let h = b.height.abs() * map.rho;
                            line += &format!(" [{} ({}, {}) h {h:.4}]", b.face, b.base.0, b.base.1);
                            bad |= (h - 3.0).abs() > 0.01;
                            start = Some((b.face, b.base.0.clone(), b.base.1.clone()));
                        }
                        Err(e) => {
                            line += &format!(" [error {e:?}]");
                            bad = true;
                            break;
                        }
                    }
                }
                if bad {
                    off.push(line);
                }
            }
        }
    }
    for line in &off {
        println!("{line}");
    }
    assert!(tried > 0, "nothing tried");
    assert!(off.is_empty(), "{} of the runs off the height 3 (of {tried} ticks)", off.len());
}

/// Many places near a corner (every 29th face, 6 places within 1e-2 of a corner, depths past CORNER_BITS to 2^100),
/// walked from the anchor: 210 of 1242 came out 1e7 to 3e8 for 3 at first (the far point a search from the corner ended
/// on), then 126 of 414 at depth 50 2.66 to 3.61 (measured from the corner)
#[test]
fn many_places_near_a_corner_past_corner_bits() {
    let mut map = sub_map::sub_map("darb_torus_smooth");
    map.smooth.as_mut().unwrap().chart.vertex_fix = true;
    let chart = map.chart();
    let places: [(f64, f64); 6] = [(1e-3, 1e-3), (5e-3, 0.0), (0.0, 4e-3), (1e-6, 1e-6), (0.995, 0.002), (0.004, 0.004)];
    let (mut tried, mut off) = (0, Vec::new());
    for levels in [24usize, 30, 40, 50, 60, 100] {
        let n = IBig::from(488) * IBig::from(2).pow(levels);
        for face in (0..map.mesh.len()).step_by(29) {
            for &(u, v) in &places {
                if map.mesh.sides(face) == 3 && u + v > 1.0 {
                    continue;
                }
                let cells = |x: f64| IBig::from((x * 488.0 * 1e6).round() as i64) * IBig::from(2).pow(levels) / IBig::from(1_000_000);
                let (ui, vi) = (cells(u), cells(v));
                let world = World::new(n.clone(), map.rho, face, ui.clone(), vi.clone());
                let Ok(normal) = map.asked(|| chart.normal(face, u, v)) else { continue };
                let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
                if !(length > 0.0) {
                    continue;
                }
                let camera = [3.0 * normal[0] / length, 3.0 * normal[1] / length, 3.0 * normal[2] / length];
                tried += 1;
                match map.asked(|| below(&map.mesh, &chart, &map.search, &world, camera, Some((face, ui.clone(), vi.clone())))) {
                    Ok(w) if (w.height.abs() * map.rho - 3.0).abs() <= 0.01 => {}
                    Ok(w) => off.push(format!("depth {levels} face {face} at ({u}, {v}): {}", w.height.abs() * map.rho)),
                    Err(e) => off.push(format!("depth {levels} face {face} at ({u}, {v}): {e:?}")),
                }
            }
        }
    }
    for line in &off {
        println!("{line}");
    }
    assert!(tried > 2000, "only {tried} places tried");
    assert!(off.is_empty(), "{} of {tried} places off the height 3", off.len());
}

/// A camera held 3 over the surface and flown tick by tick, the world anchored under it each tick as a host keeps it
/// and each below() started from the last foot: (cells from the corner along u, along v) for each tick
fn flown(map: &sub_map::SubMap, face: usize, levels: usize, path: &[(i64, i64)]) -> Vec<String> {
    let chart = map.chart();
    let n = IBig::from(488) * IBig::from(2).pow(levels);
    let size = 488.0 * 2f64.powi(levels as i32);
    let mut start: Option<(usize, IBig, IBig)> = None;
    let mut off = Vec::new();
    for (tick, &(i, j)) in path.iter().enumerate() {
        let (ui, vi) = (IBig::from(i), IBig::from(j));
        let world = World::new(n.clone(), map.rho, face, ui.clone(), vi.clone());
        let Ok(normal) = map.asked(|| chart.normal(face, i as f64 / size, j as f64 / size)) else { continue };
        let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
        let camera = [3.0 * normal[0] / length, 3.0 * normal[1] / length, 3.0 * normal[2] / length];
        match map.asked(|| below(&map.mesh, &chart, &map.search, &world, camera, start.clone())) {
            Ok(b) => {
                let h = b.height.abs() * map.rho;
                if (h - 3.0).abs() > 0.01 {
                    off.push(format!("face {face} depth {levels} tick {tick} at ({i}, {j}) cells: {h} (face {})", b.face));
                }
                start = Some((b.face, b.base.0.clone(), b.base.1.clone()));
            }
            Err(e) => off.push(format!("face {face} depth {levels} tick {tick} at ({i}, {j}) cells: {e:?}")),
        }
    }
    off
}

/// Up to a vertex two cells a tick, along the face's diagonal and along its side, onto the vertex itself
#[test]
fn an_approach_to_a_vertex() {
    let mut map = sub_map::sub_map("darb_torus_smooth");
    map.smooth.as_mut().unwrap().chart.vertex_fix = true;
    let mut off = Vec::new();
    for face in [1363usize, 1131, 594, 1648] {
        for levels in [24usize, 30, 50, 100] {
            let diagonal: Vec<(i64, i64)> = (0..=30).rev().map(|k| (2 * k, 2 * k)).collect();
            let side: Vec<(i64, i64)> = (0..=30).rev().map(|k| (2 * k, 0)).collect();
            off.extend(flown(&map, face, levels, &diagonal));
            off.extend(flown(&map, face, levels, &side));
        }
    }
    for line in &off {
        println!("{line}");
    }
    assert!(off.is_empty(), "{} ticks off the height 3", off.len());
}

/// Through a corner's surroundings fast: from 2e-2 of the face off the corner (outside them, where the search is the
/// floats' up to 2^40 cells) to 1e-4 of it, 40 ticks, each millions of cells from the last foot
#[test]
fn a_fast_pass_into_a_corners_surroundings() {
    let mut map = sub_map::sub_map("darb_torus_smooth");
    map.smooth.as_mut().unwrap().chart.vertex_fix = true;
    let mut off = Vec::new();
    for face in [1363usize, 1131, 594, 1648] {
        for levels in [24usize, 30, 40, 60] {
            let size = 488.0 * 2f64.powi(levels as i32);
            let path: Vec<(i64, i64)> =
                (0..40).map(|k| 2e-2 - (2e-2 - 1e-4) * k as f64 / 39.0).map(|u| ((u * size) as i64, (0.3 * u * size) as i64)).collect();
            off.extend(flown(&map, face, levels, &path));
        }
    }
    for line in &off {
        println!("{line}");
    }
    assert!(off.is_empty(), "{} ticks off the height 3", off.len());
}

fn norm(a: [f64; 3]) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// The level's point of face g on its diagonal from its corner at the vertex, `away` units from the vertex (the cells
/// along the diagonal bisected in log2; world: anchored at the vertex)
fn at_distance(map: &sub_map::SubMap, world: &World, g: usize, n: &IBig, away: f64) -> (IBig, IBig) {
    let chart = map.chart();
    let point = |x: f64| -> (IBig, IBig) {
        let cells = IBig::from(2).pow(x.floor() as usize) * IBig::from((2f64.powf(x - x.floor()) * 1048576.0) as i64) / IBig::from(1048576);
        (cells.clone(), cells)
    };
    let (mut low, mut high) = (0.0f64, (n.bit_len() - 2) as f64);
    for _ in 0..50 {
        let mid = 0.5 * (low + high);
        let (i, j) = point(mid);
        if norm(map.asked(|| world.offset(&chart, g, &i, &j)).unwrap()) < away {
            low = mid;
        } else {
            high = mid;
        }
    }
    point(0.5 * (low + high))
}

/// A flight across a vertex in units, as a drone flies (a fraction of its height a tick, each below() started from
/// the last foot, the world anchored under the camera): in along a face's diagonal onto the vertex, out along
/// another face's, the camera 3 over a point of the level each tick. By a vertex a cell is anything from 1e-30 units
/// (three faces) to 1e9 (many) deep down, so the same flight is millions of cells a tick or a millionth of one. The
/// faces flown out on are those with the vertex at their (0, 0): at the other corners a float can't hold a point's
/// place in the face deep down (1 - 1e-33), and the camera's "3 over it" would be along the wrong normal.
#[test]
fn a_flight_across_a_vertex() {
    let mut map = sub_map::sub_map("darb_torus_smooth");
    map.smooth.as_mut().unwrap().chart.vertex_fix = true;
    let chart = map.chart();
    let (mut off, mut flown, mut worst) = (Vec::new(), 0, 0.0f64);
    // (a vertex of three faces, one of thirteen, one of four)
    for face in [1363usize, 594, 1131] {
        for levels in [24usize, 36, 50, 100, 200] {
            let n = IBig::from(488) * IBig::from(2).pow(levels);
            let at_vertex = World::new(n.clone(), map.rho, face, IBig::ZERO, IBig::ZERO);
            let key = map.mesh.key(face, &IBig::ZERO, &IBig::ZERO, &n);
            let round: Vec<usize> = (0..map.mesh.len())
                .filter(|g| *g != face && map.mesh.param_in(&key, &n, *g) == Some((IBig::ZERO, IBig::ZERO)))
                .take(4)
                .collect();
            for &out in &round {
                for step in [0.3f64, 1.5] {
                    let count = 16;
                    let mut path: Vec<(usize, IBig, IBig)> = Vec::new();
                    for k in (1..=count).rev() {
                        let (i, j) = at_distance(&map, &at_vertex, face, &n, step * k as f64);
                        path.push((face, i, j));
                    }
                    path.push((face, IBig::ZERO, IBig::ZERO));
                    for k in 1..=count {
                        let (i, j) = at_distance(&map, &at_vertex, out, &n, step * k as f64);
                        path.push((out, i, j));
                    }
                    flown += 1;
                    let mut start: Option<(usize, IBig, IBig)> = None;
                    for (tick, (g, i, j)) in path.iter().enumerate() {
                        let world = World::new(n.clone(), map.rho, *g, i.clone(), j.clone());
                        let (u, v) = (eternal_return_engine::numbers::quotient(i, &n), eternal_return_engine::numbers::quotient(j, &n));
                        let Ok(normal) = map.asked(|| chart.normal(*g, u, v)) else { continue };
                        let l = norm(normal);
                        let camera = [3.0 * normal[0] / l, 3.0 * normal[1] / l, 3.0 * normal[2] / l];
                        match map.asked(|| below(&map.mesh, &chart, &map.search, &world, camera, start.clone())) {
                            Ok(b) => {
                                let h = b.height.abs() * map.rho;
                                worst = worst.max((h - 3.0).abs());
                                if (h - 3.0).abs() > 0.01 {
                                    off.push(format!("face {face} to {out} depth {levels} step {step} tick {tick}: {h} (face {})", b.face));
                                }
                                start = Some((b.face, b.base.0.clone(), b.base.1.clone()));
                            }
                            Err(e) => off.push(format!("face {face} to {out} depth {levels} step {step} tick {tick}: {e:?}")),
                        }
                    }
                }
            }
        }
    }
    for line in off.iter().take(30) {
        println!("{line}");
    }
    println!("{flown} flights, the worst {worst:.2e} off the height 3");
    assert!(flown >= 40, "only {flown} flights");
    assert!(off.is_empty(), "{} ticks off the height 3", off.len());
}
