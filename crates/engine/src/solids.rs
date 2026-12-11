//! The 3D frames' pieces as solids (the add-on's tiling.solid_faces(), parts.Prism and parts.Shape): each piece a
//! polygon in two of its axes extruded along the third, its faces (sides, then caps, ear clipped where the outline isn't
//! convex, an arch's) and the measures the lay-out and the giant levels take of them all.

use crate::chart::V3;
use crate::layout::Solids;
use crate::pieces::{Kind, Prism, Shape};

/// A piece's solid as the map gives it: its kind (0 on a vertex, a post; 1 on an edge, a beam), its polygon in axes a
/// and b, extruded along the third (k) from low to high, its caps unless open ("+z", "-y", ...)
#[derive(Debug, Clone)]
pub struct Piece {
    pub kind: usize,
    pub a: usize,
    pub b: usize,
    pub polygon: Vec<[f64; 2]>,
    pub low: f64,
    pub high: f64,
    pub open: Vec<String>,
}

impl Piece {
    /// The extrusion's axis
    pub fn k(&self) -> usize {
        3 - self.a - self.b
    }

    fn at(&self, p: [f64; 2], w: f64) -> V3 {
        let mut c = [0.0; 3];
        (c[self.a], c[self.b], c[self.k()]) = (p[0], p[1], w);
        c
    }

    /// Its corners: the polygon at low, then at high
    pub fn corners(&self) -> Vec<V3> {
        [self.low, self.high].iter().flat_map(|&w| self.polygon.iter().map(move |&p| self.at(p, w))).collect()
    }

    /// Its faces, each its corners in turn, wound to face out (tiling.solid_faces()), with its triangles (corners'
    /// indices): its sides (quads), then its caps
    pub fn faces(&self) -> Vec<(Vec<V3>, Vec<[usize; 3]>)> {
        let count = self.polygon.len();
        let area: f64 = (0..count)
            .map(|i| {
                let (p, q) = (self.polygon[i], self.polygon[(i + 1) % count]);
                p[0] * q[1] - q[0] * p[1]
            })
            .sum();
        let cyclic = matches!((self.a, self.b, self.k()), (0, 1, 2) | (1, 2, 0) | (2, 0, 1));
        let mut polygon = self.polygon.clone();
        if (area < 0.0) == cyclic {
            polygon.reverse();
        }
        let bottom: Vec<V3> = polygon.iter().map(|&p| self.at(p, self.low)).collect();
        let top: Vec<V3> = polygon.iter().map(|&p| self.at(p, self.high)).collect();
        let mut faces: Vec<(Vec<V3>, Vec<[usize; 3]>)> = (0..count)
            .map(|i| {
                (vec![bottom[i], bottom[(i + 1) % count], top[(i + 1) % count], top[i]], vec![[0, 1, 2], [0, 2, 3]])
            })
            .collect();
        let axis = ["x", "y", "z"][self.k()];
        let mut caps = Vec::new();
        if !self.open.iter().any(|o| *o == format!("+{axis}")) {
            caps.push(top);
        }
        if !self.open.iter().any(|o| *o == format!("-{axis}")) {
            caps.push(bottom.into_iter().rev().collect());
        }
        for cap in caps {
            let plan: Vec<[f64; 2]> = cap.iter().map(|c| [c[self.a], c[self.b]]).collect();
            let triangles = ear_triangles(&plan);
            faces.push((cap, triangles));
        }
        faces
    }

    /// How far a 2D point of its polygon's plane is from its outline, negative inside (parts.Prism.across())
    fn across(&self, p: [f64; 2]) -> f64 {
        let prism =
            Prism { a: 0, b: 1, k: 2, polygon: self.polygon.clone(), low: f64::NEG_INFINITY, high: f64::INFINITY };
        prism.distance([p[0], p[1], 0.0])
    }
}

/// A simple polygon in triangles, each three of its corners' indices, wound as it is (the add-on's
/// parts.ear_triangles()); a degenerate rest goes as a fan
pub fn ear_triangles(points: &[[f64; 2]]) -> Vec<[usize; 3]> {
    let n = points.len();
    let area: f64 = (0..n).map(|i| points[i][0] * points[(i + 1) % n][1] - points[(i + 1) % n][0] * points[i][1]).sum();
    let sign = if area > 0.0 { 1.0 } else { -1.0 };
    let cross = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut left: Vec<usize> = (0..n).collect();
    let mut triangles = Vec::new();
    'clip: while left.len() > 3 {
        let m = left.len();
        for k in 0..m {
            let (i0, i1, i2) = (left[(k + m - 1) % m], left[k], left[(k + 1) % m]);
            let (p0, p1, p2) = (points[i0], points[i1], points[i2]);
            if cross(p0, p1, p2) * sign <= 0.0 {
                continue;
            }
            let inside = left.iter().filter(|&&j| j != i0 && j != i1 && j != i2).any(|&j| {
                cross(p0, p1, points[j]) * sign > 0.0
                    && cross(p1, p2, points[j]) * sign > 0.0
                    && cross(p2, p0, points[j]) * sign > 0.0
            });
            if inside {
                continue;
            }
            triangles.push([i0, i1, i2]);
            left.remove(k);
            continue 'clip;
        }
        break;
    }
    for k in 1..left.len().saturating_sub(1) {
        triangles.push([left[0], left[k], left[k + 1]]);
    }
    triangles
}

