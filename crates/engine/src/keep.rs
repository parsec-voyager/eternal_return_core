//! Which of a level's tiles are near the drone: the step every build of a substitution map's floor and frames
//! starts from.
//!
//! A level's tiles are small whole numbers from their faces' roots ([`crate::level::Tiles`]); a root is an exact
//! ring point, placed on the map once (its place and its face's (u, v)). Shallow, tiles are tested by their map
//! places, all faces at once (float64 has them to far under a unit). Deep, each face's tiles are tested in the
//! face's ideal coordinates, in the level's units, from the point below as that face sees it (exactly, once a
//! face), which never overflows however big the level's tiles are in map units; then by their map places too,
//! where those are good enough.
//!
//! On a smooth chart ([`Chart::Smooth`]) the same, its points worked out by its trees: a call may stop at
//! [`Stop::Need`], and is made again once what it names is given.

use crate::chart::{Bilinear, Chart, V3};
use crate::level::Tiles;
use crate::numbers::{Element, ExactPoint, Q5, float_sqrt, int_float, ldexp};
use crate::rule::Rule;
use crate::smooth::Stop;
use dashu::integer::IBig;
use dashu::rational::RBig;
use std::cell::OnceCell;
use std::collections::BTreeMap;

/// Shallower than this many loops, levels are placed in float64 from the mesh's own coordinates and tested by
/// their map places; deeper, exactly, a face at a time.
pub const FLOAT_N: i64 = 24;
/// The tiles kept are placed (to drop those out of the window) only when there are more than this many.
pub const FEW_KEPT: usize = 32;
/// A kept level keeps at least the tiles within this many of its tiles of the point below.
pub const MIN_KEEP: f64 = 0.25;
/// The most tiles a level keeps: the nearest, past that.
pub const MAX_TILES: usize = 60000;
/// A face's sides' offsets are worked out in float64 while its corners' coefficients are under this.
pub const FLOAT_SIDES: i64 = 1 << 20;

/// What a map's faces are to its substitution rule (the rule's frame on each face), as plain data.
#[derive(Debug, Clone)]
pub struct Frames {
    /// Whether tiles are cut to their faces (a rule whose tiles straddle faces: each face has a polygon then)
    pub clip: bool,
    /// Each face's second side in its ideal frame (its first is along 1): as floats, and exactly (y over the
    /// ring's stretch)
    pub ev_x: Vec<f64>,
    pub ev_y: Vec<f64>,
    pub q_ev_x: Vec<Q5>,
    pub q_ev_y: Vec<Q5>,
    /// How far a step in a face's frame moves its point, at least and at most
    pub sigma: Vec<f64>,
    pub sigma_hi: Vec<f64>,
    /// Clipped rules: each face's corners in its frame (ring points), its sides' outward unit normals and lengths
    pub polygon: Vec<Vec<Element>>,
    pub side_normals: Vec<[[f64; 2]; 4]>,
    pub side_lengths: Vec<[f64; 4]>,
}

/// Where the drone's world is: its level, its units, and its anchor's exact place in the mesh's units.
#[derive(Debug, Clone)]
pub struct World {
    pub n: i64,
    pub rho: f64,
    pub anchor: ExactPoint,
}

impl World {
    /// The tick's world ([`crate::below::World`]: N cells across a face, its anchor a lattice point) as the levels
    /// take it: `levels` is its n (N = 2^n on a rule's map), the host's to say, and its anchor's exact point is
    /// worked out here once (a smooth chart may need something given first)
    pub fn of(world: &crate::below::World, chart: &Chart, levels: i64) -> Result<World, Stop> {
        Ok(World { n: levels, rho: world.rho, anchor: world.anchor_point(chart)? })
    }

    /// The anchor's coordinates in the mesh's units, as fractions
    pub(crate) fn anchor_rational(&self) -> [RBig; 3] {
        [0, 1, 2].map(|k| whole(&self.anchor.x[k]) / whole(&self.anchor.d))
    }
}

/// An exact point of the mesh's units (a chart's point_q5()) from the anchor's, in map units (rho 2^n the mesh's),
/// each coordinate rounded once
pub(crate) fn offset_of(point: &[Q5; 3], anchor: &[RBig; 3], n: i64, rho: f64) -> V3 {
    let two_n = RBig::from(IBig::ONE << n.max(0) as usize);
    [0, 1, 2].map(|k| {
        let a = &point[k].a - &anchor[k];
        rho * float_sqrt(&(a * &two_n), &(&point[k].b * &two_n), 5, 64)
    })
}

