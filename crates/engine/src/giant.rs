//! A giant level's 3D pieces on a mesh's lattice (a square or triangle map's), worked out for the camera exactly, all
//! in one: what each piece stands on (the add-on's surface.piece_stand(), with its Known: the lattice keys' exact
//! points, each worked out once a level; their offsets from the piece's first point, rounded once in the level's own
//! units; their normals; a vertex piece's stretch; an edge piece's scales from its vertices' sizes; and the camera's
//! exact offset from the piece's first point), then the pieces themselves ([`pieces::giant_pieces`]). In Python the
//! stands were Fractions a key at a time, some three fifths of a giant window's build.

use dashu::integer::IBig;
use dashu::rational::RBig;

use crate::below::World;
use crate::chart::{Chart, V3};
use crate::hash::Map;
use crate::layout::{Solids, foot_stretch};
use crate::mesh::{Key, Mesh};
use crate::near::NORMALS_CANCEL;
use crate::numbers::{numpy_sum, quotient};
use crate::pieces::{self, Cameras, Faces, Given, Shape};
use crate::smooth::{Stop, of_float};

/// What's asked of a giant level: its cells across a face (m), its pieces (each one's kind, 0 a vertex piece on its
/// vertex then that one's neighbors, 1 an edge piece on its two ends, the smaller key first), the camera (in units
/// from the anchor's point: the add-on's camera over rho), what a vertex piece's foot needs for its stretch (foot:
/// vertex_top, vertex_low and vertex_plan; the rest unused), and the window (map units)
pub struct Asked<'a> {
    pub m: &'a IBig,
    pub pieces: &'a [(i64, Vec<Key>)],
    pub camera: V3,
    pub foot: &'a Solids,
    pub window: f64,
}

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
        let m = RBig::from(self.m.clone());
        [0, 1, 2].map(|k| {
            let x = (&p[k] - &from[k]) * &m;
            quotient(x.numerator(), &IBig::from(x.denominator().clone()))
        })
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
        relative.push([0, 1, 2].map(|k| &camera[k] - &first[k]));
    }
    let given = Given { kind: &kind, counts: &counts, points: &points, normals: &piece_normals, stretch: &stretch, scales: &scales };
    let unit = RBig::from(IBig::ONE) / RBig::from(m.clone());
    pieces::giant_pieces(shape, &given, &Cameras::Exact { relative: &relative, unit: &unit, rho: world.rho, n: &world.n }, asked.window)
        .map_err(|error| Stop::Bad(error.0))
}
