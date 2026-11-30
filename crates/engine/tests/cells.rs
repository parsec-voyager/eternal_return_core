//! A cells map's cells near a point ([`eternal_return_engine::cells`]) on a flat unit cube, against every cell of every
//! face looked at one by one: the walk finds exactly the cells whose middle is within their radius of the window, in
//! the middle of a face and by an edge (where it goes on into the face across it). (On real maps it's held against the
//! add-on's own walk on recorded builds: its tools/checks/cells.py.)

use dashu::integer::IBig;
use eternal_return_engine::below::World;
use eternal_return_engine::cells::{Ask, SQUARE, cells};
use eternal_return_engine::chart::{Bilinear, Chart, V3};
use eternal_return_engine::mesh::Mesh;

fn cube() -> (Vec<V3>, Vec<Vec<usize>>) {
    let positions = (0..8).map(|v| [(v & 1) as f64, ((v >> 1) & 1) as f64, ((v >> 2) & 1) as f64]).collect();
    let faces = vec![vec![0, 2, 3, 1], vec![4, 5, 7, 6], vec![0, 1, 5, 4], vec![2, 6, 7, 3], vec![0, 4, 6, 2], vec![1, 3, 7, 5]];
    (positions, faces)
}

/// Face f's point at (u, v): the bilinear patch from its corner 0 (u toward corner 1, v toward corner 3)
fn point(positions: &[V3], face: &[usize], u: f64, v: f64) -> V3 {
    let [a, b, c, d] = [0, 1, 2, 3].map(|k| positions[face[k]]);
    [0, 1, 2].map(|k| a[k] * (1.0 - u) * (1.0 - v) + b[k] * u * (1.0 - v) + c[k] * u * v + d[k] * (1.0 - u) * v)
}

/// Every cell of every face (M across) whose middle is within its radius of the window round center (map units:
/// the mesh's from the anchor's point, times N), as (face, I, J)
fn brute_force(positions: &[V3], faces: &[Vec<usize>], m: usize, n: f64, anchor: V3, center: V3, window: f64) -> Vec<(i64, i64, i64)> {
    let mut out = Vec::new();
    for (f, face) in faces.iter().enumerate() {
        for x in 0..m {
            for y in 0..m {
                let corners = [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)].map(|(i, j)| {
                    let p = point(positions, face, i as f64 / m as f64, j as f64 / m as f64);
                    [0, 1, 2].map(|k| (p[k] - anchor[k]) * n - center[k])
                });
                let middle = [0, 1, 2].map(|k| corners.iter().map(|c| c[k]).sum::<f64>() / 4.0);
                let length = |p: V3| (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
                let radius = corners.iter().map(|c| length([c[0] - middle[0], c[1] - middle[1], c[2] - middle[2]])).fold(0.0, f64::max);
                // (A hair of slack either way: the walk's places come from the chart's steps, not these)
                if length(middle) - radius <= window + 1e-9 {
                    out.push((f as i64, x as i64, y as i64));
                }
            }
        }
    }
    out.sort();
    out
}

#[test]
fn a_cubes_cells_near_a_point() {
    let (positions, faces) = cube();
    let chart = Bilinear::new(&positions, &faces).unwrap();
    let mesh = Mesh::new(faces.clone(), vec![1.0; 6], vec![1.0; 6], vec![0.0; 6]).unwrap();
    let flat = Chart::Flat(&chart);
    // The anchor: face 0's middle, 1024 units across a face, a map unit a unit; level M = 8 cells across a face, a
    // cell 128 map units
    let world = World::new(IBig::from(1024), 1.0, 0, IBig::from(512), IBig::from(512));
    let anchor = [0.5, 0.5, 0.0];
    let m = IBig::from(8);
    let ask = |center: V3, window: f64, start: (usize, i64, i64)| Ask {
        m: &m,
        scale: 128.0,
        center,
        window,
        cap: 1024,
        start: (start.0, IBig::from(start.1), IBig::from(start.2)),
    };

    // At the face's middle: 32 cells round it on face 0 alone, its root there
    let found = cells(&mesh, &flat, &world, &ask([0.0; 3], 300.0, (0, 4, 4))).unwrap();
    assert_eq!(found.roots.len(), 1);
    assert_eq!((found.roots[0].face, found.roots[0].place), (0, [0.0; 3]));
    let mut got: Vec<(i64, i64, i64)> = (0..found.face.len())
        .map(|c| {
            let root = found.roots.iter().find(|r| r.face as i64 == found.face[c]).unwrap();
            let (i, j) = (i64::try_from(&root.i).unwrap(), i64::try_from(&root.j).unwrap());
            (found.face[c], i + found.coef[c][0], j + found.coef[c][1])
        })
        .collect();
    got.sort();
    assert_eq!(got.len(), 32);
    assert_eq!(got, brute_force(&positions, &faces, 8, 1024.0, anchor, [0.0; 3], 300.0));
    assert!(found.kind.iter().all(|&k| k == SQUARE));

    // By the edge x = 1 (face 0's v = 1): on into face 5, the cube's side there, and the same cells as one by one
    let center = [448.0, 0.0, 0.0];
    let found = cells(&mesh, &flat, &world, &ask(center, 200.0, (0, 4, 8))).unwrap();
    assert!(found.roots.iter().any(|r| r.face == 5), "{:?}", found.roots);
    let mut got: Vec<(i64, i64, i64)> = (0..found.face.len())
        .map(|c| {
            let root = found.roots.iter().find(|r| r.face as i64 == found.face[c]).unwrap();
            let (i, j) = (i64::try_from(&root.i).unwrap(), i64::try_from(&root.j).unwrap());
            (found.face[c], i + found.coef[c][0], j + found.coef[c][1])
        })
        .collect();
    got.sort();
    let wanted = brute_force(&positions, &faces, 8, 1024.0, anchor, center, 200.0);
    assert!(wanted.iter().any(|c| c.0 == 5));
    assert_eq!(got, wanted);
}
