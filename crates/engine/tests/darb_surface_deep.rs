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
    let map = sub_map::sub_map("darb_torus_smooth");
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
#[ignore = "open bug: the point below over or beside a smooth chart's extraordinary vertex is wrong from depth ~15 (TODO.md, the floor keeping up with a dive)"]
fn the_same_over_many_faces_and_places_at_depth_21() {
    let map = sub_map::sub_map("darb_torus_smooth");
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
            let world = World::new(n.clone(), map.rho, face, ui, vi);
            let Ok(normal) = map.asked(|| chart.normal(face, u, v)) else { continue };
            let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
            if !(length > 0.0) {
                continue;
            }
            let camera = [3.0 * normal[0] / length, 3.0 * normal[1] / length, 3.0 * normal[2] / length];
            let Ok(found) = map.asked(|| below(&map.mesh, &chart, &map.search, &world, camera, None)) else { continue };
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
    let map = sub_map::sub_map("darb_torus_smooth");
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
    let map = sub_map::sub_map("darb_torus_smooth");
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
    let map = sub_map::sub_map("darb_torus_smooth");
    let chart = map.chart();
    let face = 1131usize;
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
