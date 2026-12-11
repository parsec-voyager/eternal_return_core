//! A mesh's lattice near a point, what a surface map's 3D frames stand on: a level's points (each quad split into M
//! x M cells, each triangle into the halves of them) within reach of one of them, found face by face, as the add-on's
//! `surface.LocalLattice.by_faces()` finds them: each point's key, its place from the point it was found round, its
//! normal and slope, its neighbors, and the edges between the points within the reach.
//!
//! A point is a [`Key`], the same from every face it's on: inside a face, the face and (I, J); on a mesh edge, the
//! edge and how far along it from its smaller vertex; at a mesh corner, the vertex. I, J and M are whole numbers of
//! any size (a level 300 deep is 2^300 cells across). A face's points near the walk are offsets from one of them in
//! floats, from its patch about that point: a regular face's Taylor expansion, an irregular one's leaves (in floats
//! while the level's steps are 2^-24 of the face or more, exactly past that).

use crate::chart::{Chart, V3};
use crate::hash::Map;
use crate::near::NORMALS_CANCEL;
use crate::numbers::quotient;
use crate::patch;
use crate::smooth::{BORDER_DEPTH, COARSE_DEPTH, Stop, shifted};
use dashu::base::BitTest;
use dashu::integer::IBig;
use dashu::rational::RBig;
use std::collections::VecDeque;

/// A face's grid is sized by its Jacobian where the walk comes in only if by its least stretch anywhere it would be
/// more points than this (the add-on's surface.LOCAL_LEAST); and only if the Jacobian changes by no more than
/// LOCAL_BEND of its least stretch across the grid; its reach is LOCAL_MARGIN wider, and a step more.
const LOCAL_LEAST: u128 = 256;
const LOCAL_BEND: f64 = 0.1;
const LOCAL_MARGIN: f64 = 1.25;
/// An irregular face's offsets are worked out in floats on a level of at most 2^this cells across (its steps 2^-24
/// of the face and more), exactly past that
const FLOAT_LEVEL_BITS: usize = 24;

/// Where a point inside a face steps to its neighbors (the add-on's surface.STEPS): a quad's four ways, a triangle's
/// six
const STEPS_QUAD: [(i64, i64); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
const STEPS_TRIANGLE: [(i64, i64); 6] = [(1, 0), (0, 1), (-1, 1), (-1, 0), (0, -1), (1, -1)];
/// How a point inside a face's side s steps into the face (surface.INWARD): a quad's one way, a triangle's two
const INWARD_QUAD: [&[(i64, i64)]; 4] = [&[(0, 1)], &[(-1, 0)], &[(0, -1)], &[(1, 0)]];
const INWARD_TRIANGLE: [&[(i64, i64)]; 3] = [&[(0, 1), (-1, 1)], &[(-1, 0), (0, -1)], &[(1, 0), (1, -1)]];

fn steps(sides: usize) -> &'static [(i64, i64)] {
    if sides == 4 { &STEPS_QUAD } else { &STEPS_TRIANGLE }
}

fn inward(sides: usize, s: usize) -> &'static [(i64, i64)] {
    if sides == 4 { INWARD_QUAD[s] } else { INWARD_TRIANGLE[s] }
}

/// A lattice point, the same from every face it's on; ordered as the add-on's key tuples are (vertices, then edges,
/// then points inside faces; each by its numbers in turn).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Key {
    /// A mesh corner: its vertex
    Vertex(usize),
    /// On a mesh edge: the edge and how far along it from its smaller vertex
    Edge(usize, IBig),
    /// Inside a face: the face and (I, J)
    Face(usize, IBig, IBig),
}

/// A mesh the lattice can't be made on: faces that aren't triangles or quads, bounds that don't fit them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadMesh(pub String);

/// A mesh of quads and triangles as its lattice sees it (the add-on's surface.Topology): each face's corners and
/// its sides' edges (and whether a side runs from the edge's smaller vertex), each edge's faces, each vertex's faces
/// and edges; and the bounds a walk sizes a face's grid by: how far a step of a face's parameters moves its point at
/// least and at most anywhere on it (sigma_lo, sigma_hi), and how fast its derivatives change (bend).
#[derive(Debug)]
pub struct Mesh {
    sides: Vec<usize>,
    corners: Vec<Vec<usize>>,
    side_edge: Vec<Vec<usize>>,
    side_forward: Vec<Vec<bool>>,
    edge_sides: Vec<Vec<(usize, usize, bool)>>,
    vertex_faces: Vec<Vec<(usize, usize)>>,
    vertex_edges: Vec<Vec<usize>>,
    sigma_lo: Vec<f64>,
    sigma_hi: Vec<f64>,
    sigma_most: f64,
    bend: Vec<f64>,
}

/// A point of a lattice near a point: one on a face's side, shared with the faces round it, by its key; one inside a
/// face by its place in the grid the walk found it in (its offsets from the grid's first point, [`Near::origins`]):
/// a few thousand of those a build, each a key of whole numbers of a deep level's size (and a map's entry), were
/// most of the walk's time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Point {
    Shared(Key),
    Inside(usize, i64, i64),
}

/// A level's points near a point, as [`Mesh::near`] finds them: rows of points (their keys: [`Near::key`]), places
/// (the level's own units, the mesh's times M, from the point), normals, slopes (how steeply the surface falls away
/// from a point on a face's side: 0 inside one), whether each is within the reach (inner), neighbors (rows, -1 for
/// none, width a row: inside a face along its steps, a shared point's as [`Mesh::neighbors`] lists them), the edges
/// between inner points (rows, the smaller key first) and the row of the point they're round; and each face's grid's
/// first point (I, J), of the faces walked (origins).
#[derive(Debug, Clone)]
pub struct Near {
    pub points: Vec<Point>,
    pub origins: Vec<Option<(IBig, IBig)>>,
    pub places: Vec<V3>,
    pub normals: Vec<V3>,
    pub slopes: Vec<f64>,
    pub inner: Vec<bool>,
    pub neighbors: Vec<i64>,
    pub width: usize,
    pub edges: Vec<[i64; 2]>,
    pub center_row: usize,
}

/// A face's grid of points near a walk (face_grid()): its offsets from the point it's found from (whole steps either
/// way), each point's place (row-major, I first; NaN where a curved triangle has no point), for a triangle how far
/// its long side is in steps of I + J, and the most steps it was let reach either way (face_grid()'s D)
pub(crate) struct Grid {
    pub(crate) di: (i64, i64),
    pub(crate) dj: (i64, i64),
    pub(crate) places: Vec<V3>,
    pub(crate) rem: f64,
    pub(crate) steps: i64,
}

