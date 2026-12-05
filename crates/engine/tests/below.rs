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
    let faces = vec![
        vec![0, 2, 3, 1],
        vec![4, 5, 7, 6],
        vec![0, 1, 5, 4],
        vec![2, 6, 7, 3],
        vec![0, 4, 6, 2],
        vec![1, 3, 7, 5],
    ];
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
    let again =
        below(&mesh, &flat, &search, &world, [10.0, 20.0, -5.0], Some((0, IBig::from(500), IBig::from(530)))).unwrap();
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

#[test]
fn the_meshs_origin_from_the_anchor() {
    // World A's anchor is the mesh's (0.5, 0.5, 0), 1024 units a face, rho 1.5: the mesh's origin is 768 map units back
    // along x and y; world B's anchor (1020, 1030) of 2048: -1.5 times those
    let (positions, faces) = cube();
    let chart = Bilinear::new(&positions, &faces).unwrap();
    let flat = Chart::Flat(&chart);
    let a = World::new(IBig::from(1024), 1.5, 0, IBig::from(512), IBig::from(512));
    assert_eq!(a.origin(&flat).unwrap(), [-768.0, -768.0, 0.0]);
    let b = World::new(IBig::from(2048), 1.5, 0, IBig::from(1030), IBig::from(1020));
    assert_eq!(b.origin(&flat).unwrap(), [-1530.0, -1545.0, 0.0]);
}

#[test]
fn a_world_from_its_text() {
    let (_, faces) = cube();
    let mesh = Mesh::new(faces.clone(), vec![1.0; 6], vec![1.0; 6], vec![0.0; 6]).unwrap();
    // 10 levels of 2, the anchor inside face 0 at (512, 512): the add-on's World.text() of it
    let (levels, world) = World::from_text("10 2 0 200 200", 1.5, 2, &mesh).unwrap();
    assert_eq!(
        (levels, world.n.clone(), world.face, world.u.clone(), world.v.clone()),
        (10, IBig::from(1024), 0, IBig::from(512), IBig::from(512))
    );
    assert_eq!(world.rho, 1.5);
    // A corner's key: the first of its faces, as the mesh lists them (Mesh::params())
    let (_, corner) = World::from_text("1 0 7 0 0", 1.0, 2, &mesh).unwrap();
    let first = mesh.params(&eternal_return_engine::mesh::Key::Vertex(7), &IBig::from(2))[0].clone();
    assert_eq!((corner.face, corner.u.clone(), corner.v.clone()), first);
    for bad in ["", "x 2 0 1 1", "3 2 0 1", "3 5 0 1 1", "-1 2 0 0 0", "3 2 0 1 zz"] {
        assert!(World::from_text(bad, 1.0, 2, &mesh).is_none(), "{bad:?}");
    }
}

