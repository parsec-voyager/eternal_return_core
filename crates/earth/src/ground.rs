//! A tile's ground: its triangles, searched for where a line meets them (straight down from the drone) and for their
//! nearest point (the add-on's tiles3d.Tile.ground() and nearest()), narrowed down by each triangle's box along the
//! tile's up and across it. Along the tile's up, not the planet's axes: the ground's triangles are mostly flat across
//! it, so their boxes are thin, and few are within a distance that are not nearly as near themselves.

use crate::content::Content;
use crate::geo::{V3, across, add, cross, dot, length, sub, times, unit};
use std::cell::{Cell, OnceCell};

/// The triangles' boxes in the tile's frame (rows: two unit vectors across the up, and the up): each triangle's least
/// and most along them, and the whole tile's
struct Boxes {
    frame: [V3; 3],
    low: Vec<[f32; 3]>,
    high: Vec<[f32; 3]>,
    whole: (V3, V3),
}

pub struct TileMesh {
    /// The tile's center (ECEF meters), its vertices from it and its triangles
    pub center: V3,
    pub vertices: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
    boxes: OnceCell<Boxes>,
    /// The triangle a line last hit: tried first, alone (the drone's usually still over it the next tick)
    pub last_hit: Cell<Option<usize>>,
}

fn point(v: [f32; 3]) -> V3 {
    [v[0] as f64, v[1] as f64, v[2] as f64]
}

fn to_frame(frame: &[V3; 3], v: V3) -> V3 {
    [dot(frame[0], v), dot(frame[1], v), dot(frame[2], v)]
}

/// Where the line origin + t direction meets the triangle a, b, c (Moller-Trumbore), if it does
pub fn triangle_hit(a: V3, b: V3, c: V3, origin: V3, direction: V3) -> Option<f64> {
    let (e1, e2) = (sub(b, a), sub(c, a));
    let p = cross(direction, e2);
    let det = dot(e1, p);
    if det.abs() <= 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let s = sub(origin, a);
    let u = dot(s, p) * inv;
    if !(-1e-9..=1.0 + 1e-9).contains(&u) {
        return None;
    }
    let q = cross(s, e1);
    let v = dot(direction, q) * inv;
    if v < -1e-9 || u + v > 1.0 + 1e-9 {
        return None;
    }
    Some(dot(e2, q) * inv)
}

/// The point of the triangle a, b, c nearest p
pub fn closest_on_triangle(p: V3, a: V3, b: V3, c: V3) -> V3 {
    let (ab, ac) = (sub(b, a), sub(c, a));
    let n = cross(ab, ac);
    let nn = dot(n, n);
    if nn > 1e-24 {
        let ap = sub(p, a);
        let foot = sub(ap, times(n, dot(ap, n) / nn));
        let (d00, d01, d11) = (dot(ab, ab), dot(ab, ac), dot(ac, ac));
        let (d20, d21) = (dot(foot, ab), dot(foot, ac));
        let denominator = d00 * d11 - d01 * d01;
        if denominator.abs() > 1e-300 {
            let v = (d11 * d20 - d01 * d21) / denominator;
            let w = (d00 * d21 - d01 * d20) / denominator;
            if v >= 0.0 && w >= 0.0 && v + w <= 1.0 {
                return add(a, foot);
            }
        }
    }
    let (mut best, mut best_d) = (a, f64::INFINITY);
    for (x, y) in [(a, b), (b, c), (c, a)] {
        let xy = sub(y, x);
        let t = (dot(sub(p, x), xy) / dot(xy, xy).max(1e-300)).clamp(0.0, 1.0);
        let q = add(x, times(xy, t));
        let d = length(sub(p, q));
        if d < best_d {
            (best, best_d) = (q, d);
        }
    }
    best
}

/// Whether the line through point along direction (either way) meets a box (center, unit axes as rows, half lengths):
/// where its stretches between each pair of the box's faces overlap
pub fn line_meets_box(point: V3, direction: V3, center: V3, axes: &[V3; 3], halves: V3) -> bool {
    let from = sub(point, center);
    let (mut enter, mut leave) = (f64::NEG_INFINITY, f64::INFINITY);
    for k in 0..3 {
        let (start, along) = (dot(axes[k], from), dot(axes[k], direction));
        if along == 0.0 {
            if start.abs() > halves[k] {
                return false;
            }
            continue;
        }
        let (a, b) = ((-halves[k] - start) / along, (halves[k] - start) / along);
        enter = enter.max(a.min(b));
        leave = leave.min(a.max(b));
    }
    enter <= leave
}