/// A face's grid as the walk numbered its points: its face and first point (I, J), each point's row (-1: none,
/// row-major, count x width), whether it's inside the face (not on its sides), and the face's sides
struct FaceRows {
    face: usize,
    origin: (IBig, IBig),
    rows: Vec<i64>,
    count: usize,
    width: usize,
    inner: Vec<bool>,
    sides: usize,
}

impl Near {
    /// Row's key
    pub fn key(&self, row: usize) -> Key {
        match &self.points[row] {
            Point::Shared(key) => key.clone(),
            Point::Inside(f, x, y) => {
                let (i, j) = self.origins[*f].as_ref().expect("a point inside a face walked");
                Key::Face(*f, i + whole(*x), j + whole(*y))
            }
        }
    }
}

/// Two points in the order of their keys: a shared point is on a face's side, a vertex or an edge's, before every
/// point inside a face; inside one, their offsets from its grid's first point order them as their (I, J) do
fn key_order(a: &Point, b: &Point) -> std::cmp::Ordering {
    use std::cmp::Ordering::{Greater, Less};
    match (a, b) {
        (Point::Shared(x), Point::Shared(y)) => x.cmp(y),
        (Point::Shared(_), Point::Inside(..)) => Less,
        (Point::Inside(..), Point::Shared(_)) => Greater,
        (Point::Inside(f, x, y), Point::Inside(g, u, v)) => (f, x, y).cmp(&(g, u, v)),
    }
}

impl Grid {
    pub(crate) fn width(&self) -> usize {
        (self.dj.1 - self.dj.0 + 1) as usize
    }

    pub(crate) fn rows(&self) -> usize {
        (self.di.1 - self.di.0 + 1) as usize
    }
}

fn norm(x: V3) -> f64 {
    (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]).sqrt()
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn whole(x: i64) -> IBig {
    IBig::from(x)
}

/// A whole number as an i64 if it fits
fn small(x: &IBig) -> Option<i64> {
    i64::try_from(x.clone()).ok()
}

fn bad<T>(text: impl Into<String>) -> Result<T, Stop> {
    Err(Stop::Bad(text.into()))
}

impl Mesh {
    /// From each face's corners (vertex numbers, in its loop's order) and the chart's bounds of each face (sigma_lo,
    /// sigma_hi, bend), as the add-on's surface.Topology makes it: edges numbered as faces first meet them.
    pub fn new(faces: Vec<Vec<usize>>, sigma_lo: Vec<f64>, sigma_hi: Vec<f64>, bend: Vec<f64>) -> Result<Mesh, BadMesh> {
        let count = faces.len();
        if faces.iter().any(|f| f.len() != 3 && f.len() != 4) {
            return Err(BadMesh("a face that isn't a triangle or a quad".into()));
        }
        if sigma_lo.len() != count || sigma_hi.len() != count || bend.len() != count {
            return Err(BadMesh(format!("{count} faces, bounds for {}, {} and {}", sigma_lo.len(), sigma_hi.len(), bend.len())));
        }
        let vertices = faces.iter().flatten().max().map_or(0, |&v| v + 1);
        let mut edge_index: Map<(usize, usize), usize> = Map::default();
        let mut edge_sides: Vec<Vec<(usize, usize, bool)>> = Vec::new();
        let mut side_edge = Vec::with_capacity(count);
        let mut side_forward = Vec::with_capacity(count);
        let mut vertex_faces: Vec<Vec<(usize, usize)>> = vec![Vec::new(); vertices];
        for (f, corners) in faces.iter().enumerate() {
            let k = corners.len();
            let (mut edges, mut forwards) = (vec![0; k], vec![false; k]);
            for s in 0..k {
                let (a, b) = (corners[s], corners[(s + 1) % k]);
                let key = (a.min(b), a.max(b));
                let e = *edge_index.entry(key).or_insert_with(|| {
                    edge_sides.push(Vec::new());
                    edge_sides.len() - 1
                });
                edge_sides[e].push((f, s, a < b));
                edges[s] = e;
                forwards[s] = a < b;
                vertex_faces[corners[s]].push((f, s));
            }
            side_edge.push(edges);
            side_forward.push(forwards);
        }
        let vertex_edges = vertex_faces
            .iter()
            .map(|around| {
                let mut edges: Vec<usize> = around
                    .iter()
                    .flat_map(|&(f, c)| [side_edge[f][c], side_edge[f][(c + faces[f].len() - 1) % faces[f].len()]])
                    .collect();
                edges.sort_unstable();
                edges.dedup();
                edges
            })
            .collect();
        let sigma_most = sigma_hi.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        Ok(Mesh {
            sides: faces.iter().map(|f| f.len()).collect(),
            corners: faces,
            side_edge,
            side_forward,
            edge_sides,
            vertex_faces,
            vertex_edges,
            sigma_lo,
            sigma_hi,
            sigma_most,
            bend,
        })
    }

    pub fn len(&self) -> usize {
        self.sides.len()
    }

    /// Face f's sides (3 or 4)
    pub fn sides(&self, f: usize) -> usize {
        self.sides[f]
    }

    /// How far a step of face f's parameters moves its point at least, anywhere on it
    pub fn sigma_lo(&self, f: usize) -> f64 {
        self.sigma_lo[f]
    }

    /// How far a step of face f's parameters moves its point at most, anywhere on it
    pub fn sigma_hi(&self, f: usize) -> f64 {
        self.sigma_hi[f]
    }

    pub fn is_empty(&self) -> bool {
        self.sides.is_empty()
    }

    // ----- the lattice's points: keys, and the faces they're on -----

    /// The key of face f's point (I, J) at a level of M cells across
    pub fn key(&self, f: usize, i: &IBig, j: &IBig, m: &IBig) -> Key {
        let zero = IBig::ZERO;
        let (s, t) = if self.sides[f] == 4 {
            let (i0, im, j0, jm) = (*i == zero, i == m, *j == zero, j == m);
            let (on_u, on_v) = (i0 || im, j0 || jm);
            if on_u && on_v {
                return Key::Vertex(self.corners[f][[0, 1, 3, 2][im as usize + 2 * jm as usize]]);
            }
            if !(on_u || on_v) {
                return Key::Face(f, i.clone(), j.clone());
            }
            if j0 {
                (0, i.clone())
            } else if im {
                (1, j.clone())
            } else if jm {
                (2, m - i)
            } else {
                (3, m - j)
            }
        } else {
            let (on0, on1, on2) = (*j == zero, &(i + j) == m, *i == zero);
            if on0 as u8 + on1 as u8 + on2 as u8 >= 2 {
                return Key::Vertex(self.corners[f][if on2 && on0 { 0 } else if on0 { 1 } else { 2 }]);
            }
            if !(on0 || on1 || on2) {
                return Key::Face(f, i.clone(), j.clone());
            }
            if on0 {
                (0, i.clone())
            } else if on1 {
                (1, j.clone())
            } else {
                (2, m - j)
            }
        };
        Key::Edge(self.side_edge[f][s], if self.side_forward[f][s] { t } else { m - t })
    }

