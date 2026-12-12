//! The point of a mesh's surface nearest a point (the add-on's `surface.Below`): its face, a lattice point of the
//! world's level there (the base: (I, J), whole numbers of any size) and the point's offset from it in level steps,
//! the point's place (foot) and the base's from the anchor's point in units (the mesh's times N), the surface's
//! normal there and the point's height over it. Found by a walk over the faces: from the anchor's point (or a start
//! given, or past a reach, the face the search of every face near it finds), down to the nearest point of the dip it
//! starts in, crossing the side a face's nearest point is past.
//!
//! A tick asks a dozen of these (the drone's, the 3D frames' points ahead, auto scale's): in Python each was a walk of
//! exact points and a chart search a step, some 100 to 500 us. Here the anchor's exact point and every base's offset
//! from it are kept with the world (they come up again tick after tick), and the rest is floats.

use crate::chart::{Chart, Nearest, V3};
use crate::hash::Map;
use crate::mesh::{Key, Mesh};
use crate::numbers::{ExactPoint, int_float, quotient};
use crate::patch;
use crate::smooth::{self, Stop};
use dashu::base::{BitTest, Gcd};
use dashu::integer::IBig;
use dashu::rational::RBig;
use std::sync::{Mutex, OnceLock};

/// The walk crosses at most this many faces (the add-on's surface.WALK_HOPS)
pub const WALK_HOPS: usize = 12;
/// From the anchor's point, a walk starts from the search of every face instead when the point is further than this
/// many units, or this share of the anchor's face's least stretch times N (surface.WALK_REACH, WALK_SHARE)
pub const WALK_REACH: f64 = 2.0;
pub const WALK_SHARE: f64 = 0.25;
/// ... and never on a level of 2^40 cells across or more (surface.GLOBAL_UNITS)
pub const GLOBAL_BITS: usize = 40;
/// Gauss-Newton steps of the search for the face below (surface.Below.nearest_face())
const SEARCH_STEPS: usize = 4;
/// A walk told to start further from the point than this many of the start's face's ball's radii starts from the
/// search of every face instead (below())
const FAR_START: f64 = 1.0;
/// With the vertex fix, past 2^CORNER_BITS cells: a point found from more than this many cells off, or this many units,
/// is searched for again from the level's point nearest it (a float holds a place to 2e-10 this far out), at most
/// REBASE_PASSES times (a foot told from so far that its cells weren't whole numbers any more is a step nearer each
/// time)
const REBASE_CELLS: f64 = 1_048_576.0;
const REBASE_UNITS: f64 = 1_048_576.0;
const REBASE_PASSES: usize = 3;
/// How many bases' offsets a world keeps before it lets them all go
const OFFSETS_KEPT: usize = 4096;

/// The map's own surface about the camera (World::face_about()) is a face's lattice cells no more than this share of the
/// reach across: a bent face (a quad whose corners aren't in one plane) is that much nearer its cells' flat quads
/// (a cell's bend goes as its size squared), and its corners' floats, near the camera, round to nothing
const CELL_SHARE: f64 = 0.25;
/// ... and no further off the face itself than this share of how far it is from the base: the levels' design
/// lies on the face's own lattice, and a face's corners' flat polygon that is further off it, small as it is beside
/// the reach, stands over the design or under it there (a Penrose sphere's quads, 3 to 13 levels down, are some
/// thousand drone meters across and meters off their two triangles: a black plane over the design, the drone between
/// the two). The surface is drawn ten times this share of its distance behind the design at least (the host's
/// PLAIN_BEHIND: a cell this far off the face stands several times as far in front of it seen along the surface).
const FLAT: f64 = 0.002;
/// A cell seen edge on (its plane through the base) counts as this share of its distance away, at least: along a
/// sphere's horizon every cell is, and they'd be split without end
const EDGE_ON: f64 = 1.0 / 32.0;
/// A cell is never split for a bend under this share of its size (a float's rounding of its corners)
const BEND_LEAST: f64 = 1e-9;
/// A smooth chart's cells are its float points while a face is no more than 2^FLOAT_BITS cells across at the world's
/// level: a float's rounding of a point, times that many units a mesh unit, is still thousands of times under a drone's
/// meter there (1e-15 x 2^34 = 2e-5 units), and deeper the surface is flat across a cell of a quarter of the reach
/// (its curve's rise goes as 2^-levels: under a thousandth of a unit by then), so its exact points do
const FLOAT_BITS: usize = 34;
/// A smooth cell's side may curve off its straight line by this share of FLAT only: beside a finer cell the gap
/// between the two is that wide (a flat chart's sides are straight: none)
const SIDE_SHARE: f64 = 0.5;
/// ... and a cell no bigger than this share of its distance from the base isn't split for its bend (a smooth
/// surface's cell that small is flat to FLAT unless it curves tighter than a sixteenth of the distance; where a chart
/// isn't smooth, by a border between quads and triangles, the split would never end)
const CELL_LEAST: f64 = 1.0 / 32.0;
/// How many cells a face's split looks at, at most (a guard: about the camera a few a level are split)
const CELLS_MOST: usize = 100_000;
/// A smooth chart's float cells are split no finer than 2^CELL_BITS across a face: a float's (u, v) tells no finer
/// apart (its 52 bits less a few for the corner's own size), and a finer split gives the same points again. Where the
/// float points jump (by an extraordinary vertex, their stand-in's last steps differ from one libm to another), a cell
/// over the jump stayed as wide at every split, and the split went on depth first, its corners' whole numbers growing
/// a bit a level, till memory ran out: the smooth Darb torus's face 594 by its vertex in the headset and on CI's Linux,
/// 10 December 2026 (the headset rebooted; the Mac's floats happened to meet)
const CELL_BITS: usize = 48;

/// A smooth chart's points in floats, as near its exact ones as floats look (by a border between quads and triangles
/// to the default depth, not the bulk points' shallow one: the design lies on the exact ones)
fn smooth_points(chart: &Chart, face: &[i64], u: &[f64], v: &[f64]) -> Result<Vec<V3>, Stop> {
    match chart {
        Chart::Smooth(smooth) => {
            let found = smooth.evaluate(face, u, v, &[(0, 0)], None)?;
            Ok(found[0].chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect())
        }
        Chart::Flat(_) => chart.points(face, u, v),
    }
}

/// What the search for the face below a far point needs of a mesh: a ball round each face (middle, radius) and each
/// face's polynomial for the search (a smooth chart's: a regular face's own, an irregular one's fitted to it, order x
/// order x 3 each; a flat chart searches its own patches)
#[derive(Debug, Clone)]
pub struct Search {
    pub middle: Vec<V3>,
    pub radius: Vec<f64>,
    pub order: usize,
    pub patches: Option<Vec<f64>>,
}

/// An exact point as either chart has it: a flat one's whole numbers over one denominator, a smooth one's fractions
#[derive(Debug, Clone)]
enum Exact {
    Ints(ExactPoint),
    Fractions([RBig; 3]),
}

/// A world (the add-on's surface.World): N cells across a face at its level, rho map units a unit, and its anchor, a
/// point of the level (face, U, V); its anchor's exact point and the bases' offsets from it in units, kept as the
/// walks work them out.
#[derive(Debug)]
pub struct World {
    pub n: IBig,
    pub rho: f64,
    pub face: usize,
    pub u: IBig,
    pub v: IBig,
    anchor: OnceLock<Exact>,
    offsets: Mutex<Map<(usize, IBig, IBig, IBig), V3>>,
}

