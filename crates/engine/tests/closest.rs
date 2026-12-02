//! The point of a set of triangles nearest a point ([`eternal_return_engine::closest`]): against every triangle tried
//! one by one, and by hand on a square.

use eternal_return_engine::closest::{Triangles, nearest_on_triangle, ray_triangle};

#[test]
fn a_square_by_hand() {
    // The unit square in z = 0 as two triangles
    let square = Triangles::new(vec![[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]], [[0.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]]]);
    assert_eq!(square.nearest([0.25, 0.5, 2.0]), Some(([0.25, 0.5, 0.0], 2.0)), "over it: straight down");
    assert_eq!(square.nearest([2.0, 0.5, 0.0]), Some(([1.0, 0.5, 0.0], 1.0)), "beside it: its side");
    assert_eq!(square.nearest([-3.0, -4.0, 0.0]), Some(([0.0, 0.0, 0.0], 5.0)), "off a corner: the corner");
    assert_eq!(square.nearest_triangle([0.75, 0.25, 1.0]).map(|(_, _, t)| t), Some(0), "the triangle under it");
    assert_eq!(square.nearest_triangle([0.25, 0.75, 1.0]).map(|(_, _, t)| t), Some(1));
    assert_eq!(Triangles::new(vec![]).nearest([0.0; 3]), None);
    // A ray down at it hits it 2 away; one pointing away, or past it, hits nothing
    assert_eq!(square.ray([0.25, 0.75, 2.0], [0.0, 0.0, -1.0]), Some((2.0, 1)));
    assert_eq!(square.ray([0.25, 0.75, 2.0], [0.0, 0.0, 1.0]), None);
    assert_eq!(square.ray([1.5, 0.5, 2.0], [0.0, 0.0, -1.0]), None);
}

#[test]
fn the_tree_finds_what_trying_every_triangle_finds() {
    // A few thousand triangles of many sizes, scattered (a fixed pseudo-random walk), and points among them
    let mut seed = 7u64;
    let mut random = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut triangles = Vec::new();
    for _ in 0..3000 {
        let size = 10f64.powf(random() * 6.0 - 3.0);
        let c = [random() * 100.0, random() * 100.0, random() * 100.0];
        let mut corner = || [c[0] + size * (random() - 0.5), c[1] + size * (random() - 0.5), c[2] + size * (random() - 0.5)];
        triangles.push([corner(), corner(), corner()]);
    }
    let tree = Triangles::new(triangles.clone());
    for _ in 0..200 {
        let p = [random() * 120.0 - 10.0, random() * 120.0 - 10.0, random() * 120.0 - 10.0];
        let (_, found) = tree.nearest(p).unwrap();
        let every = triangles
            .iter()
            .map(|t| {
                let q = nearest_on_triangle(p, t[0], t[1], t[2]);
                ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2) + (q[2] - p[2]).powi(2)).sqrt()
            })
            .fold(f64::INFINITY, f64::min);
        assert_eq!(found, every, "at {p:?}");
        // A ray from there: the first hit, as trying every triangle finds it
        let d = [random() - 0.5, random() - 0.5, random() - 0.5];
        let first = triangles.iter().filter_map(|t| ray_triangle(p, d, t[0], t[1], t[2])).fold(f64::INFINITY, f64::min);
        assert_eq!(tree.ray(p, d).map_or(f64::INFINITY, |(t, _)| t), first, "a ray from {p:?} along {d:?}");
    }
}
