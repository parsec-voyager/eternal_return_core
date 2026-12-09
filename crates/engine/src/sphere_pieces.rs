//! The cube sphere map's 3D frames, built round one of its lattice points, for a host that has no Python (the add-on's
//! parts_sphere.py: `CubeChart`, `LocalPieces`, `Pieces` and what parts.py asks of `SphereLattice`): the lattice point
//! nearest the point below the drone ([`Cube::center`]), a level's lattice near it (the mesh machinery's walk over the
//! cube's six flat faces: [`crate::mesh`]), those points placed on the sphere ([`placed`]), the pieces laid out on
//! them, and the point's place in the map.
//!
//! The cube is a mesh like any surface map's (a square lattice a face, `2N / 2^level` units a cell), and its lattice
//! near a point is found the same way; what the sphere changes is where its points are. A level's pieces are laid out
//! in a world of the level's own, anchored at the point they are round (`n = level - 1 + REDUCED`, its cells `2^REDUCED`
//! units, rho 1), so their places are a few bits from it, exact as floats however deep the map is, and the point itself
//! is put in the map from the map's anchor, in floats near it and with digits ([`sphere_exact`]) away from it.
//!
//! Each level's pieces come out as [`mesh_pieces::Pieces`] (posts, then beams: places, ups, sizes, frames, kinds, tops
//! and the points distances are measured from, in the level's own units from the lattice point, that point in the map
//! and map units to an own unit), so a host instances a level as it does a mesh map's. What a mesh level doesn't need
//! is kept beside them in [`Pieces`]: the lattice rows each piece stands on, their keys and places on the sphere (what
//! the giant levels work a piece out from, [`crate::sphere_giants`]), and the point's place as [`Origin`] (decimals
//! where floats can't hold it).
//!
//! The add-on keeps three things between calls that a host keeps instead: each world's cell sizes
//! ([`cell_sizes`], measured for a batch of levels: asked again for the same levels in a batch of another size they
//! differ in the last bits), each level's pieces round a point (the lay-out of [`build`] is the same whatever the map's
//! anchor, so a host keeps it by level, point and radius), and the placers ([`LazyPlacer`], by world text and digits).

use crate::chart::{Bilinear, Chart, V3};
use crate::layout::{Solids, lay_out};
use crate::mesh::{Key, Mesh, Whole};
use crate::mesh_pieces::{self, Laid, WHOLE_RADIUS};
use crate::numbers::{ldexp, quotient};
use crate::smooth::Stop;
use crate::sphere_exact::{D3, Decimal, Digits, Placer, digits_for};
use crate::sphere_plan::Below;
use crate::sphere_world::{self, LEVEL_SHIFT, World};
use dashu::base::Abs;
use dashu::integer::IBig;
use dashu::rational::RBig;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// A level's pieces are placed in a world of the level's own, anchored at the vertex they're round, its cells this many
/// powers of 2 of a unit: their lattice points' offsets from it are then a few bits, exact as floats, at any depth
pub const REDUCED: i64 = 40;
/// The vertex's own place, from the map's anchor, is placed in floats within N >> NEAR_SHIFT of the anchor, in a world
/// under 2^NEAR_N (past that the globe's offsets near a float's range), else with digits
pub const NEAR_SHIFT: usize = 6;
pub const NEAR_N: i64 = 990;
/// How far the chart takes a cell from a square: under this share, the drone's place in a giant level's cells rules
/// pieces in and out; over it the level is placed in floats to see
pub const DISTORTION_LIMIT: f64 = 0.25;
/// How far the sphere curves away under a piece's base, at most, in its cells
pub const SAG: f64 = 0.002;
/// The most points a level kept whole has (the add-on's surface.GLOBAL_POINTS)
pub const GLOBAL_POINTS: f64 = 20000.0;

/// The cube's corners (x, y, z in -1, 1, x outermost) and its six faces' loops of them: for each axis and side, the
/// square counterclockwise seen from outside
const CORNERS: [[i64; 3]; 8] = [
    [-1, -1, -1],
    [-1, -1, 1],
    [-1, 1, -1],
    [-1, 1, 1],
    [1, -1, -1],
    [1, -1, 1],
    [1, 1, -1],
    [1, 1, 1],
];