/// How far a point is outside a box (0 inside)
pub fn outside_box(point: V3, center: V3, axes: &[V3; 3], halves: V3) -> f64 {
    let from = sub(point, center);
    let mut sum = 0.0;
    for k in 0..3 {
        let out = (dot(axes[k], from).abs() - halves[k]).max(0.0);
        sum += out * out;
    }
    sum.sqrt()
}

impl TileMesh {
    /// Every part's vertices and triangles in one
    pub fn new(content: &Content) -> TileMesh {
        let (mut vertices, mut triangles) = (Vec::new(), Vec::new());
        for part in &content.parts {
            let first = vertices.len() as u32;
            vertices.extend_from_slice(&part.positions);
            triangles.extend(part.triangles.iter().map(|t| [t[0] + first, t[1] + first, t[2] + first]));
        }
        TileMesh { center: content.center, vertices, triangles, boxes: OnceCell::new(), last_hit: Cell::new(None) }
    }

    pub fn bytes(&self) -> usize {
        self.vertices.len() * 12 + self.triangles.len() * 12
    }

    fn corners(&self, t: usize) -> [V3; 3] {
        let [a, b, c] = self.triangles[t];
        [point(self.vertices[a as usize]), point(self.vertices[b as usize]), point(self.vertices[c as usize])]
    }