#[test]
fn records_placed_in_todays_map() {
    use eternal_return_engine::records::{Built, Records};
    let (positions, faces) = cube();
    let chart = Bilinear::new(&positions, &faces).unwrap();
    let flat = Chart::Flat(&chart);
    let mesh = Mesh::new(faces.clone(), vec![1.0; 6], vec![1.0; 6], vec![0.0; 6]).unwrap();
    // World A as in another_worlds_map_placed_in_this_one(), and B: 11 levels, its anchor at (1030, 1020) of face 0
    let (a, b) = ("10 2 0 200 200", "11 2 0 406 3fc");
    let built = |center: V3, camera: Option<V3>| Built {
        center,
        camera,
        window: 7.0,
        shown: 0.5,
        coarse: false,
        cover: false,
        empty: false,
        split_height: Some(3.0),
        holds: None,
        urgent: None,
        faces: 12,
    };
    let mut records = Records::default();
    let mut places = eternal_return_engine::below::Places::default();
    records.set_drawn(3, true, b, built([2.0, 4.0, 0.0], Some([0.0, 0.0, 2.0])));
    records.set_ready(4, a, built([1.0, 1.0, 1.0], None));
    let (_, here) = World::from_text(a, 1.5, 2, &mesh).unwrap();
    let (drawn, ready) = records.placed(&mut places, &mesh, &flat, 2, a, &here).unwrap();
    // B's map in A's: from (-3, 4.5, 0), half the size; A's own where it was
    let (d, has_object, record) = &drawn[0];
    assert_eq!(
        (*d, *has_object, record.center, record.camera, record.scale),
        (3, true, [-2.0, 6.5, 0.0], Some([-3.0, 4.5, 1.0]), 0.5)
    );
    assert_eq!(
        (record.window, record.shown, record.split_height, record.faces),
        (7.0, 0.5, Some(3.0), 12),
        "the rest as built"
    );
    assert_eq!((ready[0].0, ready[0].1.center, ready[0].1.camera, ready[0].1.scale), (4, [1.0, 1.0, 1.0], None, 1.0));
    // After a loop to B: A's map from (6, -9, 0), twice the size
    let (_, there) = World::from_text(b, 1.5, 2, &mesh).unwrap();
    let (drawn, ready) = records.placed(&mut places, &mesh, &flat, 2, b, &there).unwrap();
    assert_eq!((drawn[0].2.center, drawn[0].2.scale), ([2.0, 4.0, 0.0], 1.0));
    assert_eq!((ready[0].1.center, ready[0].1.scale), ([8.0, -7.0, 2.0], 2.0));
    records.forget_drawn(3);
    assert_eq!(records.counts(), (0, 1));
    // A world's text the mesh can't place: an error, not a record dropped
    records.set_drawn(5, false, "nonsense", built([0.0; 3], None));
    assert!(records.placed(&mut places, &mesh, &flat, 2, b, &there).is_err());
}

/// The polygons' area seen from above (the shoelace sum of each, its corners' x and y)
fn area_xy(cells: &[Vec<V3>]) -> f64 {
    cells
        .iter()
        .map(|p| {
            (0..p.len())
                .map(|i| p[i][0] * p[(i + 1) % p.len()][1] - p[(i + 1) % p.len()][0] * p[i][1])
                .sum::<f64>()
                .abs()
                / 2.0
        })
        .sum()
}

#[test]
fn a_face_about_the_camera() {
    // World A (anchor the bottom face's middle, 1024 units a face, rho 1.5): face 0 whole within a big cube, its corners
    // 768 map units from the anchor along x and y; within a cube of 10 about (1, 2, 0), its cells clipped to the 20 x 20
    // square, all of it
    let (positions, faces) = cube();
    let chart = Bilinear::new(&positions, &faces).unwrap();
    let flat = Chart::Flat(&chart);
    let a = World::new(IBig::from(1024), 1.5, 0, IBig::from(512), IBig::from(512));
    let whole = a.face_about(&flat, 0, 4, [0.0; 3], 1e4, 2).unwrap();
    assert_eq!(whole.len(), 1, "a face small against the reach is itself");
    let mut sorted: Vec<[i64; 3]> = whole[0].iter().map(|c| c.map(|x| x as i64)).collect();
    sorted.sort();
    assert_eq!(sorted, [[-768, -768, 0], [-768, 768, 0], [768, -768, 0], [768, 768, 0]]);
    let clipped = a.face_about(&flat, 0, 4, [1.0, 2.0, 0.0], 10.0, 2).unwrap();
    assert!(clipped.iter().flatten().all(|c| c[0].abs() <= 10.0 && c[1].abs() <= 10.0 && c[2] == 0.0), "{clipped:?}");
    assert!((area_xy(&clipped) - 400.0).abs() < 1e-9, "{}", area_xy(&clipped));
    // A side face (x = 1, 768 map units off along x) is wholly past the small cube: nothing
    assert!(a.face_about(&flat, 5, 4, [0.0; 3], 10.0, 2).unwrap().is_empty());
    // 3^700 units a face (its corners past a float's range): its cells about the camera, the same square
    let n = IBig::from(3).pow(700);
    let half = &n / IBig::from(2);
    let deep = World::new(n, 1.0, 0, half.clone(), half);
    let clipped = deep.face_about(&flat, 0, 4, [0.0; 3], 10.0, 3).unwrap();
    assert!(clipped.iter().flatten().all(|c| c[2].abs() < 1e-9), "{clipped:?}");
    assert!((area_xy(&clipped) - 400.0).abs() < 1e-6, "{}", area_xy(&clipped));
}