    /// The point t along side s of a face of k sides (from its corner s), as (I, J)
    pub(crate) fn side_point(k: usize, s: usize, t: &IBig, m: &IBig) -> (IBig, IBig) {
        let zero = IBig::ZERO;
        match (k, s) {
            (4, 0) | (3, 0) => (t.clone(), zero),
            (4, 1) => (m.clone(), t.clone()),
            (4, 2) => (m - t, m.clone()),
            (4, _) => (zero, m - t),
            (_, 1) => (m - t, t.clone()),
            _ => (zero, m - t),
        }
    }

    pub(crate) fn corner_point(k: usize, c: usize, m: &IBig) -> (IBig, IBig) {
        let zero = IBig::ZERO;
        match (k, c) {
            (_, 0) => (zero.clone(), zero),
            (_, 1) => (m.clone(), zero),
            (4, 2) => (m.clone(), m.clone()),
            _ => (zero, m.clone()),
        }
    }

    /// Face f's corners (its vertices) in its loop's order
    pub fn face_corners(&self, f: usize) -> &[usize] {
        &self.corners[f]
    }

    /// Every (face, I, J) a key is
    pub fn params(&self, key: &Key, m: &IBig) -> Vec<(usize, IBig, IBig)> {
        match key {
            Key::Face(f, i, j) => vec![(*f, i.clone(), j.clone())],
            Key::Edge(e, t) => self.edge_sides[*e]
                .iter()
                .map(|&(f, s, forward)| {
                    let (i, j) = Self::side_point(self.sides[f], s, &if forward { t.clone() } else { m - t }, m);
                    (f, i, j)
                })
                .collect(),
            Key::Vertex(v) => self.vertex_faces[*v]
                .iter()
                .map(|&(f, c)| {
                    let (i, j) = Self::corner_point(self.sides[f], c, m);
                    (f, i, j)
                })
                .collect(),
        }
    }

    /// A key's (I, J) in a face it's on
    pub fn param_in(&self, key: &Key, m: &IBig, face: usize) -> Option<(IBig, IBig)> {
        self.params(key, m).into_iter().find(|(f, _, _)| *f == face).map(|(_, i, j)| (i, j))
    }

    /// The face across face f's side s (None at the mesh's rim)
    pub fn across(&self, f: usize, s: usize) -> Option<usize> {
        self.edge_sides[self.side_edge[f][s]].iter().find(|&&(g, _, _)| g != f).map(|&(g, _, _)| g)
    }

    /// The face across face f's side s, the side of it that's the same edge (its first on it), and whether that side
    /// runs the same way (from the same corner) as f's: how a point along one side is counted along the other (None at
    /// the mesh's rim)
    pub fn side_across(&self, f: usize, s: usize) -> Option<(usize, usize, bool)> {
        let g = self.across(f, s)?;
        let edge = self.side_edge[f][s];
        let side = self.side_edge[g].iter().position(|&e| e == edge)?;
        Some((g, side, self.corners[g][side] == self.corners[f][s]))
    }

    /// A quad mesh's sides as arrays (the add-on's parts_substitution.topology_arrays()): each face's sides' edges and
    /// whether each runs from its edge's smaller vertex, each edge's vertices (smaller first), and the lowest numbered
    /// face on each edge and on each vertex (-1 for a vertex no face has). None where a face isn't a quad.
    #[allow(clippy::type_complexity)]
    pub fn quad_sides(&self) -> Option<(Vec<[i64; 4]>, Vec<[bool; 4]>, Vec<[i64; 2]>, Vec<i64>, Vec<i64>)> {
        if self.sides.iter().any(|&k| k != 4) {
            return None;
        }
        let side_edge = self.side_edge.iter().map(|e| [e[0] as i64, e[1] as i64, e[2] as i64, e[3] as i64]).collect();
        let side_forward = self.side_forward.iter().map(|f| [f[0], f[1], f[2], f[3]]).collect();
        let edges = self
            .edge_sides
            .iter()
            .map(|sides| {
                let &(f, s, forward) = &sides[0];
                let (a, b) = (self.corners[f][s] as i64, self.corners[f][(s + 1) % 4] as i64);
                if forward { [a, b] } else { [b, a] }
            })
            .collect();
        let edge_home = self.edge_sides.iter().map(|sides| sides.iter().map(|&(g, _, _)| g as i64).min().unwrap_or(-1)).collect();
        let vertex_home = self.vertex_faces.iter().map(|around| around.iter().map(|&(g, _)| g as i64).min().unwrap_or(-1)).collect();
        Some((side_edge, side_forward, edges, edge_home, vertex_home))
    }

    /// The sides of face f its point (I, J) is on
    fn sides_on(&self, f: usize, i: &IBig, j: &IBig, m: &IBig) -> Vec<usize> {
        let zero = IBig::ZERO;
        let on: Vec<bool> = if self.sides[f] == 4 {
            vec![*j == zero, i == m, j == m, *i == zero]
        } else {
            vec![*j == zero, &(i + j) == m, *i == zero]
        };
        (0..on.len()).filter(|&s| on[s]).collect()
    }

    /// A key's neighbors a cell away: inside a face along its steps; inside an edge along it either way and a step
    /// into each of its faces; at a corner along each of its edges. Each as (its key, a face both are on, the key's
    /// (I, J) there, the neighbor's).
    #[allow(clippy::type_complexity)]
    pub fn neighbors(&self, key: &Key, m: &IBig) -> Vec<(Key, usize, (IBig, IBig), (IBig, IBig))> {
        let mut out = Vec::new();
        match key {
            Key::Face(f, i, j) => {
                for &(di, dj) in steps(self.sides[*f]) {
                    let (ti, tj) = (i + whole(di), j + whole(dj));
                    out.push((self.key(*f, &ti, &tj, m), *f, (i.clone(), j.clone()), (ti, tj)));
                }
            }
            Key::Edge(e, t) => {
                let (f, s, forward) = self.edge_sides[*e][0];
                let k = self.sides[f];
                let here = Self::side_point(k, s, &if forward { t.clone() } else { m - t }, m);
                for step in [1, -1] {
                    let along = t + whole(step);
                    let there = Self::side_point(k, s, &if forward { along.clone() } else { m - &along }, m);
                    out.push((self.key(f, &there.0, &there.1, m), f, here.clone(), there));
                }
                for &(f, s, forward) in &self.edge_sides[*e] {
                    let k = self.sides[f];
                    let here = Self::side_point(k, s, &if forward { t.clone() } else { m - t }, m);
                    for &(di, dj) in inward(k, s) {
                        let there = (&here.0 + whole(di), &here.1 + whole(dj));
                        out.push((self.key(f, &there.0, &there.1, m), f, here.clone(), there));
                    }
                }
            }
            Key::Vertex(v) => {
                for &e in &self.vertex_edges[*v] {
                    let (f, s, _forward) = self.edge_sides[e][0];
                    let k = self.sides[f];
                    let at_start = self.corners[f][s] == *v;
                    let (from, to) = if at_start { (IBig::ZERO, IBig::ONE) } else { (m.clone(), m - IBig::ONE) };
                    let here = Self::side_point(k, s, &from, m);
                    let there = Self::side_point(k, s, &to, m);
                    out.push((self.key(f, &there.0, &there.1, m), f, here, there));
                }
            }
        }
        out
    }