/// Face f's point at exact (u, v) from the world's anchor's, in map units, as floats (the add-on's exact_offset();
/// a smooth chart's asks for what it lacks)
pub fn exact_offset(chart: &Chart, world: &World, f: usize, u: &Q5, v: &Q5) -> Result<V3, Stop> {
    if f >= chart.len() {
        return Err(Stop::Bad(format!("face {f} of {}", chart.len())));
    }
    Ok(offset_of(&chart.point_q5(f, u, v)?, &world.anchor_rational(), world.n, world.rho))
}

/// A face's root: an exact point of the level, and once placed, its map place and the face's (u, v) there.
#[derive(Debug, Clone, PartialEq)]
pub struct Root {
    pub tau: Element,
    pub placed: Option<(V3, f64, f64)>,
}

/// The point below as a face near it sees it: its ideal point (x, and y over the stretch), and what the step onto
/// that face's patch left over (map units).
#[derive(Debug, Clone)]
pub struct Center {
    pub x: Q5,
    pub y: Q5,
    pub extra: f64,
}

/// What can't be kept: arrays that don't fit, or a face the map doesn't have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadLevel(pub String);

impl From<BadLevel> for Stop {
    fn from(error: BadLevel) -> Stop {
        Stop::Bad(error.0)
    }
}

/// A flat chart's stop as a [`BadLevel`] (it never needs anything given).
pub(crate) fn bad_of(stop: Stop) -> BadLevel {
    match stop {
        Stop::Bad(text) => BadLevel(text),
        other => BadLevel(format!("{other:?}")),
    }
}

/// The tiles kept, and what was found out on the way.
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    /// The rows of the level's tiles kept, in order
    pub rows: Vec<usize>,
    /// How far round the point below the kept tiles cover (map units)
    pub window: f64,
    /// The roots placed on the way (their faces)
    pub placed: Vec<i64>,
    /// Whether none of the tiles was the level's own to begin with (a rule whose tiles are cut to their faces: none
    /// could reach its face), or it had none: nothing was looked at then
    pub none_its_own: bool,
}

fn whole(x: &IBig) -> RBig {
    RBig::from(x.clone())
}

/// A ring point's x, and its y over the stretch, exactly.
pub(crate) fn exact_xy(rule: &Rule, z: &Element) -> (Q5, Q5) {
    let ((px, qx), (py, qy)) = rule.ring.xy_parts(z);
    let quarter = |v: &IBig| whole(v) / RBig::from(4);
    (Q5::new(quarter(&px), quarter(&qx)), Q5::new(quarter(&py), quarter(&qy)))
}

fn norm3(a: V3) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// A level being trimmed: its tiles as they came (rows of the caller's arrays), and its roots.
pub struct Level<'a> {
    pub d: i64,
    /// Map units per ideal unit of the level
    pub scale: f64,
    pub tiles: &'a Tiles,
    /// Each tile's place from its face's root as floats (x, y), as the caller has them
    pub rel: &'a [[f64; 2]],
    pub roots: BTreeMap<i64, Root>,
}

pub(crate) struct Ctx<'a> {
    pub(crate) rule: &'a Rule,
    pub(crate) chart: &'a Chart<'a>,
    pub(crate) frames: &'a Frames,
    world: &'a World,
    d: i64,
    /// The level's tile size in level 0's (worked out once: it's whole-number work, and asked for every tile)
    pub(crate) small: f64,
    /// The same exactly, and the anchor's coordinates, worked out when a root is first placed exactly
    shrink: OnceCell<Q5>,
    anchor: OnceCell<[RBig; 3]>,
}

/// A ring point of level d (from nowhere: a root, or a root and a corner from it) as face f's (u, v), exactly.
fn uv_exact(rule: &Rule, frames: &Frames, f: usize, z: &Element, shrink: &Q5) -> Result<(Q5, Q5), BadLevel> {
    let (x, y) = exact_xy(rule, z);
    let v = y.div(&frames.q_ev_y[f]).ok_or_else(|| BadLevel(format!("face {f} has no height")))?;
    let u = x.sub(&v.mul(&frames.q_ev_x[f]));
    Ok((u.mul(shrink), v.mul(shrink)))
}

