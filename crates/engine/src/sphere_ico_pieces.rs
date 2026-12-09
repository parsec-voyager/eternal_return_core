//! The icosahedron sphere map's 3D frames, built round one of its lattice points, for a host that has no Python (the
//! add-on's parts_ico.py: `IcoChart`, `IcoPlacer`, and with parts_sphere.py's `LocalPieces` and `Pieces` what
//! parts.py asks of `SphereLattice`): the lattice point nearest the point below the drone ([`Icosahedron::center`]), a
//! level's lattice near it (the mesh machinery's walk over the icosahedron's 20 flat triangles: [`crate::mesh`]),
//! those points placed on the sphere ([`placed`]), the pieces laid out on them, and the point's place in the map.
//!
//! It is [`crate::sphere_pieces`]'s cube with the chart changed, and the mesh machinery, the lay-out and the pieces
//! are the same ones. What the icosahedron changes:
//! - a lattice point is a face's corners and whole weights on them ([`Point`]: a face's corner and a multiple of a
//!   level's cells), not three coordinates; a level's cells are N / 2^level units, and a key is the mesh's, as every
//!   mesh map's
//! - a point is placed from its whole weights, never from the flat triangle's places (the flat icosahedron's aren't the
//!   chart's): folded into the chart's domain, 1/120 of the sphere, wall by wall, each wall's reflection a relabelling
//!   of the 12 corners and which side of a wall a point is on decided exactly from its weights; the chart's series
//!   from the folded anchor or from the domain's corner V, whichever is nearer; and back through the same walls
//!   ([`offsets`])
//! - with more digits than floats have ([`IcoPlacer`]) the chart's series is worked out in decimals in the folded
//!   anchor's frame; the anchor's fold is irrational, so the placer leaves it, its `turn`, to the piece's exact work
//!   ([`crate::sphere_ico_giants`] turns only the camera, near the anchor, and the faces, a window across), and the
//!   point in the map ([`Origin::Exact`]) is in the folded frame too
//! - where the drone is in a level's triangles is read from the anchor's weights ([`cell_place`]), and the chart's
//!   distortion is the cube's with a different pinch ([`distortion`])
//!
//! The add-on keeps what a host keeps instead: each world's cell sizes ([`cell_sizes`]), each level's pieces round a
//! point, and the placers ([`IcoLazyPlacer`], by world text and digits).

use crate::chart::{Bilinear, Chart, V3};
use crate::layout::{Solids, lay_out};
use crate::mesh::{Key, Mesh, Whole};
use crate::mesh_pieces::{self, Laid, WHOLE_RADIUS};
use crate::numbers::{float_rational, int_float, ldexp};
use crate::smooth::Stop;
use crate::sphere_chart::{self as chart, Complex, FAR_WALL_DISTANCE, ICO_FOLD_STEPS, ICO_WALLS, M3, ROOT3_HALF};
use crate::sphere_exact::{AMBIENT_DIGITS, C, D3, Decimal, Digits, digits_for, root};
use crate::sphere_ico::{self, IcoBelow, IcoWorld};
use crate::sphere_pieces::{GLOBAL_POINTS, NEAR_N, NEAR_SHIFT, Origin, REDUCED};
use crate::sphere_plan::fraction_float;
use crate::sphere_world::round_half_even;
use dashu::integer::{IBig, UBig};
use dashu::rational::RBig;
use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::{Arc, Mutex, OnceLock};

/// A lattice point of the icosahedron: a face's three corners (vertex numbers) and its weights on them, summing to N
/// units (any whole multiples of a level's cells: ints, or fractions of a unit past the world's own depth).
pub type Point = ([usize; 3], [RBig; 3]);

/// How many reflections a point's fold may take before it's called a failure (the add-on's FOLD_LIMIT)
const FOLD_LIMIT: usize = 4 * ICO_FOLD_STEPS;
/// Whole offsets under this (in units) are exact as floats, x + y / 2 too
const SMALL: i64 = 1 << 51;

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// `m @ v` for a 3 x 3 matrix `m` (rows) and a vector
fn apply(m: &M3, v: V3) -> V3 {
    [dot(m[0], v), dot(m[1], v), dot(m[2], v)]
}

/// `v @ m`: the vector as a row, times the matrix (so `m` transposed applied to it)
fn row_times(v: V3, m: &M3) -> V3 {
    [0, 1, 2].map(|c| v[0] * m[0][c] + v[1] * m[1][c] + v[2] * m[2][c])
}

fn whole(x: &IBig) -> RBig {
    RBig::from(x.clone())
}

// ----- the icosahedron's corners, faces and walls, combinatorially -----

/// Each wall's reflection as a relabelling of the 12 corners, and which side of it each corner is on (+1 the domain's,
/// -1 the other, 0 on it)
struct Walls {
    perm: [[usize; 12]; 3],
    side: [[i8; 12]; 3],
}

fn walls() -> &'static Walls {
    static WALLS: OnceLock<Walls> = OnceLock::new();
    WALLS.get_or_init(|| {
        let vertices = &chart::ico_geometry().vertices;
        let mut perm = [[0; 12]; 3];
        let mut side = [[0i8; 12]; 3];
        for (w, nu) in ICO_WALLS.iter().enumerate() {
            for v in 0..12 {
                let s = 2.0 * dot(vertices[v], *nu);
                let reflected = [0, 1, 2].map(|k| vertices[v][k] - s * nu[k]);
                perm[w][v] = chart::ico_vertex(reflected);
                let d = dot(vertices[v], *nu);
                side[w][v] = if d.abs() < 1e-9 {
                    0
                } else if d > 0.0 {
                    1
                } else {
                    -1
                };
            }
        }
        Walls { perm, side }
    })
}

