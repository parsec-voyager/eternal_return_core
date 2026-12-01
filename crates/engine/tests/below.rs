//! The point below ([`eternal_return_engine::below`]) on a flat unit cube, where it's known: under a face, its foot
//! straight up and its height the distance; far off, found by the search of every face and on the face it's over;
//! walked from a start, the same. (On real maps it's held against the add-on's own walk on recorded worlds: its
//! tools/checks/below.py.)

use dashu::integer::IBig;
use eternal_return_engine::below::{Search, World, below};
use eternal_return_engine::chart::{Bilinear, Chart, V3};
use eternal_return_engine::mesh::Mesh;

fn cube() -> (Vec<V3>, Vec<Vec<usize>>) {
    let positions = (0..8).map(|v| [(v & 1) as f64, ((v >> 1) & 1) as f64, ((v >> 2) & 1) as f64]).collect();
    // Each face's loop turned so its normal (its patch's u x v) points out
    let faces = vec![vec![0, 2, 3, 1], vec![4, 5, 7, 6], vec![0, 1, 5, 4], vec![2, 6, 7, 3], vec![0, 4, 6, 2], vec![1, 3, 7, 5]];
    (positions, faces)
}

fn close(a: V3, b: V3, tolerance: f64) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() <= tolerance)
}

#[test]
fn the_point_below_on_a_cube() {
    let (positions, faces) = cube();
    let chart = Bilinear::new(&positions, &faces).unwrap();
    let mesh = Mesh::new(faces.clone(), vec![1.0; 6], vec![1.0; 6], vec![0.0; 6]).unwrap();
    let middle = faces
        .iter()
        .map(|f| {
            let mut m = [0.0; 3];
            for &v in f {
                for k in 0..3 {
                    m[k] += positions[v][k] / f.len() as f64;
                }
            }
            m
        })
        .collect();
    let search = Search { middle, radius: vec![0.5f64.sqrt(); 6], order: 0, patches: None };
    let n = IBig::from(1024);
    // The anchor: face 0's middle (the bottom, z = 0), 1024 cells across a face: a unit of map is a cell
    let world = World::new(n.clone(), 1.0, 0, IBig::from(512), IBig::from(512));
    let flat = Chart::Flat(&chart);

    // Under the bottom face (its normal down): the foot straight up from it, the height its distance
    let found = below(&mesh, &flat, &search, &world, [10.0, 20.0, -5.0], None).unwrap();
    assert_eq!(found.face, 0);
    assert!(close(found.foot, [10.0, 20.0, 0.0], 1e-9), "{:?}", found.foot);
    assert!((found.height - 5.0).abs() < 1e-9);
    assert!(close(found.normal.unwrap(), [0.0, 0.0, -1.0], 1e-12));
    // The same walked from a start nearby
    let again = below(&mesh, &flat, &search, &world, [10.0, 20.0, -5.0], Some((0, IBig::from(500), IBig::from(530)))).unwrap();
    assert_eq!(again.face, 0);
    assert!(close(again.foot, found.foot, 1e-9) && (again.height - found.height).abs() < 1e-9);

    // Off the side x = 1, a fifth of a face out (the mesh's (1.2, 0.5, 0.5)): far from the anchor, so found by the
    // search of every face; on face 5, the foot the side's middle
    let p = [1.2 * 1024.0 - 512.0, 0.0, 512.0];
    let found = below(&mesh, &flat, &search, &world, p, None).unwrap();
    assert_eq!(found.face, 5);
    assert!(close(found.foot, [512.0, 0.0, 512.0], 1e-6), "{:?}", found.foot);
    assert!((found.height - 0.2 * 1024.0).abs() < 1e-6, "{}", found.height);
    assert!(close(found.normal.unwrap(), [1.0, 0.0, 0.0], 1e-12));

    // Just past the bottom face's edge x = 1, near the anchor's reach: walked across from the anchor's face
    let world_small = World::new(IBig::from(4), 1.0, 0, IBig::from(2), IBig::from(2));
    let found = below(&mesh, &flat, &search, &world_small, [2.5, 0.0, 0.5], None).unwrap();
    assert_eq!(found.face, 5, "{found:?}");
    assert!((found.height - 0.5).abs() < 1e-9);
}

#[test]
fn another_worlds_map_placed_in_this_one() {
    // On the flat unit cube: world A 1024 units a face (10 levels of 2), its anchor face 0's middle; world B 2048 (11
    // levels), its anchor face 0's (1030, 1020). Face 0 runs (v, u, 0) (its corners 0, 2, 3, 1), so B's anchor is at
    // (1020 / 2048, 1030 / 2048, 0): from A's, (-2, 3, 0) units of A's; and B's map units are half A's
    let (positions, faces) = cube();
    let chart = Bilinear::new(&positions, &faces).unwrap();
    let flat = Chart::Flat(&chart);
    let a = World::new(IBig::from(1024), 1.5, 0, IBig::from(512), IBig::from(512));
    let b = World::new(IBig::from(2048), 1.5, 0, IBig::from(1030), IBig::from(1020));
    let (offset, scale) = a.place_of(&flat, &b, 2, 10, 11).unwrap();
    assert_eq!((offset, scale), ([-3.0, 4.5, 0.0], 0.5), "rho 1.5 times (-2, 3, 0)");
    // And A's in B's: the other way round, twice as big, from B's anchor (2048 units a face)
    let (offset, scale) = b.place_of(&flat, &a, 2, 11, 10).unwrap();
    assert_eq!((offset, scale), ([6.0, -9.0, 0.0], 2.0));
}
