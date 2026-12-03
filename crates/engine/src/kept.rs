//! A substitution map's level as it's kept between builds (the add-on's surface_substitution.Level, as much of it as
//! is whole numbers): its tiles near where the drone was ([`crate::level::Tiles`]), each face's root (an exact ring
//! point of the level, the same point at every level below: LAMBDA times its coefficients), and each tile's place
//! from its face's root as floats (`rel`: what [`crate::keep::keep_near`] and the bars' builds take).
//!
//! Level 0 is the faces' own tiles ([`Kept::zero`], the add-on's level_zero()); each level below is its parent's
//! tiles' children ([`Kept::below`], level_below()); a build trims a level to the rows it keeps ([`Kept::take`]) and
//! gives a face whose tiles' coefficients have grown a new root among them ([`Kept::reroot`]).
//!
//! The roots, tiles and re-rooting are whole numbers, the add-on's to the last digit (which tile a face is re-rooted
//! at too). The places are the coefficients times the ring's basis, summed left to right: the add-on's to a last
//! bit (its numpy hands that product to a BLAS, whose order is its own).

use crate::chart::{Chart, V3};
use crate::faces::Faces;
use crate::keep::{self, Center, Root};
use crate::level::{BadTiles, Tiles, children};
use crate::numbers::Element;
use crate::rule::{Rule, Tile};
use crate::smooth::Stop;
use dashu::integer::IBig;
use std::collections::BTreeMap;

/// A kept level re-roots a face once one of its tiles' coefficients is this big (a root stays where it is as levels
/// split, so the tiles near the drone get further from it in their own units, by the loop factor a level)
pub const COEF_LIMIT: i64 = 1 << 40;

/// A level's tiles near where the drone was: level `d` of the world `world` (its text), round `center` out to
/// `window` (that world's map units; 0 until [`crate::keep::keep_near`] says how far the tiles kept cover), a level
/// unit `scale` map units
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    pub d: i64,
    pub world: String,
    pub center: V3,
    pub window: f64,
    pub scale: f64,
    pub roots: BTreeMap<i64, Root>,
    pub tiles: Tiles,
    /// Each tile's place from its face's root (level units)
    pub rel: Vec<[f64; 2]>,
}

/// The world a level is made in: its text, its levels (the add-on's world.n) and rho
#[derive(Debug, Clone, Copy)]
pub struct In<'a> {
    pub text: &'a str,
    pub levels: i64,
    pub rho: f64,
}

/// Each tile's place from its face's root as floats: its coefficients times the ring's basis powers' x and y
fn places(rule: &Rule, coef: &[i64]) -> Vec<[f64; 2]> {
    let dot = |c: &[i64], basis: &[f64; 4]| c[0] as f64 * basis[0] + c[1] as f64 * basis[1] + c[2] as f64 * basis[2] + c[3] as f64 * basis[3];
    coef.chunks_exact(4).map(|c| [dot(c, &rule.basis_x), dot(c, &rule.basis_y)]).collect()
}

impl Kept {
    /// A level of no tiles yet
    fn empty(rule: &Rule, d: i64, world: &In, center: V3) -> Kept {
        Kept {
            d,
            world: world.text.to_owned(),
            center,
            window: 0.0,
            scale: world.rho * rule.shrink_float(d, world.levels),
            roots: BTreeMap::new(),
            tiles: Tiles::default(),
            rel: Vec::new(),
        }
    }

    fn set_tiles(&mut self, rule: &Rule, tiles: Tiles) {
        self.rel = places(rule, &tiles.coef);
        self.tiles = tiles;
    }

    /// Level 0: the tiles of the faces `near` (`faces[f]`: face f's level 0 tiles, in its own ideal frame), in that
    /// order. Each face's root is its first tile's place; `on_face` (a curved chart's), its corner 0, its own
    /// frame's origin, always on the face: a girih tile's place is often a face or more off its pieces, and a point
    /// off its face is the surface's beyond its sides, which round a cone corner is two places.
    pub fn zero(rule: &Rule, world: &In, center: V3, faces: &[Vec<Tile>], near: &[i64], on_face: bool) -> Result<Kept, BadTiles> {
        let mut level = Kept::empty(rule, 0, world, center);
        let mut tiles = Tiles::default();
        for &f in near {
            let Some(own) = usize::try_from(f).ok().and_then(|f| faces.get(f)) else { return Err(BadTiles(format!("face {f} of {}", faces.len()))) };
            let Some(first) = own.first() else { return Err(BadTiles(format!("face {f} has no tiles"))) };
            let root = if on_face { [IBig::ZERO, IBig::ZERO, IBig::ZERO, IBig::ZERO] } else { first.tau.clone() };
            for tile in own {
                let from = rule.ring.sub(&tile.tau, &root);
                let mut coef = [0i64; 4];
                for (c, x) in coef.iter_mut().zip(&from) {
                    *c = i64::try_from(x).map_err(|_| BadTiles(format!("face {f}'s tiles are too far from its root")))?;
                }
                tiles.face.push(f);
                tiles.kind.push(tile.kind as i8);
                tiles.rot.push(tile.rot as i8);
                tiles.mirror.push(tile.mirror);
                tiles.coef.extend_from_slice(&coef);
            }
            level.roots.insert(f, Root { tau: root, placed: None });
        }
        tiles.validate(rule)?;
        level.set_tiles(rule, tiles);
        Ok(level)
    }

