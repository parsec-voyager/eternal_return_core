//! A giant level's pieces on a mesh's lattice ([`eternal_return_engine::giant`]) on a flat unit cube, a level of one
//! cell a face (its lattice points the cube's corners): a vertex piece on a corner and its three neighbors, and an edge
//! piece along a side, with what they stand on worked out by hand as the add-on's piece_stand() does (the corners'
//! offsets, the mean of three faces' normals, the corner's slope and so the piece's stretch, the edge's ends' scales,
//! the camera exactly from the piece's first point), must come out as the pieces themselves given that. (On real maps
//! it's held against the add-on's own on recorded builds: tools/checks/replay_builds.py, surface.levels_pieces.)

use dashu::integer::IBig;
use dashu::rational::RBig;
use eternal_return_engine::below::World;
use eternal_return_engine::chart::{Bilinear, Chart, V3};
use eternal_return_engine::giant::{Asked, giant_level};
use eternal_return_engine::layout::{Solids, foot_stretch};
use eternal_return_engine::mesh::{Key, Mesh};
use eternal_return_engine::pieces::{self, Cameras, Given, Kind, Prism, Shape};
use serde_json::Value;

fn cube() -> (Vec<V3>, Vec<Vec<usize>>) {
    let positions = (0..8).map(|v| [(v & 1) as f64, ((v >> 1) & 1) as f64, ((v >> 2) & 1) as f64]).collect();
    let faces = vec![vec![0, 2, 3, 1], vec![4, 5, 7, 6], vec![0, 1, 5, 4], vec![2, 6, 7, 3], vec![0, 4, 6, 2], vec![1, 3, 7, 5]];
    (positions, faces)
}

/// The first shape of the giant pieces' vectors (vectors/engine/pieces.json)
fn shape() -> Shape {
    let path = format!("{}/../../vectors/engine/pieces.json", env!("CARGO_MANIFEST_DIR"));
    let whole: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let value = &whole["cases"][0]["shape"];
    let float = |v: &Value| f64::from_bits(v.as_u64().unwrap());
    let floats = |v: &Value| v.as_array().unwrap().iter().map(float).collect::<Vec<f64>>();
    let mut shape = Shape { meet: float(&value["meet"]), top: float(&value["top"]), kinds: [Kind::default(), Kind::default()] };
    for face in value["faces"].as_array().unwrap() {
        let kind = &mut shape.kinds[face[0].as_u64().unwrap() as usize];
        kind.index.push(face[1].as_i64().unwrap());
        kind.faces.push(floats(&face[2]).chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect());
    }
    for prism in value["prisms"].as_array().unwrap() {
        let (a, b) = (prism[1].as_u64().unwrap() as usize, prism[2].as_u64().unwrap() as usize);
        shape.kinds[prism[0].as_u64().unwrap() as usize].prisms.push(Prism {
            a,
            b,
            k: 3 - a - b,
            polygon: floats(&prism[3]).chunks_exact(2).map(|p| [p[0], p[1]]).collect(),
            low: float(&prism[4]),
            high: float(&prism[5]),
        });
    }
    shape
}

