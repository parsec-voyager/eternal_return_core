//! A surface map's plain floor near the camera ([`eternal_return_engine::floor`]) on a flat unit cube, against every
//! cell of every face looked at one by one: the walk keeps exactly the cells whose middle is within their radius of
//! the window, each corner from the camera, by an edge too (on into the face across it); a flat face's cells never
//! split. (On real maps, curved ones and their splits too, it's held against the add-on's own on recorded builds:
//! tools/checks/replay_builds.py, surface.floor_job.)

use dashu::integer::IBig;
use eternal_return_engine::below::World;
use eternal_return_engine::chart::{Bilinear, Chart, V3};
use eternal_return_engine::floor::{FloorAsk, floor};
use eternal_return_engine::mesh::Mesh;

fn cube() -> (Vec<V3>, Vec<Vec<usize>>) {
    let positions = (0..8).map(|v| [(v & 1) as f64, ((v >> 1) & 1) as f64, ((v >> 2) & 1) as f64]).collect();
    let faces = vec![vec![0, 2, 3, 1], vec![4, 5, 7, 6], vec![0, 1, 5, 4], vec![2, 6, 7, 3], vec![0, 4, 6, 2], vec![1, 3, 7, 5]];
    (positions, faces)
}

fn point(positions: &[V3], face: &[usize], u: f64, v: f64) -> V3 {
    let [a, b, c, d] = [0, 1, 2, 3].map(|k| positions[face[k]]);
    [0, 1, 2].map(|k| a[k] * (1.0 - u) * (1.0 - v) + b[k] * u * (1.0 - v) + c[k] * u * v + d[k] * (1.0 - u) * v)
}

/// Every cell of every face (8 across) whose middle is within its radius of the window, its corners from the camera
/// (map units: the mesh's from the anchor's point times 1024, less the camera's), sorted
fn brute_force(positions: &[V3], faces: &[Vec<usize>], camera: V3, window: f64) -> Vec<(i64, Vec<[i64; 3]>)> {
    let anchor = [0.5, 0.5, 0.0];
    let mut out = Vec::new();
    for (f, face) in faces.iter().enumerate() {
        for x in 0..8 {
            for y in 0..8 {
                let corners: Vec<V3> = [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)]
                    .iter()
                    .map(|&(i, j)| {
                        let p = point(positions, face, i as f64 / 8.0, j as f64 / 8.0);
                        [0, 1, 2].map(|k| (p[k] - anchor[k]) * 1024.0 - camera[k])
                    })
                    .collect();
                let middle = [0, 1, 2].map(|k| corners.iter().map(|c| c[k]).sum::<f64>() / 4.0);
                let length = |p: V3| (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
                let radius = corners.iter().map(|c| length([c[0] - middle[0], c[1] - middle[1], c[2] - middle[2]])).fold(0.0, f64::max);
                if length(middle) - radius <= window {
                    out.push((f as i64, corners.iter().map(|c| c.map(|x| x as i64)).collect()));
                }
            }
        }
    }
    out.sort();
    out
}

#[test]
fn a_cubes_floor_near_the_camera() {
    let (positions, faces) = cube();
    let chart = Bilinear::new(&positions, &faces).unwrap();
    let mesh = Mesh::new(faces.clone(), vec![1.0; 6], vec![1.0; 6], vec![0.0; 6]).unwrap();
    let flat = Chart::Flat(&chart);
    let world = World::new(IBig::from(1024), 1.0, 0, IBig::from(512), IBig::from(512));
    let m = IBig::from(8);
    for (camera, window, start) in [([0.0, 0.0, -64.0], 300.0, (0, 4, 4)), ([448.0, 0.0, -32.0], 200.0, (0, 4, 8))] {
        let ask = FloorAsk {
            m: &m,
            scale: 128.0,
            camera,
            window,
            cap: 64,
            start: (start.0, IBig::from(start.1), IBig::from(start.2)),
            height: 64.0,
            most_cells: 20000,
            flatness: 1e-3,
            splits: 24,
        };
        let found = floor(&mesh, &flat, &world, &ask).unwrap();
        assert!(!found.split, "a flat face's cells split");
        assert!(found.sizes.iter().all(|&k| k == 4));
        let mut got: Vec<(i64, Vec<[i64; 3]>)> = (0..found.sizes.len())
            .map(|c| (found.faces[c], found.corners[12 * c..12 * c + 12].chunks_exact(3).map(|p| [p[0] as i64, p[1] as i64, p[2] as i64]).collect()))
            .collect();
        got.sort();
        let wanted = brute_force(&positions, &faces, camera, window);
        assert!(!wanted.is_empty());
        assert_eq!(got, wanted, "camera {camera:?}");
        if start.2 == 8 {
            assert!(found.faces.contains(&5), "the walk didn't go on into the side across the edge");
        }
    }
}