    /// The next level, in a world (this level's, or one it's been placed in): every tile's children, each once
    /// ([`children`]), and the roots LAMBDA times this level's (the same points), not placed yet
    pub fn below(&self, rule: &Rule, world: &In, center: V3) -> Result<Kept, BadTiles> {
        let mut level = Kept::empty(rule, self.d + 1, world, center);
        level.roots = self.roots.iter().map(|(&f, root)| (f, Root { tau: rule.ring.mul(&rule.lambda, &root.tau), placed: None })).collect();
        level.set_tiles(rule, children(rule, &self.tiles)?);
        Ok(level)
    }

    /// Only the tiles `rows`, in that order (the roots stay: the caller drops those of faces with no tile left
    /// once it's done, as the add-on's keep_near() does)
    pub fn take(&mut self, rows: &[usize]) -> Result<(), BadTiles> {
        let n = self.tiles.len();
        if let Some(bad) = rows.iter().find(|&&t| t >= n) {
            return Err(BadTiles(format!("tile {bad} of {n}")));
        }
        let t = &self.tiles;
        self.tiles = Tiles {
            face: rows.iter().map(|&r| t.face[r]).collect(),
            kind: rows.iter().map(|&r| t.kind[r]).collect(),
            rot: rows.iter().map(|&r| t.rot[r]).collect(),
            mirror: rows.iter().map(|&r| t.mirror[r]).collect(),
            coef: rows.iter().flat_map(|&r| t.coef[4 * r..4 * r + 4].iter().copied()).collect(),
        };
        self.rel = rows.iter().map(|&r| self.rel[r]).collect();
        Ok(())
    }

    /// Keep the tiles whose pieces come within `window` (map units) of the point below (`center`; deep down also
    /// `seen`, the point as each face near it sees it: [`crate::centers::Centers::seen`]), as
    /// [`keep::keep_near`] picks them (the add-on's Level.keep_near()): the level is round `center` then and covers
    /// what the tiles kept do, the roots of faces left without tiles go, and faces whose coefficients have grown
    /// are re-rooted. A level none of whose tiles was its own (a rule whose tiles are cut to their faces) is left
    /// empty where it was. A smooth chart may stop at what it needs given: the level is as it was then, but for the
    /// roots placed so far, and the call is made again.
    #[allow(clippy::too_many_arguments)]
    pub fn keep_near(
        &mut self, rule: &Rule, chart: &Chart, faces: &Faces, world: &keep::World, seen: &BTreeMap<i64, Center>, window: f64, center: V3,
    ) -> Result<(), Stop> {
        let mut level = keep::Level { d: self.d, scale: self.scale, tiles: &self.tiles, rel: &self.rel, roots: std::mem::take(&mut self.roots) };
        let found = keep::keep_near(rule, chart, &faces.frames, world, &mut level, seen, window, center);
        self.roots = level.roots;
        let found = found?;
        self.take(&found.rows).map_err(|error| Stop::Bad(error.0))?;
        if found.none_its_own {
            self.window = 0.0;
            return Ok(());
        }
        self.center = center;
        let tiles = &self.tiles;
        self.roots.retain(|f, _| tiles.face.contains(f));
        self.window = found.window;
        self.reroot(rule, COEF_LIMIT);
        Ok(())
    }

    /// Faces whose tiles have a coefficient as big as `limit` get the tile nearest their tiles' middle as their
    /// root (its place added to the root, taken from every tile of the face), their root to be placed again. The
    /// middle is the mean of the tiles' places, each coordinate summed in the tiles' order, and the nearest the
    /// first of the least distances, as numpy's mean and argmin have them: which tile it is decides every
    /// coefficient after.
    pub fn reroot(&mut self, rule: &Rule, limit: i64) {
        let faces: Vec<i64> = self.roots.keys().copied().collect();
        for f in faces {
            let rows: Vec<usize> = (0..self.tiles.len()).filter(|&t| self.tiles.face[t] == f).collect();
            let most = rows.iter().flat_map(|&t| self.tiles.coef[4 * t..4 * t + 4].iter()).map(|c| c.unsigned_abs()).max();
            if !most.is_some_and(|most| most >= limit.unsigned_abs()) {
                continue;
            }
            let count = rows.len() as f64;
            let sum = rows.iter().fold([0.0, 0.0], |sum: [f64; 2], &t| [sum[0] + self.rel[t][0], sum[1] + self.rel[t][1]]);
            let mean = [sum[0] / count, sum[1] / count];
            let mut middle = rows[0];
            let mut least = f64::INFINITY;
            for &t in &rows {
                let (x, y) = (self.rel[t][0] - mean[0], self.rel[t][1] - mean[1]);
                let off = (x * x + y * y).sqrt();
                if off < least {
                    (middle, least) = (t, off);
                }
            }
            let shift: [i64; 4] = std::array::from_fn(|k| self.tiles.coef[4 * middle + k]);
            let root = self.roots.get_mut(&f).expect("a face of the roots");
            let moved: Element = std::array::from_fn(|k| IBig::from(shift[k]));
            *root = Root { tau: rule.ring.add(&root.tau, &moved), placed: None };
            for &t in &rows {
                for k in 0..4 {
                    self.tiles.coef[4 * t + k] -= shift[k];
                }
            }
        }
        self.rel = places(rule, &self.tiles.coef);
    }
}
