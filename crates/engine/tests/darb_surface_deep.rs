//! The smooth Darb torus's surface as the host draws it against its point below, deep down (the user's map, 9 December
//! 2026: from about depth 20 of a dive the drawn surface was at the camera while the point below said 7 units, the
//! drone held still above it). The world at each depth over the middle of face 0, the camera 3 units over the surface
//! along its normal: the point below's height must be 3, and the nearest point of the face's cells (World::face_about(),
//! the cells the host draws) must be 3 away too, to a share.

mod common;
#[path = "common/sub_map.rs"]
mod sub_map;

use dashu::integer::IBig;
use eternal_return_engine::below::{World, below};
use eternal_return_engine::chart::V3;
use std::sync::OnceLock;

/// The map, loaded once for every test here (about 470 MB a copy, and the trees grow with deep questions: with a copy a
/// test, four at a time, the file took some 6 GB and CI's Linux job died in it), its chart searching near extraordinary vertices the robust way as the Godot host does
fn darb() -> &'static sub_map::SubMap {
    static MAP: OnceLock<sub_map::SubMap> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut map = sub_map::sub_map("darb_torus_smooth");
        map.smooth.as_mut().unwrap().chart.vertex_fix = true;
        map
    })
}

/// How far the origin is from a polygon (a fan of triangles from its first corner), clamped to the triangles
fn distance_to_polygon(p: &[V3]) -> f64 {
    let dot = |a: V3, b: V3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let sub = |a: V3, b: V3| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let mut best = f64::INFINITY;
    for k in 1..p.len().saturating_sub(1) {
        let (a, b, c) = (p[0], p[k], p[k + 1]);
        // closest point of triangle abc to the origin (Ericson)
        let (ab, ac, ap) = (sub(b, a), sub(c, a), sub([0.0; 3], a));
        let (d1, d2) = (dot(ab, ap), dot(ac, ap));
        let q = if d1 <= 0.0 && d2 <= 0.0 {
            a
        } else {
            let bp = sub([0.0; 3], b);
            let (d3, d4) = (dot(ab, bp), dot(ac, bp));
            if d3 >= 0.0 && d4 <= d3 {
                b
            } else {
                let vc = d1 * d4 - d3 * d2;
                if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
                    let t = d1 / (d1 - d3);
                    [a[0] + t * ab[0], a[1] + t * ab[1], a[2] + t * ab[2]]
                } else {
                    let cp = sub([0.0; 3], c);
                    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
                    if d6 >= 0.0 && d5 <= d6 {
                        c
                    } else {
                        let vb = d5 * d2 - d1 * d6;
                        if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
                            let t = d2 / (d2 - d6);
                            [a[0] + t * ac[0], a[1] + t * ac[1], a[2] + t * ac[2]]
                        } else {
                            let va = d3 * d6 - d5 * d4;
                            if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
                                let t = (d4 - d3) / ((d4 - d3) + (d5 - d6));
                                [b[0] + t * (c[0] - b[0]), b[1] + t * (c[1] - b[1]), b[2] + t * (c[2] - b[2])]
                            } else {
                                let denom = 1.0 / (va + vb + vc);
                                let (v, w) = (vb * denom, vc * denom);
                                [a[0] + ab[0] * v + ac[0] * w, a[1] + ab[1] * v + ac[1] * w, a[2] + ab[2] * v + ac[2] * w]
                            }
                        }
                    }
                }
            }
        };
        best = best.min(dot(q, q).sqrt());
    }
    best
}

#[test]
fn the_smooth_darb_torus_drawn_surface_and_its_point_below_agree_at_every_depth() {
    let map = darb();
    let chart = map.chart();
    let mut worst = 1.0f64;
    for levels in [0u32, 5, 10, 15, 18, 19, 20, 21, 22, 24, 28, 33] {
        let n = IBig::from(488) * IBig::from(2).pow(levels as usize);
        let half = &n / IBig::from(2);
        let world = World::new(n.clone(), map.rho, 0, half.clone(), half);
        // the camera 3 map units over the surface at the anchor, along the chart's normal there (in mesh axes)
        let normal = map.asked(|| chart.normal(0, 0.5, 0.5)).unwrap();
        let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
        let camera = [3.0 * normal[0] / length, 3.0 * normal[1] / length, 3.0 * normal[2] / length];
        let found = map.asked(|| below(&map.mesh, &chart, &map.search, &world, camera, None)).unwrap();
        let reach = 40.0;
        let cells = map.asked(|| world.face_about(&chart, 0, map.mesh.sides(0), camera, reach, 2)).unwrap();
        let nearest = cells.iter().map(|c| distance_to_polygon(c)).fold(f64::INFINITY, f64::min);
        let height = found.height.abs() * map.rho;
        println!("depth {levels:>2}: the point below says {height:.6}, the cells' nearest point {nearest:.6} ({} cells)", cells.len());
        worst = worst.min(nearest / height);
    }
    assert!(worst > 0.9, "the drawn cells come nearer to the camera than the point below by up to {:.1}% of its height", 100.0 * (1.0 - worst));
}