/// Which side of a wall a point ({corner: weight} of its face's corners, no weight 0) is on (+1 the domain's, -1 the
/// other, 0 on it), exactly. A wall cutting a face is its altitude through one corner, the other two mirror images, so
/// the side is which of those two weighs more; otherwise every corner with weight is on the same side (or on it).
fn side(point: &[(usize, RBig)], wall: usize) -> i32 {
    let signs = &walls().side[wall];
    let (mut plus, mut minus): (Option<&RBig>, Option<&RBig>) = (None, None);
    for (v, weight) in point {
        match signs[*v] {
            s if s > 0 => plus = Some(weight),
            s if s < 0 => minus = Some(weight),
            _ => {}
        }
    }
    match (plus, minus) {
        (Some(p), Some(m)) => (p > m) as i32 - (p < m) as i32,
        (Some(_), None) => 1,
        (None, Some(_)) => -1,
        (None, None) => 0,
    }
}

/// A point ({corner: weight}, the anchor's fold's corner numbers) folded into the domain, exactly: the walls it's
/// reflected across in turn, and its weights on V1 and V2 (i, j) there. None for a point that doesn't fold (the
/// add-on raises).
fn fold(point: &[(usize, RBig)]) -> Option<(Vec<usize>, RBig, RBig)> {
    let mut point: Vec<(usize, RBig)> = point.iter().filter(|(_, w)| *w != RBig::ZERO).cloned().collect();
    let mut walls_taken = Vec::new();
    let table = walls();
    let mut folded = false;
    for _ in 0..FOLD_LIMIT {
        let Some(wall) = (0..3).find(|&w| side(&point, w) < 0) else {
            folded = true;
            break;
        };
        for (v, _) in point.iter_mut() {
            *v = table.perm[wall][*v];
        }
        walls_taken.push(wall);
    }
    if !folded || point.iter().any(|(v, _)| *v > 2) {
        return None;
    }
    let weight = |c: usize| point.iter().find(|(v, _)| *v == c).map_or(RBig::ZERO, |(_, w)| w.clone());
    Some((walls_taken, weight(1), weight(2)))
}

/// The anchor's fold G as a relabelling of the corners: corner v goes to G v's
fn anchor_perm(world: &IcoWorld) -> [usize; 12] {
    let vertices = &chart::ico_geometry().vertices;
    std::array::from_fn(|v| chart::ico_vertex(apply(&world.g, vertices[v])))
}

/// A point's corners with the anchor's fold applied and equal ones joined, no weight 0
fn relabelled(perm: &[usize; 12], point: &Point) -> Vec<(usize, RBig)> {
    let mut out: Vec<(usize, RBig)> = Vec::with_capacity(3);
    for (v, w) in point.0.iter().zip(&point.1) {
        if *w == RBig::ZERO {
            continue;
        }
        match out.iter_mut().find(|(u, _)| *u == perm[*v]) {
            Some(entry) => entry.1 += w,
            None => out.push((perm[*v], w.clone())),
        }
    }
    out
}

// ----- the icosahedron as a mesh: keys, and lattice points as keys -----

/// The icosahedron's 20 faces as a mesh (the add-on's `parts_ico.topology()` and `IcoChart`'s key functions), its flat
/// chart and the whole lattices of its coarse levels kept ([`Icosahedron::whole`]): its keys name a lattice point the
/// same from every face it's on, and its flat places only pick which points are near which.
pub struct Icosahedron {
    mesh: Mesh,
    flat: Bilinear,
    faces: Vec<Vec<usize>>,
    wholes: Mutex<HashMap<i64, Arc<Whole>>>,
}

impl Default for Icosahedron {
    fn default() -> Icosahedron {
        Icosahedron::new()
    }
}

impl Icosahedron {
    pub fn new() -> Icosahedron {
        let geometry = chart::ico_geometry();
        let faces: Vec<Vec<usize>> = geometry.faces.iter().map(|f| f.to_vec()).collect();
        let flat = Bilinear::new(&geometry.vertices, &faces).expect("the icosahedron's 20 triangles");
        // The bounds a walk sizes a face's grid by are the flat chart's, as the add-on's Topology takes them
        let mesh = Mesh::new(faces.clone(), flat.sigma_lo.clone(), flat.sigma_hi.clone(), vec![0.0; faces.len()])
            .expect("the icosahedron's 20 triangles");
        Icosahedron { mesh, flat, faces, wholes: Mutex::new(HashMap::new()) }
    }

    pub fn mesh(&self) -> &Mesh {
        &self.mesh
    }

    /// The 20 faces, each its three corners' vertex numbers
    pub fn faces(&self) -> &[Vec<usize>] {
        &self.faces
    }

