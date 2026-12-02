//! The point of a set of triangles nearest a point, and the first a ray hits: a scene's meshes, for how far the drone
//! is from the nearest geometry (auto scale's size, gravity's way down) where no surface map gives a point below, and
//! what the drone's view points at (the add-on's click at the middle of the view). The triangles in a bounding volume
//! hierarchy (their middles split in half along the longest side, a few to a leaf), searched nearest box first and
//! pruned by the best found so far.

use crate::chart::V3;

/// Triangles at most this many to a leaf
const LEAF: usize = 8;

struct Node {
    lo: V3,
    hi: V3,
    /// A leaf's triangles (start, count: in `order`), or an inner node's children (the next node, right) with count 0
    start: usize,
    count: usize,
    right: usize,
}

/// A set of triangles searched for the point nearest a point (nearest())
pub struct Triangles {
    triangles: Vec<[V3; 3]>,
    order: Vec<usize>,
    nodes: Vec<Node>,
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn along(a: V3, d: V3, t: f64) -> V3 {
    [a[0] + d[0] * t, a[1] + d[1] * t, a[2] + d[2] * t]
}

/// The point of triangle abc nearest p (by its regions: a corner's, an edge's, or inside)
pub fn nearest_on_triangle(p: V3, a: V3, b: V3, c: V3) -> V3 {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return along(a, ab, d1 / (d1 - d3));
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return along(a, ac, d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return along(b, sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let denominator = 1.0 / (va + vb + vc);
    let (v, w) = (vb * denominator, vc * denominator);
    [a[0] + ab[0] * v + ac[0] * w, a[1] + ab[1] * v + ac[1] * w, a[2] + ab[2] * v + ac[2] * w]
}

/// How far along a ray (origin, direction) it enters the box lo..hi, if it does before `most` (0 starting inside)
fn box_entry(origin: V3, inverse: V3, lo: V3, hi: V3, most: f64) -> Option<f64> {
    let (mut near, mut far) = (0.0f64, most);
    for k in 0..3 {
        let (a, b) = ((lo[k] - origin[k]) * inverse[k], (hi[k] - origin[k]) * inverse[k]);
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        // (A NaN, a ray along a face of the box, keeps the bounds it had)
        if a > near {
            near = a;
        }
        if b < far {
            far = b;
        }
        if near > far {
            return None;
        }
    }
    Some(near)
}

/// How far along a ray (origin, direction) it hits triangle abc, if it does ahead of it (Moller and Trumbore's test)
pub fn ray_triangle(origin: V3, direction: V3, a: V3, b: V3, c: V3) -> Option<f64> {
    let (ab, ac) = (sub(b, a), sub(c, a));
    let p = [direction[1] * ac[2] - direction[2] * ac[1], direction[2] * ac[0] - direction[0] * ac[2], direction[0] * ac[1] - direction[1] * ac[0]];
    let det = dot(ab, p);
    if det == 0.0 || det.is_nan() {
        return None;
    }
    let inverse = 1.0 / det;
    let t0 = sub(origin, a);
    let u = dot(t0, p) * inverse;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = [t0[1] * ab[2] - t0[2] * ab[1], t0[2] * ab[0] - t0[0] * ab[2], t0[0] * ab[1] - t0[1] * ab[0]];
    let v = dot(direction, q) * inverse;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = dot(ac, q) * inverse;
    (t > 0.0).then_some(t)
}

/// The square of the distance from p to the box lo..hi (0 inside)
fn box_distance2(p: V3, lo: V3, hi: V3) -> f64 {
    (0..3)
        .map(|k| {
            let d = (lo[k] - p[k]).max(0.0).max(p[k] - hi[k]);
            d * d
        })
        .sum()
}

impl Triangles {
    pub fn new(triangles: Vec<[V3; 3]>) -> Triangles {
        let mut out = Triangles { order: (0..triangles.len()).collect(), triangles, nodes: Vec::new() };
        if !out.triangles.is_empty() {
            out.build(0, out.order.len());
        }
        out
    }

    pub fn len(&self) -> usize {
        self.triangles.len()
    }

    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    /// Triangle i's corners
    pub fn triangle(&self, i: usize) -> [V3; 3] {
        self.triangles[i]
    }

    fn bounds(&self, start: usize, count: usize) -> (V3, V3) {
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for &t in &self.order[start..start + count] {
            for p in &self.triangles[t] {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
        }
        (lo, hi)
    }

    /// The node of order[start..start + count] and its subtree (its left child is the node after it); its index
    fn build(&mut self, start: usize, count: usize) -> usize {
        let (lo, hi) = self.bounds(start, count);
        let at = self.nodes.len();
        self.nodes.push(Node { lo, hi, start, count, right: 0 });
        if count <= LEAF {
            return at;
        }
        let middle = |t: &[V3; 3], k: usize| (t[0][k] + t[1][k] + t[2][k]) / 3.0;
        let k = (0..3).max_by(|&a, &b| (hi[a] - lo[a]).total_cmp(&(hi[b] - lo[b]))).unwrap_or(0);
        let triangles = &self.triangles;
        self.order[start..start + count].sort_unstable_by(|&a, &b| middle(&triangles[a], k).total_cmp(&middle(&triangles[b], k)));
        let half = count / 2;
        self.build(start, half);
        let right = self.build(start + half, count - half);
        self.nodes[at].count = 0;
        self.nodes[at].right = right;
        at
    }

    /// The point of the triangles nearest p and its distance; None for no triangles
    pub fn nearest(&self, p: V3) -> Option<(V3, f64)> {
        self.nearest_triangle(p).map(|(q, d, _)| (q, d))
    }

    /// The point of the triangles nearest p, its distance, and which triangle it's on (its place in the triangles
    /// given); None for no triangles
    pub fn nearest_triangle(&self, p: V3) -> Option<(V3, f64, usize)> {
        if self.nodes.is_empty() {
            return None;
        }
        let (mut best, mut best2, mut which) = ([0.0; 3], f64::INFINITY, 0);
        let mut stack = vec![0usize];
        while let Some(n) = stack.pop() {
            let node = &self.nodes[n];
            if box_distance2(p, node.lo, node.hi) >= best2 {
                continue;
            }
            if node.count > 0 {
                for &t in &self.order[node.start..node.start + node.count] {
                    let [a, b, c] = self.triangles[t];
                    let q = nearest_on_triangle(p, a, b, c);
                    let d = sub(q, p);
                    let d2 = dot(d, d);
                    if d2 < best2 {
                        (best, best2, which) = (q, d2, t);
                    }
                }
            } else {
                // The nearer child searched first (pushed last)
                let (left, right) = (n + 1, node.right);
                let (dl, dr) = (box_distance2(p, self.nodes[left].lo, self.nodes[left].hi), box_distance2(p, self.nodes[right].lo, self.nodes[right].hi));
                if dl < dr {
                    stack.extend([right, left]);
                } else {
                    stack.extend([left, right]);
                }
            }
        }
        Some((best, best2.sqrt(), which))
    }

    /// The first triangle a ray (origin, direction) hits: how far along it (in direction's lengths), and which
    /// triangle; None if it hits none
    pub fn ray(&self, origin: V3, direction: V3) -> Option<(f64, usize)> {
        if self.nodes.is_empty() {
            return None;
        }
        let inverse = [1.0 / direction[0], 1.0 / direction[1], 1.0 / direction[2]];
        let (mut best, mut which) = (f64::INFINITY, None);
        let mut stack = vec![0usize];
        while let Some(n) = stack.pop() {
            let node = &self.nodes[n];
            if box_entry(origin, inverse, node.lo, node.hi, best).is_none() {
                continue;
            }
            if node.count > 0 {
                for &t in &self.order[node.start..node.start + node.count] {
                    let [a, b, c] = self.triangles[t];
                    if let Some(at) = ray_triangle(origin, direction, a, b, c)
                        && at < best
                    {
                        (best, which) = (at, Some(t));
                    }
                }
            } else {
                let (left, right) = (n + 1, node.right);
                let entry = |i: usize| box_entry(origin, inverse, self.nodes[i].lo, self.nodes[i].hi, best).unwrap_or(f64::INFINITY);
                if entry(left) < entry(right) {
                    stack.extend([right, left]);
                } else {
                    stack.extend([left, right]);
                }
            }
        }
        which.map(|t| (best, t))
    }
}
