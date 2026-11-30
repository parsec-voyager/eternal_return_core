//! A mesh's lattice ([`eternal_return_engine::mesh`]) on closed meshes of quads and of triangles with flat faces:
//! every point's key the same from every face it's on, neighbors that are what they say, as many points as Euler's
//! formula says, and the walk near a point finding exactly the points a search of every face finds within its reach.
//! (On smooth charts it's held against the add-on's own walk on recorded maps: its tools/checks/mesh_lattice.py.)

use dashu::integer::IBig;
use eternal_return_engine::chart::{Bilinear, Chart, V3};
use eternal_return_engine::mesh::{Key, Mesh};
use std::collections::HashSet;

/// A unit cube's corners (vertex x + 2 y + 4 z) and faces, each in its loop's order
fn cube() -> (Vec<V3>, Vec<Vec<usize>>) {
    let positions = (0..8).map(|v| [(v & 1) as f64, ((v >> 1) & 1) as f64, ((v >> 2) & 1) as f64]).collect();
    let faces = vec![vec![0, 2, 3, 1], vec![4, 5, 7, 6], vec![0, 1, 5, 4], vec![2, 6, 7, 3], vec![0, 4, 6, 2], vec![1, 3, 7, 5]];
    (positions, faces)
}

/// An octahedron's corners and faces
fn octahedron() -> (Vec<V3>, Vec<Vec<usize>>) {
    let positions = vec![[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0]];
    let faces = vec![
        vec![0, 2, 4], vec![2, 1, 4], vec![1, 3, 4], vec![3, 0, 4], vec![2, 0, 5], vec![1, 2, 5], vec![3, 1, 5], vec![0, 3, 5],
    ];
    (positions, faces)
}

/// The mesh with each face's bounds from its chart: its Jacobian's least and most stretch (a flat face's are its
/// sides' lengths, bent nowhere)
fn mesh_of(positions: &[V3], faces: &[Vec<usize>]) -> Mesh {
    let length = |a: usize, b: usize| {
        let (p, q) = (positions[a], positions[b]);
        ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
    };
    let (mut lo, mut hi) = (Vec::new(), Vec::new());
    for f in faces {
        let (a, b) = (length(f[0], f[1]), length(f[0], f[f.len() - 1]));
        // (A right isoceles triangle's legs; an equilateral one's Jacobian stretches its legs' length and less)
        lo.push(a.min(b) * if f.len() == 3 { 0.5 } else { 1.0 });
        hi.push(a.max(b) * if f.len() == 3 { 2.0 } else { 1.0 });
    }
    Mesh::new(faces.to_vec(), lo, hi, vec![0.0; faces.len()]).unwrap()
}

/// Every lattice point of every face at a level of m cells across, with its face and (I, J)
fn every_point(faces: &[Vec<usize>], m: i64) -> Vec<(usize, i64, i64)> {
    let mut out = Vec::new();
    for (f, corners) in faces.iter().enumerate() {
        for i in 0..=m {
            for j in 0..=m {
                if corners.len() == 4 || i + j <= m {
                    out.push((f, i, j));
                }
            }
        }
    }
    out
}

#[test]
fn keys_are_the_same_from_every_face_and_as_many_as_euler_says() {
    for (name, (positions, faces), per) in [("cube", cube(), 6), ("octahedron", octahedron(), 4)] {
        let mesh = mesh_of(&positions, &faces);
        for m in [1i64, 2, 5, 8] {
            let big = IBig::from(m);
            let mut keys = HashSet::new();
            for (f, i, j) in every_point(&faces, m) {
                let key = mesh.key(f, &IBig::from(i), &IBig::from(j), &big);
                // Each of the faces it's on has it at its own (I, J), and gives it the same key there
                let params = mesh.params(&key, &big);
                assert!(params.contains(&(f, IBig::from(i), IBig::from(j))), "{name}: {key:?} isn't at face {f} ({i}, {j})");
                for (g, gi, gj) in params {
                    assert_eq!(mesh.key(g, &gi, &gj, &big), key, "{name}: face {g} ({gi}, {gj})");
                }
                keys.insert(key);
            }
            // A closed mesh's points: V - E + F = 2 for its cells, so M^2 F' / 2 + 2 points for F' quads or triangles
            assert_eq!(keys.len() as i64, per * m * m + 2, "{name} at {m} cells across");
        }
    }
}