    pub fn chart(&self) -> Chart<'_> {
        Chart::Flat(&self.flat)
    }

    /// Whether a level is kept whole (the add-on's surface.is_whole()): its first radius is every point
    pub fn is_whole(&self, level: i64) -> bool {
        mesh_pieces::is_whole(&self.mesh, &(IBig::ONE << level.max(0) as usize), GLOBAL_POINTS)
    }

    /// A kept-whole level's lattice, made the first time it's asked for
    fn whole(&self, level: i64) -> Result<Arc<Whole>, Stop> {
        let mut kept = self.wholes.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(whole) = kept.get(&level) {
            return Ok(whole.clone());
        }
        let whole = Arc::new(self.mesh.whole(&self.chart(), &(IBig::ONE << level.max(0) as usize))?);
        kept.insert(level, whole.clone());
        Ok(whole)
    }

    /// A first level's radius in cells (SphereLattice.first_radius()): infinity (the whole level) if it's kept whole,
    /// else what the build asks
    pub fn first_radius(&self, level: i64, build: f64) -> f64 {
        if self.is_whole(level) { f64::INFINITY } else { build }
    }

    /// A key of a level of M = 2^level cells across as a point in the level's cells: its face's corners and the
    /// weights (M - I - J, I, J) on them (parts_ico.key_point())
    pub fn key_point(&self, key: &Key, level: i64) -> Point {
        let m = IBig::ONE << level as usize;
        let (f, i, j) = self.mesh.params(key, &m).into_iter().next().expect("a key on a face");
        let corners = self.mesh.face_corners(f);
        ([corners[0], corners[1], corners[2]], [whole(&(&m - &i - &j)), whole(&i), whole(&j)])
    }

    /// A world point (a lattice point of the level of cells `cell` units, M across) as the level's key
    /// (parts_ico.point_key()), or None where it isn't a point of the lattice
    pub fn key_of(&self, point: &Point, cell: &RBig, level: i64) -> Option<Key> {
        let m = IBig::ONE << level as usize;
        let held: Vec<(usize, RBig)> =
            point.0.iter().zip(&point.1).filter(|(_, w)| **w != RBig::ZERO).map(|(v, w)| (*v, w / cell)).collect();
        let (f, corners) = self.faces.iter().enumerate().find(|(_, c)| held.iter().all(|(v, _)| c.contains(v)))?;
        let weight = |c: usize| held.iter().find(|(v, _)| *v == c).map_or(RBig::ZERO, |(_, w)| w.clone());
        let (i, j) = (weight(corners[1]), weight(corners[2]));
        let one = UBig::ONE;
        if *i.denominator() != one || *j.denominator() != one {
            return None;
        }
        Some(self.mesh.key(f, i.numerator(), j.numerator(), &m))
    }

    /// A key of a level as a world point: its cells' weights times the level's cell (units)
    pub fn world_point(&self, key: &Key, level: i64, cell: &RBig) -> Point {
        scaled(&self.key_point(key, level), cell)
    }

    /// The lattice point of the level (cells of `world.cell(level)` units) nearest the point below, as its key
    /// (SphereLattice.center())
    pub fn center(&self, world: &IcoWorld, below: &Below, level: i64) -> Option<Key> {
        let cell = world.cell(level as usize);
        let point = below.lattice_point(&cell)?;
        self.key_of(&point, &cell, level)
    }
}

/// A point's weights times a factor (parts_ico.scaled())
pub fn scaled(point: &Point, factor: &RBig) -> Point {
    (point.0, [0, 1, 2].map(|k| &point.1[k] * factor))
}

// ----- placing lattice points on the sphere from the anchor -----

/// N (n(P) - n(A)) in the map's axes (the icosahedron's own) for lattice points P, as floats (parts_ico.offsets()): the
/// module's account. `view_units`: about how far the points reach from the anchor, in units (what the chart is scaled
/// for), worked out if not given. None where the add-on raises (a point that doesn't fold, one folded across a wall far
/// past the view, a view past a float's range).
pub fn offsets(world: &mut IcoWorld, points: &[Point], view_units: Option<f64>) -> Option<Vec<V3>> {
    let perm = anchor_perm(world);
    let (i, j) = (whole(&world.folded[1]), whole(&world.folded[2]));
    let folds: Vec<(Vec<usize>, RBig, RBig)> =
        points.iter().map(|p| fold(&relabelled(&perm, p))).collect::<Option<Vec<_>>>()?;
    let view_units = view_units.unwrap_or_else(|| {
        // The skew offsets' Euclidean sizes, in units
        let size = |x: &RBig, y: &RBig| {
            let (x, y) = (fraction_float(x), fraction_float(y));
            (x + y / 2.0).hypot(ROOT3_HALF * y)
        };
        folds.iter().map(|(_, ip, jp)| 2.0 * size(&(ip - &i), &(jp - &j))).filter(|s| s.is_finite()).fold(1.0, f64::max)
    });
    let charts = world.charts(view_units, None)?;
    let s = charts.anchor.wall_distances();
    let mut m = vec![[0.0; 3]; points.len()];
    // Each point from the domain's corner V if it's nearer that than the anchor (as the GPU does), else from the
    // anchor: whole offsets a float holds exactly in one go, the same to the bit as the exact route
    let small = |x: &RBig| {
        (*x.denominator() == UBig::ONE)
            .then(|| i64::try_from(x.numerator().clone()).ok())
            .flatten()
            .filter(|v| v.abs() < SMALL)
    };
    let e = -(charts.anchor.e_delta + world.n);
    for (row, (_, ip, jp)) in folds.iter().enumerate() {
        let (di, dj) = (ip - &i, jp - &j);
        // |x + y e^(i pi/3)|^2 = x^2 + x y + y^2, exactly
        let corner = RBig::from(4) * (ip * ip + ip * jp + jp * jp) < &di * &di + &di * &dj + &dj * &dj;
        m[row] = if corner {
            let dz = charts.corner.dz_of(ip, jp);
            let f = charts.corner.forward_scaled(dz);
            [0, 1, 2].map(|k| charts.m_corner[k] + f[k])
        } else if let (Some(a), Some(b)) = (small(&di), small(&dj)) {
            let (a, b) = (a as f64, b as f64);
            charts.anchor.forward_scaled(Complex::new(ldexp(a + b / 2.0, e), ROOT3_HALF * ldexp(b, e)))
        } else {
            charts.anchor.forward_scaled(charts.anchor.dz_of(&di, &dj))
        };
    }
    // Back through each point's walls, first ones last: m' = sigma_1 ... sigma_k m + sum_j sigma_1 ... sigma_(j-1)
    // (-2 s_j nu_j), the same walls together
    let mut back: HashMap<&[usize], (M3, V3)> = HashMap::new();
    for (row, (taken, _, _)) in folds.iter().enumerate() {
        if taken.is_empty() {
            continue;
        }
        if !back.contains_key(taken.as_slice()) {
            let (mut matrix, mut shift) = ([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], [0.0; 3]);
            for &wall in taken {
                let nu = ICO_WALLS[wall];
                if s[wall] == FAR_WALL_DISTANCE {
                    return None;
                }
                let step = apply(&matrix, nu.map(|c| -2.0 * s[wall] * c));
                shift = [0, 1, 2].map(|k| shift[k] + step[k]);
                let reflection: M3 =
                    [0, 1, 2].map(|r| [0, 1, 2].map(|c| (r == c) as i32 as f64 - 2.0 * (nu[r] * nu[c])));
                matrix = [0, 1, 2].map(|r| {
                    [0, 1, 2].map(|c| {
                        matrix[r][0] * reflection[0][c]
                            + matrix[r][1] * reflection[1][c]
                            + matrix[r][2] * reflection[2][c]
                    })
                });
            }
            back.insert(taken.as_slice(), (matrix, shift));
        }
        let (matrix, shift) = &back[taken.as_slice()];
        let moved = apply(matrix, m[row]);
        m[row] = [0, 1, 2].map(|k| moved[k] + shift[k]);
    }
    Some(m.into_iter().map(|v| row_times(v, &world.g)).collect())
}

