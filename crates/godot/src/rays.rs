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
        // Skimming the floor at the wall: met at the wall, not past it
        assert!((rays.first([0.0, 0.5, 0.3], [1.0, 0.0, 0.0], 100.0).unwrap() - 10.0).abs() < 1e-12);
        assert!(rays.first([0.0, 0.5, 0.3], [1.0, 0.0, 0.0], 9.0).is_none());
    }
}
