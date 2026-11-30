//! The 3D frames' pieces laid out ([`eternal_return_engine::layout`]) where the answer is known: a flat grid's posts
//! upright and square, its beams along their edges standing on their posts; a post stretched to a floor that falls
//! away; a beam whose ends' normals are folded back; a post with no first neighbor. (On real lattices it's held
//! against the add-on's own numpy on recorded maps: its tools/checks/lay_out.py.)

use eternal_return_engine::chart::V3;
use eternal_return_engine::layout::{Solids, edge_frame, foot_stretch, lay_out, perpendicular};

const SOLIDS: Solids = Solids { vertex_top: 2.0, vertex_low: -0.25, vertex_plan: 0.5, edge_top: 1.5, meet: 0.75 };

fn close(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-12)
}

/// A lattice as lay_out() takes it: points, normals, inner rows, neighbors and edges
type Lattice = (Vec<V3>, Vec<V3>, Vec<usize>, Vec<i64>, Vec<[usize; 2]>);

/// A flat n x n grid of points a unit apart on z = 0, normals up, each point's neighbors along +x, +y, -x, -y (-1
/// off the grid), the inner points those not on its rim, and the edges between inner points
fn grid(n: usize) -> Lattice {
    let at = |i: usize, j: usize| i * n + j;
    let points = (0..n * n).map(|r| [(r / n) as f64, (r % n) as f64, 0.0]).collect();
    let normals = vec![[0.0, 0.0, 1.0]; n * n];
    let mut neighbors = Vec::new();
    for i in 0..n {
        for j in 0..n {
            for (di, dj) in [(1i64, 0i64), (0, 1), (-1, 0), (0, -1)] {
                let (a, b) = (i as i64 + di, j as i64 + dj);
                neighbors.push(if a < 0 || b < 0 || a >= n as i64 || b >= n as i64 { -1 } else { at(a as usize, b as usize) as i64 });
            }
        }
    }
    let inner: Vec<usize> = (1..n - 1).flat_map(|i| (1..n - 1).map(move |j| at(i, j))).collect();
    let mut edges = Vec::new();
    for &r in &inner {
        for &s in &[r + n, r + 1] {
            if inner.contains(&s) {
                edges.push([r, s]);
            }
        }
    }
    (points, normals, inner, neighbors, edges)
}

#[test]
fn a_flat_grids_pieces_are_square_and_upright() {
    let (points, normals, inner, neighbors, edges) = grid(5);
    let found = lay_out(&points, &normals, &inner, &neighbors, 4, &edges, 12, None, &SOLIDS).unwrap();
    assert_eq!(found.sizes.len(), 9);
    assert_eq!(inner[found.middle], 12);
    for (t, &r) in inner.iter().enumerate() {
        assert!((found.sizes[t] - 1.0).abs() < 1e-12);
        // x toward the first neighbor (+x), y across, z up: the identity, as columns
        assert!(close(&found.frames[t], &[1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]), "{:?}", found.frames[t]);
        assert!(close(&found.places[t], &points[r]));
    }
    assert_eq!(found.edge_frames.len(), edges.len());
    for (e, &[i, j]) in edges.iter().enumerate() {
        // Along its edge, a unit long; its ends' posts a unit (scales 1), standing on them: placed at its start
        let along: V3 = [points[j][0] - points[i][0], points[j][1] - points[i][1], 0.0];
        let frame = found.edge_frames[e];
        assert!(close(&[frame[0], frame[3], frame[6]], &along));
        assert!(close(&[frame[2], frame[5], frame[8]], &[0.0, 0.0, 1.0]));
        assert!(close(&found.edge_scales[e], &[1.0, 1.0]));
        assert!(close(&found.edge_places[e], &points[i]));
        assert!((found.edge_lengths[e] - 1.0).abs() < 1e-12);
        assert!(close(&found.edge_ups[e], &[0.0, 0.0, 1.0]));
        assert!((found.edge_tops[e] - SOLIDS.edge_top).abs() < 1e-12);
    }
}

#[test]
fn posts_stretch_down_to_a_floor_that_falls_away() {
    // Flat: the foot reaches the floor already
    assert_eq!(foot_stretch(&SOLIDS, 0.0), 1.0);
    // Steep: the foot must reach plan x slope x 1.1 down, from a piece 2.25 high
    let slope = 2.0;
    let foot = -SOLIDS.vertex_plan * slope * 1.1;
    let stretch = foot_stretch(&SOLIDS, slope);
    assert!((stretch - (SOLIDS.vertex_top - foot) / (SOLIDS.vertex_top - SOLIDS.vertex_low)).abs() < 1e-12);
    let (points, normals, inner, neighbors, edges) = grid(3);
    let slopes = vec![slope; 9];
    let found = lay_out(&points, &normals, &inner, &neighbors, 4, &edges, 4, Some(&slopes), &SOLIDS).unwrap();
    // z scaled by the stretch about the top: the place moved down by (stretch - 1) top size
    assert!((found.frames[0][8] - stretch).abs() < 1e-12);
    assert!((found.places[0][2] - (1.0 - stretch) * SOLIDS.vertex_top).abs() < 1e-12);
}

#[test]
fn a_beam_over_a_fold_stands_on_its_first_end() {
    // Normals folded back (opposite): no lean, z its first end's normal made perpendicular to the edge
    let (frame, place, length) = edge_frame([0.0; 3], [2.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0], 0.75, [0.5, 0.5]);
    assert!((length - 2.0).abs() < 1e-12);
    assert!(close(&place, &[0.0; 3]));
    assert!(close(&[frame[0], frame[3], frame[6]], &[1.0, 0.0, 0.0]));
    assert!(close(&[frame[2], frame[5], frame[8]], &[0.0, 0.0, 0.5]));
    // A post whose neighbor is straight up its normal: x the coordinate axis furthest from it
    assert!(close(&perpendicular([0.0, 0.0, 3.0], [0.0, 0.0, 1.0]), &[1.0, 0.0, 0.0]));
}

#[test]
fn a_post_with_no_first_neighbor_turns_toward_the_last_point() {
    // As numpy indexes -1: the last point
    let points = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    let normals = vec![[0.0, 0.0, 1.0]; 3];
    let neighbors = vec![-1, 1, -1, 0, -1, -1, 0, -1, -1];
    let found = lay_out(&points, &normals, &[0], &neighbors, 3, &[], 0, None, &SOLIDS).unwrap();
    assert!(close(&[found.frames[0][0], found.frames[0][3], found.frames[0][6]], &[0.0, 1.0, 0.0]));
    // Its size: the mean distance to the neighbors it has
    assert!((found.sizes[0] - 1.0).abs() < 1e-12);
    assert!(lay_out(&points, &normals, &[0], &neighbors, 3, &[], 1, None, &SOLIDS).is_err());
}