/// A point below, as [`below`] finds it (the fields of the add-on's Below)
#[derive(Debug, Clone)]
pub struct Below {
    pub face: usize,
    pub base: (IBig, IBig),
    pub d: [f64; 2],
    pub base_offset: V3,
    pub foot: V3,
    /// None by a border between quads and triangles: there the host takes the normal itself (its depth there differs)
    pub normal: Option<V3>,
    pub height: f64,
}

fn norm(a: V3) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

fn bad<T>(text: impl Into<String>) -> Result<T, Stop> {
    Err(Stop::Bad(text.into()))
}

/// The nearest point of a face a walk looked at: how far it is (squared), the face, its base, the offset from it in
/// steps, the base's offset from the anchor and the point's place from the base
struct Looked {
    square: f64,
    face: usize,
    base: (IBig, IBig),
    d: [f64; 2],
    base_offset: V3,
    place: V3,
}

/// The part of a polygon (corners in turn) on the inner side of the plane x[axis] = reach (sign 1) or -reach (sign
/// -1): Sutherland-Hodgman, in floats
fn clip_float(polygon: &[V3], axis: usize, sign: f64, reach: f64) -> Vec<V3> {
    let inside = |p: &V3| reach - sign * p[axis];
    let mut out = Vec::with_capacity(polygon.len() + 1);
    for (k, a) in polygon.iter().enumerate() {
        let b = &polygon[(k + 1) % polygon.len()];
        let (da, db) = (inside(a), inside(b));
        if da >= 0.0 {
            out.push(*a);
        }
        if (da >= 0.0) != (db >= 0.0) {
            let t = da / (da - db);
            out.push([0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t));
        }
    }
    out
}

/// A float rounded as Python's round() does: halves to even
fn round_even(x: f64) -> f64 {
    x.round_ties_even()
}

impl World {
    pub fn new(n: IBig, rho: f64, face: usize, u: IBig, v: IBig) -> World {
        World { n, rho, face, u, v, anchor: OnceLock::new(), offsets: Mutex::new(Map::default()) }
    }

    /// A world from its text (the add-on's World.text(), what a map and every record keep: its levels n, then its
    /// anchor's key (kind, a, b, c: Mesh::key()'s, the kind 0 a vertex, 1 an edge, 2 a point inside a face) in hex), on
    /// a mesh whose faces split k x k a level, its map's rho: its levels and the world, its anchor's place the first
    /// of the key's (Mesh::params()). None for a text that isn't a world's.
    pub fn from_text(text: &str, rho: f64, k: i64, mesh: &Mesh) -> Option<(i64, World)> {
        let mut words = text.split_whitespace();
        let levels: i64 = words.next()?.parse().ok()?;
        let parts: Vec<IBig> = words.map(|word| IBig::from_str_radix(word, 16).ok()).collect::<Option<_>>()?;
        if levels < 0 || k < 2 || parts.len() != 4 {
            return None;
        }
        let a = usize::try_from(parts[1].clone()).ok()?;
        let key = match i64::try_from(parts[0].clone()).ok()? {
            0 => Key::Vertex(a),
            1 => Key::Edge(a, parts[2].clone()),
            2 => Key::Face(a, parts[2].clone(), parts[3].clone()),
            _ => return None,
        };
        let n = IBig::from(k).pow(usize::try_from(levels).ok()?);
        let (face, u, v) = mesh.params(&key, &n).into_iter().next()?;
        Some((levels, World::new(n, rho, face, u, v)))
    }

    /// Face f's point (I, J) of the world's level, exactly
    fn exact(chart: &Chart, f: usize, i: &IBig, j: &IBig, n: &IBig) -> Result<Exact, Stop> {
        Ok(match chart {
            Chart::Flat(flat) => Exact::Ints(flat.exact_point(f, i, j, n)),
            Chart::Smooth(smooth) => {
                let (u, v) =
                    (RBig::from(i.clone()) / RBig::from(n.clone()), RBig::from(j.clone()) / RBig::from(n.clone()));
                Exact::Fractions(smooth.exact_point(f, &u, &v)?)
            }
        })
    }

    fn anchor(&self, chart: &Chart) -> Result<&Exact, Stop> {
        if let Some(found) = self.anchor.get() {
            return Ok(found);
        }
        let found = Self::exact(chart, self.face, &self.u, &self.v, &self.n)?;
        Ok(self.anchor.get_or_init(|| found))
    }

    /// How many levels finer this world is than `was`, if it is the same anchor's point at another level (a loop, or
    /// several; under 0 coarser; 0 the same world), on faces that split k x k a level. A world's place in this one
    /// is then its place in `was` times k to that, as is its scale (see [`Places`]).
    pub fn loops_from(&self, was: &World, k: i64) -> Option<i32> {
        loops_between(&(was.face, was.n.clone(), was.u.clone(), was.v.clone()), &(self.face, self.n.clone(), self.u.clone(), self.v.clone()), k)
    }

    /// Where another world's map is in this one's (the add-on's surface.transform()): its origin, the other world's
    /// anchor's point, in this one's map units (rho times its offset from this anchor's point in units, each coordinate
    /// rounded once), and how much bigger map units are here, k^(levels here - levels there) (the platform's pow, as
    /// the add-on's float power is: inf past a float's range, 0 under it). k and each world's levels (its n, not N)
    /// are the host's: the world keeps N only.
    pub fn place_of(
        &self,
        chart: &Chart,
        other: &World,
        k: i64,
        levels: i64,
        other_levels: i64,
    ) -> Result<(V3, f64), Stop> {
        // (the other's anchor: its own point, kept with it, as offset_at() would work it out)
        let units = self.offset_of(other.anchor(chart)?, self.anchor(chart)?)?;
        let offset = [self.rho * units[0], self.rho * units[1], self.rho * units[2]];
        Ok((offset, (k as f64).powf((levels - other_levels) as f64)))
    }

    /// The mesh's origin (a torus's center) in map units from the anchor's point, as the add-on's center_vector()
    /// works it out (rho World.units() of it): what zoom and orbit scale and turn the drone about, the map's object's
    /// origin being the anchor's point. Each coordinate rounded once, infinite past a float's range.
    pub fn origin(&self, chart: &Chart) -> Result<V3, Stop> {
        let a = self.anchor_rational(chart)?;
        let n = RBig::from(self.n.clone());
        Ok([0, 1, 2].map(|k| {
            let x = &a[k] * &n;
            -self.rho * quotient(x.numerator(), &IBig::from(x.denominator().clone()))
        }))
    }