    fn boxes(&self) -> &Boxes {
        self.boxes.get_or_init(|| {
            let up = unit(self.center);
            let up = if length(up) > 0.0 { up } else { [0.0, 0.0, 1.0] };
            let (e1, e2) = across(up);
            let frame = [e1, e2, up];
            let (mut low, mut high) = (Vec::with_capacity(self.triangles.len()), Vec::with_capacity(self.triangles.len()));
            let (mut whole_low, mut whole_high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
            for t in 0..self.triangles.len() {
                let (mut least, mut most) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
                for corner in self.corners(t) {
                    let q = to_frame(&frame, corner);
                    for k in 0..3 {
                        // (rounded outward: the boxes only ever narrow the search down)
                        least[k] = least[k].min((q[k] as f32).next_down());
                        most[k] = most[k].max((q[k] as f32).next_up());
                        whole_low[k] = whole_low[k].min(q[k]);
                        whole_high[k] = whole_high[k].max(q[k]);
                    }
                }
                low.push(least);
                high.push(most);
            }
            if self.triangles.is_empty() {
                (whole_low, whole_high) = ([0.0; 3], [0.0; 3]);
            }
            Boxes { frame, low, high, whole: (whole_low, whole_high) }
        })
    }

    /// Where the line meets the triangle it hit last, alone, if it still does (no further ahead than reach): the
    /// drone's usually still over it the next tick. Nothing else of the tile is looked at: a tile's skirt reaches out
    /// under its neighbors, and the line straight down from over a neighbor meets it below the neighbor's own ground.
    pub fn last_hit_again(&self, origin: V3, direction: V3, reach: f64) -> Option<f64> {
        let [a, b, c] = self.corners(self.last_hit.get()?);
        triangle_hit(a, b, c, origin, direction).filter(|t| *t <= reach)
    }

    /// Where the line origin + t direction (meters from the tile's center; direction a unit vector) meets the tile's
    /// triangles, no further ahead than reach: the nearest ahead (t >= 0) and the nearest behind (t < 0)
    pub fn ground(&self, origin: V3, direction: V3, reach: f64) -> (Option<f64>, Option<f64>) {
        if self.triangles.is_empty() {
            return (None, None);
        }
        if let Some(last) = self.last_hit.get() {
            let [a, b, c] = self.corners(last);
            if let Some(t) = triangle_hit(a, b, c, origin, direction).filter(|t| *t <= reach) {
                return if t >= 0.0 { (Some(t), None) } else { (None, Some(t)) };
            }
        }
        let boxes = self.boxes();
        let (whole_low, whole_high) = boxes.whole;
        let depth = whole_high[2] - whole_low[2];
        let (o2, d2) = (to_frame(&boxes.frame, origin), to_frame(&boxes.frame, direction));
        // Along the line, within the tile's depth of the origin's height, its place across up moves this much
        let steep = d2[2].abs() > 1e-9;
        let t_mid = if steep { -o2[2] / d2[2] } else { 0.0 };
        let at = [o2[0] + t_mid * d2[0], o2[1] + t_mid * d2[1]];
        let pad = if steep { (depth / d2[2]).abs() * d2[0].hypot(d2[1]) } else { f64::INFINITY } + 1e-3;
        // Not over the tile at all (a neighbor's box often reaches the line)
        if at[0] + pad < whole_low[0] || at[0] - pad > whole_high[0] || at[1] + pad < whole_low[1] || at[1] - pad > whole_high[1] {
            return (None, None);
        }
        let (mut ahead, mut behind): (Option<(f64, usize)>, Option<(f64, usize)>) = (None, None);
        for t in 0..self.triangles.len() {
            let (low, high) = (boxes.low[t], boxes.high[t]);
            if (low[0] as f64) > at[0] + pad || (high[0] as f64) < at[0] - pad || (low[1] as f64) > at[1] + pad || (high[1] as f64) < at[1] - pad {
                continue;
            }
            let [a, b, c] = self.corners(t);
            let Some(hit) = triangle_hit(a, b, c, origin, direction).filter(|hit| *hit <= reach) else { continue };
            if hit >= 0.0 {
                if ahead.is_none_or(|(best, _)| hit < best) {
                    ahead = Some((hit, t));
                }
            } else if behind.is_none_or(|(best, _)| hit > best) {
                behind = Some((hit, t));
            }
        }
        // The nearest ahead (else behind) is the next one's first try
        if let Some((_, t)) = ahead.or(behind) {
            self.last_hit.set(Some(t));
        }
        (ahead.map(|h| h.0), behind.map(|h| h.0))
    }

    /// The distance from point (meters from the tile's center) to the nearest of the tile's triangles, and that
    /// nearest point (from the tile's center), if it's under limit: only the triangles whose boxes are within limit
    /// are measured
    pub fn nearest(&self, at: V3, limit: f64) -> Option<(f64, V3)> {
        if self.triangles.is_empty() {
            return None;
        }
        let boxes = self.boxes();
        let p = to_frame(&boxes.frame, at);
        let mut best: Option<(f64, V3)> = None;
        let mut limit = limit;
        for t in 0..self.triangles.len() {
            let (low, high) = (boxes.low[t], boxes.high[t]);
            let mut outside = 0.0;
            for k in 0..3 {
                let out = (low[k] as f64 - p[k]).max(p[k] - high[k] as f64).max(0.0);
                outside += out * out;
            }
            if outside > limit * limit {
                continue;
            }
            let [a, b, c] = self.corners(t);
            let q = closest_on_triangle(at, a, b, c);
            let d = length(sub(at, q));
            if d < limit {
                limit = d;
                best = Some((d, q));
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::Part;

    fn slab() -> TileMesh {
        // Two triangles, a 100 m square 10 m over the tile's center, at the north pole (up = +z)
        let positions = vec![[-50.0, -50.0, 10.0], [50.0, -50.0, 10.0], [50.0, 50.0, 10.0], [-50.0, 50.0, 10.0]];
        let content = Content {
            center: [0.0, 0.0, 6.0e6],
            radius: 80.0,
            parts: vec![Part { positions, uv: vec![[0.0; 2]; 4], triangles: vec![[0, 1, 2], [0, 2, 3]], pixels: None }],
            copyright: String::new(),
        };
        TileMesh::new(&content)
    }

    #[test]
    fn down_and_nearest() {
        let mesh = slab();
        let down = [0.0, 0.0, -1.0];
        assert_eq!(mesh.ground([10.0, 20.0, 110.0], down, 1e9), (Some(100.0), None));
        // From under it, it's behind
        assert_eq!(mesh.ground([10.0, 20.0, 4.0], down, 1e9), (None, Some(-6.0)));
        // Off its edge, nothing
        assert_eq!(mesh.ground([60.0, 20.0, 110.0], down, 1e9), (None, None));
        let (d, q) = mesh.nearest([60.0, 20.0, 10.0], 100.0).unwrap();
        assert!((d - 10.0).abs() < 1e-9 && (q[0] - 50.0).abs() < 1e-9 && (q[1] - 20.0).abs() < 1e-9);
        assert!(mesh.nearest([60.0, 20.0, 10.0], 5.0).is_none());
    }

    #[test]
    fn boxes() {
        let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        assert!(line_meets_box([0.5, 0.5, 10.0], [0.0, 0.0, -1.0], [0.0; 3], &axes, [1.0, 1.0, 1.0]));
        assert!(!line_meets_box([1.5, 0.5, 10.0], [0.0, 0.0, -1.0], [0.0; 3], &axes, [1.0, 1.0, 1.0]));
        assert!((outside_box([3.0, 0.0, 5.0], [0.0; 3], &axes, [1.0, 1.0, 1.0]) - (4.0f64 + 16.0).sqrt()).abs() < 1e-12);
    }
}