impl<'a> Ctx<'a> {
    pub(crate) fn new(rule: &'a Rule, chart: &'a Chart<'a>, frames: &'a Frames, world: &'a World, d: i64) -> Self {
        Ctx { rule, chart, frames, world, d, small: rule.shrink_float(d, 0), shrink: OnceCell::new(), anchor: OnceCell::new() }
    }

    /// A root's (face f's, the ring point tau) map place and (u, v): exactly from the anchor deep down, in float64
    /// from the mesh's own coordinates shallow.
    fn root_place(&self, f: i64, tau: &Element) -> Result<(V3, f64, f64), Stop> {
        let face = f as usize;
        if self.world.n < FLOAT_N {
            let (x, y) = self.rule.ring.xy_float(tau);
            let scale = self.small;
            let dv = y / self.frames.ev_y[face];
            let du = x - dv * self.frames.ev_x[face];
            let (ur, vr) = (du * scale, dv * scale);
            let mesh = self.chart.points(&[f], &[ur], &[vr])?[0];
            let anchor = self.world.anchor.float(&IBig::ONE);
            let unit = self.world.rho * ldexp(1.0, self.world.n);
            Ok(([0, 1, 2].map(|k| unit * (mesh[k] - anchor[k])), ur, vr))
        } else {
            // The root as the face's (u, v), exactly
            let shrink = self.shrink.get_or_init(|| self.rule.q_grow(-self.d));
            let (u, v) = uv_exact(self.rule, self.frames, face, tau, shrink)?;
            // Its place from the anchor's, in map units
            let anchor = self.anchor.get_or_init(|| self.world.anchor_rational());
            let place = offset_of(&self.chart.point_q5(face, &u, &v)?, anchor, self.world.n, self.world.rho);
            Ok((place, u.float(), v.float()))
        }
    }

    /// A level's face's root placed, once.
    pub(crate) fn place_root(&self, level: &mut Level, f: i64, placed: &mut Vec<i64>) -> Result<(V3, f64, f64), Stop> {
        let root = level.roots.get(&f).ok_or_else(|| BadLevel(format!("no root for face {f}")))?;
        if let Some(found) = root.placed {
            return Ok(found);
        }
        let found = self.root_place(f, &root.tau)?;
        level.roots.get_mut(&f).unwrap().placed = Some(found);
        placed.push(f);
        Ok(found)
    }

    /// Ideal points of tiles (level units, from each one's face's root; their faces' roots placed in `params`) as
    /// map points, all in one walk of the chart (a smooth chart steps a face's tiles from one point of it at once,
    /// in the order given, as the host's do).
    pub(crate) fn map_points(
        &self, level: &Level, faces: &[i64], params: &BTreeMap<i64, (V3, f64, f64)>, ideal: &[[f64; 2]],
    ) -> Result<Vec<V3>, Stop> {
        let count = faces.len();
        let (mut ur, mut vr, mut du, mut dv) = (Vec::with_capacity(count), Vec::with_capacity(count), Vec::with_capacity(count), Vec::with_capacity(count));
        for (t, &face) in faces.iter().enumerate() {
            let f = face as usize;
            let (_place, u, v) = params[&face];
            ur.push(u);
            vr.push(v);
            let step_v = ideal[t][1] / self.frames.ev_y[f];
            dv.push(step_v);
            du.push(ideal[t][0] - step_v * self.frames.ev_x[f]);
        }
        let offsets = self.chart.steps(faces, &ur, &vr, &du, &dv, 1, self.small, None)?;
        Ok((0..count)
            .map(|t| {
                let place = params[&faces[t]].0;
                [0, 1, 2].map(|k| place[k] + level.scale * offsets[3 * t + k])
            })
            .collect())
    }

    /// A face's sides' distances from its root (the level's units): for a point p inside, normal . p <= offset on
    /// every side (a triangle's last side twice). Exactly once its corners are big: deep down a face's corners are
    /// far bigger than the tiles' places near the drone, and a distance from floats of them would be all rounding.
    fn side_offsets(&self, level: &Level, f: i64, grow: &Element) -> Result<[f64; 4], BadLevel> {
        let root = &level.roots.get(&f).ok_or_else(|| BadLevel(format!("no root for face {f}")))?.tau;
        sides_from(self.rule, self.frames, f, root, grow)
    }
}

