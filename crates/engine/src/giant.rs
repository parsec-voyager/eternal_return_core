//! A giant level's 3D pieces on a mesh's lattice (a square or triangle map's), worked out for the camera exactly, all
//! in one: what each piece stands on (the add-on's surface.piece_stand(), with its Known: the lattice keys' exact
//! points, each worked out once a level; their offsets from the piece's first point, rounded once in the level's own
//! units; their normals; a vertex piece's stretch; an edge piece's scales from its vertices' sizes; and the camera's
//! exact offset from the piece's first point), then the pieces themselves ([`pieces::giant_pieces`]). In Python the
//! stands were Fractions a key at a time, some three fifths of a giant window's build.

use dashu::integer::IBig;
use dashu::rational::RBig;

use std::collections::BTreeMap;

use crate::below::World;
use crate::chart::{Chart, V3};
use crate::hash::Map;
use crate::keep::{Frames, exact_point_on};
use crate::layout::{Solids, foot_stretch};
use crate::mesh::{Key, Mesh};
use crate::near::NORMALS_CANCEL;
use crate::numbers::{Element, Q5, numpy_sum, quotient};
use crate::pieces::{self, Camera, Cameras, Faces, Given, Shape};
use crate::rule::Rule;
use crate::smooth::{Stop, of_float};

/// What's asked of a giant level: its cells across a face (m), its pieces (each one's kind, 0 a vertex piece on its
/// vertex then that one's neighbors, 1 an edge piece on its two ends, the smaller key first), the camera (in units
/// from the anchor's point: the add-on's camera over rho), what a vertex piece's foot needs for its stretch (foot:
/// vertex_top, vertex_low and vertex_plan; the rest unused), the window (map units), and how far off (map units) a
/// piece worked out in floats may be (float_within: the add-on's EXACT_SHARE of the drone's height; 0, every piece
/// exactly)
pub struct Asked<'a> {
    pub m: &'a IBig,
    pub pieces: &'a [(i64, Vec<Key>)],
    pub camera: V3,
    pub foot: &'a Solids,
    pub window: f64,
    pub float_within: f64,
}

/// How far a float64 puts a point, as a share of its distance from where it's measured from (the add-on's
/// parts.FLOAT_ERROR)
pub const FLOAT_ERROR: f64 = 1e-14;

fn norm(x: V3) -> f64 {
    (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]).sqrt()
}

/// A level's keys' exact points, normals and vertex sizes, each worked out once (the add-on's Known)
struct Known<'a> {
    mesh: &'a Mesh,
    chart: &'a Chart<'a>,
    m: &'a IBig,
    points: Map<Key, [RBig; 3]>,
    normals: Map<Key, V3>,
    sizes: Map<Key, f64>,
}

impl Known<'_> {
    fn point(&mut self, key: &Key) -> Result<[RBig; 3], Stop> {
        if let Some(found) = self.points.get(key) {
            return Ok(found.clone());
        }
        let (f, i, j) = self.mesh.params(key, self.m).into_iter().next().ok_or_else(|| Stop::Bad(format!("a key on no face: {key:?}")))?;
        let found = World::point_rational(self.chart, f, &i, &j, self.m)?;
        self.points.insert(key.clone(), found.clone());
        Ok(found)
    }

    /// The surface's normal at a key and each of its faces' there, a point at a time (Topology.key_normal(): its
    /// face's, or the mean of its faces', or where they cancel its first face's)
    fn normal_and_faces(&self, key: &Key) -> Result<(V3, Vec<V3>), Stop> {
        let mut faces = Vec::new();
        for (f, i, j) in self.mesh.params(key, self.m) {
            faces.push(self.chart.normal(f, quotient(&i, self.m), quotient(&j, self.m))?);
        }
        let (mut x, mut y, mut z) = (0.0, 0.0, 0.0);
        for n in &faces {
            (x, y, z) = (x + n[0], y + n[1], z + n[2]);
        }
        let length = (x * x + y * y + z * z).sqrt();
        let first = *faces.first().ok_or_else(|| Stop::Bad(format!("a key on no face: {key:?}")))?;
        // (Not "<=": a NaN length takes the first face's)
        #[allow(clippy::neg_cmp_op_on_partial_ord)]
        let mean = if !(length > NORMALS_CANCEL * faces.len() as f64) { first } else { [x / length, y / length, z / length] };
        Ok((mean, faces))
    }

    fn normal(&mut self, key: &Key) -> Result<V3, Stop> {
        if let Some(&found) = self.normals.get(key) {
            return Ok(found);
        }
        let (found, _faces) = self.normal_and_faces(key)?;
        self.normals.insert(key.clone(), found);
        Ok(found)
    }

    /// How steeply the surface falls away from a key's tangent plane (Topology.key_slope()): the tangent of the most
    /// any of its faces is tilted from its normal, at most 5; 0 inside a face
    fn slope(&mut self, key: &Key) -> Result<f64, Stop> {
        if matches!(key, Key::Face(..)) {
            return Ok(0.0);
        }
        let (mean, faces) = self.normal_and_faces(key)?;
        let mut steepest: f64 = 0.0;
        for n in faces {
            let c = (mean[0] * n[0] + mean[1] * n[1]) + mean[2] * n[2];
            steepest = steepest.max((1.0 - c * c).max(0.0).sqrt() / c.max(0.2));
        }
        Ok(steepest)
    }

    /// (p - from) in the level's own units (the mesh's times m), each coordinate rounded once
    fn offset(&self, p: &[RBig; 3], from: &[RBig; 3]) -> V3 {
        [0, 1, 2].map(|k| scaled_gap(&p[k], &from[k], self.m))
    }

    /// A vertex's size: the mean distance to its neighbors in the level's own units (surface.vertex_size())
    fn size(&mut self, key: &Key) -> Result<f64, Stop> {
        if let Some(&found) = self.sizes.get(key) {
            return Ok(found);
        }
        let p = self.point(key)?;
        let mut gaps = Vec::new();
        for (neighbor, ..) in self.mesh.neighbors(key, self.m) {
            let q = self.point(&neighbor)?;
            gaps.push(norm(self.offset(&q, &p)));
        }
        let found = numpy_sum(&gaps) / gaps.len() as f64;
        self.sizes.insert(key.clone(), found);
        Ok(found)
    }
}