fn corner_index(c: [i64; 3]) -> usize {
    (4 * (c[0] > 0) as usize) + (2 * (c[1] > 0) as usize) + (c[2] > 0) as usize
}

/// The cube [-1, 1]^3 as a mesh of six flat squares (the add-on's CubeChart.topology()) and its bilinear chart, with
/// the whole lattices of its coarse levels kept ([`Cube::whole`]: the add-on's Topology.level_lattice())
pub struct Cube {
    mesh: Mesh,
    flat: Bilinear,
    faces: Vec<Vec<usize>>,
    wholes: Mutex<HashMap<i64, Arc<Whole>>>,
}

impl Default for Cube {
    fn default() -> Cube {
        Cube::new()
    }
}

impl Cube {
    pub fn new() -> Cube {
        let mut faces = Vec::with_capacity(6);
        for axis in 0..3 {
            let (a, b) = match axis {
                0 => (1, 2),
                1 => (0, 2),
                _ => (0, 1),
            };
            for side in [-1i64, 1] {
                let mut face = Vec::with_capacity(4);
                for (ua, ub) in [(-1, -1), (1, -1), (1, 1), (-1, 1)] {
                    let mut c = [0i64; 3];
                    c[axis] = side;
                    c[a] = ua;
                    c[b] = ub;
                    face.push(corner_index(c));
                }
                // Outward: counterclockwise seen from outside
                if side < 0 {
                    face.reverse();
                }
                faces.push(face);
            }
        }
        let positions: Vec<V3> = CORNERS.iter().map(|c| c.map(|x| x as f64)).collect();
        // A face is 2 across along its u and v: a step of its parameters moves its point 2, however far, and it is flat
        let mesh = Mesh::new(faces.clone(), vec![2.0; 6], vec![2.0; 6], vec![0.0; 6]).expect("the cube's six squares");
        let flat = Bilinear::new(&positions, &faces).expect("the cube's six squares");
        Cube { mesh, flat, faces, wholes: Mutex::new(HashMap::new()) }
    }

    pub fn mesh(&self) -> &Mesh {
        &self.mesh
    }

    /// The cube's six faces, each its four corners' indices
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

    /// A key of a level of M = 2^level cells across as a point in the level's cells, from the cube's middle (the
    /// add-on's CubeChart.key_point()): half a cell or whole ones
    pub fn key_point(&self, key: &Key, level: i64) -> [RBig; 3] {
        let m = IBig::ONE << level as usize;
        let (f, i, j) = self.mesh.params(key, &m).into_iter().next().expect("a key on a face");
        let loop_ = self.mesh.face_corners(f);
        let p0 = CORNERS[loop_[0]];
        let (a, b) = (CORNERS[loop_[1]], CORNERS[*loop_.last().unwrap()]);
        // The face's point (I, J) is P0 + I/M eu + J/M ev in the cube's units, M / 2 cells of them to the unit
        [0, 1, 2].map(|k| {
            let doubled = IBig::from(p0[k]) * &m + &i * IBig::from(a[k] - p0[k]) + &j * IBig::from(b[k] - p0[k]);
            RBig::from(doubled) / RBig::from(IBig::from(2))
        })
    }

    /// A world point (the lattice point of the level of cells `c` units, M across) as the level's key (CubeChart.key_of()),
    /// or None where it isn't a point of the cube's lattice
    pub fn key_of(&self, point: &[RBig; 3], c: &RBig, level: i64) -> Option<Key> {
        let m = IBig::ONE << level as usize;
        let cells = [0, 1, 2].map(|k| &point[k] / c);
        let half = RBig::from(m.clone()) / RBig::from(IBig::from(2));
        for (f, loop_) in self.faces.iter().enumerate() {
            let p0 = CORNERS[loop_[0]];
            let (a, b) = (CORNERS[loop_[1]], CORNERS[*loop_.last().unwrap()]);
            let (eu, ev) = ([0, 1, 2].map(|k| a[k] - p0[k]), [0, 1, 2].map(|k| b[k] - p0[k]));
            let axis = (0..3).find(|&k| eu[k] == 0 && ev[k] == 0)?;
            if cells[axis] != &half * RBig::from(IBig::from(p0[axis])) {
                continue;
            }
            let (ua, va) = ((0..3).find(|&k| eu[k] != 0)?, (0..3).find(|&k| ev[k] != 0)?);
            let along = |at: usize, step: i64| (&cells[at] - &half * RBig::from(IBig::from(p0[at]))) * RBig::from(IBig::from(step / 2));
            let (i, j) = (along(ua, eu[ua]), along(va, ev[va]));
            let whole = |x: &RBig| (*x.denominator() == dashu::integer::UBig::ONE).then(|| x.numerator().clone());
            let (i, j) = (whole(&i)?, whole(&j)?);
            return (i >= IBig::ZERO && i <= m && j >= IBig::ZERO && j <= m).then(|| self.mesh.key(f, &i, &j, &m));
        }
        None
    }