/// A face's sides' distances from a root of its (see [`side_offsets`]); `grow` is the loop factor to the level's
/// power.
pub(crate) fn sides_from(rule: &Rule, frames: &Frames, f: i64, root: &Element, grow: &Element) -> Result<[f64; 4], BadLevel> {
    let face = f as usize;
    let polygon = frames.polygon.get(face).ok_or_else(|| BadLevel(format!("no polygon for face {f}")))?;
    let ring = &rule.ring;
    let corners: Vec<Element> = polygon.iter().map(|c| ring.sub(&ring.mul(grow, c), root)).collect();
    let n = corners.len();
    let mut out = [0.0; 4];
    let limit = IBig::from(FLOAT_SIDES);
    let small = corners.iter().flatten().all(|c| c < &limit && c > &-limit.clone());
    for i in 0..n {
        out[i] = if small {
            let c = [0, 1, 2, 3].map(|j| int_float(&corners[i][j]));
            let dot = |basis: &[f64; 4]| c[0] * basis[0] + c[1] * basis[1] + c[2] * basis[2] + c[3] * basis[3];
            let normal = frames.side_normals[face][i];
            normal[0] * dot(&rule.basis_x) + normal[1] * dot(&rule.basis_y)
        } else {
            // normal . a = (ey ax - ex ay) / |e|, exactly
            let e = ring.sub(&polygon[(i + 1) % n], &polygon[i]);
            let (ex, ey) = exact_xy(rule, &e);
            let (ax, ay) = exact_xy(rule, &corners[i]);
            ey.mul(&ax).sub(&ex.mul(&ay)).float() * ring.stretch / frames.side_lengths[face][i]
        };
    }
    for i in n..4 {
        out[i] = out[n - 1];
    }
    Ok(out)
}

fn face_of(f: i64, chart: &Bilinear, frames: &Frames) -> Result<usize, BadLevel> {
    if f < 0 || f as usize >= chart.len() || f as usize >= frames.ev_y.len() {
        return Err(BadLevel(format!("face {f} of {}", chart.len())));
    }
    Ok(f as usize)
}

/// Roots of level d (each a face and its ring point) placed: each one's map place and its face's (u, v) there.
/// Deep down this is exact work, a face at a time: the most of a giant level's frames.
pub fn place_roots(
    rule: &Rule, chart: &Bilinear, frames: &Frames, world: &World, d: i64, roots: &[(i64, Element)],
) -> Result<Vec<(V3, f64, f64)>, BadLevel> {
    let flat = Chart::Flat(chart);
    let ctx = Ctx::new(rule, &flat, frames, world, d);
    roots.iter().map(|(f, tau)| face_of(*f, chart, frames).and_then(|_| ctx.root_place(*f, tau).map_err(bad_of))).collect()
}

/// For roots of level d of a rule whose tiles are cut to their faces: each one's face's sides' distances from it
/// (the level's units): for a point p inside the face, normal . p <= offset on every side (a triangle's last side
/// twice).
pub fn side_offsets(rule: &Rule, frames: &Frames, d: i64, roots: &[(i64, Element)]) -> Result<Vec<[f64; 4]>, BadLevel> {
    let grow = rule.power(d);
    if grow.shift != 0 {
        return Err(BadLevel(format!("level {d} has no whole power of the loop factor")));
    }
    roots
        .iter()
        .map(|(f, tau)| if *f < 0 { Err(BadLevel(format!("face {f}"))) } else { sides_from(rule, frames, *f, tau, &grow.c) })
        .collect()
}

/// A ring point of level d on face f (z: its root and its place from it, added) in the mesh's units, exactly.
pub fn exact_point(rule: &Rule, chart: &Bilinear, frames: &Frames, d: i64, f: i64, z: &Element) -> Result<[Q5; 3], BadLevel> {
    let face = face_of(f, chart, frames)?;
    let (u, v) = uv_exact(rule, frames, face, z, &rule.q_grow(-d))?;
    Ok(chart.point_q5(face, &u, &v))
}

/// A ring point of level d on face f (z: its root and its place from it, added) in the mesh's units, exactly, on any
/// chart (a smooth one's asks for what it lacks)
pub fn exact_point_on(rule: &Rule, chart: &Chart, frames: &Frames, d: i64, f: i64, z: &Element) -> Result<[Q5; 3], Stop> {
    if f < 0 || f as usize >= chart.len() || f as usize >= frames.ev_y.len() {
        return Err(Stop::Bad(format!("face {f} of {}", chart.len())));
    }
    let (u, v) = uv_exact(rule, frames, f as usize, z, &rule.q_grow(-d)).map_err(|error| Stop::Bad(error.0))?;
    chart.point_q5(f as usize, &u, &v)
}