/// The pieces' measures (parts.Shape): each kind's top, lowest point, reach from where its distance is measured (a
/// post's vertex, a beam's middle) and reach in plan (a post's from its vertex, a beam's across its edge); the height
/// beams meet their posts at; how far past its ends a beam reaches; a post's core (the biggest upright cylinder round
/// its vertex inside it: radius, bottom, top)
#[derive(Debug, Clone)]
pub struct Measures {
    pub heights: [f64; 2],
    pub floors: [f64; 2],
    pub reach: [f64; 2],
    pub plan: [f64; 2],
    pub meet: f64,
    pub past: f64,
    pub core: Option<(f64, f64, f64)>,
}

impl Measures {
    pub fn of(pieces: &[Piece]) -> Measures {
        let mut m = Measures {
            heights: [0.0; 2],
            floors: [0.0; 2],
            reach: [0.0; 2],
            plan: [0.0; 2],
            meet: 0.0,
            past: 0.0,
            core: None,
        };
        let has = |kind: usize| pieces.iter().any(|p| p.kind == kind);
        for kind in 0..2 {
            let mut corners: Vec<V3> = pieces.iter().filter(|p| p.kind == kind).flat_map(|p| p.corners()).collect();
            if corners.is_empty() {
                corners.push([0.0; 3]);
            }
            let from = if kind == 0 { [0.0; 3] } else { [0.5, 0.0, 0.0] };
            if has(kind) {
                m.heights[kind] = corners.iter().map(|c| c[2]).fold(f64::NEG_INFINITY, f64::max);
            }
            m.floors[kind] = corners.iter().map(|c| c[2]).fold(f64::INFINITY, f64::min);
            m.reach[kind] = corners
                .iter()
                .map(|c| ((c[0] - from[0]).powi(2) + (c[1] - from[1]).powi(2) + (c[2] - from[2]).powi(2)).sqrt())
                .fold(0.0, f64::max);
            m.plan[kind] =
                corners.iter().map(|c| if kind == 0 { c[0].hypot(c[1]) } else { c[1].abs() }).fold(0.0, f64::max);
            if kind == 1 && has(1) {
                m.past = corners.iter().map(|c| (-c[0]).max(c[0] - 1.0)).fold(f64::NEG_INFINITY, f64::max);
                let post = if has(0) { m.plan[0] } else { 0.0 };
                let ends: Vec<f64> =
                    corners.iter().filter(|c| c[0] <= post || c[0] >= 1.0 - post).map(|c| c[2]).collect();
                m.meet = if ends.is_empty() { 0.0 } else { ends.iter().sum::<f64>() / ends.len() as f64 };
            }
        }
        for piece in pieces.iter().filter(|p| p.kind == 0 && p.k() == 2) {
            let inside = -piece.across([0.0, 0.0]);
            if inside > 0.0 && m.core.is_none_or(|(radius, ..)| inside > radius) {
                m.core = Some((inside, piece.low, piece.high));
            }
        }
        m
    }

    /// What the lay-out takes of them
    pub fn solids(&self) -> Solids {
        Solids {
            vertex_top: self.heights[0],
            vertex_low: self.floors[0],
            vertex_plan: self.plan[0],
            edge_top: self.heights[1],
            meet: self.meet,
        }
    }
}

/// The core's shape for the giant levels' pieces (parts.Shape.native()): each kind's faces (sides, then caps in
/// triangles: convex, so cutting one keeps it in one piece) with the piece each is of (its index among them all, for
/// its color), and its prisms
pub fn shape(pieces: &[Piece], measures: &Measures) -> Shape {
    let mut kinds: [Kind; 2] = Default::default();
    for (index, piece) in pieces.iter().enumerate() {
        let kind = &mut kinds[piece.kind];
        let sides = piece.polygon.len();
        for (number, (face, triangles)) in piece.faces().into_iter().enumerate() {
            if number < sides {
                kind.faces.push(face);
                kind.index.push(index as i64);
            } else {
                for t in triangles {
                    kind.faces.push(t.iter().map(|&i| face[i]).collect());
                    kind.index.push(index as i64);
                }
            }
        }
        kind.prisms.push(Prism {
            a: piece.a,
            b: piece.b,
            k: piece.k(),
            polygon: piece.polygon.clone(),
            low: piece.low,
            high: piece.high,
        });
    }
    Shape { kinds, meet: measures.meet, top: measures.heights[0], bend: false }
}