    /// Face f (of so many sides) within the cube reach map units each way about base (map units from the anchor's
    /// point), in map units from base: flat polygons, each clipped to the cube, that together are the face there (empty
    /// if none of it is). The mesh's own surface drawn about the camera however deep. A face no more than CELL_SHARE of
    /// the reach across is itself; a bigger one is its lattice's cells (the floor's own lattice points, so the two
    /// agree), each split k ways (k x k, a triangle's into its k^2) while it reaches into the cube and is bigger than
    /// that: a bent face's corners can be far off its plane near the camera (a monkey's quad 2^31 times its size is
    /// millions of units from its corners' plane there), its small cells aren't. A cell that small is split on while
    /// its flat polygon is further off the face than FLAT of its distance from the base: a quad whose corners aren't
    /// in one plane, and on a smooth chart the curve between its corners (measured at the next lattice's points: its
    /// middle, its sides' middles). A smooth chart's cells that way are thousands, and its exact points too dear for
    /// them (0.4 to 0.6 s a build on the smooth monkey): they're its float points down to FLOAT_BITS, where floats
    /// hold them, and its exact ones, unsplit for their curve, below. A cell wholly past one side of the
    /// cube is left out (a bilinear cell lies within its corners' hull; a smooth chart's within its own size of it),
    /// so the split follows the camera down a few cells a level. Corners are World::offset_at()'s floats, each rounded once (infinite past a float's range: such a
    /// cell is split till its corners are near).
    pub fn face_about(
        &self,
        chart: &Chart,
        f: usize,
        sides: usize,
        base: V3,
        reach: f64,
        k: u32,
    ) -> Result<Vec<Vec<V3>>, Stop> {
        type Corner = (IBig, IBig);
        let start: Vec<Corner> = if sides == 3 {
            vec![(IBig::ZERO, IBig::ZERO), (IBig::ONE, IBig::ZERO), (IBig::ZERO, IBig::ONE)]
        } else {
            vec![(IBig::ZERO, IBig::ZERO), (IBig::ONE, IBig::ZERO), (IBig::ONE, IBig::ONE), (IBig::ZERO, IBig::ONE)]
        };
        let kb = IBig::from(k);
        let smooth = !chart.flat();
        // A smooth chart's float points (mesh units, from the anchor's own, times the world's units a mesh unit)
        let floats = if !chart.flat() && self.n.bit_len() <= FLOAT_BITS {
            let anchor =
                smooth_points(chart, &[self.face as i64], &[quotient(&self.u, &self.n)], &[quotient(&self.v, &self.n)])?[0];
            Some((anchor, int_float(&self.n)))
        } else {
            None
        };
        // Face f's points (I, J) of a level of M cells across, in map units from base (a smooth chart's float points
        // asked for together, and kept by their place on the face: a cell's corners were its parent's middles)
        let mut kept: Map<(u64, u64), V3> = Map::default();
        let mut place = |at: &[(&IBig, &IBig)], m: &IBig| -> Result<Vec<V3>, Stop> {
            let Some((anchor, n)) = floats else {
                return at
                    .iter()
                    .map(|(i, j)| self.offset_at(chart, f, i, j, m).map(|u| [0, 1, 2].map(|a| self.rho * u[a] - base[a])))
                    .collect();
            };
            let uv: Vec<(f64, f64)> = at.iter().map(|(i, j)| (quotient(i, m), quotient(j, m))).collect();
            let new: Vec<(f64, f64)> =
                uv.iter().copied().filter(|(u, v)| !kept.contains_key(&(u.to_bits(), v.to_bits()))).collect();
            if !new.is_empty() {
                let (us, vs): (Vec<f64>, Vec<f64>) = new.iter().copied().unzip();
                let points = smooth_points(chart, &vec![f as i64; new.len()], &us, &vs)?;
                for ((u, v), p) in new.iter().zip(points) {
                    kept.insert((u.to_bits(), v.to_bits()), [0, 1, 2].map(|a| self.rho * n * (p[a] - anchor[a]) - base[a]));
                }
            }
            Ok(uv.iter().map(|(u, v)| kept[&(u.to_bits(), v.to_bits())]).collect())
        };
        let mut cells: Vec<(Vec<Corner>, IBig)> = vec![(start, IBig::ONE)];
        let (mut out, mut looked) = (Vec::new(), 0);
        while let Some((cell, m)) = cells.pop() {
            looked += 1;
            let corners = place(&cell.iter().map(|(i, j)| (i, j)).collect::<Vec<_>>(), &m)?;
            let across = (0..3)
                .map(|a| {
                    let (low, high) =
                        corners.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), c| (l.min(c[a]), h.max(c[a])));
                    high - low
                })
                .fold(0.0, f64::max);
            // Wholly past one side of the cube: left out. A flat chart's cell lies within its corners' hull. A smooth
            // chart's swells out of it, by less than its own size (a surface that turns no tighter than an eighth of
            // the cell across): left out past the cube by that much only. Deep down a face's swell is far more than
            // the reach (a face of 2^24 units under a camera 6 over it: its corners millions of units under the
            // cube), and left out by its corners, as it was, the whole surface was: none was built from some 23
            // levels down on a smooth map (the user's maps, 6 and 7 December 2026: no floor between the design's
            // lines there, and nothing for a click or a step of flight to meet).
            let swell = if smooth { across } else { 0.0 };
            if (0..3).any(|a| corners.iter().all(|c| c[a] > reach + swell) || corners.iter().all(|c| c[a] < -reach - swell)) {
                continue;
            }
            // Its cells on the next lattice, k times finer: corner + a e1 + b e2 from the corner k times over
            let at = |c: &Corner| (&c.0 * &kb, &c.1 * &kb);
            let step = |from: &Corner, a: i64, b: i64, e1: &Corner, e2: &Corner| -> Corner {
                (&from.0 + &e1.0 * a + &e2.0 * b, &from.1 + &e1.1 * a + &e2.1 * b)
            };
            let origin = at(&cell[0]);
            let e1 = (&cell[1].0 - &cell[0].0, &cell[1].1 - &cell[0].1);
            let last = cell.len() - 1;
            let e2 = (&cell[last].0 - &cell[0].0, &cell[last].1 - &cell[0].1);
            let finer = &m * &kb;
            let k = k as i64;
            let splits = floats.is_none() || finer.bit_len() <= CELL_BITS;
            let mut split = splits && across > CELL_SHARE * reach;
            if splits && !split && (floats.is_some() || (sides != 3 && chart.flat())) && looked < CELLS_MOST {
                // How far the face is off the cell's flat polygon. A flat chart's quad: its corners' own bend (its two
                // triangles' fold is off the bilinear cell's middle by a quarter of the gap between its diagonals'
                // middles). A smooth chart's cell: how far the next lattice's points are off it, at its middle (a
                // quad's, against its fold: the polygon is drawn as a fan from its first corner) and its sides'
                // middles (a side's counts for more, SIDE_SHARE).
                let mut bend = 0.0f64;
                if floats.is_some() {
                    let h = (k / 2).max(1);
                    let places: &[(i64, i64, f64)] = if sides == 3 {
                        &[(h, 0, SIDE_SHARE), (0, h, SIDE_SHARE), (k - h, h, SIDE_SHARE)]
                    } else {
                        &[(h, h, 1.0), (h, 0, SIDE_SHARE), (0, h, SIDE_SHARE), (h, k, SIDE_SHARE), (k, h, SIDE_SHARE)]
                    };
                    let at: Vec<Corner> = places.iter().map(|&(a, b, _)| step(&origin, a, b, &e1, &e2)).collect();
                    let points = place(&at.iter().map(|(i, j)| (i, j)).collect::<Vec<_>>(), &finer)?;
                    for (&(a, b, share), point) in places.iter().zip(points) {
                        let (s, t) = (a as f64 / k as f64, b as f64 / k as f64);
                        let off = (0..3)
                            .map(|x| {
                                let flat = if sides == 3 {
                                    corners[0][x] + s * (corners[1][x] - corners[0][x]) + t * (corners[2][x] - corners[0][x])
                                } else if a == b {
                                    corners[0][x] + s * (corners[2][x] - corners[0][x])
                                } else {
                                    (1.0 - s) * (1.0 - t) * corners[0][x]
                                        + s * (1.0 - t) * corners[1][x]
                                        + s * t * corners[2][x]
                                        + (1.0 - s) * t * corners[3][x]
                                };
                                (point[x] - flat).powi(2)
                            })
                            .sum::<f64>()
                            .sqrt();
                        bend = bend.max(off / share);
                    }
                } else {
                    let gap = [0, 1, 2].map(|a| corners[0][a] + corners[2][a] - corners[1][a] - corners[3][a]);
                    bend = (gap[0] * gap[0] + gap[1] * gap[1] + gap[2] * gap[2]).sqrt() / 4.0;
                }
                // How far the cell is from the base, at least: off its box, and off its plane (the base over its
                // middle); seen edge on, a share of how far its middle is
                let middle = [0, 1, 2].map(|a| corners.iter().map(|c| c[a]).sum::<f64>() / corners.len() as f64);
                let far = (middle[0] * middle[0] + middle[1] * middle[1] + middle[2] * middle[2]).sqrt();
                let boxed = (0..3)
                    .map(|a| {
                        let (low, high) = corners
                            .iter()
                            .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), c| (l.min(c[a]), h.max(c[a])));
                        low.max(-high).max(0.0).powi(2)
                    })
                    .sum::<f64>()
                    .sqrt();
                let (p, q) = (
                    [0, 1, 2].map(|a| corners[1][a] - corners[0][a]),
                    [0, 1, 2].map(|a| corners[last][a] - corners[0][a]),
                );
                let normal = [p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0]];
                let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
                let plane = if length > 0.0 {
                    ((normal[0] * middle[0] + normal[1] * middle[1] + normal[2] * middle[2]) / length).abs()
                } else {
                    0.0
                };
                let away = plane.max(boxed.min(far)).max(EDGE_ON * far);
                split = bend > FLAT * away && bend > BEND_LEAST * across && across > CELL_LEAST * away;
            }
            if split && looked < CELLS_MOST {
                for a in 0..k {
                    for b in 0..k {
                        let p = |da: i64, db: i64| step(&origin, a + da, b + db, &e1, &e2);
                        if sides == 3 {
                            if a + b < k {
                                cells.push((vec![p(0, 0), p(1, 0), p(0, 1)], finer.clone()));
                            }
                            if a + b + 2 <= k {
                                cells.push((vec![p(1, 0), p(1, 1), p(0, 1)], finer.clone()));
                            }
                        } else {
                            cells.push((vec![p(0, 0), p(1, 0), p(1, 1), p(0, 1)], finer.clone()));
                        }
                    }
                }
                continue;
            }
            let mut polygon = corners;
            for axis in 0..3 {
                for sign in [1.0, -1.0] {
                    polygon = clip_float(&polygon, axis, sign, reach);
                }
            }
            if polygon.len() >= 3 {
                out.push(polygon);
            }
        }
        Ok(out)
    }

    /// The anchor's point in the mesh's own units as whole numbers over one denominator (the add-on's
    /// World.anchor_point(); a smooth chart's fractions over their least common one: the same point)
    pub fn anchor_point(&self, chart: &Chart) -> Result<ExactPoint, Stop> {
        Ok(match self.anchor(chart)? {
            Exact::Ints(point) => point.clone(),
            Exact::Fractions(point) => {
                let d = point.iter().fold(IBig::ONE, |d, x| {
                    let den = IBig::from(x.denominator().clone());
                    let shared = IBig::from((&d).gcd(&den));
                    d / shared * den
                });
                ExactPoint { x: point.iter().map(|x| x.numerator() * (&d / IBig::from(x.denominator().clone()))).collect(), d }
            }
        })
    }

    /// The anchor's point in the mesh's own units, exactly (three rationals)
    pub(crate) fn anchor_rational(&self, chart: &Chart) -> Result<[RBig; 3], Stop> {
        Ok(rational_of(self.anchor(chart)?))
    }

    /// Face f's point (I, J) of a level of M cells across in the mesh's own units, exactly (three rationals)
    pub(crate) fn point_rational(chart: &Chart, f: usize, i: &IBig, j: &IBig, m: &IBig) -> Result<[RBig; 3], Stop> {
        Ok(rational_of(&Self::exact(chart, f, i, j, m)?))
    }

    /// The anchor's point in the mesh's own units, in floats (each coordinate rounded once)
    fn anchor_float(&self, chart: &Chart) -> Result<V3, Stop> {
        Ok(match self.anchor(chart)? {
            Exact::Ints(point) => {
                let x = point.float(&IBig::ONE);
                [x[0], x[1], x[2]]
            }
            Exact::Fractions(point) => {
                point.clone().map(|x| quotient(x.numerator(), &IBig::from(x.denominator().clone())))
            }
        })
    }

    /// Face f's point (I, J)'s offset from the anchor's point in units (the mesh's times N), each coordinate rounded
    /// once: kept
    pub fn offset(&self, chart: &Chart, f: usize, i: &IBig, j: &IBig) -> Result<V3, Stop> {
        self.offset_at(chart, f, i, j, &self.n)
    }

    /// Face f's point (I, J) of a level of M cells across's offset from the anchor's point in units (the mesh's times
    /// N, the add-on's World.units()), each coordinate rounded once: kept
    pub(crate) fn offset_at(&self, chart: &Chart, f: usize, i: &IBig, j: &IBig, m: &IBig) -> Result<V3, Stop> {
        let key = (f, i.clone(), j.clone(), m.clone());
        if let Some(found) = self.offsets.lock().unwrap().get(&key) {
            return Ok(*found);
        }
        let point = Self::exact(chart, f, i, j, m)?;
        let found = self.offset_of(&point, self.anchor(chart)?)?;
        let mut offsets = self.offsets.lock().unwrap();
        if offsets.len() >= OFFSETS_KEPT {
            offsets.clear();
        }
        offsets.insert(key, found);
        Ok(found)
    }
}

