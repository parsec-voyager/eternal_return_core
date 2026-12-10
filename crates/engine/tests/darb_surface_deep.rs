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
    let mut map = sub_map::sub_map("darb_torus_smooth");
    map.smooth.as_mut().unwrap().chart.vertex_fix = true;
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

/// The same at depth 21 over many faces and places on them (the middle, near the sides and the corners): where the
/// drawn surface comes nearer than the point below says, if anywhere
#[test]
fn the_same_over_many_faces_and_places_at_depth_21() {
    let mut map = sub_map::sub_map("darb_torus_smooth");
    map.smooth.as_mut().unwrap().chart.vertex_fix = true;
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
            // (the walk from where the world is anchored, as in flight: the search of every face for a far camera is another matter)
            let Ok(found) = map.asked(|| below(&map.mesh, &chart, &map.search, &world, camera, Some((face, ui.clone(), vi.clone())))) else { continue };
            let height = found.height.abs() * map.rho;
            let sides = map.mesh.sides(face);
            let Ok(cells) = map.asked(|| world.face_about(&chart, face, sides, camera, 40.0, 2)) else { continue };
            let nearest = cells.iter().map(|c| distance_to_polygon(c)).fold(f64::INFINITY, f64::min);
            tried += 1;
            if nearest < 0.9 * height.min(3.0) || (height - 3.0).abs() > 0.3 {
                off.push(format!("face {face} at ({u}, {v}): the point below {height:.4}, the cells' nearest {nearest:.4}"));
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
    let mut map = sub_map::sub_map("darb_torus_smooth");
    map.smooth.as_mut().unwrap().chart.vertex_fix = true;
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

/// Where the point below goes wrong over a mesh vertex: its height over the corner (0, 0) of some faces at each depth
#[test]
fn the_point_below_over_a_vertex_at_each_depth() {
    let mut map = sub_map::sub_map("darb_torus_smooth");
    map.smooth.as_mut().unwrap().chart.vertex_fix = true;
    let chart = map.chart();
    for face in [1363usize, 1131, 319, 0] {
        let mut line = format!("face {face}:");
        for levels in (0u32..=33).step_by(3) {
            let n = IBig::from(488) * IBig::from(2).pow(levels as usize);
            let world = World::new(n.clone(), map.rho, face, IBig::ZERO, IBig::ZERO);
            let normal = map.asked(|| chart.normal(face, 0.0, 0.0)).unwrap();
            let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
            let camera = [3.0 * normal[0] / length, 3.0 * normal[1] / length, 3.0 * normal[2] / length];
            match map.asked(|| below(&map.mesh, &chart, &map.search, &world, camera, None)) {
                Ok(found) => line += &format!(" {levels}:{:.3}", found.height.abs() * map.rho),
                Err(e) => line += &format!(" {levels}:{e:?}"),
            }
        }
        println!("{line}");
    }
}

/// One face's nearest point over its corner, as the chart gives it (face 1131 at depth 18, where the point below goes wrong)
#[test]
fn the_charts_nearest_point_over_a_vertex() {
    let mut map = sub_map::sub_map("darb_torus_smooth");
    map.smooth.as_mut().unwrap().chart.vertex_fix = true;
    let chart = map.chart();
    let face = 1363usize;
    for levels in [9u32, 12, 15, 18, 21] {
        let n = IBig::from(488) * IBig::from(2).pow(levels as usize);
        let normal = map.asked(|| chart.normal(face, 0.0, 0.0)).unwrap();
        let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
        let camera = [3.0 * normal[0] / length, 3.0 * normal[1] / length, 3.0 * normal[2] / length];
        let r = [camera[0] / map.rho, camera[1] / map.rho, camera[2] / map.rho];
        let smooth = match &chart {
            eternal_return_engine::chart::Chart::Smooth(s) => *s,
            _ => panic!("smooth"),
        };
        let found = map.asked(|| smooth.nearest(face, &IBig::ZERO, &IBig::ZERO, &n, r)).unwrap();
        println!("depth {levels}: r {:?} -> d {:?}, free {:?}, past {:?}, place {:?}", r, found.d, found.free, found.past, found.place);
    }
}

/// Over a point of the surface about k units from the vertex (the world anchored on the vertex, a surface point taken from
/// the drawn cells): the point below's height for a camera 3 over it, k = 0.5 to 1e5, at depth 18 and 24 on the two faces
/// that went wrong over the vertex itself
#[test]
fn the_point_below_k_units_from_a_vertex() {
    let mut map = sub_map::sub_map("darb_torus_smooth");
    map.smooth.as_mut().unwrap().chart.vertex_fix = true;
    let chart = map.chart();
    for face in [1363usize, 1131] {
        for levels in [18u32, 24] {
            let n = IBig::from(488) * IBig::from(2).pow(levels as usize);
            let world = World::new(n.clone(), map.rho, face, IBig::ZERO, IBig::ZERO);
            let cells = map.asked(|| world.face_about(&chart, face, map.mesh.sides(face), [0.0; 3], 3.0e5, 2)).unwrap();
            let up = map.asked(|| chart.normal(face, 0.0, 0.0)).unwrap();
            let mut line = format!("face {face}, depth {levels} ({} cells):", cells.len());
            for k in [0.5f64, 1.0, 3.0, 10.0, 100.0, 1e3, 1e4, 1e5] {
                // the cell corner whose distance from the vertex is nearest k
                let mut best: Option<(f64, V3, V3)> = None;
                for c in &cells {
                    if c.len() < 3 {
                        continue;
                    }
                    let (a, b) = ([c[1][0] - c[0][0], c[1][1] - c[0][1], c[1][2] - c[0][2]], [c[2][0] - c[0][0], c[2][1] - c[0][1], c[2][2] - c[0][2]]);
                    let nv = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
                    let len = (nv[0] * nv[0] + nv[1] * nv[1] + nv[2] * nv[2]).sqrt();
                    if len <= 0.0 {
                        continue;
                    }
                    let sign = if nv[0] * up[0] + nv[1] * up[1] + nv[2] * up[2] < 0.0 { -1.0 } else { 1.0 };
                    let unit = [sign * nv[0] / len, sign * nv[1] / len, sign * nv[2] / len];
                    for p in c {
                        let distance = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
                        let off = (distance / k).ln().abs();
                        if best.as_ref().is_none_or(|(o, _, _)| off < *o) {
                            best = Some((off, *p, unit));
                        }
                    }
                }
                let Some((_, point, unit)) = best else { continue };
                let camera = [point[0] + 3.0 * unit[0], point[1] + 3.0 * unit[1], point[2] + 3.0 * unit[2]];
                let away = (point[0] * point[0] + point[1] * point[1] + point[2] * point[2]).sqrt();
                // (as in the flight: the walk starts from where the last one found the foot, here the vertex)
                match map.asked(|| below(&map.mesh, &chart, &map.search, &world, camera, Some((face, IBig::ZERO, IBig::ZERO)))) {
                    Ok(found) => line += &format!(" {away:.0e}:{:.3}", found.height.abs() * map.rho),
                    Err(e) => line += &format!(" {away:.0e}:{e:?}"),
                }
            }
            println!("{line}");
        }
    }
}

/// The face the dive's foot stuck on (1648), over its corner (0, 0): the point below from the vertex start and the drawn cells
/// at depths 15 to 24, the camera 3 over the vertex and 7 over it
#[test]
fn face_1648_over_its_vertex() {
    let mut map = sub_map::sub_map("darb_torus_smooth");
    map.smooth.as_mut().unwrap().chart.vertex_fix = true;
    let chart = map.chart();
    let face = 1648usize;
    for levels in [12u32, 15, 18, 21, 24] {
        let n = IBig::from(488) * IBig::from(2).pow(levels as usize);
        let world = World::new(n.clone(), map.rho, face, IBig::ZERO, IBig::ZERO);
        let normal = map.asked(|| chart.normal(face, 0.0, 0.0)).unwrap();
        let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
        let mut line = format!("depth {levels}:");
        for height in [3.0f64, 7.0] {
            let camera = [height * normal[0] / length, height * normal[1] / length, height * normal[2] / length];
            let below_none = map.asked(|| below(&map.mesh, &chart, &map.search, &world, camera, None)).map(|f| f.height * map.rho);
            let below_start = map.asked(|| below(&map.mesh, &chart, &map.search, &world, camera, Some((face, IBig::ZERO, IBig::ZERO)))).map(|f| f.height * map.rho);
            let cells = map.asked(|| world.face_about(&chart, face, map.mesh.sides(face), camera, 40.0, 2)).unwrap();
            let nearest = cells.iter().map(|c| distance_to_polygon(c)).fold(f64::INFINITY, f64::min);
            line += &format!("  camera {height}: below(None) {:?}, below(vertex) {:?}, cells' nearest {nearest:.4}", below_none.ok(), below_start.ok());
        }
        println!("{line}");
    }
}

/// The dive's world and camera at the moment the drawn surface was at the camera and the point below said 6.96 (captured in
/// flight, 9 December 2026): the world n = 2^21 anchored on the corner (u = n, v = 0) of face 592, the camera 6.959 from
/// it. Every face's cells against the point below.
#[test]
fn the_dives_stuck_moment_replayed() {
    let mut map = sub_map::sub_map("darb_torus_smooth");
    map.smooth.as_mut().unwrap().chart.vertex_fix = true;
    let chart = map.chart();
    let n = IBig::from(2).pow(21);
    let world = World::new(n.clone(), map.rho, 592, n.clone(), IBig::ZERO);
    let camera: V3 = [-4.795698757593128e-16, 2.8559860304409197, 6.345637129624324];
    let walk = map.asked(|| below(&map.mesh, &chart, &map.search, &world, camera, Some((1648, IBig::ZERO, IBig::ZERO)))).unwrap();
    let fresh = map.asked(|| below(&map.mesh, &chart, &map.search, &world, camera, None)).unwrap();
    println!("the point below: from the foot {:.6} (face {}, d {:?}), from nothing {:.6} (face {}, d {:?})", walk.height * map.rho, walk.face, walk.d, fresh.height * map.rho, fresh.face, fresh.d);
    for reach in [2.0f64, 20.0] {
        let mut best: Option<(f64, usize, usize)> = None;
        for face in 0..map.mesh.len() {
            let Ok(cells) = map.asked(|| world.face_about(&chart, face, map.mesh.sides(face), camera, reach, 2)) else { continue };
            for c in &cells {
                let d = distance_to_polygon(c);
                if best.is_none_or(|(b, _, _)| d < b) {
                    best = Some((d, face, c.len()));
                }
            }
        }
        println!("reach {reach}: the cells' nearest point {:?} (distance, face, corners)", best);
        // the drone is on the surface a few cells from the vertex: the point below must say so too (it was the vertex, 6.96 off)
        let nearest = best.unwrap().0;
        assert!((walk.height * map.rho).abs() < 1e-3 + 2.0 * nearest, "the point below {} against the cells' {nearest}", walk.height * map.rho);
        assert!((fresh.height * map.rho).abs() < 1e-3 + 2.0 * nearest, "the point below from nothing {} against the cells' {nearest}", fresh.height * map.rho);
    }
}

/// The same moment, the walk started on face 594 (where the cells say the surface is) at its corners: what does the chart
/// say is nearest on that face?
#[test]
fn the_dives_stuck_moment_from_face_594() {
    let mut map = sub_map::sub_map("darb_torus_smooth");
    map.smooth.as_mut().unwrap().chart.vertex_fix = true;
    let chart = map.chart();
    let n = IBig::from(2).pow(21);
    let world = World::new(n.clone(), map.rho, 592, n.clone(), IBig::ZERO);
    let camera: V3 = [-4.795698757593128e-16, 2.8559860304409197, 6.345637129624324];
    for (i, j) in [(0i64, 0i64), (2097152, 0), (0, 2097152), (1048576, 1048576), (1000, 1000), (1000000, 0)] {
        let start = Some((594usize, IBig::from(i), IBig::from(j)));
        match map.asked(|| below(&map.mesh, &chart, &map.search, &world, camera, start.clone())) {
            Ok(f) => println!("from face 594 ({i}, {j}): height {:.6} on face {} d {:?}", f.height * map.rho, f.face, f.d),
            Err(e) => println!("from face 594 ({i}, {j}): {e:?}"),
        }
    }
}

/// The polygon of the drawn cells nearest the camera at the dive's stuck moment: its corners from the camera, and how big
#[test]
fn the_dives_stuck_moment_the_nearest_polygon() {
    let mut map = sub_map::sub_map("darb_torus_smooth");
    map.smooth.as_mut().unwrap().chart.vertex_fix = true;
    let chart = map.chart();
    let n = IBig::from(2).pow(21);
    let world = World::new(n.clone(), map.rho, 592, n.clone(), IBig::ZERO);
    let camera: V3 = [-4.795698757593128e-16, 2.8559860304409197, 6.345637129624324];
    let cells = map.asked(|| world.face_about(&chart, 594, map.mesh.sides(594), camera, 20.0, 2)).unwrap();
    let mut by: Vec<(f64, &Vec<V3>)> = cells.iter().map(|c| (distance_to_polygon(c), c)).collect();
    by.sort_by(|a, b| a.0.total_cmp(&b.0));
    println!("{} cells of face 594; the nearest five:", cells.len());
    for (d, c) in by.iter().take(5) {
        let across = c.iter().flat_map(|p| p.iter()).fold(0.0f64, |m, x| m.max(x.abs()));
        println!("  {d:.3e} away, {} corners, largest coordinate {across:.4e}: {:?}", c.len(), c);
    }
}

/// The vertex the dive anchored on, evaluated from each face that has it as a corner: the same point, to what?
#[test]
fn the_vertex_from_each_face_that_has_it() {
    let mut map = sub_map::sub_map("darb_torus_smooth");
    map.smooth.as_mut().unwrap().chart.vertex_fix = true;
    let chart = map.chart();
    let at = |face: usize, u: f64, v: f64| map.asked(|| chart.points(&[face as i64], &[u], &[v])).unwrap()[0];
    let anchor = at(592, 1.0, 0.0);
    println!("the anchor (face 592, 1, 0): {anchor:?}");
    for face in 0..map.mesh.len() {
        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            let p = at(face, u, v);
            let off = ((p[0] - anchor[0]).powi(2) + (p[1] - anchor[1]).powi(2) + (p[2] - anchor[2]).powi(2)).sqrt();
            if off < 1e-3 {
                println!("  face {face} corner ({u}, {v}): {off:.3e} from the anchor ({:?})", [p[0] - anchor[0], p[1] - anchor[1], p[2] - anchor[2]]);
            }
        }
    }
}