    // ----- a face's points near the walk -----

    /// Face f's points (I + gi, J + gj) of a level of M cells across from its point (I, J), in the level's own units
    /// (the mesh's times M): a flat face's bilinear patch exactly; a smooth chart's regular face from its patch's
    /// expansion about (I, J), an irregular one's from its leaves (in floats on a level of 2^24 cells or fewer,
    /// exactly past that), as the add-on's charts' grid_offsets() work them out.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn grid_offsets(chart: &Chart, f: usize, i: &IBig, j: &IBig, m: &IBig, gi: &[f64], gj: &[f64]) -> Result<Vec<V3>, Stop> {
        match chart {
            Chart::Flat(flat) => Ok(gi.iter().zip(gj).map(|(&x, &y)| flat.grid_offset(f, i, j, m, x, y)).collect()),
            Chart::Smooth(smooth) => {
                if smooth.regular[f] {
                    let n = smooth.order;
                    let size = n * n * 3;
                    let mut e = shifted(&smooth.patches[f * size..(f + 1) * size], n, quotient(i, m), quotient(j, m));
                    let inv_m = quotient(&IBig::ONE, m);
                    for a in 0..n {
                        for b in 0..n {
                            let step = if a + b > 0 { inv_m.powf((a + b) as f64 - 1.0) } else { 0.0 };
                            for x in 0..3 {
                                e[(a * n + b) * 3 + x] *= step;
                            }
                        }
                    }
                    let found = patch::values(&e, n, gi, gj, 0, 0).map_err(|error| Stop::Bad(format!("{error:?}")))?;
                    return Ok(found.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect());
                }
                let bits = m.bit_len();
                if bits <= FLOAT_LEVEL_BITS + 1 && *m <= (IBig::ONE << FLOAT_LEVEL_BITS) {
                    // In floats, from the float tree (by a border as deep as the steps need)
                    let depth = BORDER_DEPTH.min(COARSE_DEPTH.max(bits / 2 + 12));
                    let (step, u, v) = (quotient(&IBig::ONE, m), quotient(i, m), quotient(j, m));
                    let faces = vec![f as i64; gi.len()];
                    let us: Vec<f64> = gi.iter().map(|&x| u + step * x).collect();
                    let vs: Vec<f64> = gj.iter().map(|&y| v + step * y).collect();
                    let points = smooth.evaluate(&faces, &us, &vs, &[(0, 0)], Some(depth))?;
                    let base = smooth.evaluate(&[f as i64], &[u], &[v], &[(0, 0)], Some(depth))?;
                    let base = [base[0][0], base[0][1], base[0][2]];
                    return Ok(points[0]
                        .chunks_exact(3)
                        .map(|p| [(p[0] - base[0]) / step, (p[1] - base[1]) / step, (p[2] - base[2]) / step])
                        .collect());
                }
                let (u, v, h) = (RBig::from(i.clone()) / RBig::from(m.clone()), RBig::from(j.clone()) / RBig::from(m.clone()),
                                 RBig::ONE / RBig::from(m.clone()));
                smooth.offsets(f, &u, &v, &h, gi, gj)
            }
        }
    }

    /// Faces' Jacobians' columns at float (u, v), as the add-on's charts' jacobians() give them (a smooth chart's
    /// walked down its irregular faces' trees as far as COARSE_DEPTH by a border)
    fn jacobians(chart: &Chart, faces: &[i64], u: &[f64], v: &[f64]) -> Result<Vec<(V3, V3)>, Stop> {
        match chart {
            Chart::Flat(flat) => Ok((0..faces.len()).map(|t| flat.jacobian(faces[t] as usize, u[t], v[t])).collect()),
            Chart::Smooth(smooth) => {
                let found = smooth.evaluate(faces, u, v, &[(1, 0), (0, 1)], Some(COARSE_DEPTH))?;
                Ok((0..faces.len())
                    .map(|t| ([found[0][3 * t], found[0][3 * t + 1], found[0][3 * t + 2]], [found[1][3 * t], found[1][3 * t + 1], found[1][3 * t + 2]]))
                    .collect())
            }
        }
    }

    /// How many steps along I and along J a point far away (the level's units) from face f's point (I, J) is at most,
    /// and a step's length there at most (the add-on's surface.local_steps()): the box round the ball's preimage under
    /// the face's Jacobian there, LOCAL_MARGIN wider and a step more; None where the Jacobian may change across it by
    /// more than LOCAL_BEND of its least stretch, or is degenerate there.
    #[allow(clippy::too_many_arguments)]
    fn local_steps(&self, chart: &Chart, f: usize, i: &IBig, j: &IBig, m: &IBig, far: f64) -> Result<Option<(i64, i64, f64)>, Stop> {
        let (a, b) = Self::jacobians(chart, &[f as i64], &[quotient(i, m)], &[quotient(j, m)])?[0];
        let (aa, ab, bb) = (dot(a, a), dot(a, b), dot(b, b));
        let det = aa * bb - ab * ab;
        if !(det > 0.0 && det.is_finite()) {
            return Ok(None);
        }
        let (mean, gap) = ((aa + bb) / 2.0, ((aa - bb) / 2.0).hypot(ab));
        let (least, most) = ((mean - gap).max(0.0).sqrt(), (mean + gap).sqrt());
        let steps_i = norm([bb * a[0] - ab * b[0], bb * a[1] - ab * b[1], bb * a[2] - ab * b[2]]) / det;
        let steps_j = norm([aa * b[0] - ab * a[0], aa * b[1] - ab * a[1], aa * b[2] - ab * a[2]]) / det;
        let (di, dj) = (far * steps_i * LOCAL_MARGIN + 1.0, far * steps_j * LOCAL_MARGIN + 1.0);
        if !(di.is_finite() && dj.is_finite()) {
            return Ok(None);
        }
        let change = self.bend[f] * di.hypot(dj) * quotient(&IBig::ONE, m);
        // (A NaN change is no reason to trust it)
        #[allow(clippy::neg_cmp_op_on_partial_ord)]
        if !(change <= LOCAL_BEND * least) {
            return Ok(None);
        }
        Ok(Some((di.ceil() as i64, dj.ceil() as i64, most * (1.0 + LOCAL_BEND) * 2f64.sqrt())))
    }

    /// The grid of face f's points di and dj steps either way of its point (I, J) placed at reference (the walk's
    /// units: scale times the level's own), cut at the face's sides; a curved triangle's points past its long side
    /// NaN (a subdivision surface has no piece there)
    #[allow(clippy::too_many_arguments)]
    fn grid(&self, chart: &Chart, f: usize, i: &IBig, j: &IBig, m: &IBig, reference: V3, di: i64, dj: i64, scale: f64) -> Result<Grid, Stop> {
        let span = |at: &IBig, d: i64| -> (i64, i64) {
            let d_big = whole(d);
            let low = if at < &d_big { small(at).unwrap_or(d) } else { d };
            let room = m - at;
            let high = if room < d_big { small(&room).unwrap_or(d) } else { d };
            (-low, high)
        };
        let (ri, rj) = (span(i, di), span(j, dj));
        let rem_big = m - i - j;
        let cap = IBig::ONE << 60;
        let rem = quotient(&if rem_big < cap { rem_big } else { cap }, &IBig::ONE);
        let triangle = self.sides[f] == 3 && !chart.flat();
        let (mut gi, mut gj, mut at) = (Vec::new(), Vec::new(), Vec::new());
        let width = (rj.1 - rj.0 + 1) as usize;
        let count = (ri.1 - ri.0 + 1) as usize * width;
        for x in ri.0..=ri.1 {
            for y in rj.0..=rj.1 {
                if !triangle || (x + y) as f64 <= rem {
                    gi.push(x as f64);
                    gj.push(y as f64);
                    at.push(((x - ri.0) as usize) * width + (y - rj.0) as usize);
                }
            }
        }
        let offsets = Self::grid_offsets(chart, f, i, j, m, &gi, &gj)?;
        let mut places = vec![[f64::NAN; 3]; count];
        for (&k, o) in at.iter().zip(&offsets) {
            places[k] = [reference[0] + scale * o[0], reference[1] + scale * o[1], reference[2] + scale * o[2]];
        }
        Ok(Grid { di: ri, dj: rj, places, rem, steps: di.max(dj) })
    }

    /// The grid of face f's points within reach of the walk's origin, found from its point (I, J) placed at reference
    /// (the add-on's surface.face_grid(), in scale times the level's own units): as many steps either way as the face's
    /// Jacobian there takes to reach that far (local_steps()), unless a point where the grid stops short of the face's
    /// sides is within reach; else as many as its least stretch anywhere takes; no more than cap
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn face_grid(
        &self, chart: &Chart, f: usize, i: &IBig, j: &IBig, m: &IBig, reference: V3, reach: f64, cap: i64, scale: f64,
    ) -> Result<Grid, Stop> {
        let distance = norm(reference) + reach;
        let sigma = self.sigma_lo[f].max(1e-12 * self.sigma_hi[f]).max(1e-300) * scale;
        let far = distance / sigma;
        let d = if far.is_finite() { ((far.ceil() as i64).saturating_add(1)).min(cap) } else { cap };
        let extent = |at: &IBig| -> u128 {
            let d_big = whole(d);
            let low = if at < &d_big { at.clone() } else { d_big.clone() };
            let room = m - at;
            let high = if room < d_big { room } else { d_big };
            u128::try_from(low + high + IBig::ONE).unwrap_or(u128::MAX)
        };
        if extent(i).saturating_mul(extent(j)) > LOCAL_LEAST {
            if let Some((di, dj, step)) = self.local_steps(chart, f, i, j, m, distance / scale)? {
                if di < d || dj < d {
                    let (di, dj) = (di.min(d), dj.min(d));
                    let grid = self.grid(chart, f, i, j, m, reference, di, dj, scale)?;
                    if !self.short_of(f, i, j, m, di, dj, &grid, reach + step * scale) {
                        return Ok(grid);
                    }
                }
            }
        }
        self.grid(chart, f, i, j, m, reference, d, d, scale)
    }

    /// Whether any of a grid's points where it stops short of the face's sides is within reach (within): then the
    /// window goes on past it
    #[allow(clippy::too_many_arguments)]
    fn short_of(&self, f: usize, i: &IBig, j: &IBig, m: &IBig, di: i64, dj: i64, grid: &Grid, within: f64) -> bool {
        let (rows, width) = (grid.rows(), grid.width());
        let near = |x: usize, y: usize| -> bool {
            let p = grid.places[x * width + y];
            let triangle_out = self.sides[f] == 3 && (grid.di.0 + x as i64 + grid.dj.0 + y as i64) as f64 > grid.rem;
            norm(p) <= within && !triangle_out
        };
        let (di, dj) = (whole(di), whole(dj));
        (i > &di && (0..width).any(|y| near(0, y)))
            || (&(i + &di) < m && (0..width).any(|y| near(rows - 1, y)))
            || (j > &dj && (0..rows).any(|x| near(x, 0)))
            || (&(j + &dj) < m && (0..rows).any(|x| near(x, width - 1)))
    }

    /// The surface's normal at a key: its face's, or on an edge or a corner, the mean of its faces' (each as the
    /// chart's normals() take it); where those cancel (the mesh folds back on itself there), its first face's
    fn key_normals(&self, chart: &Chart, keys: &[&Key], m: &IBig) -> Result<Vec<V3>, Stop> {
        let (mut rows, mut faces, mut us, mut vs) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (r, key) in keys.iter().enumerate() {
            for (f, i, j) in self.params(key, m) {
                rows.push(r);
                faces.push(f as i64);
                us.push(quotient(&i, m));
                vs.push(quotient(&j, m));
            }
        }
        let normals = chart.normals(&faces, &us, &vs)?;
        let mut sums = vec![[0.0; 3]; keys.len()];
        let mut counts = vec![0usize; keys.len()];
        let mut first: Vec<Option<V3>> = vec![None; keys.len()];
        for (&r, n) in rows.iter().zip(&normals) {
            for x in 0..3 {
                sums[r][x] += n[x];
            }
            counts[r] += 1;
            first[r].get_or_insert(*n);
        }
        Ok((0..keys.len())
            .map(|r| {
                let length = norm(sums[r]);
                if length > NORMALS_CANCEL * counts[r] as f64 {
                    [sums[r][0] / length, sums[r][1] / length, sums[r][2] / length]
                } else {
                    first[r].unwrap_or([0.0; 3])
                }
            })
            .collect())
    }

    /// How steeply the surface falls away from each key's tangent plane (the add-on's Topology.key_slopes()): the
    /// tangent of the most any of its faces is tilted from its normal (the mean of theirs), at most 5; 0 inside a face
    fn slopes(&self, chart: &Chart, points: &[Point], m: &IBig) -> Result<Vec<f64>, Stop> {
        let mut out = vec![0.0; points.len()];
        let (mut rows, mut faces, mut us, mut vs) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for (r, point) in points.iter().enumerate() {
            let Point::Shared(key) = point else { continue };
            if matches!(key, Key::Face(..)) {
                continue;
            }
            for (f, i, j) in self.params(key, m) {
                rows.push(r);
                faces.push(f as i64);
                us.push(quotient(&i, m));
                vs.push(quotient(&j, m));
            }
        }
        if rows.is_empty() {
            return Ok(out);
        }
        let normals = chart.normals(&faces, &us, &vs)?;
        let mut sums = vec![[0.0; 3]; points.len()];
        let mut counts = vec![0usize; points.len()];
        let mut first: Vec<Option<V3>> = vec![None; points.len()];
        for (&r, n) in rows.iter().zip(&normals) {
            for x in 0..3 {
                sums[r][x] += n[x];
            }
            counts[r] += 1;
            first[r].get_or_insert(*n);
        }
        let mean: Vec<V3> = (0..points.len())
            .map(|r| {
                let length = norm(sums[r]);
                if length > NORMALS_CANCEL * counts[r] as f64 {
                    [sums[r][0] / length, sums[r][1] / length, sums[r][2] / length]
                } else {
                    first[r].unwrap_or([0.0; 3])
                }
            })
            .collect();
        for (&r, n) in rows.iter().zip(&normals) {
            let c = dot(*n, mean[r]);
            let tilt = (1.0 - c * c).max(0.0).sqrt() / c.max(0.2);
            out[r] = out[r].max(tilt);
        }
        Ok(out)
    }

    /// The radius in the level's own units (radius times the mean step from center to its neighbors) and the reach a
    /// point has to be within to be a neighbor of one inside it (the add-on's LocalLattice.reach())
    fn reach(&self, chart: &Chart, m: &IBig, center: &Key, radius: f64) -> Result<(f64, f64), Stop> {
        let neighbors = self.neighbors(center, m);
        let mut total = 0.0;
        for (_key, f, (i0, j0), (i1, j1)) in &neighbors {
            let (si, sj) = (small(&(i1 - i0)).unwrap_or(0) as f64, small(&(j1 - j0)).unwrap_or(0) as f64);
            total += norm(Self::grid_offsets(chart, *f, i0, j0, m, &[si], &[sj])?[0]);
        }
        let r_in = radius * total / neighbors.len().max(1) as f64;
        Ok((r_in, r_in + 2.0 * self.sigma_most))
    }

    /// A level's points (M cells across a face) near its point center out to radius cells (the mean distance from
    /// center to its neighbors) and a ring more, found face by face from center's (the add-on's
    /// LocalLattice.by_faces() and the edges and ranks its constructor works out): in each face reached, the grid of
    /// its points within reach, from a point of it already placed, then the faces across the sides its points within
    /// reach are on, from those points.
    pub fn near(&self, chart: &Chart, m: &IBig, center: &Key, radius: f64) -> Result<Near, Stop> {
        if chart.len() != self.len() {
            return bad(format!("a chart of {} faces for a mesh of {}", chart.len(), self.len()));
        }
        if *m <= IBig::ZERO {
            return bad("a level of no cells");
        }
        let (r_in, r_out) = self.reach(chart, m, center, radius)?;
        let cap = 4 * radius.ceil() as i64 + 16;
        let inv_m = quotient(&IBig::ONE, m);
        let mut points: Vec<Point> = Vec::new();
        let mut places: Vec<V3> = Vec::new();
        let mut normals: Vec<V3> = Vec::new();
        // The shared points by key; a point inside a face is found by its face's grid (grid_of)
        let mut index: Map<Key, usize> = Map::default();
        let mut grids: Vec<FaceRows> = Vec::new();
        let mut grid_of: Vec<Option<usize>> = vec![None; self.len()];
        let mut queue: VecDeque<(usize, IBig, IBig, V3)> =
            self.params(center, m).into_iter().map(|(f, i, j)| (f, i, j, [0.0; 3])).collect();
        let mut done = vec![false; self.len()];
        while let Some((f, ir, jr, reference)) = queue.pop_front() {
            if done[f] {
                continue;
            }
            done[f] = true;
            let k = self.sides[f];
            let grid = self.face_grid(chart, f, &ir, &jr, m, reference, r_out, cap, 1.0)?;
            let (rows_n, width) = (grid.rows(), grid.width());
            let (di0, dj0) = (grid.di.0, grid.dj.0);
            let origin = (&ir + whole(di0), &jr + whole(dj0));
            let first_i = origin.0 == IBig::ZERO;
            let first_j = origin.1 == IBig::ZERO;
            let last_i = &(&ir + whole(grid.di.1)) == m;
            let last_j = &(&jr + whole(grid.dj.1)) == m;
            let mut keep = vec![false; rows_n * width];
            let mut inner = vec![true; rows_n * width];
            for x in 0..rows_n {
                for y in 0..width {
                    let q = x * width + y;
                    keep[q] = norm(grid.places[q]) <= r_out;
                    if x == 0 && first_i || y == 0 && first_j {
                        inner[q] = false;
                    }
                    if k == 4 {
                        if x == rows_n - 1 && last_i || y == width - 1 && last_j {
                            inner[q] = false;
                        }
                    } else {
                        let sum = (di0 + x as i64 + dj0 + y as i64) as f64;
                        keep[q] &= sum <= grid.rem;
                        inner[q] &= sum < grid.rem;
                    }
                }
            }
            let mut rows = vec![-1i64; rows_n * width];
            // Inside the face: its own points, all at once
            let inside: Vec<usize> = (0..rows_n * width).filter(|&q| keep[q] && inner[q]).collect();
            let (u0, v0) = (quotient(&ir, m), quotient(&jr, m));
            let faces = vec![f as i64; inside.len()];
            let us: Vec<f64> = inside.iter().map(|&q| u0 + (di0 + (q / width) as i64) as f64 * inv_m).collect();
            let vs: Vec<f64> = inside.iter().map(|&q| v0 + (dj0 + (q % width) as i64) as f64 * inv_m).collect();
            let frames = Self::jacobians(chart, &faces, &us, &vs)?;
            for (&q, (ju, jv)) in inside.iter().zip(frames) {
                let n = cross(ju, jv);
                let length = norm(n).max(1e-300);
                rows[q] = points.len() as i64;
                points.push(Point::Inside(f, (q / width) as i64, (q % width) as i64));
                places.push(grid.places[q]);
                normals.push([n[0] / length, n[1] / length, n[2] / length]);
            }
            // On its sides: the points shared with the faces round it, and on to those faces
            let shared: Vec<usize> = (0..rows_n * width).filter(|&q| keep[q] && !inner[q]).collect();
            let mut fresh: Vec<(usize, Key)> = Vec::new();
            for &q in &shared {
                let (i, j) = (&origin.0 + whole((q / width) as i64), &origin.1 + whole((q % width) as i64));
                let key = self.key(f, &i, &j, m);
                let row = match index.get(&key) {
                    Some(&row) => row,
                    None => {
                        let row = points.len();
                        index.insert(key.clone(), row);
                        points.push(Point::Shared(key.clone()));
                        places.push(grid.places[q]);
                        normals.push([0.0; 3]);
                        fresh.push((row, key.clone()));
                        row
                    }
                };
                rows[q] = row as i64;
                for s in self.sides_on(f, &i, &j, m) {
                    if let Some(g) = self.across(f, s) {
                        if !done[g] {
                            if let Some((ig, jg)) = self.param_in(&key, m, g) {
                                queue.push_back((g, ig, jg, grid.places[q]));
                            }
                        }
                    }
                }
            }
            if !fresh.is_empty() {
                let found = self.key_normals(chart, &fresh.iter().map(|(_, key)| key).collect::<Vec<_>>(), m)?;
                for ((row, _), n) in fresh.iter().zip(found) {
                    normals[*row] = n;
                }
            }
            grid_of[f] = Some(grids.len());
            grids.push(FaceRows { face: f, origin, rows, count: rows_n, width, inner, sides: k });
        }
        // A key's row: a shared one's by key, one inside a face by its face's grid
        let row_of = |key: &Key| -> Option<usize> {
            match key {
                Key::Face(f, i, j) => {
                    let grid = &grids[grid_of[*f]?];
                    let (x, y) = (small(&(i - &grid.origin.0))?, small(&(j - &grid.origin.1))?);
                    if x < 0 || y < 0 || x >= grid.count as i64 || y >= grid.width as i64 {
                        return None;
                    }
                    let q = x as usize * grid.width + y as usize;
                    if grid.inner[q] && grid.rows[q] >= 0 { Some(grid.rows[q] as usize) } else { None }
                }
                _ => index.get(key).copied(),
            }
        };
        let count = points.len();
        let center_row = row_of(center).ok_or_else(|| Stop::Bad("the center isn't among the points found".into()))?;
        let inner: Vec<bool> = places.iter().map(|&p| norm(p) <= r_in).collect();
        let slopes = self.slopes(chart, &points, m)?;
        // Neighbors: inside a face from its grid, along its steps; a shared point's by key
        let shared: Vec<(usize, Vec<Key>)> = points
            .iter()
            .enumerate()
            .filter_map(|(row, point)| match point {
                Point::Shared(key) => Some((row, self.neighbors(key, m).into_iter().map(|(nb, ..)| nb).collect())),
                Point::Inside(..) => None,
            })
            .collect();
        let width = grids
            .iter()
            .map(|g| steps(g.sides).len())
            .chain(shared.iter().map(|(_, nbs)| nbs.len()))
            .chain([4])
            .max()
            .unwrap_or(4);
        let mut neighbors = vec![-1i64; count * width];
        for grid in &grids {
            for x in 0..grid.count {
                for y in 0..grid.width {
                    let q = x * grid.width + y;
                    if grid.rows[q] < 0 || !grid.inner[q] {
                        continue;
                    }
                    for (slot, &(sx, sy)) in steps(grid.sides).iter().enumerate() {
                        let (tx, ty) = (x as i64 + sx, y as i64 + sy);
                        let there = if tx < 0 || ty < 0 || tx >= grid.count as i64 || ty >= grid.width as i64 {
                            -1
                        } else {
                            grid.rows[tx as usize * grid.width + ty as usize]
                        };
                        neighbors[grid.rows[q] as usize * width + slot] = there;
                    }
                }
            }
        }
        for (row, nbs) in &shared {
            for (slot, nb) in nbs.iter().enumerate() {
                neighbors[row * width + slot] = row_of(nb).map_or(-1, |r| r as i64);
            }
        }
        // Each point's rank among the keys in order, and the edges between inner points, each once, the smaller key
        // first, slot by slot
        let mut order: Vec<usize> = (0..count).collect();
        order.sort_by(|&a, &b| key_order(&points[a], &points[b]));
        let mut rank = vec![0usize; count];
        for (r, &row) in order.iter().enumerate() {
            rank[row] = r;
        }
        let inner_rows: Vec<usize> = (0..count).filter(|&r| inner[r]).collect();
        let mut edges = Vec::new();
        for slot in 0..width {
            for &i in &inner_rows {
                let j = neighbors[i * width + slot];
                if j >= 0 && (j as usize) > i && inner[j as usize] {
                    let j = j as usize;
                    edges.push(if rank[i] > rank[j] { [j as i64, i as i64] } else { [i as i64, j as i64] });
                }
            }
        }
        let mut origins = vec![None; self.len()];
        for grid in grids {
            origins[grid.face] = Some(grid.origin);
        }
        Ok(Near { points, origins, places, normals, slopes, inner, neighbors, width, edges, center_row })
    }
}