    /// A key of a level as a world point: its cells from the middle times the level's cell (units)
    pub fn world_point(&self, key: &Key, level: i64, cell: &RBig) -> [RBig; 3] {
        self.key_point(key, level).map(|c| c * cell)
    }

    /// The lattice point of the level (cells of `world.cell(level)` units) nearest the point below, as its key
    /// (SphereLattice.center())
    pub fn center(&self, world: &World, below: &Below, level: i64) -> Option<Key> {
        let cell = world.cell(level as usize);
        let point = below.lattice_point(&cell)?;
        self.key_of(&point, &cell, level)
    }
}

// ----- where the cube's points are on the sphere, and the chart's measures -----

/// Whether a world point is a lattice point of the level of cells `cell` units (CubeChart.on_level())
pub fn on_level(world: &World, point: &[RBig; 3], cell: &RBig) -> bool {
    let big_n = RBig::from(world.big_n());
    point.iter().all(|c| *((c + &big_n) / cell).denominator() == dashu::integer::UBig::ONE)
}

/// Whether a world point is near enough the map's anchor to be placed from it in floats (CubeChart.near())
pub fn near(world: &World, point: &[RBig; 3]) -> bool {
    let reach = RBig::from(world.big_n() >> NEAR_SHIFT);
    world.n < NEAR_N
        && (0..3).map(|k| (&point[k] - RBig::from(world.anchor[k].clone())).abs()).max().is_some_and(|far| far <= reach)
}

/// The offsets of world points from the anchor, as floats, and how far a view they need (CubeChart.placed()'s)
fn offsets(world: &World, points: &[[RBig; 3]]) -> (Vec<V3>, f64) {
    let deltas: Vec<V3> = points
        .iter()
        .map(|p| {
            [0, 1, 2].map(|k| {
                let gap = &p[k] - RBig::from(world.anchor[k].clone());
                quotient(gap.numerator(), &IBig::from(gap.denominator().clone()))
            })
        })
        .collect();
    let most = deltas.iter().flatten().fold(0.0f64, |m, x| if x.abs() > m || x.is_nan() { x.abs() } else { m });
    (deltas, 1.0f64.max(most * 2.0))
}

/// World points on the sphere, in map coordinates from the map's origin, and the sphere's unit normals there, in floats
/// (CubeChart.placed()). None where the world can't be placed in.
pub fn placed(world: &mut World, points: &[[RBig; 3]]) -> Option<(Vec<V3>, Vec<V3>)> {
    let (deltas, view) = offsets(world, points);
    sphere_world::placed(world, &deltas, view, 0.0)
}

/// World points and their normals placed with a placer's digits (CubeChart.exact_placed()): decimals, the map's axes
pub fn exact_placed(placer: &mut Placer, world: &World, points: &[[RBig; 3]]) -> (Vec<D3>, Vec<D3>) {
    let deltas: Vec<[RBig; 3]> =
        points.iter().map(|p| [0, 1, 2].map(|k| &p[k] - RBig::from(world.anchor[k].clone()))).collect();
    placer.placed(&deltas)
}