/// Lattice points on the sphere in map coordinates from the map's origin (no lift), and the sphere's unit normals there:
/// (points, normals), as the cube's `sphere_pieces::placed`. None where [`offsets`] is.
pub fn placed(world: &mut IcoWorld, points: &[Point]) -> Option<(Vec<V3>, Vec<V3>)> {
    let m = offsets(world, points, None)?;
    let normal = world.normal();
    let normals = m
        .iter()
        .map(|v| {
            let n = if world.n < 1070 { [0, 1, 2].map(|k| normal[k] + ldexp(v[k], -world.n)) } else { normal };
            let length = dot(n, n).sqrt();
            n.map(|c| c / length)
        })
        .collect();
    Some((m.iter().map(|v| v.map(|c| world.rho * c)).collect(), normals))
}

/// Whether a world point is a lattice point of the level of cells `cell` units: its weights whole multiples of it
pub fn on_level(point: &Point, cell: &RBig) -> bool {
    point.1.iter().all(|w| *(w / cell).denominator() == UBig::ONE)
}

/// Whether a world point is near enough the map's anchor to be placed from it in floats (IcoChart.near()): within
/// N >> NEAR_SHIFT units of it, in a world under 2^NEAR_N. False where it can't be placed at all.
pub fn near(world: &mut IcoWorld, point: &Point) -> bool {
    if world.n >= NEAR_N {
        return false;
    }
    match offsets(world, std::slice::from_ref(point), None) {
        Some(m) => {
            m[0].iter().all(|x| x.is_finite()) && dot(m[0], m[0]).sqrt() <= ldexp(1.0, world.n - NEAR_SHIFT as i64)
        }
        None => false,
    }
}

// ----- the point below the drone, and the chart's measures -----

/// The point of the sphere below a map point, folded into the chart's domain: where it is there, from the folded anchor
/// or the corner V (exact base, float skew offset), and the fold's way back (parts_ico.Below). [`Below::lattice_point`]
/// rounds it to any level's lattice.
#[derive(Clone, Debug)]
pub struct Below {
    pub below: IcoBelow,
    /// The offset from the base, in lattice steps along the face's first edge and its second
    pub di: f64,
    pub dj: f64,
    /// The face the point's corners are, in the sphere's own labelling
    pub corners: [usize; 3],
}

impl Below {
    pub fn new(world: &mut IcoWorld, p: V3) -> Option<Below> {
        let below = IcoBelow::new(world, p)?;
        let (di, dj) = chart::IcoReference::lattice_offset(below.d);
        let vertices = &chart::ico_geometry().vertices;
        let corners = [0, 1, 2].map(|k| chart::ico_vertex(apply(&below.back, vertices[k])));
        Some(Below { below, di, dj, corners })
    }

    /// The point of the lattice of `step` units (a power of 2: whole, or a fraction under 1) nearest it, exactly: its
    /// corners and weights (as sphere_ico.IcoWorld.nearest_vertex() rounds it)
    pub fn lattice_point(&self, step: &RBig) -> Option<Point> {
        let big_n = &self.below.big_n;
        let along = |base: &IBig, d: f64| Some((whole(base) + float_rational(d)?) / step);
        let (ci, cj) =
            sphere_ico::nearest_corner(&along(&self.below.base[0], self.di)?, &along(&self.below.base[1], self.dj)?);
        let (pi, pj) = (RBig::from(ci) * step, RBig::from(cj) * step);
        // In the domain, N - i - j >= i >= j >= 0
        let pj = if pj < RBig::ZERO { RBig::ZERO } else { pj };
        let mut pi = if pi < pj { pj.clone() } else { pi };
        let mut pj = pj;
        let n = whole(big_n);
        if RBig::from(2) * &pi + &pj > n {
            pi = step * ((&n - &pj) / (RBig::from(2) * step)).floor();
            if pj > pi {
                pj = pi.clone();
            }
        }
        let first = &n - &pi - &pj;
        Some((self.corners, [first, pi, pj]))
    }
}

/// The point below's distance from the domain's corner V, in units (IcoChart.to_corner(): the skew place as x + i y)
pub fn to_corner(below: &Below) -> f64 {
    let vi = int_float(&below.below.base[0]) + below.di;
    let vj = int_float(&below.below.base[1]) + below.dj;
    (vi + vj / 2.0).hypot(ROOT3_HALF * vj)
}

/// Where the point below is in its triangle of the level of cells `cell` units, `level` of them (IcoChart.cell_place()):
/// its distances from the lattice corners round it (sorted, triangle sides) and from the nearest lattice line (the
/// three families: J, I and I + J whole, each a triangle's height, sqrt 3 / 2, apart). None for a point below that isn't
/// a number.
pub fn cell_place(world: &IcoWorld, below: &Below, cell: &RBig, level: i64) -> Option<(Vec<f64>, f64)> {
    let along = |base: &IBig, d: f64| -> f64 {
        let at = whole(base);
        let rest = (&at - cell * (&at / cell).floor()) / cell;
        fraction_float(&rest) + ldexp(d, level - world.n)
    };
    let (fi, fj) = (along(&below.below.base[0], below.di), along(&below.below.base[1], below.dj));
    let (fi, fj) = (fi - fi.floor(), fj - fj.floor());
    if fi.is_nan() || fj.is_nan() {
        return None;
    }
    let mut corners = Vec::with_capacity(16);
    for a in [-1.0, 0.0, 1.0, 2.0] {
        for b in [-1.0, 0.0, 1.0, 2.0] {
            corners.push((fi - a + (fj - b) / 2.0).hypot(ROOT3_HALF * (fj - b)));
        }
    }
    corners.sort_by(|a, b| a.total_cmp(b));
    let line = [fi, fj, fi + fj].iter().map(|x| (x - x.round_ties_even()).abs()).fold(f64::INFINITY, f64::min);
    Some((corners, line * ROOT3_HALF))
}