impl World {
    /// An exact point's offset from the anchor's point (anchor(): passed in) in units (the mesh's times N), each
    /// coordinate rounded once
    fn offset_of(&self, point: &Exact, anchor: &Exact) -> Result<V3, Stop> {
        Ok(match (point, anchor) {
            (Exact::Ints(p), Exact::Ints(a)) => {
                let x = p.sub(a).float(&self.n);
                [x[0], x[1], x[2]]
            }
            (Exact::Fractions(p), Exact::Fractions(a)) => {
                let n = RBig::from(self.n.clone());
                [0, 1, 2].map(|k| {
                    let x = (&p[k] - &a[k]) * &n;
                    quotient(x.numerator(), &IBig::from(x.denominator().clone()))
                })
            }
            _ => return bad("an anchor of another chart"),
        })
    }
}

/// Where each world's map is in today's (World::place_of()), by the world's text: worked out once a world while today's
/// stays (a loop or a recenter makes it anew)
#[derive(Debug, Default)]
pub struct Places {
    here: Option<String>,
    /// Today's world as the places were worked out in: its face, cells across and anchor
    at: Option<(usize, IBig, IBig, IBig)>,
    /// Each world's place by its text, and the today it was last asked in (let go after two todays unasked)
    of: std::collections::BTreeMap<String, (V3, f64, u64)>,
    /// Each world asked for in today's or the last today's, by its text: its levels, and the world made of it (its
    /// anchor's exact point worked out once, kept with it), and the today it was last asked in (`todays`' count)
    worlds: std::collections::BTreeMap<String, (i64, World, u64)>,
    todays: u64,
}

/// How many places a world's are kept for through loops (past it they're let go and worked out as asked again)
const PLACES_KEPT: usize = 256;