/// How far the chart takes a cell of a level from a square, at most (a share of its size), for a drone `to_corner`
/// units from the cube's corner (CubeChart.distortion(): the conformal factor's change over the cell, from the corner's
/// pinch, about a third of the distance from it, and the face's own, about 2 / N, twice that for the turn)
pub fn distortion(n: i64, level: i64, to_corner: f64) -> f64 {
    if to_corner == 0.0 {
        return f64::INFINITY;
    }
    let mut pinch = 0.0;
    if to_corner.is_finite() {
        let exponent = (n + 1 - level) as f64 - (3.0 * to_corner).log2();
        pinch = if exponent > 60.0 { f64::INFINITY } else { exponent.exp2() };
    }
    2.0 * (pinch + 6.0 * ldexp(1.0, -level)) + 1e-9
}

/// The point below's distance from the cube's corner its chart is folded to, in units (CubeChart.to_corner())
pub fn to_corner(world: &World, below: &Below) -> f64 {
    let big_n = world.big_n();
    let far = |base: &IBig| crate::numbers::int_float(&(&big_n - base));
    (far(&below.base[0]) - below.d.re).hypot(far(&below.base[1]) - below.d.im)
}

/// Where the point below is in its cell of the level of cells `cell` units, `level` of them: its distances from the
/// cell's corners (sorted) and from the nearest of its sides, in cells (CubeChart.cell_place()). None for a point
/// below that isn't a number.
pub fn cell_place(world: &World, below: &Below, cell: &RBig, level: i64) -> Option<([f64; 4], f64)> {
    let along = |base: &IBig, d: f64| -> f64 {
        let rest = RBig::from(base.clone()) - cell * RBig::from((RBig::from(base.clone()) / cell).floor());
        let share = rest / cell;
        let f = quotient(share.numerator(), &IBig::from(share.denominator().clone())) + ldexp(d, level - world.n - 1);
        f - f.floor()
    };
    let (fa, fb) = (along(&below.base[0], below.d.re), along(&below.base[1], below.d.im));
    if fa.is_nan() || fb.is_nan() {
        return None;
    }
    let mut corners = [0.0; 4];
    for (n, (x, y)) in [(fa, fb), (fa, 1.0 - fb), (1.0 - fa, fb), (1.0 - fa, 1.0 - fb)].into_iter().enumerate() {
        corners[n] = x.hypot(y);
    }
    corners.sort_by(|a, b| a.total_cmp(b));
    Some((corners, fa.min(1.0 - fa).min(fb).min(1.0 - fb)))
}