#[test]
fn neighbors_are_a_step_away_on_a_face_both_are_on() {
    for (positions, faces) in [cube(), octahedron()] {
        let mesh = mesh_of(&positions, &faces);
        let m = IBig::from(6);
        for (f, i, j) in every_point(&faces, 6) {
            let key = mesh.key(f, &IBig::from(i), &IBig::from(j), &m);
            let neighbors = mesh.neighbors(&key, &m);
            assert!(!neighbors.is_empty());
            for (nb, g, here, there) in neighbors {
                assert_eq!(mesh.key(g, &here.0, &here.1, &m), key);
                assert_eq!(mesh.key(g, &there.0, &there.1, &m), nb);
                let (di, dj) = (&there.0 - &here.0, &there.1 - &here.1);
                let steps = [(1, 0), (0, 1), (-1, 0), (0, -1), (-1, 1), (1, -1)];
                assert!(steps.iter().any(|&(a, b)| di == IBig::from(a) && dj == IBig::from(b)), "{key:?} to {nb:?}");
            }
        }
        for f in 0..faces.len() {
            for s in 0..faces[f].len() {
                let g = mesh.across(f, s).expect("a closed mesh");
                assert!((0..faces[g].len()).any(|t| mesh.across(g, t) == Some(f)));
            }
        }
    }
}

#[test]
fn the_walk_finds_every_point_within_its_reach() {
    for (name, (positions, faces), m, center, radius) in [
        ("cube", cube(), 16i64, (0usize, 2i64, 3i64), 4.0),
        ("cube, far", cube(), 16, (2, 8, 8), 11.0),
        ("octahedron", octahedron(), 20, (0, 3, 4), 5.0),
    ] {
        let mesh = mesh_of(&positions, &faces);
        let chart = Bilinear::new(&positions, &faces).unwrap();
        let big = IBig::from(m);
        let center_key = mesh.key(center.0, &IBig::from(center.1), &IBig::from(center.2), &big);
        let near = mesh.near(&Chart::Flat(&chart), &big, &center_key, radius).unwrap();
        assert_eq!(near.key(near.center_row), center_key, "{name}");
        // Every point's place from the center (the level's units: the mesh's times M), from its own face
        let place = |(f, i, j): (usize, i64, i64)| -> V3 {
            let p = chart.point(f, i as f64 / m as f64, j as f64 / m as f64);
            let c = chart.point(center.0, center.1 as f64 / m as f64, center.2 as f64 / m as f64);
            [(p[0] - c[0]) * m as f64, (p[1] - c[1]) * m as f64, (p[2] - c[2]) * m as f64]
        };
        let norm = |p: V3| (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
        let found: HashSet<Key> = (0..near.points.len()).map(|row| near.key(row)).collect();
        assert_eq!(found.len(), near.points.len(), "{name}: a point twice");
        // Its reach: radius times the mean step from the center, and twice the most a step stretches
        let step = mesh
            .neighbors(&center_key, &big)
            .iter()
            .map(|(nb, ..)| {
                let (f, i, j) = mesh.params(nb, &big)[0].clone();
                norm(place((f, i64::try_from(i).unwrap(), i64::try_from(j).unwrap())))
            })
            .sum::<f64>()
            / mesh.neighbors(&center_key, &big).len() as f64;
        let most = if faces[0].len() == 3 { 2.0 * 2f64.sqrt() } else { 1.0 };
        let (r_in, r_out) = (radius * step, radius * step + 2.0 * most);
        for (row, p) in near.places.iter().enumerate() {
            let key = near.key(row);
            let (f, i, j) = mesh.params(&key, &big)[0].clone();
            let own = place((f, i64::try_from(i).unwrap(), i64::try_from(j).unwrap()));
            assert!(norm([p[0] - own[0], p[1] - own[1], p[2] - own[2]]) < 1e-9, "{name}: {key:?} at {p:?}, {own:?}");
            assert!(norm(*p) <= r_out + 1e-9, "{name}: {key:?} past the reach");
            if (norm(*p) - r_in).abs() > 1e-9 {
                // (Right at the reach, the walk's own rounding of it decides)
                assert_eq!(near.inner[row], norm(*p) <= r_in, "{name}: {key:?}");
            }
        }
        for point in every_point(&faces, m) {
            let key = mesh.key(point.0, &IBig::from(point.1), &IBig::from(point.2), &big);
            if norm(place(point)) < r_out - 1e-9 {
                assert!(found.contains(&key), "{name}: {key:?} within reach, not found");
            }
        }
        // Edges join inner points a step apart, the smaller key first, each once
        let mut seen = HashSet::new();
        for [a, b] in &near.edges {
            let (a, b) = (*a as usize, *b as usize);
            assert!(near.inner[a] && near.inner[b]);
            assert!(near.key(a) < near.key(b));
            assert!(seen.insert((a, b)), "{name}: an edge twice");
            let row = &near.neighbors[a * near.width..(a + 1) * near.width];
            assert!(row.contains(&(b as i64)), "{name}: an edge between points that aren't neighbors");
        }
        assert!(!near.edges.is_empty());
    }
}