/// (a - b) m, rounded once: in whole numbers over the product of their denominators, not reduced (reducing it, a gcd of
/// numbers of hundreds of digits, was most of a giant window's build, and the nearest float to the same number is the
/// same either way)
fn scaled_gap(a: &RBig, b: &RBig, m: &IBig) -> f64 {
    let (a_under, b_under) = (IBig::from(a.denominator().clone()), IBig::from(b.denominator().clone()));
    quotient(&((a.numerator() * &b_under - b.numerator() * &a_under) * m), &(a_under * b_under))
}

/// The giant level's pieces in the window (the add-on's piece_stand() for each, then giant_faces() of them all)
pub fn giant_level(mesh: &Mesh, chart: &Chart, world: &World, shape: &Shape, asked: &Asked) -> Result<Faces, Stop> {
    if chart.len() != mesh.len() {
        return Err(Stop::Bad(format!("a chart of {} faces for a mesh of {}", chart.len(), mesh.len())));
    }
    let m = asked.m;
    if *m <= IBig::ZERO {
        return Err(Stop::Bad("a level of no cells".into()));
    }
    let mut known = Known { mesh, chart, m, points: Map::default(), normals: Map::default(), sizes: Map::default() };
    if asked.pieces.iter().any(|(_, piece)| piece.is_empty()) {
        return Err(Stop::Bad("a piece on no keys".into()));
    }
    // The camera exactly: the anchor's point plus its offset (floats, units) over N
    let anchor = world.anchor_rational(chart)?;
    let n = RBig::from(world.n.clone());
    let mut camera = Vec::with_capacity(3);
    for k in 0..3 {
        camera.push(&anchor[k] + of_float(asked.camera[k])? / &n);
    }

    // A level unit in map units, for the pieces worked out in floats: rho N / m (none past a float's range: every
    // piece exactly then)
    let per_unit = world.rho * quotient(&world.n, m);
    let floats = asked.float_within > 0.0 && per_unit.is_finite() && per_unit > 0.0;
    let unit = RBig::from(IBig::ONE) / RBig::from(m.clone());

    let count = asked.pieces.len();
    let (mut kind, mut counts) = (Vec::with_capacity(count), Vec::with_capacity(count));
    let (mut points, mut piece_normals) = (Vec::new(), Vec::new());
    let (mut stretch, mut scales, mut relative) = (Vec::with_capacity(count), Vec::with_capacity(2 * count), Vec::with_capacity(count));
    for (piece_kind, piece) in asked.pieces {
        let first = known.point(&piece[0])?;
        let mut offsets = Vec::with_capacity(piece.len());
        for key in piece {
            let p = known.point(key)?;
            offsets.push(known.offset(&p, &first));
        }
        for (key, offset) in piece.iter().zip(&offsets) {
            points.extend_from_slice(offset);
            piece_normals.extend_from_slice(&known.normal(key)?);
        }
        kind.push(*piece_kind);
        counts.push(piece.len() as i64);
        if *piece_kind == 0 {
            let slope = known.slope(&piece[0])?;
            stretch.push(foot_stretch(asked.foot, slope));
        } else {
            stretch.push(f64::NAN);
        }
        if *piece_kind == 1 && piece.len() == 2 {
            let length = norm(offsets[1]);
            scales.push(known.size(&piece[0])? / length);
            scales.push(known.size(&piece[1])? / length);
        } else {
            scales.extend_from_slice(&[0.0, 0.0]);
        }
        // The camera's offset from the piece's first point, exactly; the piece worked out in floats from it (rounded
        // once, in the level's units) where they put it no further off than float_within (as the add-on's
        // window_rows() reckons it: FLOAT_ERROR of how far its points and the camera are from its first point, and a
        // unit for its size), else exactly. Exactly, a tiled monkey's giant window was some 30 ms of a build process's
        // time, its levels' pieces nearly all well within it.
        let mut chosen = None;
        if floats {
            let local = [0, 1, 2].map(|k| scaled_gap(&camera[k], &first[k], m));
            let farthest = offsets.iter().fold(0.0f64, |most, offset| most.max(norm(*offset)));
            let off = FLOAT_ERROR * (farthest + norm(local) + 1.0) * per_unit;
            if off < asked.float_within {
                chosen = Some(Camera::Float { relative: local, scale: per_unit });
            }
        }
        relative.push(chosen.unwrap_or_else(|| Camera::Exact {
            relative: [0, 1, 2].map(|k| &camera[k] - &first[k]),
            unit: unit.clone(),
            rho: world.rho,
            n: world.n.clone(),
        }));
    }
    let given = Given { kind: &kind, counts: &counts, points: &points, normals: &piece_normals, stretch: &stretch, scales: &scales };
    pieces::giant_pieces(shape, &given, &Cameras::Each(&relative), asked.window).map_err(|error| Stop::Bad(error.0))
}