/// Each of a batch of levels' cells at the anchor, in map units, measured (CubeChart.cell_sizes()): from the level's
/// lattice point nearest the anchor to the next one along the surface, placed in floats. The batch is placed
/// together, so a level's size is the same to the last bits only in the same batch: a host keeps each world's sizes
/// as the add-on does, by world text. None where a point can't be placed.
pub fn cell_sizes(world: &mut World, levels: &[i64]) -> Option<Vec<f64>> {
    let big_n = RBig::from(world.big_n());
    let mut points = Vec::with_capacity(2 * levels.len());
    for &level in levels {
        let cell = world.cell(level as usize);
        // A level's points are where (P + N) / C is whole; the face's own axis (+-N) always is
        let x: Vec<RBig> = (0..3)
            .map(|k| {
                let at = (RBig::from(world.anchor[k].clone()) + &big_n) / &cell;
                &cell * RBig::from(crate::sphere_world::round_half_even(&at)) - &big_n
            })
            .collect();
        // The next one along the surface: along an axis off the face, toward the face's middle (at a cube corner,
        // every axis is a face's)
        let axis = (0..3).min_by_key(|&k| x[k].clone().abs()).unwrap_or(0);
        let mut y = x.clone();
        y[axis] = if x[axis] > RBig::ZERO { &y[axis] - &cell } else { &y[axis] + &cell };
        points.push([x[0].clone(), x[1].clone(), x[2].clone()]);
        points.push([y[0].clone(), y[1].clone(), y[2].clone()]);
    }
    let (places, _normals) = placed(world, &points)?;
    Some(
        places
            .chunks_exact(2)
            .map(|p| {
                let d = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
                (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
            })
            .collect(),
    )
}

/// Where a level built for another world (its text) is in this one's map: (offset, scale), its map's origin then (the
/// anchor it was built for) from this map's origin, and how much bigger map units are now (SphereLattice.transform():
/// exact from the two anchors, the one it was built for scaled to today's units, placed from today's). A host keeps the
/// answer with the level, by the text of the world it was asked for.
pub fn transform(world: &mut World, then_text: &str) -> Option<(V3, f64)> {
    let then = World::from_text(then_text, world.rho)?;
    let shift = world.n - then.n;
    let offset = if shift == 0 && then.anchor == world.anchor {
        [0.0; 3]
    } else {
        let factor = if shift >= 0 { RBig::from(IBig::ONE << shift as usize) } else { RBig::from(IBig::ONE) / RBig::from(IBig::ONE << shift.unsigned_abs() as usize) };
        let point = [0, 1, 2].map(|k| RBig::from(then.anchor[k].clone()) * &factor);
        placed(world, &[point])?.0[0]
    };
    Some((offset, ldexp(1.0, shift)))
}

/// The unit of the level whose cells are about a unit at the anchor (SphereLattice.unit_level())
pub fn unit_level(world: &World) -> i64 {
    world.n + LEVEL_SHIFT
}

// ----- what's placed with more digits than floats have -----

/// A world's exact placer, made when first needed (the add-on's `placer()` lambda; it keeps the made one by world text
/// and digits, which a host does by keeping this): digits for a world and the drone's height over it
/// (sphere_exact.digits_for())
pub struct LazyPlacer {
    pub digits: usize,
    made: Option<Placer>,
}

impl LazyPlacer {
    /// The placer for a world of n levels with the drone `h` map units over it (SphereLattice.placer())
    pub fn new(n: i64, rho: f64, h: f64) -> LazyPlacer {
        LazyPlacer { digits: digits_for(n, h / rho), made: None }
    }

    pub fn get(&mut self, world: &World) -> Result<&mut Placer, Stop> {
        if self.made.is_none() {
            self.made = Some(world.placer(self.digits).ok_or_else(|| Stop::Bad("a world no placer can be made for".into()))?);
        }
        Ok(self.made.as_mut().expect("made above"))
    }
}

/// Where a level's lattice point is in the map (map units from its origin): floats near the anchor, else decimals of
/// the placer's digits
#[derive(Debug, Clone)]
pub enum Origin {
    Near(V3),
    Exact(D3),
}

impl Origin {
    /// As floats (the nearest, infinite past a float's range): a place to build a level object at, not to measure from
    pub fn float(&self) -> V3 {
        match self {
            Origin::Near(p) => *p,
            Origin::Exact(d) => [d[0].float(), d[1].float(), d[2].float()],
        }
    }
}

// ----- a level's pieces round a lattice point -----

/// A level's pieces round a lattice point (a key of the level) out to a radius in cells (the add-on's Pieces and
/// LocalPieces): `built` are the pieces as a mesh map's are; the rest is what a sphere's giant levels work a piece
/// out from. Rows are lattice rows: `laid.near` is the lattice as the cube's flat faces give it (keys, flat places),
/// `points` and `normals` the same rows on the sphere, in the pieces' own units from the point.
pub struct Pieces {
    pub built: mesh_pieces::Pieces,
    pub laid: Laid,
    pub center: Key,
    pub origin: Origin,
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
        cube: &Cube,
        world: &World,
        placer: &mut LazyPlacer,
        rows: &[usize],
    ) -> Result<(Vec<D3>, Vec<D3>), Stop> {
        let cell = world.cell(self.built.level as usize);
        let points: Vec<[RBig; 3]> = rows.iter().map(|&r| cube.world_point(&self.key(r), self.built.level, &cell)).collect();
        Ok(exact_placed(placer.get(world)?, world, &points))
    }

    /// A camera (map units, floats) in the pieces' own units from the point, as floats, and float64's rounding of the
    /// point's place in them (Pieces.camera()); with digits, measured in the placer's, so exactly
    pub fn camera(&self, world: &World, camera: V3, placer: &mut LazyPlacer) -> Result<(V3, f64), Stop> {
        match &self.origin {
            Origin::Near(origin) => {
                let scale = self.scale();
                let norm = (origin[0] * origin[0] + origin[1] * origin[1] + origin[2] * origin[2]).sqrt();
                Ok(([0, 1, 2].map(|k| (camera[k] - origin[k]) / scale), crate::giant::FLOAT_ERROR * norm / scale))
            }
            Origin::Exact(origin) => {
                let k = Digits(placer.digits);
                // (the world only checks the placer exists: its digits are the context)
                placer.get(world)?;
                let scale = k.mul(&Decimal::of_float(self.rho), &k.power_of_two(self.scale_log2));
                let relative = [0, 1, 2].map(|c| k.div(&k.sub(&Decimal::of_float(camera[c]), &origin[c]), &scale).float());
                Ok((relative, 0.0))
            }
        }
    }
}