/// How many levels finer the world `now` is than `was`, if it is the same anchor's point at another level (a loop,
/// or several: under 0 coarser), on faces that split k x k a level: each as (face, cells across, anchor)
fn loops_between(was: &(usize, IBig, IBig, IBig), now: &(usize, IBig, IBig, IBig), k: i64) -> Option<i32> {
    if was.0 != now.0 {
        return None;
    }
    let (fine, coarse, sign) = if now.1 >= was.1 { (now, was, 1) } else { (was, now, -1) };
    let (mut factor, mut levels) = (IBig::ONE, 0);
    while &coarse.1 * &factor < fine.1 && levels < 64 {
        factor *= IBig::from(k);
        levels += 1;
    }
    (&coarse.1 * &factor == fine.1 && &coarse.2 * &factor == fine.2 && &coarse.3 * &factor == fine.3).then_some(sign * levels)
}

impl Places {
    /// The world of that text placed in today's (here, its text), on a mesh whose faces split k x k a level, and its
    /// chart: (offset, scale). A text the mesh can't make a world of is an error (Stop::Bad); the chart's needs come
    /// back first (Stop::Need).
    pub fn place(
        &mut self,
        mesh: &Mesh,
        chart: &Chart,
        k: i64,
        here_text: &str,
        here: &World,
        world: &str,
    ) -> Result<(V3, f64), Stop> {
        if self.here.as_deref() != Some(here_text) {
            // Another today. After a loop it's the same anchor's point a level finer (or coarser), and a world's
            // place there is its place before times k, as is its scale: with k 2 exactly so, bit for bit what
            // working it out again gives (a float doubled, and the whole number it was rounded from doubled). Worked
            // out again each was an exact point of as many digits as the dive is deep: at 35 loops a second a
            // thousand levels down, a third of the Mac's tick and 4 ms of the headset's (11 December 2026).
            let now = (here.face, here.n.clone(), here.u.clone(), here.v.clone());
            let was_here = self.here.take();
            match self.at.as_ref().and_then(|was| loops_between(was, &now, k)) {
                Some(levels) if k == 2 && self.of.len() <= PLACES_KEPT => {
                    // (and the last today itself, at its own place in itself: what was cut in it is asked for next,
                    // the rungs, cuts and pieces of the frames that just went by, and each was worked out exactly)
                    if let Some(was_here) = was_here {
                        self.of.insert(was_here, ([0.0; 3], 1.0, self.todays));
                    }
                    let times = 2f64.powi(levels);
                    for (offset, scale, _) in self.of.values_mut() {
                        *offset = offset.map(|x| x * times);
                        *scale *= times;
                    }
                }
                _ => self.of.clear(),
            }
            self.here = Some(here_text.to_owned());
            self.at = Some(now);
            // (the worlds the last today asked for kept: a dive's giant levels' answers and walk are a world a loop,
            // all of them placed again each today, and made again from their texts each was an exact point as deep
            // as the dive, a thousand of them worked out at every loop a thousand levels down: placing them took a
            // third of the headset's frame and grew with the depth, 12 December 2026; the places as long again, as
            // a dive adds one every loop and they were all let go every PLACES_KEPT loops)
            self.todays += 1;
            let todays = self.todays;
            self.worlds.retain(|_, (_, _, asked)| *asked + 1 >= todays);
            self.of.retain(|_, (_, _, asked)| *asked + 2 >= todays);
        }
        let todays = self.todays;
        if let Some((offset, scale, asked)) = self.of.get_mut(world) {
            *asked = todays;
            return Ok((*offset, *scale));
        }
        let bad = |text: &str| Stop::Bad(format!("a world's text: {text}"));
        let levels: i64 =
            here_text.split_whitespace().next().and_then(|w| w.parse().ok()).ok_or_else(|| bad(here_text))?;
        if !self.worlds.contains_key(world) {
            let (then, other) = World::from_text(world, here.rho, k, mesh).ok_or_else(|| bad(world))?;
            self.worlds.insert(world.to_owned(), (then, other, self.todays));
        }
        let (then, other, asked) = self.worlds.get_mut(world).expect("just kept");
        *asked = self.todays;
        let found = here.place_of(chart, other, k, levels, *then)?;
        self.of.insert(world.to_owned(), (found.0, found.1, todays));
        Ok(found)
    }
}

/// An exact point as three rationals, whichever chart's it is
fn rational_of(point: &Exact) -> [RBig; 3] {
    match point {
        Exact::Ints(p) => {
            let d = RBig::from(p.d.clone());
            [0, 1, 2].map(|k| RBig::from(p.x[k].clone()) / &d)
        }
        Exact::Fractions(p) => p.clone(),
    }
}

/// The point of a face of k sides' lattice of M cells across nearest (u, v) (in cells, floats): rounded (halves to
/// even, as Python's round()), kept in the face (the add-on's surface.nearest_point())
/// Where a point (the world's base (I, J) plus d level steps) is in a level's cells of its face, exactly ((u, v) in
/// cells: the add-on's Below.cell_place()), in a world of so many levels, k x k a level. None for a d that isn't
/// finite.
pub fn cell_place(levels: i64, k: i64, base: (&IBig, &IBig), d: [f64; 2], level: i64) -> Option<(RBig, RBig)> {
    let (d0, d1) = (crate::numbers::float_rational(d[0])?, crate::numbers::float_rational(d[1])?);
    let shift = levels - level;
    let k = IBig::from(k);
    let place = |b: &IBig, d: RBig| -> RBig {
        let u = RBig::from(b.clone()) + d;
        if shift >= 0 {
            u / RBig::from(k.pow(shift as usize))
        } else {
            u * RBig::from(k.pow(shift.unsigned_abs() as usize))
        }
    };
    Some((place(base.0, d0), place(base.1, d1)))
}

/// Python's round() of a rational: to the nearest whole number, a half to the even one
fn round_half_even(x: &RBig) -> IBig {
    let floor = x.floor();
    let rest = x - RBig::from(floor.clone());
    let half = RBig::from_parts(IBig::ONE, dashu::integer::UBig::from(2u8));
    let odd = &floor % IBig::from(2) != IBig::ZERO;
    if rest > half || (rest == half && odd) { floor + IBig::ONE } else { floor }
}

/// The point of a face of k sides' lattice of m cells across nearest (u, v) in its parameters (in cells), exactly
/// (the add-on's surface.nearest_point()): rounded, kept in the face, and past a triangle's long side backed off along
/// whichever was rounded up the more
pub fn nearest_point_exact(k: usize, u: &RBig, v: &RBig, m: &IBig) -> (IBig, IBig) {
    let clamp = |x: IBig| x.max(IBig::ZERO).min(m.clone());
    let (mut i, mut j) = (clamp(round_half_even(u)), clamp(round_half_even(v)));
    while k == 3 && &i + &j > *m {
        let (up_i, up_j) = (RBig::from(i.clone()) - u, RBig::from(j.clone()) - v);
        if (up_i >= up_j && i > IBig::ZERO) || j == IBig::ZERO {
            i -= IBig::ONE;
        } else {
            j -= IBig::ONE;
        }
    }
    (i, j)
}

fn nearest_point(k: usize, u: f64, v: f64, m: f64) -> (f64, f64) {
    let (mut i, mut j) = (round_even(u).max(0.0).min(m), round_even(v).max(0.0).min(m));
    while k == 3 && i + j > m {
        // Past the long side: back off along whichever was rounded up the more
        if (i - u >= j - v && i > 0.0) || j == 0.0 {
            i -= 1.0;
        } else {
            j -= 1.0;
        }
    }
    (i, j)
}