/// The same at depth 21 over many faces and places on them (the middle, near the sides and the corners): the point
/// below 3 units, walked from the anchor or searched, and the drawn surface no nearer
#[test]
fn the_same_over_many_faces_and_places_at_depth_21() {
    let map = darb();
    let chart = map.chart();
    let faces = map.mesh.len();
    let n = IBig::from(488) * IBig::from(2).pow(21);
    let places: [(f64, f64); 11] = [(0.5, 0.5), (0.5, 0.02), (0.9, 0.05), (0.02, 0.02), (0.6, 0.35), (0.3, 0.6), (0.001, 0.5), (0.0, 0.0), (1e-6, 1e-6), (1e-3, 1e-3), (1.0, 0.0)];
    let (mut tried, mut off) = (0, Vec::new());
    for face in (0..faces).step_by(29) {
        for &(u, v) in &places {
            let size = 488.0 * 2f64.powi(21);
            let ui = IBig::from((u * size).round() as i64);
            let vi = IBig::from((v * size).round() as i64);
            let world = World::new(n.clone(), map.rho, face, ui.clone(), vi.clone());
            let Ok(normal) = map.asked(|| chart.normal(face, u, v)) else { continue };
            let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
            if !(length > 0.0) {
                continue;
            }
            let camera = [3.0 * normal[0] / length, 3.0 * normal[1] / length, 3.0 * normal[2] / length];
            // (the walk from where the world is anchored, as in flight, and the search of every face, as for a camera
            // with no point below yet: both must find the surface 3 under it)
            let Ok(walked) = map.asked(|| below(&map.mesh, &chart, &map.search, &world, camera, Some((face, ui.clone(), vi.clone())))) else { continue };
            let Ok(searched) = map.asked(|| below(&map.mesh, &chart, &map.search, &world, camera, None)) else { continue };
            let (height, searched) = (walked.height.abs() * map.rho, searched.height.abs() * map.rho);
            let sides = map.mesh.sides(face);
            let Ok(cells) = map.asked(|| world.face_about(&chart, face, sides, camera, 6.0, 2)) else { continue };
            let nearest = cells.iter().map(|c| distance_to_polygon(c)).fold(f64::INFINITY, f64::min);
            tried += 1;
            if nearest < 0.9 * height.min(3.0) || (height - 3.0).abs() > 0.3 || (searched - 3.0).abs() > 0.3 {
                off.push(format!("face {face} at ({u}, {v}): the point below {height:.4} (searched {searched:.4}), the cells' nearest {nearest:.4}"));
            }
        }
    }
    println!("{tried} places tried, {} off", off.len());
    for line in off.iter().take(15) {
        println!("{line}");
    }
    assert!(off.is_empty(), "{} of {tried} places off", off.len());
}


/// The surface beyond the reach (the user's dive: the build's cube 1.3 units a side half, the surface 7 below the camera,
/// the drone's clip end shrunk under its height): nothing of the surface is inside the cube, so none of it is drawn;
/// a polygon of the drawn surface there is a phantom the drone is stopped by and auto scale shrinks to
#[test]
fn no_surface_is_drawn_inside_a_reach_the_surface_is_beyond() {
    let map = darb();
    let chart = map.chart();
    let mut phantoms = Vec::new();
    for levels in [0u32, 10, 19, 21, 24] {
        let n = IBig::from(488) * IBig::from(2).pow(levels as usize);
        let half = &n / IBig::from(2);
        let world = World::new(n.clone(), map.rho, 0, half.clone(), half);
        let normal = map.asked(|| chart.normal(0, 0.5, 0.5)).unwrap();
        let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
        for height in [3.0f64, 7.0] {
            for reach in [0.3f64, 1.3, 2.0, 4.0] {
                let camera = [height * normal[0] / length, height * normal[1] / length, height * normal[2] / length];
                let cells = map.asked(|| world.face_about(&chart, 0, map.mesh.sides(0), camera, reach, 2)).unwrap();
                let nearest = cells.iter().map(|c| distance_to_polygon(c)).fold(f64::INFINITY, f64::min);
                // inside the cube the surface can only be if it's within reach of the camera (a corner of the cube is
                // reach x sqrt 3 away at most): a polygon nearer than the height minus that has no business there
                if nearest < height - 1.8 * reach {
                    phantoms.push(format!("depth {levels}, camera {height} over, reach {reach}: a polygon {nearest:.4} away ({} cells)", cells.len()));
                }
            }
        }
    }
    println!("{} phantoms", phantoms.len());
    for line in phantoms.iter().take(20) {
        println!("{line}");
    }
    assert!(phantoms.is_empty(), "{} phantom polygons", phantoms.len());
}