/// A coarse level's whole lattice (the add-on's surface.LevelLattice, kept whole while it's at most GLOBAL_POINTS
/// points): every face's grid of points, each key once in the order the faces first have it (face by face, I then J),
/// its place (the mesh's units), normal (its faces' normals summed, as key_normal() has it where they cancel), slope,
/// neighbors (rows, -1 for none: inside a face along its steps, a shared point's as [`Mesh::neighbors`] lists them) and
/// rank among the keys in order. Unlike a walk from a point ([`Mesh::near`]), it has every island of a mesh (Suzanne's
/// eyes) and every point however far round the surface it is.
#[derive(Debug, Clone)]
pub struct Whole {
    keys: Vec<Key>,
    index: Map<Key, usize>,
    places: Vec<V3>,
    normals: Vec<V3>,
    slopes: Vec<f64>,
    neighbors: Vec<i64>,
    width: usize,
    rank: Vec<usize>,
}

impl Mesh {
    /// The whole lattice of a level of m cells across ([`Whole`])
    pub fn whole(&self, chart: &Chart, m: &IBig) -> Result<Whole, Stop> {
        let size = small(m).filter(|&s| s > 0 && s <= 1 << 20).ok_or_else(|| Stop::Bad("a whole level too fine to keep".into()))?;
        let mf = size as f64;
        let mut keys: Vec<Key> = Vec::new();
        let mut index: Map<Key, usize> = Map::default();
        let (mut faces, mut us, mut vs, mut first) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut rows_of: Vec<Vec<i64>> = Vec::with_capacity(self.len());
        // Each face's grid (I, J) to its rows, and every occurrence's row (for the normals' sums)
        let mut occurrences: Vec<usize> = Vec::new();
        for f in 0..self.len() {
            let triangle = self.sides[f] == 3;
            let mut rows = vec![-1i64; ((size + 1) * (size + 1)) as usize];
            for i in 0..=size {
                for j in 0..=size {
                    if triangle && i + j > size {
                        continue;
                    }
                    let key = self.key(f, &whole(i), &whole(j), m);
                    let row = match index.get(&key) {
                        Some(&row) => row,
                        None => {
                            let row = keys.len();
                            index.insert(key.clone(), row);
                            keys.push(key);
                            first.push(faces.len());
                            row
                        }
                    };
                    rows[(i * (size + 1) + j) as usize] = row as i64;
                    faces.push(f as i64);
                    us.push(i as f64 / mf);
                    vs.push(j as f64 / mf);
                    occurrences.push(row);
                }
            }
            rows_of.push(rows);
        }
        let count = keys.len();
        let points = chart.points(&first.iter().map(|&o| faces[o]).collect::<Vec<_>>(), &first.iter().map(|&o| us[o]).collect::<Vec<_>>(), &first.iter().map(|&o| vs[o]).collect::<Vec<_>>())?;
        let mut total = vec![[0.0; 3]; count];
        let mut counts = vec![0usize; count];
        for (o, (ju, jv)) in Self::jacobians(chart, &faces, &us, &vs)?.into_iter().enumerate() {
            let n = cross(ju, jv);
            let length = norm(n).max(1e-300);
            let r = occurrences[o];
            for x in 0..3 {
                total[r][x] += n[x] / length;
            }
            counts[r] += 1;
        }
        let mut normals: Vec<V3> = total.iter().map(|t| { let l = norm(*t).max(1e-300); [t[0] / l, t[1] / l, t[2] / l] }).collect();
        // (Not "<=": a NaN sum cancels too)
        #[allow(clippy::neg_cmp_op_on_partial_ord)]
        let cancelled: Vec<usize> = (0..count).filter(|&r| !(norm(total[r]) > NORMALS_CANCEL * counts[r] as f64)).collect();
        if !cancelled.is_empty() {
            let found = self.key_normals(chart, &cancelled.iter().map(|&r| &keys[r]).collect::<Vec<_>>(), m)?;
            for (&r, n) in cancelled.iter().zip(found) {
                normals[r] = n;
            }
        }
        let as_points: Vec<Point> = keys.iter().map(|key| Point::Shared(key.clone())).collect();
        let slopes = self.slopes(chart, &as_points, m)?;
        // Neighbors: a point inside a face along its face's steps, the rest by key
        let around: Vec<(usize, Vec<Key>)> = keys
            .iter()
            .enumerate()
            .filter(|(_, key)| !matches!(key, Key::Face(..)))
            .map(|(row, key)| (row, self.neighbors(key, m).into_iter().map(|(nb, ..)| nb).collect()))
            .collect();
        let inside_sides: Vec<usize> = keys.iter().filter_map(|key| if let Key::Face(f, ..) = key { Some(self.sides[*f]) } else { None }).collect();
        let width = around.iter().map(|(_, nbs)| nbs.len()).chain(inside_sides.iter().map(|&k| steps(k).len())).max().unwrap_or(4);
        let mut neighbors = vec![-1i64; count * width];
        for (row, nbs) in &around {
            for (slot, nb) in nbs.iter().enumerate() {
                neighbors[row * width + slot] = index.get(nb).map_or(-1, |&r| r as i64);
            }
        }
        for (row, key) in keys.iter().enumerate() {
            let Key::Face(f, i, j) = key else { continue };
            let (Some(i), Some(j)) = (small(i), small(j)) else { continue };
            for (slot, &(di, dj)) in steps(self.sides[*f]).iter().enumerate() {
                let (ti, tj) = (i + di, j + dj);
                if ti < 0 || tj < 0 || ti > size || tj > size {
                    continue;
                }
                neighbors[row * width + slot] = rows_of[*f][(ti * (size + 1) + tj) as usize];
            }
        }
        let mut order: Vec<usize> = (0..count).collect();
        order.sort_by(|&a, &b| keys[a].cmp(&keys[b]));
        let mut rank = vec![0usize; count];
        for (r, &row) in order.iter().enumerate() {
            rank[row] = r;
        }
        Ok(Whole { keys, index, places: points, normals, slopes, neighbors, width, rank })
    }
}