/// How far the chart takes a cell of a level from a similarity, at most (a share of its size), for a drone `to_corner`
/// units from the domain's corner V (IcoChart.distortion(): the cube's measure with the pinch at the icosahedron's
/// corners, whose conformal factor changes by about 1 / 5 of the distance from V, taken as the cube's 1 / 3, and the
/// face's own). The cube's exponent is n + 1 - level, this layout's n - level.
pub fn distortion(n: i64, level: i64, to_corner: f64) -> f64 {
    crate::sphere_pieces::distortion(n - 1, level, to_corner)
}

/// Each of a batch of levels' cells at the anchor, in map units, measured (IcoChart.cell_sizes()): from the level's
/// lattice point nearest the folded anchor on its face to the next one along the face, placed together (so a level's
/// size is the same to the last bits only in the same batch: a host keeps each world's sizes, as the add-on does, by
/// world text). None where a point can't be placed.
pub fn cell_sizes(world: &mut IcoWorld, levels: &[i64]) -> Option<Vec<f64>> {
    let big_n = whole(&world.big_n());
    let (i, j) = (whole(&world.folded[1]), whole(&world.folded[2]));
    let mut points: Vec<Point> = Vec::with_capacity(2 * levels.len());
    for &level in levels {
        let cell = world.cell(level as usize);
        let (ci, cj) =
            (&cell * RBig::from(round_half_even(&(&i / &cell))), &cell * RBig::from(round_half_even(&(&j / &cell))));
        let cj = if cj > &big_n - &ci { &big_n - &ci } else { cj };
        let next = if &ci + &cj + &cell <= big_n { (&ci + &cell, cj.clone()) } else { (&ci - &cell, cj.clone()) };
        for (a, b) in [(ci, cj), next] {
            let first = &big_n - &a - &b;
            points.push((world.corners, [first, a, b]));
        }
    }
    let (places, _normals) = placed(world, &points)?;
    Some(
        places
            .chunks_exact(2)
            .map(|p| {
                let d = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
                dot(d, d).sqrt()
            })
            .collect(),
    )
}

/// Where a level built for another world (its text) is in this one's map: (offset, scale), as the cube's
/// `sphere_pieces::transform`: exact from the two anchors, the one it was built for scaled to today's units, placed
/// from today's
pub fn transform(world: &mut IcoWorld, then_text: &str) -> Option<(V3, f64)> {
    let then = IcoWorld::from_text(then_text, world.rho)?;
    let shift = world.n - then.n;
    let offset = if shift == 0 && then.anchor == world.anchor {
        [0.0; 3]
    } else {
        let factor = if shift >= 0 {
            RBig::from(IBig::ONE << shift as usize)
        } else {
            RBig::from(IBig::ONE) / RBig::from(IBig::ONE << shift.unsigned_abs() as usize)
        };
        let point: Point = (then.anchor.0, then.anchor.1.clone().map(|w| RBig::from(w)));
        placed(world, &[scaled(&point, &factor)])?.0[0]
    };
    Some((offset, ldexp(1.0, shift)))
}

/// The unit of the level whose cells are about a unit at the anchor (SphereLattice.unit_level()): the icosahedron's
/// cells are N / 2^level units, the cube's 2N / 2^level
pub fn unit_level(world: &IcoWorld) -> i64 {
    world.n + sphere_ico::LEVEL_SHIFT
}

// ----- what's placed with more digits than floats have -----

/// The icosahedron chart's constants as decimals at a precision (parts_ico.constants()): its series' coefficients exactly,
/// sqrt 3 / 2, and the domain's walls' unit normals to the precision
struct Constants {
    g: Vec<Decimal>,
    root3_half: Decimal,
    walls: [D3; 3],
}

impl Constants {
    fn new(k: Digits) -> Constants {
        let (zero, one, two, four) = (Decimal::ZERO, Decimal::small(1), Decimal::small(2), Decimal::small(4));
        let five = k.sqrt(&Decimal::small(5));
        // cos atan 2
        let cos_side = k.div(&one, &five);
        let sin_36 = k.div(&k.sqrt(&k.sub(&Decimal::small(10), &k.mul(&two, &five))), &four);
        let cos_36 = k.div(&k.add(&one, &five).neg(), &four);
        let walls = [
            [zero.clone(), zero.clone(), one.clone()],
            [zero.clone(), sin_36, cos_36],
            [k.sqrt(&k.div(&k.sub(&one, &cos_side), &two)), k.sqrt(&k.div(&k.add(&one, &cos_side), &two)).neg(), zero],
        ];
        Constants {
            g: chart::g_ico().iter().map(|g| Decimal::of_float(*g)).collect(),
            root3_half: k.div(&k.sqrt(&Decimal::small(3)), &two),
            walls,
        }
    }
}

/// A complex of decimals' fifth root, its argument taken in (-90, 270] degrees as the chart's sector_root takes it (the
/// domain's values are between 0 and 180, and one on the altitude wall, at 180, mustn't go to -180 by a rounding)
fn fifth_root(x: &C, k: Digits) -> C {
    let first = |z: Complex| {
        let mut angle = z.im.atan2(z.re);
        if angle <= -PI / 2.0 {
            angle += 2.0 * PI;
        }
        let size = z.abs().powf(0.2);
        Complex::new(size * (angle / 5.0).cos(), size * (angle / 5.0).sin())
    };
    root(x, 5, first, k)
}