/// The point below over a mesh vertex (the corner (0, 0) of faces round extraordinary vertices and ordinary ones) at
/// each depth to 50, searched and walked from the corner: 3 units, as the camera is. (Before the deep search's corner
/// starts and below()'s search from the corner past 2^32 cells, 10 December 2026: 2.98 at 31 and millions of units off
/// from 32 over the extraordinary ones)
#[test]
fn the_point_below_over_a_vertex_at_each_depth() {
    let map = darb();
    let chart = map.chart();
    let mut off = Vec::new();
    for face in [1363usize, 1131, 319, 0] {
        let mut line = format!("face {face}:");
        for levels in [0u32, 3, 6, 9, 12, 15, 18, 21, 24, 27, 29, 30, 31, 32, 33, 36, 40, 50] {
            let n = IBig::from(488) * IBig::from(2).pow(levels as usize);
            let world = World::new(n.clone(), map.rho, face, IBig::ZERO, IBig::ZERO);
            let normal = map.asked(|| chart.normal(face, 0.0, 0.0)).unwrap();
            let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
            let camera = [3.0 * normal[0] / length, 3.0 * normal[1] / length, 3.0 * normal[2] / length];
            for start in [None, Some((face, IBig::ZERO, IBig::ZERO))] {
                let how = if start.is_none() { "searched" } else { "walked" };
                match map.asked(|| below(&map.mesh, &chart, &map.search, &world, camera, start.clone())) {
                    Ok(found) => {
                        let height = found.height.abs() * map.rho;
                        if start.is_none() {
                            line += &format!(" {levels}:{height:.3}");
                        }
                        if (height - 3.0).abs() > 0.01 {
                            off.push(format!("face {face} depth {levels} {how}: {height}"));
                        }
                    }
                    Err(e) => off.push(format!("face {face} depth {levels} {how}: {e:?}")),
                }
            }
        }
        println!("{line}");
    }
    assert!(off.is_empty(), "the point below over a vertex off: {off:?}");
}


/// The same over face 1363's corner (an extraordinary vertex) far deeper, each point below a first question of its
/// level, as a host's each level change in a dive over the vertex is: an answer within a time bound, 3 units, searched
/// and walked alike. (Before the deep search's corner starts were a golden-section search, 10 December 2026: 5.5 s at
/// 2^50, 42 s at 2^100, no answer within minutes at 2^200 and 2^400; with vertex_fix off a fraction of a second, and
/// 9.8 units.) Past 2^1024 cells, where the levels' floats are infinite, only that the question ends
#[test]
fn the_point_below_over_an_extraordinary_vertex_far_down_in_time() {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};
    let map = darb();
    let face = 1363usize;
    let limit = Duration::from_secs(10);
    let mut off = Vec::new();
    for levels in [100usize, 200, 400, 1100] {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let chart = map.chart();
            let n = IBig::from(488) * IBig::from(2).pow(levels);
            let world = World::new(n.clone(), map.rho, face, IBig::ZERO, IBig::ZERO);
            let normal = map.asked(|| chart.normal(face, 0.0, 0.0)).unwrap();
            let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
            let camera = [3.0 * normal[0] / length, 3.0 * normal[1] / length, 3.0 * normal[2] / length];
            for start in [None, Some((face, IBig::ZERO, IBig::ZERO))] {
                let t = Instant::now();
                let found = map.asked(|| below(&map.mesh, &chart, &map.search, &world, camera, start.clone()));
                let _ = tx.send((start.is_none(), t.elapsed(), found.map(|f| f.height.abs() * map.rho)));
            }
        });
        let mut heights = Vec::new();
        for _ in 0..2 {
            match rx.recv_timeout(limit) {
                Ok((searched, took, found)) => {
                    let how = if searched { "searched" } else { "walked" };
                    println!("depth {levels} {how}: {:.3} s, {found:?}", took.as_secs_f64());
                    if took > limit {
                        off.push(format!("depth {levels} {how}: {:.1} s", took.as_secs_f64()));
                    }
                    if levels < 1024 {
                        match found {
                            Ok(height) => heights.push(height),
                            Err(e) => off.push(format!("depth {levels} {how}: {e:?}")),
                        }
                    }
                }
                Err(_) => {
                    off.push(format!("depth {levels}: no answer within {limit:?}"));
                    break;
                }
            }
        }
        for height in &heights {
            if (height - 3.0).abs() > 0.01 {
                off.push(format!("depth {levels}: the point below {height}, not 3"));
            }
        }
        if let [searched, walked] = heights[..]
            && (searched - walked).abs() > 1e-3
        {
            off.push(format!("depth {levels}: searched {searched}, walked {walked}"));
        }
    }
    assert!(off.is_empty(), "over the vertex far down: {off:?}");
}