// ----- a substitution map's (Penrose's, Darb-i Imam's) -----

/// What's asked of a substitution map's giant level, d: each face's root (a ring point of the level), its pieces
/// (each one's kind and how many corners it stands on, those corners in a row: each one's face and ring offsets from
/// that face's root; their normals, a vertex piece's stretch and an edge piece's scales, as its layout has them), the
/// camera exactly (three rationals, the mesh's units), how many bits of sqrt 5 the camera's offsets are taken to, the
/// window (map units), rho and N.
pub struct RingAsked<'a> {
    pub d: i64,
    pub roots: &'a BTreeMap<i64, Element>,
    pub kind: &'a [i64],
    pub counts: &'a [i64],
    pub corners: &'a [(i64, [i64; 4])],
    pub normals: &'a [f64],
    pub stretch: &'a [f64],
    pub scales: &'a [f64],
    pub camera: &'a [RBig; 3],
    pub bits: usize,
    pub window: f64,
    pub rho: f64,
    pub n: &'a IBig,
}

/// A substitution map's giant level's pieces worked out for the camera exactly (the add-on's
/// parts_substitution.giant_faces(), its exact way): each piece's corners' exact points in Q(sqrt 5) (each corner
/// worked out once), their differences from the piece's first in the level's own units, rounded once, and the
/// camera's exact offset from that first corner with sqrt 5 to `bits` bits; then the pieces. In Python, Fractions a
/// corner at a time.
pub fn ring_level(rule: &Rule, frames: &Frames, chart: &Chart, shape: &Shape, asked: &RingAsked) -> Result<Faces, Stop> {
    let total: i64 = asked.counts.iter().sum();
    if asked.counts.len() != asked.kind.len() || asked.counts.iter().any(|&c| c < 1) || total as usize != asked.corners.len() {
        return Err(Stop::Bad(format!("{} corners for counts adding up to {total}", asked.corners.len())));
    }
    let (grow, shrink) = (rule.q_grow(asked.d), rule.q_grow(-asked.d));
    let mut known: Map<(i64, [i64; 4]), [Q5; 3]> = Map::default();
    let mut point = |f: i64, rel: [i64; 4]| -> Result<[Q5; 3], Stop> {
        if let Some(found) = known.get(&(f, rel)) {
            return Ok(found.clone());
        }
        let root = asked.roots.get(&f).ok_or_else(|| Stop::Bad(format!("no root for face {f}")))?;
        let z = rule.ring.add(root, &rel.map(IBig::from));
        let found = exact_point_on(rule, chart, frames, asked.d, f, &z)?;
        known.insert((f, rel), found.clone());
        Ok(found)
    };
    let mut points = Vec::with_capacity(3 * asked.corners.len());
    let mut relative = Vec::with_capacity(asked.kind.len());
    let mut start = 0;
    for &count in asked.counts {
        let piece = &asked.corners[start..start + count as usize];
        start += count as usize;
        let first = point(piece[0].0, piece[0].1)?;
        for &(f, rel) in piece {
            let p = point(f, rel)?;
            points.extend((0..3).map(|k| p[k].sub(&first[k]).mul(&grow).float()));
        }
        relative.push([0, 1, 2].map(|k| Q5::new(&asked.camera[k] - &first[k].a, -first[k].b.clone()).fraction(asked.bits)));
    }
    let given = Given { kind: asked.kind, counts: asked.counts, points: &points, normals: asked.normals, stretch: asked.stretch, scales: asked.scales };
    let unit = shrink.fraction(asked.bits);
    pieces::giant_pieces(shape, &given, &Cameras::Exact { relative: &relative, unit: &unit, rho: asked.rho, n: asked.n }, asked.window)
        .map_err(|error| Stop::Bad(error.0))
}