#[test]
fn a_bent_face_about_the_camera_deep_down() {
    // The bottom face bent (its corner (1, 1) raised 0.2: z = 0.2 x y on it) and the cube turned 30 degrees about z (a
    // bent face's sections along its own sides are straight, so one lined up with the axes clipped right anyway), 2^40
    // units a face, the camera 3 over its middle: its corners' polygon is ~10^10 units off the face there and missed
    // the cube (nothing drawn: the monkey's sky through the floor); its cells are the face, tilted 0.1 along its own x
    // and y, all of the 20 x 20 square
    let (c, s) = (30f64.to_radians().cos(), 30f64.to_radians().sin());
    let (mut positions, faces) = cube();
    positions[3][2] = 0.2;
    for p in positions.iter_mut() {
        *p = [c * p[0] - s * p[1], s * p[0] + c * p[1], p[2]];
    }
    let chart = Bilinear::new(&positions, &faces).unwrap();
    let flat = Chart::Flat(&chart);
    let n = IBig::from(2).pow(40);
    let half = &n / IBig::from(2);
    let deep = World::new(n, 1.0, 0, half.clone(), half);
    let cells = deep.face_about(&flat, 0, 4, [0.0, 0.0, 3.0], 10.0, 2).unwrap();
    assert!(!cells.is_empty(), "the face is there under the camera");
    for p in cells.iter().flatten() {
        let (x, y) = (c * p[0] + s * p[1], -s * p[0] + c * p[1]);
        assert!((p[2] + 3.0 - 0.1 * x - 0.1 * y).abs() < 1e-6, "off the face: {p:?}");
    }
    assert!((area_xy(&cells) - 400.0).abs() < 1e-6, "{}", area_xy(&cells));
}

#[test]
fn a_bent_face_smaller_than_the_reach_about_a_near_camera() {
    // The same bent face (z = 0.2 x y on it), 2^10 units a face, the camera 3 units over its middle, the reach 10^4:
    // a tenth of the reach across, the face was its four corners' polygon, drawn as two triangles whose fold is 51
    // units off it at the middle (a Penrose sphere's quads 3 to 13 levels down: the plain surface meters over the
    // design, the drone between the two). Its cells are split till each is no further off the face than a five
    // hundredth of how far it is from the camera: all of the face still, the cell under the camera within a
    // hundredth of a unit of it, a few thousand cells
    let (c, s) = (30f64.to_radians().cos(), 30f64.to_radians().sin());
    let (mut positions, faces) = cube();
    positions[3][2] = 0.2;
    for p in positions.iter_mut() {
        *p = [c * p[0] - s * p[1], s * p[0] + c * p[1], p[2]];
    }
    let chart = Bilinear::new(&positions, &faces).unwrap();
    let flat = Chart::Flat(&chart);
    let n = IBig::from(2).pow(10);
    let half = &n / IBig::from(2);
    let world = World::new(n, 1.0, 0, half.clone(), half);
    let cells = world.face_about(&flat, 0, 4, [0.0, 0.0, 3.0], 1e4, 2).unwrap();
    assert!((area_xy(&cells) - 1024.0 * 1024.0).abs() < 1e-3, "{}", area_xy(&cells));
    assert!(cells.len() > 16 && cells.len() < 5000, "{} cells", cells.len());
    let mut under = f64::INFINITY;
    for cell in &cells {
        assert_eq!(cell.len(), 4, "a cell within the reach is whole");
        let bend = (0..3).map(|a| (cell[0][a] + cell[2][a] - cell[1][a] - cell[3][a]).powi(2)).sum::<f64>().sqrt() / 4.0;
        let far = cell.iter().map(|p| (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt()).fold(0.0, f64::max);
        assert!(bend <= 0.002 * far, "a cell {bend} off the face, {far} away at most: {cell:?}");
        let (low, high) = cell.iter().fold(([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]), |(l, h), p| {
            ([l[0].min(p[0]), l[1].min(p[1])], [h[0].max(p[0]), h[1].max(p[1])])
        });
        if low[0] <= 0.0 && high[0] >= 0.0 && low[1] <= 0.0 && high[1] >= 0.0 {
            under = under.min(bend);
        }
    }
    assert!(under <= 0.01, "the cell under the camera is {under} off the face");
}