/// A world's lattice points placed with `digits` digits (parts_ico.IcoPlacer: [`offsets`] with decimals), in the folded
/// anchor's frame: the map's axes turned by `turn` (G, floats), which the piece's exact work applies to the camera and
/// the window's faces
pub struct IcoPlacer {
    pub digits: Digits,
    pub turn: M3,
    big_n: IBig,
    perm: [usize; 12],
    n0: D3,
    /// N times the anchor's distance from each wall, measured from the wall's foot nearest it along the face, so the
    /// folds join exactly
    walls: D3,
    /// The walls' unit normals the reflections' shifts are worked out with: at [`AMBIENT_DIGITS`], as the add-on's (its
    /// constants are asked for outside the placer's precision). The walls' distances are measured with the placer's own.
    fold_normals: [D3; 3],
    rho: Decimal,
    constants: Constants,
    directions: HashMap<(RBig, RBig), D3>,
}

/// How many points' directions a placer keeps (the add-on's 4096)
const DIRECTIONS_KEPT: usize = 4096;

impl IcoPlacer {
    pub fn new(world: &IcoWorld, digits: usize) -> Option<IcoPlacer> {
        if digits == 0 {
            return None;
        }
        let k = Digits(digits);
        let big_n = world.big_n();
        let (i, j) = (whole(&world.folded[1]), whole(&world.folded[2]));
        let mut placer = IcoPlacer {
            digits: k,
            turn: world.g,
            big_n: big_n.clone(),
            perm: anchor_perm(world),
            n0: [Decimal::ZERO, Decimal::ZERO, Decimal::ZERO],
            walls: [Decimal::ZERO, Decimal::ZERO, Decimal::ZERO],
            fold_normals: Constants::new(Digits(AMBIENT_DIGITS)).walls,
            rho: Decimal::of_float(world.rho),
            constants: Constants::new(k),
            directions: HashMap::new(),
        };
        placer.n0 = placer.direction_kept(&i, &j);
        let n = whole(&big_n);
        let half = RBig::from_parts(IBig::ONE, UBig::from(2u8));
        let feet = [(i.clone(), RBig::ZERO), ((&i + &j) * &half, (&i + &j) * &half), ((&n - &j) * &half, j.clone())];
        let scale = Decimal::whole(big_n);
        for (wall, (fi, fj)) in feet.iter().enumerate() {
            if *fi == i && *fj == j {
                continue;
            }
            let foot = placer.direction_kept(fi, fj);
            let m = [0, 1, 2].map(|c| k.mul(&k.sub(&foot[c], &placer.n0[c]), &scale));
            let inside = dot_d(&m, &placer.constants.walls[wall], k).neg();
            if inside.compare(&Decimal::ZERO) == Some(std::cmp::Ordering::Greater) {
                placer.walls[wall] = inside;
            }
        }
        Some(placer)
    }

    /// n(P) for the domain's point P (weights N - i - j, i, j on V, V1, V2) in the domain's frame: decimals at the
    /// precision (the chart's n0, with every digit)
    fn direction(&self, i: &RBig, j: &RBig) -> D3 {
        let k = self.digits;
        let n = whole(&self.big_n);
        let xi = C::new(
            k.fraction(&(i / &n + j / (RBig::from(2) * &n))),
            k.mul(&self.constants.root3_half, &k.fraction(&(j / &n))),
        );
        let x2 = xi.mul(&xi, k);
        let x3 = x2.mul(&xi, k);
        let t = x3.mul(&x3, k);
        let mut w = C::new(Decimal::ZERO, Decimal::ZERO);
        for g in self.constants.g[1..].iter().rev() {
            w = w.add(&C::real(g.clone()), k).mul(&t, k);
        }
        let w = fifth_root(&w, k);
        let s = k.add(&Decimal::small(1), &w.abs2(k));
        let two = Decimal::small(2);
        [k.div(&k.sub(&two, &s), &s), k.div(&k.mul(&two, &w.re), &s), k.div(&k.mul(&two, &w.im), &s)]
    }

    /// direction(), kept by the point (the same point at every depth)
    fn direction_kept(&mut self, i: &RBig, j: &RBig) -> D3 {
        let key = (i.clone(), j.clone());
        if let Some(found) = self.directions.get(&key) {
            return found.clone();
        }
        if self.directions.len() > DIRECTIONS_KEPT {
            self.directions.clear();
        }
        let found = self.direction(i, j);
        self.directions.insert(key, found.clone());
        found
    }

    /// N (n(P) - n(A)) in the folded anchor's frame for lattice points P: decimal triples. None for a point that doesn't
    /// fold.
    pub fn offsets(&mut self, points: &[Point]) -> Option<Vec<D3>> {
        let k = self.digits;
        let scale = Decimal::whole(self.big_n.clone());
        let minus_two = Decimal::small(-2);
        let mut out = Vec::with_capacity(points.len());
        for point in points {
            let (taken, ip, jp) = fold(&relabelled(&self.perm, point))?;
            let n1 = self.direction_kept(&ip, &jp);
            let mut m = [0, 1, 2].map(|c| k.mul(&k.sub(&n1[c], &self.n0[c]), &scale));
            for &wall in taken.iter().rev() {
                let nu = &self.fold_normals[wall];
                let d = k.mul(&Decimal::small(2), &dot_d(&m, nu, k));
                m = [0, 1, 2].map(|c| k.sub(&m[c], &k.mul(&d, &nu[c])));
                let shift = k.mul(&minus_two, &self.walls[wall]);
                m = [0, 1, 2].map(|c| k.add(&m[c], &k.mul(&nu[c], &shift)));
            }
            out.push(m);
        }
        Some(out)
    }