/// Faces' points and Jacobians for the search: a smooth chart's from the search polynomials, a flat one's own
fn search_frame(chart: &Chart, search: &Search, f: usize, u: f64, v: f64) -> Result<(V3, V3, V3), Stop> {
    match (chart, &search.patches) {
        (Chart::Flat(flat), _) => {
            let (ju, jv) = flat.jacobian(f, u, v);
            Ok((flat.point(f, u, v), ju, jv))
        }
        (Chart::Smooth(_), Some(patches)) => {
            let n = search.order;
            let c = &patches[f * n * n * 3..(f + 1) * n * n * 3];
            let at = |a, b| patch::value(c, n, u, v, a, b);
            Ok((at(0, 0), at(1, 0), at(0, 1)))
        }
        (Chart::Smooth(_), None) => bad("a smooth chart's search without its polynomials"),
    }
}

/// The faces whose surface may come within the cube reach map units each way of base (map units from the anchor's
/// point): those whose ball (Search: each face's control points' hull, or its sampled points and their gaps) comes that
/// near, in the mesh's own units, give or take a float's rounding of the anchor's point there. Only these are worth a
/// World::face_about(): the rest give no cells, and on a smooth chart deeper than its floats each one's first cell
/// asked for exact points, and the supplier for its trees' nodes: some 2,000 faces of the smooth Darb torus once a
/// dive passed 2^34 cells across a face, a 4.4 s surface build while the drone was held at the last one drawn
/// (10 December 2026).
pub fn faces_within(search: &Search, world: &World, chart: &Chart, base: V3, reach: f64) -> Result<Vec<usize>, Stop> {
    let a = world.anchor_float(chart)?;
    let to_mesh = 1.0 / (world.rho * int_float(&world.n));
    let s = [a[0] + base[0] * to_mesh, a[1] + base[1] * to_mesh, a[2] + base[2] * to_mesh];
    let room = reach * 3f64.sqrt() * to_mesh + 1e-12 * (1.0 + norm(a));
    Ok((0..search.middle.len())
        .filter(|&f| {
            let m = search.middle[f];
            !(norm([m[0] - s[0], m[1] - s[1], m[2] - s[2]]) - search.radius[f] > room)
        })
        .collect())
}

/// The face nearest q (units from the anchor's point) among them all, in the mesh's own coordinates in floats, and
/// the level point of it nearest there (the add-on's Below.global_face() and nearest_face()): only the faces whose
/// balls reach nearer than the nearest middle, each searched by a few Gauss-Newton steps from its middle
fn global_face(mesh: &Mesh, chart: &Chart, search: &Search, world: &World, q: V3) -> Result<(usize, IBig, IBig), Stop> {
    let n = int_float(&world.n);
    let a = world.anchor_float(chart)?;
    let s = [a[0] + q[0] * (1.0 / n), a[1] + q[1] * (1.0 / n), a[2] + q[2] * (1.0 / n)];
    let reach: Vec<f64> = search.middle.iter().map(|m| norm([m[0] - s[0], m[1] - s[1], m[2] - s[2]])).collect();
    let least = reach.iter().cloned().fold(f64::INFINITY, f64::min);
    let faces: Vec<usize> = (0..mesh.len()).filter(|&f| reach[f] - search.radius[f] <= least).collect();
    let mut best: Option<(f64, usize, f64, f64)> = None;
    for &f in &faces {
        let triangle = mesh.sides(f) == 3;
        let (mut u, mut v) = if triangle { (1.0 / 3.0, 1.0 / 3.0) } else { (0.5, 0.5) };
        for _ in 0..SEARCH_STEPS {
            let (x, ju, jv) = search_frame(chart, search, f, u, v)?;
            let r = [s[0] - x[0], s[1] - x[1], s[2] - x[2]];
            let dot = |p: V3, q: V3| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
            let (a11, a12, a22, b1, b2) = (dot(ju, ju), dot(ju, jv), dot(jv, jv), dot(ju, r), dot(jv, r));
            let det = (a11 * a22 - a12 * a12).max(1e-300);
            u = (u + (a22 * b1 - a12 * b2) / det).clamp(0.0, 1.0);
            v = (v + (a11 * b2 - a12 * b1) / det).clamp(0.0, 1.0);
            // Back into a triangle across its long side
            let over = if triangle { (u + v - 1.0).max(0.0) / 2.0 } else { 0.0 };
            u = (u - over).clamp(0.0, 1.0);
            v = (v - over).clamp(0.0, 1.0);
        }
        let x = search_frame(chart, search, f, u, v)?.0;
        let square = (x[0] - s[0]).powi(2) + (x[1] - s[1]).powi(2) + (x[2] - s[2]).powi(2);
        if best.is_none_or(|(least, ..)| square < least) {
            best = Some((square, f, u, v));
        }
    }
    let Some((_, f, u, v)) = best else { return bad("no face near the point") };
    let (i, j) = nearest_point(mesh.sides(f), u * n, v * n, n);
    Ok((f, IBig::from(i as i64), IBig::from(j as i64)))
}

/// A face's point nearest r (units from its lattice point (I, J)), as either chart's nearest() finds it
fn nearest(chart: &Chart, f: usize, i: &IBig, j: &IBig, n: &IBig, r: V3) -> Result<Nearest, Stop> {
    match chart {
        Chart::Flat(flat) => Ok(flat.nearest(f, i, j, n, r)),
        Chart::Smooth(smooth) => smooth.nearest(f, i, j, n, r),
    }
}

/// The point of the surface nearest map point p, from a search of every face (global_face()) and the walk from the
/// face it finds: the nearest part of the whole body, where below() walks from where it's told to start and stays on
/// the part it's over (a knot's strand, with another a hair away). Not on a level of 2^GLOBAL_BITS cells across or
/// more, where the search's floats can't tell the level's points apart.
pub fn below_anywhere(mesh: &Mesh, chart: &Chart, search: &Search, world: &World, p: V3) -> Result<Below, Stop> {
    if chart.len() != mesh.len() || search.middle.len() != mesh.len() || search.radius.len() != mesh.len() {
        return bad("a chart, search or mesh of other faces");
    }
    if world.n >= (IBig::ONE << GLOBAL_BITS) {
        return bad("a level too fine for a search of every face");
    }
    let q = [p[0] / world.rho, p[1] / world.rho, p[2] / world.rho];
    let start = global_face(mesh, chart, search, world, q)?;
    below(mesh, chart, search, world, p, Some(start))
}