/// A point of the mesh's units (three fractions: the camera) from a ring point of level d on face f, in the level's
/// units: both exact, rounded once.
pub fn from_point(
    rule: &Rule, chart: &Bilinear, frames: &Frames, d: i64, f: i64, z: &Element, point: &[RBig; 3],
) -> Result<V3, BadLevel> {
    let at = exact_point(rule, chart, frames, d, f, z)?;
    let grow = rule.q_grow(d);
    Ok([0, 1, 2].map(|k| Q5::new(&point[k] - &at[k].a, -at[k].b.clone()).mul(&grow).float()))
}

/// The tiles of a level whose pieces come within `window` (map units) of the point below (`center`, map units; deep
/// down also `centers`: the point below as each face near it sees it).
pub fn keep_near(
    rule: &Rule, chart: &Chart, frames: &Frames, world: &World, level: &mut Level, centers: &BTreeMap<i64, Center>,
    window: f64, center: V3,
) -> Result<Kept, Stop> {
    let tiles = level.tiles;
    tiles.validate(rule).map_err(|error| Stop::Bad(error.0))?;
    if level.rel.len() != tiles.len() {
        return Err(Stop::Bad(format!("{} tiles, {} places", tiles.len(), level.rel.len())));
    }
    if let Some(bad) = tiles.face.iter().find(|&&f| f < 0 || f as usize >= chart.len() || f as usize >= frames.ev_y.len()) {
        return Err(Stop::Bad(format!("face {bad} of {}", chart.len())));
    }
    let ctx = Ctx::new(rule, chart, frames, world, level.d);
    let mut placed = Vec::new();
    // Each tile's middle from its face's root
    let cent = |t: usize| {
        let turn = rule.orient[tiles.rot[t] as usize][tiles.mirror[t] as usize];
        let middle = rule.middles[tiles.kind[t] as usize];
        [
            level.rel[t][0] + (turn[0][0] * middle[0] + turn[0][1] * middle[1]),
            level.rel[t][1] + (turn[1][0] * middle[0] + turn[1][1] * middle[1]),
        ]
    };
    let radius = |t: usize| rule.radii[tiles.kind[t] as usize];
    let mut rows: Vec<usize> = (0..tiles.len()).collect();
    if frames.clip && !rows.is_empty() {
        // Tiles cut to their faces: only those whose descendants can reach the face (a rule's straddle past a tile
        // by its pad at most) are its
        let grow = rule.power(level.d);
        if grow.shift != 0 {
            return Err(Stop::Bad(format!("level {} has no whole power of the loop factor", level.d)));
        }
        let mut offsets: BTreeMap<i64, [f64; 4]> = BTreeMap::new();
        let mut mine = Vec::with_capacity(rows.len());
        for &t in &rows {
            let f = tiles.face[t];
            if !offsets.contains_key(&f) {
                offsets.insert(f, ctx.side_offsets(level, f, &grow.c)?);
            }
            let (normals, offset) = (&frames.side_normals[f as usize], offsets[&f]);
            let p = cent(t);
            let mut outside = f64::NEG_INFINITY;
            for s in 0..4 {
                let past = normals[s][0] * p[0] + normals[s][1] * p[1] - offset[s];
                // (the most it's past a side; a side that isn't a number spoils it, as numpy's max does)
                outside = if past.is_nan() || outside.is_nan() { f64::NAN } else { outside.max(past) };
            }
            if outside <= radius(t) + rule.pad {
                mine.push(t);
            }
        }
        rows = mine;
    }
    if rows.is_empty() {
        return Ok(Kept { rows, window: 0.0, placed, none_its_own: true });
    }
    // The faces these tiles are of, in order
    let faces: Vec<i64> = {
        let mut found: Vec<i64> = rows.iter().map(|&t| tiles.face[t]).collect();
        found.sort_unstable();
        found.dedup();
        found
    };
    let mut keep = vec![false; tiles.len()];
    let mut away = vec![f64::INFINITY; tiles.len()];
    let mut covered;
    let off = |place: V3| norm3([place[0] - center[0], place[1] - center[1], place[2] - center[2]]);
    if world.n < FLOAT_N {
        let mut params = BTreeMap::new();
        for &f in &faces {
            params.insert(f, ctx.place_root(level, f, &mut placed)?);
        }
        let faces_of: Vec<i64> = rows.iter().map(|&t| tiles.face[t]).collect();
        let cents: Vec<[f64; 2]> = rows.iter().map(|&t| cent(t)).collect();
        let places = ctx.map_points(level, &faces_of, &params, &cents)?;
        for (i, &t) in rows.iter().enumerate() {
            let reach = radius(t) * level.scale * frames.sigma_hi[tiles.face[t] as usize];
            away[t] = off(places[i]) - reach;
            keep[t] = away[t] <= window;
        }
        covered = window;
    } else {
        covered = f64::INFINITY;
        let grow = rule.q_grow(level.d);
        // Each face's tiles
        let mut by_face: BTreeMap<i64, Vec<usize>> = BTreeMap::new();
        for &t in &rows {
            by_face.entry(tiles.face[t]).or_default().push(t);
        }
        for &f in &faces {
            let Some(seen) = centers.get(&f) else { continue };
            let root = &level.roots.get(&f).ok_or_else(|| Stop::Bad(format!("no root for face {f}")))?.tau;
            let (x, y) = exact_xy(rule, root);
            let here = [seen.x.mul(&grow).sub(&x).float(), seen.y.mul(&grow).sub(&y).float() * rule.ring.stretch];
            // Map units an ideal level unit, at least
            let per = level.scale * frames.sigma[f as usize].max(1e-300);
            let mut margin = (if per > 0.0 { window / per } else { 0.0 }).max(MIN_KEEP);
            let extra = if per > 0.0 { seen.extra / per } else { 0.0 };
            if !margin.is_finite() {
                margin = f64::INFINITY;
            }
            let mut any = false;
            for &t in &by_face[&f] {
                let c = cent(t);
                let gap = ((c[0] - here[0]).powi(2) + (c[1] - here[1]).powi(2)).sqrt() - radius(t);
                away[t] = gap * per;
                if gap <= margin + extra {
                    keep[t] = true;
                    any = true;
                }
            }
            if any {
                covered = covered.min(margin * per);
            }
        }
        // A face's ideal units are at least `per` map units, and up to its greatest stretch: on a stretched face
        // that kept many times the tiles the window reaches. Of those kept, the ones whose map places are out of
        // the window's reach go too, unless the window is a speck in a tile (a big level's places are only good to
        // a ten-thousandth of a tile). A few kept are near whatever their places: placing each face's root exactly
        // was a third of a deep endless plane's first settle.
        let kept: Vec<usize> = rows.iter().copied().filter(|&t| keep[t]).collect();
        if kept.len() > FEW_KEPT {
            let mut params = BTreeMap::new();
            for &f in &faces {
                params.insert(f, ctx.place_root(level, f, &mut placed)?);
            }
            let mut least = f64::INFINITY;
            let mut any = false;
            let faces_of: Vec<i64> = kept.iter().map(|&t| tiles.face[t]).collect();
            let cents: Vec<[f64; 2]> = kept.iter().map(|&t| cent(t)).collect();
            let places = ctx.map_points(level, &faces_of, &params, &cents)?;
            for (i, &t) in kept.iter().enumerate() {
                let f = tiles.face[t];
                let size = level.scale * frames.sigma_hi[f as usize];
                least = least.min(size);
                let out = off(places[i]) - radius(t) * size;
                if out.is_finite() && out > window.max(MIN_KEEP * size) {
                    keep[t] = false;
                    any = true;
                }
            }
            if any {
                covered = covered.min(window.max(MIN_KEEP * least));
            }
        }
    }
    let mut kept: Vec<usize> = rows.iter().copied().filter(|&t| keep[t]).collect();
    if kept.len() > MAX_TILES {
        // A guard: the nearest kept, and the level said to cover only as far as the first one left out
        let mut order: Vec<usize> = (0..kept.len()).collect();
        // (stable, and a distance that isn't a number last, as numpy sorts)
        order.sort_by(|&a, &b| {
            let (x, y) = (away[kept[a]], away[kept[b]]);
            x.partial_cmp(&y).unwrap_or_else(|| x.is_nan().cmp(&y.is_nan()))
        });
        let dropped = away[kept[order[MAX_TILES]]];
        kept = order[..MAX_TILES].iter().map(|&i| kept[i]).collect();
        if dropped.is_finite() {
            covered = covered.min(dropped.max(0.0));
        }
    }
    let window = if kept.is_empty() { 0.0 } else { covered };
    Ok(Kept { rows: kept, window, placed, none_its_own: false })
}