/// The dive's world and camera at the moment the drawn surface was at the camera and the point below said 6.96 (captured in
/// flight, 9 December 2026): the world n = 2^21 anchored on the corner (u = n, v = 0) of face 592, the camera 6.959 from
/// it. Every face's cells against the point below.
#[test]
fn the_dives_stuck_moment_replayed() {
    let map = darb();
    let chart = map.chart();
    let n = IBig::from(2).pow(21);
    let world = World::new(n.clone(), map.rho, 592, n.clone(), IBig::ZERO);
    let camera: V3 = [-4.795698757593128e-16, 2.8559860304409197, 6.345637129624324];
    let walk = map.asked(|| below(&map.mesh, &chart, &map.search, &world, camera, Some((1648, IBig::ZERO, IBig::ZERO)))).unwrap();
    let fresh = map.asked(|| below(&map.mesh, &chart, &map.search, &world, camera, None)).unwrap();
    println!("the point below: from the foot {:.6} (face {}, d {:?}), from nothing {:.6} (face {}, d {:?})", walk.height * map.rho, walk.face, walk.d, fresh.height * map.rho, fresh.face, fresh.d);
    // the drawn surface's nearest point: every face's cells in a cube 2 units about the camera
    let mut best: Option<(f64, usize)> = None;
    for face in 0..map.mesh.len() {
        let Ok(cells) = map.asked(|| world.face_about(&chart, face, map.mesh.sides(face), camera, 2.0, 2)) else { continue };
        for c in &cells {
            let d = distance_to_polygon(c);
            if best.is_none_or(|(b, _)| d < b) {
                best = Some((d, face));
            }
        }
    }
    println!("the cells' nearest point {best:?} (distance, face)");
    // the drone is on the surface a few cells from the vertex: the point below must say so too (it was the vertex, 6.96 off)
    let nearest = best.unwrap().0;
    assert!((walk.height * map.rho).abs() < 1e-3 + 2.0 * nearest, "the point below {} against the cells' {nearest}", walk.height * map.rho);
    assert!((fresh.height * map.rho).abs() < 1e-3 + 2.0 * nearest, "the point below from nothing {} against the cells' {nearest}", fresh.height * map.rho);
}

/// The point below from a start far from it (a host starts each call from its last foot, and a drone high over a map
/// and fast moves its foot many faces a tick): 0.5, 20 and 200 units over the middles of faces all over the torus,
/// each asked from face 0's middle. The walk from there crossed a side at a time, 12 at most, and ended on a face on
/// the way: 11693 for 0.5 over a face 200 faces off, at 1 to 7 ms a call where the search of every face takes 0.05
/// (below()'s FAR_START: from that search instead). Every answer right, and all of them quick.
#[test]
fn the_point_below_from_a_start_far_from_it() {
    let map = darb();
    let chart = map.chart();
    let n = IBig::from(488);
    let half = IBig::from(244);
    let world = World::new(n.clone(), map.rho, 0, half.clone(), half.clone());
    let faces = [1usize, 5, 20, 60, 200, 594, 900, 1363, 1700];
    let mut off = Vec::new();
    let began = std::time::Instant::now();
    let mut asked = 0;
    for up in [0.5f64, 20.0, 200.0] {
        for &f in &faces {
            let offset = map.asked(|| world.offset(&chart, f, &half, &half)).unwrap();
            let normal = map.asked(|| chart.normal(f, 0.5, 0.5)).unwrap();
            let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
            let p = [0, 1, 2].map(|i| offset[i] * map.rho + up * normal[i] / length);
            let found = map.asked(|| below(&map.mesh, &chart, &map.search, &world, p, Some((0, half.clone(), half.clone()))));
            asked += 1;
            match found {
                Ok(b) if (b.height.abs() * map.rho - up).abs() <= 1e-3 * up.max(1.0) => {}
                Ok(b) => off.push(format!("{up} over face {f}: {} (face {})", b.height.abs() * map.rho, b.face)),
                Err(e) => off.push(format!("{up} over face {f}: {e:?}")),
            }
        }
    }
    let took = began.elapsed().as_secs_f64();
    println!("{asked} points below asked from a far start in {took:.3} s; off: {off:?}");
    assert!(off.is_empty(), "{} of {asked} off", off.len());
    // (the first call of each pays the chart's first asking of its face; 27 walks took 0.1 s, warm, where these take 2 ms)
    assert!(took < 5.0, "{took} s for {asked} calls");
}