#[test]
fn a_cubes_giant_pieces_stand_as_worked_out_by_hand() {
    let (positions, faces) = cube();
    let chart = Bilinear::new(&positions, &faces).unwrap();
    let mesh = Mesh::new(faces.clone(), vec![1.0; 6], vec![1.0; 6], vec![0.0; 6]).unwrap();
    let flat = Chart::Flat(&chart);
    let n = IBig::from(1024);
    let world = World::new(n.clone(), 1.0, 0, IBig::from(512), IBig::from(512));
    let m = IBig::ONE;
    let shape = shape();
    let foot = Solids { vertex_top: 1.0, vertex_low: -0.5, vertex_plan: 0.5, edge_top: 0.0, meet: 0.0 };

    // A vertex piece on corner 0 (its keys: it, then its neighbors as the mesh lists them), an edge piece on the side
    // from corner 0 to corner 1
    let neighbors: Vec<Key> = mesh.neighbors(&Key::Vertex(0), &m).into_iter().map(|(key, ..)| key).collect();
    let mut vertex_keys = vec![Key::Vertex(0)];
    vertex_keys.extend(neighbors.iter().cloned());
    let asked_pieces = vec![(0i64, vertex_keys.clone()), (1i64, vec![Key::Vertex(0), Key::Vertex(1)])];
    let camera = [100.0, -300.0, -200.0];
    let window = 2000.0;
    let found = giant_level(&mesh, &flat, &world, &shape, &Asked { m: &m, pieces: &asked_pieces, camera, foot: &foot, window, float_within: 0.0 }).unwrap();
    assert!(!found.sizes.is_empty());

    // By hand: a corner's place is its position (one cell a face: the level's units are the mesh's)
    let corner = |key: &Key| match key {
        Key::Vertex(v) => positions[*v],
        _ => panic!("a corner key expected"),
    };
    // Each corner's faces' normals point out: its mean the corner's diagonal, out of the cube
    let normal = |key: &Key| {
        let p = corner(key);
        let x = 1.0 / 3f64.sqrt();
        [if p[0] > 0.5 { x } else { -x }, if p[1] > 0.5 { x } else { -x }, if p[2] > 0.5 { x } else { -x }]
    };
    let (mut points, mut normals) = (Vec::new(), Vec::new());
    for keys in [&vertex_keys, &vec![Key::Vertex(0), Key::Vertex(1)]] {
        let first = corner(&keys[0]);
        for key in keys {
            let p = corner(key);
            points.extend_from_slice(&[p[0] - first[0], p[1] - first[1], p[2] - first[2]]);
            normals.extend_from_slice(&normal(key));
        }
    }
    // The corner's faces are each tilted from its normal by the angle whose cosine is 1 / sqrt(3)
    let c = {
        let (mean, face) = (normal(&Key::Vertex(0)), [0.0, 0.0, -1.0]);
        (mean[0] * face[0] + mean[1] * face[1]) + mean[2] * face[2]
    };
    let slope = (1.0 - c * c).max(0.0).sqrt() / c.max(0.2);
    let stretch = vec![foot_stretch(&foot, slope), f64::NAN];
    assert!(stretch[0] > 1.0);
    // A corner's size is its mean distance to its three neighbors, one cell each: the edge's ends' scales are 1
    let scales = vec![0.0, 0.0, 1.0, 1.0];
    // The camera exactly: the anchor's point (face 0's middle) plus its offset over N, from each piece's first corner
    let anchor = [RBig::from(1) / RBig::from(2), RBig::from(1) / RBig::from(2), RBig::ZERO];
    let at = |x: f64| RBig::try_from(x).unwrap() / RBig::from(n.clone());
    let exact_camera: Vec<RBig> = (0..3).map(|k| &anchor[k] + at(camera[k])).collect();
    let relative: Vec<[RBig; 3]> = vec![
        [0, 1, 2].map(|k| exact_camera[k].clone()),
        [0, 1, 2].map(|k| exact_camera[k].clone()),
    ];
    let (kind, counts) = (vec![0, 1], vec![vertex_keys.len() as i64, 2]);
    let given = Given { kind: &kind, counts: &counts, points: &points, normals: &normals, stretch: &stretch, scales: &scales };
    let wanted = pieces::giant_pieces(&shape, &given, &Cameras::Exact { relative: &relative, unit: &RBig::ONE, rho: 1.0, n: &n }, window).unwrap();
    assert_eq!(found, wanted);
}

#[test]
fn pieces_in_floats_where_they_hold_come_out_as_worked_out_exactly() {
    // The cube's level as above, asked with the pieces allowed in floats when they'd be no further off than
    // float_within: here (N = 1024 map units a level unit, the camera a few hundred units out) float64 puts them some
    // 1e-11 off, so with 1e-6 they're in floats: the same faces of the same pieces, their corners within a hair of the
    // exact ones; with 1e-12 they aren't, and come out exactly as with none
    let (positions, faces) = cube();
    let chart = Bilinear::new(&positions, &faces).unwrap();
    let mesh = Mesh::new(faces.clone(), vec![1.0; 6], vec![1.0; 6], vec![0.0; 6]).unwrap();
    let flat = Chart::Flat(&chart);
    let world = World::new(IBig::from(1024), 1.0, 0, IBig::from(512), IBig::from(512));
    let m = IBig::ONE;
    let shape = shape();
    let foot = Solids { vertex_top: 1.0, vertex_low: -0.5, vertex_plan: 0.5, edge_top: 0.0, meet: 0.0 };
    let neighbors: Vec<Key> = mesh.neighbors(&Key::Vertex(0), &m).into_iter().map(|(key, ..)| key).collect();
    let mut vertex_keys = vec![Key::Vertex(0)];
    vertex_keys.extend(neighbors);
    let asked_pieces = vec![(0i64, vertex_keys), (1i64, vec![Key::Vertex(0), Key::Vertex(1)]), (1i64, vec![Key::Vertex(1), Key::Vertex(3)])];
    let window = 2000.0;
    for camera in [[100.0, -300.0, -200.0], [512.0, 512.0, 40.0], [-700.0, 260.0, 900.0]] {
        let asked = |float_within: f64| Asked { m: &m, pieces: &asked_pieces, camera, foot: &foot, window, float_within };
        let exactly = giant_level(&mesh, &flat, &world, &shape, &asked(0.0)).unwrap();
        assert!(!exactly.sizes.is_empty(), "the camera at {camera:?} sees some faces");
        let floats = giant_level(&mesh, &flat, &world, &shape, &asked(1e-6)).unwrap();
        assert_eq!((&floats.sizes, &floats.index, &floats.row), (&exactly.sizes, &exactly.index, &exactly.row), "the same faces at {camera:?}");
        let most = exactly.corners.iter().zip(&floats.corners).fold(0.0f64, |most, (a, b)| most.max((a - b).abs()));
        assert!(most <= 1e-9 * window, "corners {most:e} apart at {camera:?}");
        assert_eq!(giant_level(&mesh, &flat, &world, &shape, &asked(1e-12)).unwrap(), exactly, "too fine for floats at {camera:?}");
    }
}
