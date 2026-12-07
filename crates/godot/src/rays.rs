//! Rays against a surface's polygons: a tree of boxes over their triangles, so a ray looks at a few dozen of them, not
//! all (a smooth map's own surface is tens of thousands). What a click selects and what a step of flight would pass
//! through are both asked of the surface as it's drawn.

pub type V3 = [f64; 3];

/// A box of the tree: its corners, and either its two halves (the first's index: the second follows it) or its
/// triangles (first, count)
struct Node {
    low: V3,
    high: V3,
    first: u32,
    count: u32,
}

/// The triangles a box may hold before it's split
const LEAF: usize = 8;

pub struct Rays {
    triangles: Vec<[V3; 3]>,
    nodes: Vec<Node>,
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The point of a triangle nearest p (its inside, a side or a corner, by which of them p is over)
fn nearest_on(t: &[V3; 3], p: V3) -> V3 {
    let (ab, ac, ap) = (sub(t[1], t[0]), sub(t[2], t[0]), sub(p, t[0]));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return t[0];
    }
    let bp = sub(p, t[1]);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return t[1];
    }
    let along = |from: V3, way: V3, share: f64| [from[0] + share * way[0], from[1] + share * way[1], from[2] + share * way[2]];
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return along(t[0], ab, d1 / (d1 - d3));
    }
    let cp = sub(p, t[2]);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return t[2];
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return along(t[0], ac, d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return along(t[1], sub(t[2], t[1]), (d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let all = va + vb + vc;
    if all == 0.0 {
        return t[0];
    }
    let (v, w) = (vb / all, vc / all);
    [t[0][0] + v * ab[0] + w * ac[0], t[0][1] + v * ab[1] + w * ac[1], t[0][2] + v * ab[2] + w * ac[2]]
}

impl Rays {
    /// Over polygons, each a fan from its first corner (as it's drawn)
    pub fn new(cells: &[Vec<V3>]) -> Rays {
        let mut triangles = Vec::new();
        for cell in cells {
            for i in 1..cell.len().saturating_sub(1) {
                triangles.push([cell[0], cell[i], cell[i + 1]]);
            }
        }
        let mut rays = Rays { triangles, nodes: Vec::new() };
        if !rays.triangles.is_empty() {
            rays.nodes.push(Node { low: [0.0; 3], high: [0.0; 3], first: 0, count: rays.triangles.len() as u32 });
            rays.split(0);
        }
        rays
    }

    /// A box fitted to its triangles, and split in two across its middles' widest spread while it holds more than
    /// LEAF (the triangles sorted into its halves in place)
    fn split(&mut self, node: usize) {
        let (first, count) = (self.nodes[node].first as usize, self.nodes[node].count as usize);
        let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        let (mut least, mut most) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        let middle = |t: &[V3; 3], a: usize| (t[0][a] + t[1][a] + t[2][a]) / 3.0;
        for t in &self.triangles[first..first + count] {
            for a in 0..3 {
                for p in t {
                    low[a] = low[a].min(p[a]);
                    high[a] = high[a].max(p[a]);
                }
                least[a] = least[a].min(middle(t, a));
                most[a] = most[a].max(middle(t, a));
            }
        }
        (self.nodes[node].low, self.nodes[node].high) = (low, high);
        if count <= LEAF {
            return;
        }
        let axis = (0..3).max_by(|&a, &b| (most[a] - least[a]).total_cmp(&(most[b] - least[b]))).unwrap_or(0);
        if !(most[axis] > least[axis]) {
            return;
        }
        let half = count / 2;
        self.triangles[first..first + count].select_nth_unstable_by(half, |s, t| middle(s, axis).total_cmp(&middle(t, axis)));
        let left = self.nodes.len();
        self.nodes.push(Node { low, high, first: first as u32, count: half as u32 });
        self.nodes.push(Node { low, high, first: (first + half) as u32, count: (count - half) as u32 });
        (self.nodes[node].first, self.nodes[node].count) = (left as u32, 0);
        self.split(left);
        self.split(left + 1);
    }

    /// How many triangles it holds
    pub fn triangles(&self) -> usize {
        self.triangles.len()
    }

    /// The point of the triangles nearest p, and how far it is, if one is within most
    pub fn nearest(&self, p: V3, most: f64) -> Option<(f64, V3)> {
        if self.nodes.is_empty() {
            return None;
        }
        let mut best = most * most;
        let mut found = None;
        let mut stack = vec![0usize];
        while let Some(n) = stack.pop() {
            let node = &self.nodes[n];
            // (a box further than the best so far holds nothing nearer)
            let off: f64 = (0..3).map(|a| (node.low[a] - p[a]).max(p[a] - node.high[a]).max(0.0).powi(2)).sum();
            if off > best {
                continue;
            }
            if node.count == 0 {
                stack.push(node.first as usize);
                stack.push(node.first as usize + 1);
                continue;
            }
            for t in &self.triangles[node.first as usize..(node.first + node.count) as usize] {
                let q = nearest_on(t, p);
                let d = sub(q, p);
                let square = dot(d, d);
                if square <= best {
                    best = square;
                    found = Some(q);
                }
            }
        }
        found.map(|q| (best.sqrt(), q))
    }

    /// How far along a ray (from, a unit way) it first meets a triangle, within most, if it does
    pub fn first(&self, from: V3, way: V3, most: f64) -> Option<f64> {
        self.first_facing(from, way, most).map(|(along, _)| along)
    }

    /// ... and whether the triangle met faces the ray's start (its corners counterclockwise seen from there)
    pub fn first_facing(&self, from: V3, way: V3, most: f64) -> Option<(f64, bool)> {
        if self.nodes.is_empty() {
            return None;
        }
        let inverse = way.map(|w| 1.0 / w);
        let mut nearest = most;
        let mut found = None;
        let mut stack = vec![0usize];
        while let Some(n) = stack.pop() {
            let node = &self.nodes[n];
            // The ray against the box's three pairs of sides (a way of 0 along an axis: inside its pair or never)
            let (mut enter, mut leave) = (0.0f64, nearest);
            let mut out = false;
            for a in 0..3 {
                if way[a] == 0.0 {
                    out |= from[a] < node.low[a] || from[a] > node.high[a];
                } else {
                    let (s, t) = ((node.low[a] - from[a]) * inverse[a], (node.high[a] - from[a]) * inverse[a]);
                    enter = enter.max(s.min(t));
                    leave = leave.min(s.max(t));
                }
            }
            if out || enter > leave {
                continue;
            }
            if node.count == 0 {
                stack.push(node.first as usize);
                stack.push(node.first as usize + 1);
                continue;
            }
            for t in &self.triangles[node.first as usize..(node.first + node.count) as usize] {
                let (e1, e2) = (sub(t[1], t[0]), sub(t[2], t[0]));
                let p = cross(way, e2);
                let det = dot(e1, p);
                if det == 0.0 {
                    continue;
                }
                let s = sub(from, t[0]);
                let u = dot(s, p) / det;
                if !(0.0..=1.0).contains(&u) {
                    continue;
                }
                let q = cross(s, e1);
                let v = dot(way, q) / det;
                if v < 0.0 || u + v > 1.0 {
                    continue;
                }
                let along = dot(e2, q) / det;
                if along > 0.0 && along <= nearest {
                    nearest = along;
                    found = Some(det < 0.0);
                }
            }
        }
        found.map(|facing| (nearest, facing))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grid of squares in the plane z = 0 and a wall of them at x = 10: rays' first meetings are the nearest, as
    /// looking at every triangle finds them
    #[test]
    fn rays_meet_what_every_triangle_says() {
        let mut cells = Vec::new();
        for i in 0..40 {
            for j in 0..40 {
                let (x, y) = (i as f64 - 20.0, j as f64 - 20.0);
                cells.push(vec![[x, y, 0.0], [x + 1.0, y, 0.0], [x + 1.0, y + 1.0, 0.0], [x, y + 1.0, 0.0]]);
                cells.push(vec![[10.0, y, i as f64], [10.0, y + 1.0, i as f64], [10.0, y + 1.0, i as f64 + 1.0], [10.0, y, i as f64 + 1.0]]);
            }
        }
        let rays = Rays::new(&cells);
        let every = |from: V3, way: V3| {
            let whole = Rays { triangles: rays.triangles.clone(), nodes: vec![Node { low: [-1e9; 3], high: [1e9; 3], first: 0, count: rays.triangles.len() as u32 }] };
            whole.first(from, way, f64::INFINITY)
        };
        let unit = |v: V3| {
            let l = dot(v, v).sqrt();
            [v[0] / l, v[1] / l, v[2] / l]
        };
        let mut hits = 0;
        for k in 0..400 {
            let a = k as f64 * 0.37;
            let from = [3.0 * a.sin(), 2.0 * (1.3 * a).cos(), 0.3 + (k % 7) as f64];
            let way = unit([(2.1 * a).cos(), (1.7 * a).sin(), -0.6 + ((k % 5) as f64) * 0.3]);
            let (fast, slow) = (rays.first(from, way, f64::INFINITY), every(from, way));
            assert_eq!(fast.is_some(), slow.is_some(), "ray {k}");
            if let (Some(f), Some(s)) = (fast, slow) {
                assert!((f - s).abs() <= 1e-9 * s.max(1.0), "ray {k}: {f} for {s}");
                hits += 1;
            }
        }
        assert!(hits > 100, "{hits} hits");
        // The nearest point: as looking at every triangle finds it
        for k in 0..200 {
            let a = k as f64 * 0.61;
            let p = [8.0 * a.sin(), 6.0 * (1.7 * a).cos(), 0.2 + (k % 9) as f64 * 0.7];
            let (far, at) = rays.nearest(p, f64::INFINITY).expect("a nearest point");
            let slow = rays.triangles.iter().map(|t| { let d = sub(nearest_on(t, p), p); dot(d, d).sqrt() }).fold(f64::INFINITY, f64::min);
            assert!((far - slow).abs() <= 1e-12 * slow.max(1.0), "point {k}: {far} for {slow}");
            let d = sub(at, p);
            assert!((dot(d, d).sqrt() - far).abs() <= 1e-12, "point {k}");
            // (the floor is z = 0 and the wall x = 10: the nearer of the two)
            assert!((far - p[2].min(10.0 - p[0])).abs() <= 1e-9, "point {k}: {far}");
        }
        assert!(rays.nearest([0.0, 0.0, 5.0], 4.0).is_none());
        // Skimming the floor at the wall: met at the wall, not past it
        assert!((rays.first([0.0, 0.5, 0.3], [1.0, 0.0, 0.0], 100.0).unwrap() - 10.0).abs() < 1e-12);
        assert!(rays.first([0.0, 0.5, 0.3], [1.0, 0.0, 0.0], 9.0).is_none());
    }
}