impl Whole {
    /// Its points within radius cells of center and a ring more, as [`Mesh::near`] gives a level's (the add-on's
    /// LocalLattice.from_level()): every point within reach in a straight line, in the whole lattice's order, places
    /// in the level's own units from center
    pub fn near(&self, mesh: &Mesh, chart: &Chart, m: &IBig, center: &Key, radius: f64) -> Result<Near, Stop> {
        let (r_in, r_out) = mesh.reach(chart, m, center, radius)?;
        let c = *self.index.get(center).ok_or_else(|| Stop::Bad("the center isn't a point of the level".into()))?;
        let mf = crate::numbers::int_float(m);
        let from = self.places[c];
        let all: Vec<V3> = self.places.iter().map(|p| [(p[0] - from[0]) * mf, (p[1] - from[1]) * mf, (p[2] - from[2]) * mf]).collect();
        let rows: Vec<usize> = (0..all.len()).filter(|&r| norm(all[r]) <= r_out).collect();
        let mut new = vec![-1i64; all.len()];
        for (n, &r) in rows.iter().enumerate() {
            new[r] = n as i64;
        }
        let width = self.width;
        let mut neighbors = vec![-1i64; rows.len() * width];
        for (n, &r) in rows.iter().enumerate() {
            for slot in 0..width {
                let nb = self.neighbors[r * width + slot];
                neighbors[n * width + slot] = if nb >= 0 { new[nb as usize] } else { -1 };
            }
        }
        let places: Vec<V3> = rows.iter().map(|&r| all[r]).collect();
        let inner: Vec<bool> = places.iter().map(|&p| norm(p) <= r_in).collect();
        let rank: Vec<usize> = rows.iter().map(|&r| self.rank[r]).collect();
        let inner_rows: Vec<usize> = (0..rows.len()).filter(|&r| inner[r]).collect();
        let mut edges = Vec::new();
        for slot in 0..width {
            for &i in &inner_rows {
                let j = neighbors[i * width + slot];
                if j >= 0 && (j as usize) > i && inner[j as usize] {
                    let j = j as usize;
                    edges.push(if rank[i] > rank[j] { [j as i64, i as i64] } else { [i as i64, j as i64] });
                }
            }
        }
        Ok(Near {
            points: rows.iter().map(|&r| Point::Shared(self.keys[r].clone())).collect(),
            origins: vec![None; mesh.len()],
            places,
            normals: rows.iter().map(|&r| self.normals[r]).collect(),
            slopes: rows.iter().map(|&r| self.slopes[r]).collect(),
            inner,
            neighbors,
            width,
            edges,
            center_row: new[c].max(0) as usize,
        })
    }
}