/// The point of the surface nearest map point p (from the anchor's point; map units), walked to from the anchor's
/// point, or from start (face, I, J: a point of the world's level there), as the add-on's Below finds it.
/// Stop::NotHere where a smooth chart leaves a search to the host (by a border where no piece is regular).
pub fn below(
    mesh: &Mesh,
    chart: &Chart,
    search: &Search,
    world: &World,
    p: V3,
    start: Option<(usize, IBig, IBig)>,
) -> Result<Below, Stop> {
    if chart.len() != mesh.len() || search.middle.len() != mesh.len() || search.radius.len() != mesh.len() {
        return bad("a chart, search or mesh of other faces");
    }
    let n = &world.n;
    let n_float = int_float(n);
    let q = [p[0] / world.rho, p[1] / world.rho, p[2] / world.rho];
    let from_foot = start.is_some();
    let (mut f, mut ub, mut vb, mut base_offset) = match start {
        Some((f, i, j)) => {
            let offset = world.offset(chart, f, &i, &j)?;
            // A start far from the point (FAR_START of its face's ball's radius off, on a level the search of every
            // face reaches): from that search instead. The walk crosses a side at a time, WALK_HOPS at most: from a
            // face a dozen off it ended on a face on the way, thousands of units from the foot (the smooth Darb
            // torus, a point 0.5 over a face 200 faces from the start: 11693), at 1 to 7 ms a call on an M1 where the
            // search of every face takes 0.05. A host starts each call from its last foot, and a drone high over a map
            // and fast moves its foot many faces a tick: three calls a frame (the tick's, the flight's two steps),
            // 50 to 120 ms of a frame in the headset as a climb reached a map's top (the user's flight of 10
            // December 2026).
            let apart = norm([q[0] - offset[0], q[1] - offset[1], q[2] - offset[2]]);
            if *n < (IBig::ONE << GLOBAL_BITS) && apart > FAR_START * search.radius[f] * n_float {
                let (f, i, j) = global_face(mesh, chart, search, world, q)?;
                let offset = world.offset(chart, f, &i, &j)?;
                (f, i, j, offset)
            } else {
                (f, i, j, offset)
            }
        }
        None => {
            let (f, i, j) = (world.face, world.u.clone(), world.v.clone());
            let reach = if *n < (IBig::ONE << GLOBAL_BITS) {
                WALK_REACH.min(WALK_SHARE * mesh.sigma_lo(f) * n_float)
            } else {
                f64::INFINITY
            };
            if norm(q) > reach {
                let (f, i, j) = global_face(mesh, chart, search, world, q)?;
                let offset = world.offset(chart, f, &i, &j)?;
                (f, i, j, offset)
            } else {
                (f, i, j, [0.0; 3])
            }
        }
    };
    // (where the walk starts, and whether from the last foot: what the vertex fix's looks round a vertex go by)
    let first = (f, ub.clone(), vb.clone());
    let mut best: Option<Looked> = None;
    let mut visited = vec![false; mesh.len()];
    for _hop in 0..WALK_HOPS {
        visited[f] = true;
        let r = [q[0] - base_offset[0], q[1] - base_offset[1], q[2] - base_offset[2]];
        let found = nearest(chart, f, &ub, &vb, n, r)?;
        let x = found.place;
        let square = (x[0] - r[0]).powi(2) + (x[1] - r[1]).powi(2) + (x[2] - r[2]).powi(2);
        if best.as_ref().is_none_or(|b| square < b.square) {
            best = Some(Looked { square, face: f, base: (ub.clone(), vb.clone()), d: found.d, base_offset, place: x });
        }
        let Some(&s) = found.past.first() else { break };
        // Across the side the face's nearest point is furthest past, if there's a face there not yet looked at, from
        // the level point of that side nearest where it crosses
        let Some(g) = mesh.across(f, s) else { break };
        if visited[g] {
            break;
        }
        let k = mesh.sides(f);
        let d = found.d;
        let (t_float, t0) = match (k, s) {
            (4, 0) | (3, 0) => (d[0], ub.clone()),
            (4, 1) | (3, 1) => (d[1], vb.clone()),
            (4, 2) => (-d[0], n - &ub),
            (4, _) => (-d[1], n - &vb),
            _ => (-d[1], n - &vb),
        };
        let mut t = t0 + IBig::from(round_even(t_float) as i64);
        if t < IBig::ZERO {
            t = IBig::ZERO;
        }
        if &t > n {
            t = n.clone();
        }
        let (i, j) = Mesh::side_point(k, s, &t, n);
        let key: Key = mesh.key(f, &i, &j, n);
        let Some((gi, gj)) = mesh.param_in(&key, n, g) else { break };
        f = g;
        ub = gi;
        vb = gj;
        base_offset = world.offset(chart, f, &ub, &vb)?;
    }
    // On a chart with the vertex fix:
    // - Past 2^CORNER_BITS cells across a face, a point found from far off (REBASE_CELLS cells, or REBASE_UNITS units:
    //   by a vertex of many faces a cell is a great many units deep down) is searched for again from the level's point
    //   nearest it (settled). A point's place is told from its base in floats, which hold a height only so far:
    //   measured from a corner's own point, as this did at first for every point within 1e-2 of the face of a corner, a
    //   foot 5e-3 of a face away came out 2.66 to 3.61 for 3 at 2^50 cells (2.7e12 cells off at 2^40: a float's last
    //   digit there is 5e-4 units), every other tick millions of units off, or with a far point the search from the
    //   corner ended on (a review, 10 December 2026). The search there is the exact leaves' wherever the base is
    //   (smooth.rs's nearest()), so the nearest point of the level is as good a base as the corner.
    // - A nearest point on a corner of its face: the surface about a vertex is every face that has it, not only those
    //   the walk crosses a side to (a face by a vertex alone is no neighbour): each other face is looked at from the
    //   vertex, and a nearer point of one taken (the smooth Darb torus, 9 December 2026: the dive's foot stuck on a
    //   vertex of face 1648 while the drone was on the surface of face 594 a few cells from it; the height 7 for 0).
    // - Also for a point only near a corner (within 1e-2 of the face of it), past 2^CORNER_BITS cells. The exact search
    //   goes a leaf at a time: from a base on one face round a vertex it ends short of a foot on another, and the
    //   walk stays where its face's nearest point is inside the face; from the vertex itself the search's rungs reach
    //   any distance. So a walk started on another face round the vertex is found again from the vertex: one started
    //   from the search of every face, whose floats by a vertex of many faces can start it there (the camera 3 over
    //   face 594, 60 cells from its vertex at 2^39: the walk ended on face 1794, 72601 off), and a flight across a
    //   vertex, each tick started from the last foot (half a height a tick across face 1363's at 2^45 cells and
    //   deeper: 3.3 to 8.9 for 3 on the far side, thousands off across face 594's, while this was only up to
    //   2^GLOBAL_BITS: core 0.25.0). The face the point is on is looked at from the vertex too, unless it was.
    //   Each look is a point of the surface, taken only if it's nearer and measured from near enough to say so
    //   (settled first if it may be).
    if matches!(chart, Chart::Smooth(smooth) if smooth.vertex_fix) {
        let deep = n.bit_len() > smooth::CORNER_BITS;
        let look = |g: usize, i: &IBig, j: &IBig| -> Result<Looked, Stop> {
            let offset = world.offset(chart, g, i, j)?;
            let r = [q[0] - offset[0], q[1] - offset[1], q[2] - offset[2]];
            let found = nearest(chart, g, i, j, n, r)?;
            let x = found.place;
            let square = (x[0] - r[0]).powi(2) + (x[1] - r[1]).powi(2) + (x[2] - r[2]).powi(2);
            Ok(Looked { square, face: g, base: (i.clone(), j.clone()), d: found.d, base_offset: offset, place: x })
        };
        let far = |at: &Looked| deep && !(at.d[0].abs().max(at.d[1].abs()) <= REBASE_CELLS && norm(at.place) <= REBASE_UNITS);
        // A look found from far off made again from the level's point nearest its foot, in its face
        let settled = |mut at: Looked| -> Result<Looked, Stop> {
            for _pass in 0..REBASE_PASSES {
                if !(far(&at) && at.d[0].is_finite() && at.d[1].is_finite()) {
                    break;
                }
                let whole = |d: f64| IBig::try_from(round_even(d)).unwrap_or(IBig::ZERO);
                let mut i = (at.base.0.clone() + whole(at.d[0])).clamp(IBig::ZERO, n.clone());
                let mut j = (at.base.1.clone() + whole(at.d[1])).clamp(IBig::ZERO, n.clone());
                if mesh.sides(at.face) == 3 && &(i.clone() + &j) > n {
                    if i > j {
                        i = n - &j;
                    } else {
                        j = n - &i;
                    }
                }
                if (&i, &j) == (&at.base.0, &at.base.1) {
                    break;
                }
                at = look(at.face, &i, &j)?;
            }
            Ok(at)
        };
        if let Some(at) = best.take() {
            best = Some(settled(at)?);
        }
        if let Some(at) = best.as_ref() {
            let count = int_float(n);
            let (fu, fv) = (quotient(&at.base.0, n) + at.d[0] / count, quotient(&at.base.1, n) + at.d[1] / count);
            let (ru, rv) = (if fu < 0.5 { 0.0 } else { 1.0 }, if fv < 0.5 { 0.0 } else { 1.0 });
            let (cu, cv) = (if ru == 0.0 { IBig::ZERO } else { n.clone() }, if rv == 0.0 { IBig::ZERO } else { n.clone() });
            let corner = !(mesh.sides(at.face) == 3 && ru == 1.0 && rv == 1.0);
            let on_corner = corner
                && at.base.0.clone() + IBig::from(round_even(at.d[0]) as i64) == cu
                && at.base.1.clone() + IBig::from(round_even(at.d[1]) as i64) == cv
                && (at.d[0] - round_even(at.d[0])).abs() < 1e-6
                && (at.d[1] - round_even(at.d[1])).abs() < 1e-6;
            // (not where the point is the last foot's face's, found from the last foot's base, which isn't a corner's:
            // the walk went on from a point found right, and the looks are a search of each face round the vertex a
            // tick; elsewhere the walk may be on another face than the foot: started afresh, or from a vertex, or
            // across a side, or found again from by a foot far from the last)
            let n_or_zero = |x: &IBig| *x == IBig::ZERO || x == n;
            let carried = from_foot
                && (at.face, &at.base.0, &at.base.1) == (first.0, &first.1, &first.2)
                && !(n_or_zero(&first.1) && n_or_zero(&first.2));
            let near_corner = corner && deep && !carried && (fu - ru).abs() + (fv - rv).abs() < 1e-2;
            if on_corner || near_corner {
                let key: Key = mesh.key(at.face, &cu, &cv, n);
                let from = at.face;
                // (its own face too, unless the point is the look from the vertex already)
                let own = !(on_corner || (&at.base.0, &at.base.1) == (&cu, &cv));
                // (the vertex where the face puts it: another face's corner for the same key must be there too)
                let vertex = world.offset(chart, from, &cu, &cv)?;
                for g in 0..mesh.len() {
                    if g == from && !own {
                        continue;
                    }
                    let Some((gi, gj)) = mesh.param_in(&key, n, g) else { continue };
                    let offset = world.offset(chart, g, &gi, &gj)?;
                    let apart = ((offset[0] - vertex[0]).powi(2) + (offset[1] - vertex[1]).powi(2) + (offset[2] - vertex[2]).powi(2)).sqrt();
                    if !(apart <= 1e-3 + 1e-9 * norm(vertex)) {
                        continue;
                    }
                    let mut other = look(g, &gi, &gj)?;
                    let least = best.as_ref().map_or(f64::INFINITY, |b| b.square);
                    if far(&other) {
                        // (measured from too far to say: made again from by its foot if it may be the nearer, a
                        // float's last digits of its place and the camera's from the vertex allowed for)
                        let coarse = 64.0 * f64::EPSILON * (norm(other.place) + norm(q) + norm(offset));
                        if !((other.square.sqrt() - coarse).max(0.0).powi(2) < least) {
                            continue;
                        }
                        other = settled(other)?;
                        if far(&other) {
                            continue;
                        }
                    }
                    if other.square < least {
                        best = Some(other);
                    }
                }
            }
        }
    }
    let Looked { face: f, base: (ub, vb), d, base_offset, place: x, .. } = best.expect("at least one face looked at");
    let foot = [base_offset[0] + x[0], base_offset[1] + x[1], base_offset[2] + x[2]];
    let inv_n = quotient(&IBig::ONE, n);
    let u = (quotient(&ub, n) + d[0] * inv_n).clamp(0.0, 1.0);
    let v = (quotient(&vb, n) + d[1] * inv_n).clamp(0.0, 1.0);
    let border = matches!(chart, Chart::Smooth(smooth) if smooth.border);
    let normal = if border { None } else { Some(chart.normals(&[f as i64], &[u], &[v])?[0]) };
    let out = [q[0] - foot[0], q[1] - foot[1], q[2] - foot[2]];
    let distance = norm(out);
    let height = match normal {
        Some(nm) if out[0] * nm[0] + out[1] * nm[1] + out[2] * nm[2] < 0.0 => -distance,
        _ => distance,
    };
    Ok(Below { face: f, base: (ub, vb), d, base_offset, foot, normal, height })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worlds_place_kept_through_a_loop_is_the_one_worked_out_again() {
        // Two unit squares side by side; today's world a point of the first, others here and there at other levels
        let positions = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.3], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0], [2.0, 1.0, 0.3]];
        let faces = vec![vec![0, 1, 4, 3], vec![1, 2, 5, 4]];
        let flat = crate::chart::Bilinear::new(&positions, &faces).unwrap();
        let mesh = Mesh::new(faces, flat.sigma_lo.clone(), flat.sigma_hi.clone(), vec![0.0; 2]).unwrap();
        let chart = Chart::Flat(&flat);
        let others = ["7 2 1 15 4f", "12 2 0 4b3 815", "10 2 0 12d 205", "3 0 4 0 0", "9 1 1 a1 0"];
        let today = |text: &str| World::from_text(text, 0.37, 2, &mesh).unwrap().1;
        let mut kept = Places::default();
        // (a dive's loop, a second, a climb's back up two, then another anchor: a recenter; each today's earlier
        // ones asked for too, kept at a loop without being worked out)
        let todays = ["10 2 0 12c 205", "11 2 0 258 40a", "12 2 0 4b0 814", "10 2 0 12c 205", "10 2 0 12b 207"];
        for (step, here) in todays.into_iter().enumerate() {
            let world = today(here);
            for other in others.into_iter().chain(todays[..step].iter().copied()) {
                let found = kept.place(&mesh, &chart, 2, here, &world, other).unwrap();
                let again = Places::default().place(&mesh, &chart, 2, here, &world, other).unwrap();
                assert!(
                    (0..3).all(|c| found.0[c].to_bits() == again.0[c].to_bits()) && found.1.to_bits() == again.1.to_bits(),
                    "step {step}, {other} in {here}: kept {found:?}, worked out {again:?}"
                );
            }
        }
        assert_eq!(loops_between(&(0, IBig::from(1024), IBig::from(300), IBig::from(517)), &(0, IBig::from(4096), IBig::from(1200), IBig::from(2068)), 2), Some(2));
        assert_eq!(loops_between(&(0, IBig::from(4096), IBig::from(1200), IBig::from(2068)), &(0, IBig::from(1024), IBig::from(300), IBig::from(517)), 2), Some(-2));
        assert_eq!(loops_between(&(0, IBig::from(1024), IBig::from(300), IBig::from(517)), &(0, IBig::from(2048), IBig::from(601), IBig::from(1034)), 2), None);
        assert_eq!(loops_between(&(0, IBig::from(1024), IBig::from(300), IBig::from(517)), &(1, IBig::from(2048), IBig::from(600), IBig::from(1034)), 2), None);
    }
}