/// Level `level`'s pieces round `center` (a key of its lattice) out to `radius` cells (infinite: every point of the
/// level), posts if `posts`, beams if `beams`, laid out for the solids, in the world, placed in its own
/// (LocalPieces and Pieces). The point in the map comes with them; `placer` makes the decimals if it's far from the
/// anchor. A level kept whole ([`Cube::is_whole`]) has its points picked from its whole lattice, the others' found
/// by walking the faces from the point, as the add-on's are.
#[allow(clippy::too_many_arguments)]
pub fn build(
    cube: &Cube,
    world: &mut World,
    level: i64,
    center: &Key,
    radius: f64,
    solids: &Solids,
    posts: bool,
    beams: bool,
    placer: &mut LazyPlacer,
) -> Result<Pieces, Stop> {
    let m = IBig::ONE << level as usize;
    let chart = cube.chart();
    let reach = if radius.is_finite() { radius } else { WHOLE_RADIUS };
    let near_points = if cube.is_whole(level) {
        cube.whole(level)?.near(&cube.mesh, &chart, &m, center, reach)?
    } else {
        cube.mesh.near(&chart, &m, center, reach)?
    };
    // The lattice's own places are the flat cube's from the point, in the level's units (a cell is 2 of them), whole
    // numbers: so they're the offsets from the point on the cube exactly, as floats. The sphere puts them in a world
    // anchored at the point.
    let anchor = cube.key_point(center, level).map(|c| c * RBig::from(IBig::ONE << REDUCED as usize));
    let anchor = anchor.map(|c| c.numerator().clone());
    let mut local = World::new(level - LEVEL_SHIFT + REDUCED, anchor, 1.0)
        .ok_or_else(|| Stop::Bad("a level's point that isn't on the cube".into()))?;
    let deltas: Vec<V3> = near_points.places.iter().map(|p| p.map(|x| ldexp(x, REDUCED - 1))).collect();
    let most = deltas.iter().flatten().fold(0.0f64, |m, x| m.max(x.abs()));
    let (points, normals) = sphere_world::placed(&mut local, &deltas, 1.0f64.max(most * 2.0), 0.0)
        .ok_or_else(|| Stop::Bad("a level's lattice that can't be placed".into()))?;
    let inner: Vec<usize> = near_points.inner.iter().enumerate().filter(|(_, inside)| **inside).map(|(r, _)| r).collect();
    let edges: Vec<[usize; 2]> = near_points.edges.iter().map(|e| [e[0].max(0) as usize, e[1].max(0) as usize]).collect();
    let laid = lay_out(&points, &normals, &inner, &near_points.neighbors, near_points.width, &edges, near_points.center_row, None, solids)
        .map_err(|e| Stop::Bad(e.0))?;
    // The point in the map: from the anchor in floats if it's near, else with digits
    let cell = world.cell(level as usize);
    let point = cube.world_point(center, level, &cell);
    let origin = if near(world, &point) {
        Origin::Near(placed(world, &[point]).ok_or_else(|| Stop::Bad("a point that can't be placed".into()))?.0[0])
    } else {
        let (found, _normals) = exact_placed(placer.get(world)?, world, &[point]);
        Origin::Exact(found.into_iter().next().ok_or_else(|| Stop::Bad("a point that can't be placed".into()))?)
    };
    let scale_log2 = world.n - (level - LEVEL_SHIFT + REDUCED);
    let mut built = mesh_pieces::Pieces {
        level,
        radius,
        origin: origin.float(),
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
        scale_log2,
        rho: world.rho,
        points,
        normals,
        edge_scales: laid.edge_scales,
        middle_piece,
    })
}