    /// The points from the map's origin and the sphere's unit normals there, in the folded anchor's frame: two lists of
    /// decimal triples
    pub fn placed_points(&mut self, points: &[Point]) -> Option<(Vec<D3>, Vec<D3>)> {
        let k = self.digits;
        let ms = self.offsets(points)?;
        let unit = k.div(&Decimal::small(1), &Decimal::whole(self.big_n.clone()));
        let positions = ms.iter().map(|m| [0, 1, 2].map(|c| k.mul(&m[c], &self.rho))).collect();
        let normals = ms
            .iter()
            .map(|m| {
                let n = [0, 1, 2].map(|c| k.add(&self.n0[c], &k.mul(&m[c], &unit)));
                let length = k.div(&Decimal::small(1), &k.sqrt(&dot_d(&n, &n, k)));
                [0, 1, 2].map(|c| k.mul(&n[c], &length))
            })
            .collect();
        Some((positions, normals))
    }

    /// A decimal vector of the folded frame in the map's axes: G^T v, G's floats taken as they are (only for what doesn't
    /// need every digit: a level object's place)
    pub fn unfold(&self, v: &D3) -> D3 {
        let k = self.digits;
        [0, 1, 2].map(|c| {
            let part = |r: usize| k.mul(&Decimal::of_float(self.turn[r][c]), &v[r]);
            k.add(&k.add(&k.add(&Decimal::ZERO, &part(0)), &part(1)), &part(2))
        })
    }
}

fn dot_d(u: &D3, v: &D3, k: Digits) -> Decimal {
    crate::sphere_exact::dot(u, v, k)
}

/// A world's exact placer, made when first needed (the add-on's `placer()` lambda; it keeps the made one by world text
/// and digits, which a host does by keeping this): digits for a world and the drone's height over it
pub struct IcoLazyPlacer {
    pub digits: usize,
    made: Option<IcoPlacer>,
}

impl IcoLazyPlacer {
    /// The placer for a world of n levels with the drone `h` map units over it
    pub fn new(n: i64, rho: f64, h: f64) -> IcoLazyPlacer {
        IcoLazyPlacer { digits: digits_for(n, h / rho), made: None }
    }

    pub fn get(&mut self, world: &IcoWorld) -> Result<&mut IcoPlacer, Stop> {
        if self.made.is_none() {
            self.made = Some(
                IcoPlacer::new(world, self.digits)
                    .ok_or_else(|| Stop::Bad("a world no placer can be made for".into()))?,
            );
        }
        Ok(self.made.as_mut().expect("made above"))
    }
}

// ----- a level's pieces round a lattice point -----

/// A level's pieces round a lattice point (a key of the level) out to a radius in cells: [`crate::sphere_pieces::Pieces`]
/// for the icosahedron. `built` are the pieces as a mesh map's are; the rest is what a sphere's giant levels work a piece
/// out from. Rows are lattice rows: `laid.near` is the lattice as the flat icosahedron gives it (keys), `points` and
/// `normals` the same rows on the sphere, in the pieces' own units from the point. An exact `origin` is the point in the
/// placer's folded frame, `turn` taking the map's axes there.
pub struct Pieces {
    pub built: mesh_pieces::Pieces,
    pub laid: Laid,
    pub center: Key,
    pub origin: Origin,
    /// The anchor's fold, from the map's axes to the placer's frame, when `origin` is exact
    pub turn: Option<M3>,
    /// Map units to an own unit, as a power of 2 times `rho` (the world's)
    pub scale_log2: i64,
    pub rho: f64,
    pub points: Vec<V3>,
    pub normals: Vec<V3>,
    /// Each edge piece's ends' sizes over its length (the lay-out's, for working a beam out again exactly)
    pub edge_scales: Vec<[f64; 2]>,
    /// The vertex piece on the middle (the point they're round), if there are vertex pieces
    pub middle_piece: Option<usize>,
}

impl Pieces {
    /// Map units to an own unit, as a float (infinite past a float's range)
    pub fn scale(&self) -> f64 {
        ldexp(self.rho, self.scale_log2)
    }

    /// The lattice rows piece `row` stands on: a post's point then its neighbors, a beam's two ends
    pub fn piece_rows(&self, row: usize) -> Vec<usize> {
        self.laid.piece_rows(row)
    }

    /// A key of the level's lattice, by row
    pub fn key(&self, row: usize) -> Key {
        self.laid.near.key(row)
    }

    /// Lattice rows' points exactly, with a placer's digits, in its frame (Pieces.exact_placed()): (points, normals)
    pub fn exact_placed(
        &self,
        ico: &Icosahedron,
        world: &IcoWorld,
        placer: &mut IcoLazyPlacer,
        rows: &[usize],
    ) -> Result<(Vec<D3>, Vec<D3>), Stop> {
        let cell = world.cell(self.built.level as usize);
        let points: Vec<Point> = rows.iter().map(|&r| ico.world_point(&self.key(r), self.built.level, &cell)).collect();
        placer.get(world)?.placed_points(&points).ok_or_else(|| Stop::Bad("a point that doesn't fold".into()))
    }

    /// A camera (map units, floats) in the pieces' own units from the point, as floats, and float64's rounding of the
    /// point's place in them (Pieces.camera()); with digits, measured in the placer's frame, so exactly, the difference
    /// turned back
    pub fn camera(&self, world: &IcoWorld, camera: V3, placer: &mut IcoLazyPlacer) -> Result<(V3, f64), Stop> {
        match &self.origin {
            Origin::Near(origin) => {
                let scale = self.scale();
                let norm = dot(*origin, *origin).sqrt();
                Ok(([0, 1, 2].map(|k| (camera[k] - origin[k]) / scale), crate::giant::FLOAT_ERROR * norm / scale))
            }
            Origin::Exact(folded) => {
                let k = Digits(placer.digits);
                let turn = placer.get(world)?.turn;
                let seen = apply(&turn, camera);
                let scale = k.mul(&Decimal::of_float(self.rho), &k.power_of_two(self.scale_log2));
                let relative =
                    [0, 1, 2].map(|c| k.div(&k.sub(&Decimal::of_float(seen[c]), &folded[c]), &scale).float());
                Ok((row_times(relative, &turn), 0.0))
            }
        }
    }
}

