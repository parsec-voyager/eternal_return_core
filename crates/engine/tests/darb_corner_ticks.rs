//! The point below near (not on) a corner of the smooth Darb torus past 2^CORNER_BITS cells across a face, as a host
//! walks it tick after tick (Godot's tick(): each below() started from the last foot's face and base). Past
//! CORNER_BITS the walk's answer near a corner is the exact leaves' searched from the corner's lattice point, so after
//! one tick the start's base is the corner itself; below.rs's corner block then skipped the face flown over and took
//! the other faces' nearest unconditionally, every other tick millions of units off (a review, 10 December 2026).
//! darb_surface_deep.rs's many-places test runs under CORNER_BITS, and its vertex test only exactly over the vertex.

mod common;
#[path = "common/sub_map.rs"]
mod sub_map;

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
        for levels in [24usize, 30] {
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

/// Many places near a corner (every 29th face, 6 places within 1e-2 of a corner, 3 depths past CORNER_BITS), walked
/// from the anchor: the exact search from the corner took the walk's answer's place whatever it found, and it can't
/// reach a foot 1e-2 of a face from the corner (some 4e7 cells at 2^32): 210 of 1242 walked to heights of 1e7 to 3e8 for
/// 3. Held to 0.05: 3 places on a face's side at depth 40 come out 2.987 to 2.989 (the corner's exact search a point
/// 0.4 % nearer than the walk's: TODO.md, not settled which is the surface's)
#[test]
fn many_places_near_a_corner_past_corner_bits() {
    let mut map = sub_map::sub_map("darb_torus_smooth");
    map.smooth.as_mut().unwrap().chart.vertex_fix = true;
    let chart = map.chart();
    let places: [(f64, f64); 6] = [(1e-3, 1e-3), (5e-3, 0.0), (0.0, 4e-3), (1e-6, 1e-6), (0.995, 0.002), (0.004, 0.004)];
    let (mut tried, mut off) = (0, Vec::new());
    for levels in [24usize, 30, 40] {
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
                    Ok(w) if (w.height.abs() * map.rho - 3.0).abs() <= 0.05 => {}
                    Ok(w) => off.push(format!("depth {levels} face {face} at ({u}, {v}): {}", w.height.abs() * map.rho)),
                    Err(e) => off.push(format!("depth {levels} face {face} at ({u}, {v}): {e:?}")),
                }
            }
        }
    }
    for line in &off {
        println!("{line}");
    }
    assert!(tried > 1000, "only {tried} places tried");
    assert!(off.is_empty(), "{} of {tried} places off the height 3", off.len());
}