/// Level `level`'s pieces round `center` (a key of its lattice) out to `radius` cells (infinite: every point of the
/// level), posts if `posts`, beams if `beams`, laid out for the solids, in the world, placed in its own
/// (LocalPieces and Pieces). The point in the map comes with them; `placer` makes the decimals if it's far from the
/// anchor. A level kept whole ([`Icosahedron::is_whole`]) has its points picked from its whole lattice, the others'
/// found by walking the faces from the point, as the add-on's are.
#[allow(clippy::too_many_arguments)]
pub fn build(
    ico: &Icosahedron,
    world: &mut IcoWorld,
    level: i64,
    center: &Key,
    radius: f64,
    solids: &Solids,
    posts: bool,
    beams: bool,
    placer: &mut IcoLazyPlacer,
) -> Result<Pieces, Stop> {
    let m = IBig::ONE << level as usize;
    let chart = ico.chart();
    let reach = if radius.is_finite() { radius } else { WHOLE_RADIUS };
    let near_points = if ico.is_whole(level) {
        ico.whole(level)?.near(&ico.mesh, &chart, &m, center, reach)?
    } else {
        ico.mesh.near(&chart, &m, center, reach)?
    };
    // The level's own world: anchored at the point, its cells 2^REDUCED units, rho 1, so every lattice point's weights
    // are whole and a few bits from the point's, placed from them (the flat triangles' places aren't the chart's)
    let grow = RBig::from(IBig::ONE << REDUCED as usize);
    let anchor = scaled(&ico.key_point(center, level), &grow);
    let anchor = (anchor.0, anchor.1.map(|w| w.numerator().clone()));
    let mut local = IcoWorld::new(level + REDUCED, &anchor, 1.0)
        .ok_or_else(|| Stop::Bad("a level's point that isn't on the icosahedron".into()))?;
    let keyed: Vec<Point> =
        (0..near_points.points.len()).map(|r| scaled(&ico.key_point(&near_points.key(r), level), &grow)).collect();
    let (points, normals) =
        placed(&mut local, &keyed).ok_or_else(|| Stop::Bad("a level's lattice that can't be placed".into()))?;
    let inner: Vec<usize> =
        near_points.inner.iter().enumerate().filter(|(_, inside)| **inside).map(|(r, _)| r).collect();
    let edges: Vec<[usize; 2]> =
        near_points.edges.iter().map(|e| [e[0].max(0) as usize, e[1].max(0) as usize]).collect();
    let laid = lay_out(
        &points,
        &normals,
        &inner,
        &near_points.neighbors,
        near_points.width,
        &edges,
        near_points.center_row,
        None,
        solids,
    )
    .map_err(|e| Stop::Bad(e.0))?;
    // The point in the map: from the anchor in floats if it's near, else with digits (in the placer's frame)
    let cell = world.cell(level as usize);
    let point = ico.world_point(center, level, &cell);
    let (origin, origin_float, turn) = if near(world, &point) {
        let at = placed(world, &[point]).ok_or_else(|| Stop::Bad("a point that can't be placed".into()))?.0[0];
        (Origin::Near(at), at, None)
    } else {
        let exact = placer.get(world)?;
        let (found, _normals) =
            exact.placed_points(&[point]).ok_or_else(|| Stop::Bad("a point that can't be placed".into()))?;
        let folded = found.into_iter().next().ok_or_else(|| Stop::Bad("a point that can't be placed".into()))?;
        let unfolded = exact.unfold(&folded);
        (Origin::Exact(folded), [unfolded[0].float(), unfolded[1].float(), unfolded[2].float()], Some(exact.turn))
    };
    let scale_log2 = world.n - (level - sphere_ico::LEVEL_SHIFT + REDUCED);
    let mut built = mesh_pieces::Pieces {
        level,
        radius,
        origin: origin_float,
        scale: ldexp(world.rho, scale_log2),
        places: Vec::new(),
        ups: Vec::new(),
        sizes: Vec::new(),
        frames: Vec::new(),
        kinds: Vec::new(),
        tops: Vec::new(),
        bends: Vec::new(),
        distance_points: Vec::new(),
        center: (points[inner[laid.middle]], normals[inner[laid.middle]], laid.sizes[laid.middle]),
    };
    if posts {
        for (n, &r) in inner.iter().enumerate() {
            built.places.push(laid.places[n]);
            built.ups.push(normals[r]);
            built.sizes.push(laid.sizes[n]);
            built.frames.push(laid.frames[n]);
            built.kinds.push(0);
            built.tops.push(solids.vertex_top);
            built.bends.push(0.0);
            built.distance_points.push(points[r]);
        }
    }
    if beams {
        for (n, e) in edges.iter().enumerate() {
            let (a, b) = (points[e[0]], points[e[1]]);
            built.places.push(laid.edge_places[n]);
            built.ups.push(laid.edge_ups[n]);
            built.sizes.push(laid.edge_lengths[n]);
            built.frames.push(laid.edge_frames[n]);
            built.kinds.push(1);
            built.tops.push(laid.edge_tops[n]);
            built.bends.push(laid.edge_bends[n]);
            built.distance_points.push([0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1]), 0.5 * (a[2] + b[2])]);
        }
    }
    let vertex_count = if posts { inner.len() } else { 0 };
    let middle_piece = posts.then_some(laid.middle);
    let kept = Laid { near: near_points, inner, edges, posts: vertex_count };
    Ok(Pieces {
        built,
        laid: kept,
        center: center.clone(),
        origin,
        turn,
        scale_log2,
        rho: world.rho,
        points,
        normals,
        edge_scales: laid.edge_scales,
        middle_piece,
    })
}
