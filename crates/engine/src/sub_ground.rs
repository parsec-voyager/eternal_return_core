//! A substitution map's (Penrose's, Darb-i Imam's) floor levels where they need no build: the rule's own tiling under
//! the drone, level by level (what [`crate::ground`] is for a cells map's lattice).
//!
//! A cells map's level is one cell's pattern on a lattice; a rule's isn't, but its levels are each other's: a level's
//! tiles are the descendants of a coarser level's, and what a tile becomes `j` levels down is the same for every tile
//! of its kind and mirroring, turned as the tile is (a supertile: [`descendants`]). Its bars, made once in the
//! descendants' own units ([`super_bars`]), placed at each tile of the level j coarser near the drone, turned as that
//! tile is, are the level: as many of them as cover the sight, however fast the drone goes, with nothing built.
//!
//! The tiles near the drone are a [`Rung`] a level: the level's tiles cut round the foot from the level above's
//! ([`cut_rung`]: the kept levels' own cut, [`crate::levels::cut_levels`]), each face's root moved among them so their
//! places from it are small, and placed: its map place and the face's frame there (a level unit's two sides on the
//! map). A host keeps a rung while it covers what's drawn of it and cuts it again from the one above when it doesn't:
//! a dive cuts each level once, where a build of it was every level's whole window again and again. A level whose
//! tiles are bigger than the sight is its bars near the foot instead, cut to a box round it ([`near`]).

use crate::below::Below;
use crate::chart::V3;
use crate::ground::{Cutter, Near};
use crate::keep;
use crate::kept::{Kept, places};
use crate::level::{BadTiles, Tiles, children};
use crate::levels::{self, Here, cut_levels};
use crate::motif::LevelBars;
use crate::rule::Rule;
use crate::smooth::Stop;
use std::collections::BTreeMap;
use std::sync::Arc;

/// A tile's descendants `j` levels down: the tiles of the level j finer that the rule makes of one tile of `kind`,
/// turned `rot` and mirrored or not, whose place is 0. Their places are that level's ring points from the tile's
/// place times LAMBDA^j (as whole numbers: [`Tiles::coef`], face 0); in [`children`]'s order, each once.
pub fn descendants(rule: &Rule, kind: usize, rot: u8, mirror: bool, j: u32) -> Result<Tiles, BadTiles> {
    let mut tiles = Tiles { face: vec![0], kind: vec![kind as i8], rot: vec![rot as i8], mirror: vec![mirror], coef: vec![0; 4] };
    tiles.validate(rule)?;
    for _ in 0..j {
        tiles = children(rule, &tiles)?;
    }
    Ok(tiles)
}

/// A supertile's bars: polygons in a row (each corner in the descendants' level units, from the parent's place times
/// LAMBDA^j), how many corners each has and each one's color code, and how far its corners reach from its middle (the
/// parent's own middle times LAMBDA^j: the descendants' places are about it)
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SuperBars {
    pub corners: Vec<[f64; 2]>,
    pub sizes: Vec<usize>,
    pub codes: Vec<i8>,
    pub middle: [f64; 2],
    pub radius: f64,
}

/// The bars of tiles (whole-number places from 0, as [`descendants`] gives them) as a level's build lays them: each
/// tile's motif (`motif`: a kind and mirroring's bars, [`crate::motif::Motif::level`]) turned by its turn and
/// mirroring's matrix and moved to its place, in the tiles' level units. `middle` is where the radius is measured
/// from (the parent's middle times LAMBDA^j).
pub fn super_bars(rule: &Rule, motif: &[LevelBars], tiles: &Tiles, middle: [f64; 2]) -> SuperBars {
    let rel = places(rule, &tiles.coef);
    let mut out = SuperBars { middle, ..SuperBars::default() };
    for t in 0..tiles.len() {
        let (kind, mirror) = (tiles.kind[t] as i64, tiles.mirror[t]);
        let Some(bars) = motif.iter().find(|bars| bars.kind == kind && bars.mirror == mirror) else { continue };
        let turn = rule.orient[tiles.rot[t] as usize][mirror as usize];
        for (p, &count) in bars.counts.iter().enumerate() {
            let size = count.max(0) as usize;
            if size < 3 {
                continue;
            }
            for k in 0..size {
                let at = 2 * (p * bars.width + k);
                let c = [bars.polygons[at], bars.polygons[at + 1]];
                // (as a build turns a corner: bars.rs's polygon at a time)
                let corner = [turn[0][0] * c[0] + turn[0][1] * c[1] + rel[t][0], turn[1][0] * c[0] + turn[1][1] * c[1] + rel[t][1]];
                out.radius = out.radius.max((corner[0] - middle[0]).hypot(corner[1] - middle[1]));
                out.corners.push(corner);
            }
            out.sizes.push(size);
            out.codes.push(bars.codes[p]);
        }
    }
    out
}

/// A tile's middle (its kind's, turned as the tile is) from its place, in its level's units
pub fn tile_middle(rule: &Rule, kind: usize, rot: u8, mirror: bool) -> [f64; 2] {
    let turn = rule.orient[rot as usize][mirror as usize];
    let m = rule.middles[kind];
    [turn[0][0] * m[0] + turn[0][1] * m[1], turn[1][0] * m[0] + turn[1][1] * m[1]]
}

/// A rung's faces get a root among their tiles once a tile's whole-number place from the root is this big: the
/// places a host draws them from stay small (a kept level's roots move only at [`crate::kept::COEF_LIMIT`])
pub const ROOT_NEAR: i64 = 1 << 10;

/// A face of a rung: its root's map place (the rung's world's map units), the face's frame there (map units a level
/// unit along the face's ideal x and y: the chart's derivatives at the root times the face's skew to its
/// parameters), on a map whose tiles are cut to their faces the face's sides from the root (level units: inside
/// where `a . p <= c` for each), and the rows of the rung's tiles on it
#[derive(Debug, Clone)]
pub struct RungFace {
    pub face: i64,
    pub place: V3,
    pub frame: [V3; 2],
    /// How far the surface strays from the frame a level unit out, over that unit's square (map units: the chart's
    /// second derivatives at the root, the most of the three, times the level's unit in the face's parameters)
    pub bend: f64,
    pub sides: Option<Vec<([f64; 2], f64)>>,
    pub rows: Vec<usize>,
}

/// A level's tiles near the foot, placed (see the module's notes): the level as cut (its world, middle and window:
/// what it covers) and each of its faces
#[derive(Debug, Clone)]
pub struct Rung {
    pub level: Kept,
    pub faces: Vec<RungFace>,
}

/// Level d's tiles within `window` (map units, today's) of `foot`, cut from its parent level (today's world's: the
/// kept levels' [`crate::levels::Levels::level`], or a rung of the level above made today's; level 0 from the faces),
/// and made a rung
pub fn cut_rung(map: &levels::Map, here: &Here, below: &Below, parent: Option<Arc<Kept>>, d: i64, window: f64, foot: V3) -> Result<Rung, Stop> {
    let parents = match parent {
        Some(parent) if parent.d == d - 1 => BTreeMap::from([(d - 1, parent)]),
        None if d == 0 => BTreeMap::new(),
        other => return Err(Stop::Bad(format!("level {d} cut from level {:?}", other.map(|p| p.d)))),
    };
    let mut cut = cut_levels(map, here, below, &parents, &[(d, window)], foot, window)?;
    let level = cut.remove(&d).ok_or_else(|| Stop::Bad(format!("level {d} wasn't cut")))?;
    rung_of(map, here, Arc::unwrap_or_clone(level))
}

/// A level (today's world's) made a rung: each face's root moved among its tiles ([`ROOT_NEAR`]), placed, and the
/// face's frame and sides there
pub fn rung_of(map: &levels::Map, here: &Here, mut level: Kept) -> Result<Rung, Stop> {
    let rule = map.rule;
    level.reroot(rule, ROOT_NEAR);
    let world = keep::World::of(here.world, map.chart, here.levels)?;
    level.face_params(rule, map.chart, map.faces, &world)?;
    let frames = &map.faces.frames;
    let sides = if frames.clip { Some(level.face_sides(rule, map.faces)?) } else { None };
    let mut faces: Vec<RungFace> = Vec::new();
    for (t, &f) in level.tiles.face.iter().enumerate() {
        if let Some(face) = faces.iter_mut().find(|face| face.face == f) {
            face.rows.push(t);
            continue;
        }
        let (place, u, v) = level.roots.get(&f).and_then(|root| root.placed).ok_or_else(|| Stop::Bad(format!("face {f}'s root unplaced")))?;
        let found = map.chart.derivatives(&[f], &[u], &[v])?;
        let (ju, jv): (V3, V3) = (std::array::from_fn(|k| found[0][k]), std::array::from_fn(|k| found[1][k]));
        let (ex, ey) = (frames.ev_x[f as usize], frames.ev_y[f as usize]);
        // (an ideal step (x, y) is (x - y ex / ey, y / ey) of the face's parameters: bars.rs's Job::map)
        let scale = level.scale;
        let frame = [ju.map(|a| scale * a), std::array::from_fn(|k| scale * (jv[k] / ey - ju[k] * ex / ey))];
        // (a level unit is `small` of the face's parameters, times its skew's longest side; a second derivative's
        // stray over a step of h is half its size times h squared, the three of them at most twice that)
        let small = rule.shrink_float(level.d, 0);
        let skew = (1.0f64 + (ex / ey).abs()).max(1.0 / ey.abs());
        let second = (2..5).map(|which| (0..3).map(|k| found[which][k] * found[which][k]).sum::<f64>().sqrt()).fold(0.0, f64::max);
        let bend = scale * small * second * skew * skew;
        let sides = sides.as_ref().map(|(normals, offsets)| {
            let mut lines: Vec<([f64; 2], f64)> = Vec::new();
            for s in 0..4 {
                let line = ([normals[8 * t + 2 * s], normals[8 * t + 2 * s + 1]], offsets[4 * t + s]);
                // (a triangle's last side is there twice)
                if !lines.contains(&line) {
                    lines.push(line);
                }
            }
            lines
        });
        faces.push(RungFace { face: f, place, frame, bend, sides, rows: vec![t] });
    }
    Ok(Rung { level, faces })
}

/// Where a map point (the rung's world's map units) is on a face of it, from its root, in level units: the frame's
/// least squares (what's off the face's plane there dropped)
pub fn from_root(face: &RungFace, point: V3) -> [f64; 2] {
    let dot = |p: V3, q: V3| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
    let [ex, ey] = face.frame;
    let r = [point[0] - face.place[0], point[1] - face.place[1], point[2] - face.place[2]];
    let (a11, a12, a22, b1, b2) = (dot(ex, ex), dot(ex, ey), dot(ey, ey), dot(ex, r), dot(ey, r));
    let det = (a11 * a22 - a12 * a12).max(1e-300);
    [(a22 * b1 - a12 * b2) / det, (a11 * b2 - a12 * b1) / det]
}

/// A rung's bars on one of its faces near the foot (`foot`: from the face's root, level units), cut to the box of
/// half side `half` round it and to the face's sides, and finer toward the foot from `fine` out (the cells' coarse
/// levels' cut, [`crate::ground::near`]'s): each tile's motif (`outlined` where the drone, `height` over the foot,
/// is within `within` of its middle, as a build's: `cores` further, and everywhere if `within` is under 0; level
/// units), each corner from the foot. None if none of the box is on the face.
#[allow(clippy::too_many_arguments)]
pub fn near(
    rule: &Rule, rung: &Rung, face: &RungFace, outlined: &[LevelBars], cores: Option<&[LevelBars]>, within: f64, height: f64, foot: [f64; 2], half: f64,
    fine: f64,
) -> Option<Near> {
    let lines: Vec<([f64; 2], f64)> = face.sides.iter().flatten().map(|&(a, c)| (a, c - (a[0] * foot[0] + a[1] * foot[1]))).collect();
    let mut cutter = Cutter::new(half, fine, lines)?;
    let tiles = &rung.level.tiles;
    let reach = half * std::f64::consts::SQRT_2;
    for &t in &face.rows {
        let (kind, rot, mirror) = (tiles.kind[t] as usize, tiles.rot[t] as u8, tiles.mirror[t]);
        let rel = rung.level.rel[t];
        let m = tile_middle(rule, kind, rot, mirror);
        let middle = (rel[0] + m[0] - foot[0]).hypot(rel[1] + m[1] - foot[1]);
        if middle - rule.radii[kind] > reach {
            continue;
        }
        let motif = match cores {
            Some(cores) if !(middle.hypot(height) <= within) => cores,
            _ => outlined,
        };
        let Some(bars) = motif.iter().find(|bars| bars.kind == kind as i64 && bars.mirror == mirror) else { continue };
        let turn = rule.orient[rot as usize][mirror as usize];
        for (p, &count) in bars.counts.iter().enumerate() {
            let polygon: Vec<[f64; 2]> = (0..count.max(0) as usize)
                .map(|k| {
                    let at = 2 * (p * bars.width + k);
                    let c = [bars.polygons[at], bars.polygons[at + 1]];
                    [turn[0][0] * c[0] + turn[0][1] * c[1] + rel[0] - foot[0], turn[1][0] * c[0] + turn[1][1] * c[1] + rel[1] - foot[1]]
                })
                .collect();
            cutter.add(polygon, bars.codes[p]);
        }
    }
    Some(cutter.out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::numbers::Element;
    use dashu::integer::IBig;

    /// A level's tiles as a sorted list of (kind, turn, mirroring, place), for comparing two as sets
    fn as_set(tiles: &Tiles) -> Vec<(i8, i8, bool, [i64; 4])> {
        let mut out: Vec<_> = (0..tiles.len())
            .map(|t| (tiles.kind[t], tiles.rot[t], tiles.mirror[t], std::array::from_fn(|k| tiles.coef[4 * t + k])))
            .collect();
        out.sort();
        out
    }

    #[test]
    fn a_turned_penrose_tiles_descendants_are_its_unturned_ones_turned() {
        // What the supertiles rest on: one mesh a kind and mirroring, turned as each tile is, is that tile's
        // descendants. Penrose's to the tile, every turn, three levels down
        let rule = Rule::penrose();
        let n = rule.n as i64;
        for kind in 0..rule.kinds {
            for mirror in [false, true] {
                let unturned = descendants(&rule, kind, 0, mirror, 3).unwrap();
                for rot in 0..rule.n as u8 {
                    let turned = descendants(&rule, kind, rot, mirror, 3).unwrap();
                    let mut expected = Tiles::default();
                    for t in 0..unturned.len() {
                        let z: Element = std::array::from_fn(|k| IBig::from(unturned.coef[4 * t + k]));
                        let moved = rule.ring.rot(&z, rot as i64);
                        expected.face.push(0);
                        expected.kind.push(unturned.kind[t]);
                        expected.rot.push(((unturned.rot[t] as i64 + rot as i64).rem_euclid(n)) as i8);
                        expected.mirror.push(unturned.mirror[t]);
                        expected.coef.extend(moved.iter().map(|x| i64::try_from(x).unwrap()));
                    }
                    assert_eq!(as_set(&turned), as_set(&expected), "kind {kind} turned {rot} mirrored {mirror}");
                }
            }
        }
    }

    /// Which codes cover each of `points` (sorted, once each), of bars turned by `turn`: two supertiles' bars
    /// compared as drawn, whichever tile they're said to be of. A Darb-i Imam decagon turned is the same decagon,
    /// written unturned from another of its corners, and its outlines' strips are then cut into other pieces.
    fn covering(bars: &SuperBars, turn: [[f64; 2]; 2], points: &[[f64; 2]]) -> Vec<Vec<i8>> {
        let mut out = vec![Vec::new(); points.len()];
        let mut at = 0;
        for (&size, &code) in bars.sizes.iter().zip(&bars.codes) {
            let corners: Vec<[f64; 2]> =
                bars.corners[at..at + size].iter().map(|c| [turn[0][0] * c[0] + turn[0][1] * c[1], turn[1][0] * c[0] + turn[1][1] * c[1]]).collect();
            at += size;
            for (i, p) in points.iter().enumerate() {
                // (inside a convex polygon either way round: every side's cross product of one sign)
                let sides: Vec<f64> = (0..size)
                    .map(|k| {
                        let (a, b) = (corners[k], corners[(k + 1) % size]);
                        (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
                    })
                    .collect();
                // (a point on a side, as a float's rounding has it, is undecided: -1 among its codes)
                let lengths: Vec<f64> = (0..size).map(|k| (corners[(k + 1) % size][0] - corners[k][0]).hypot(corners[(k + 1) % size][1] - corners[k][1])).collect();
                let on_side = (0..size).any(|k| sides[k].abs() <= 1e-9 * lengths[k]);
                let inside = sides.iter().all(|&x| x > 0.0) || sides.iter().all(|&x| x < 0.0);
                let code = if on_side { -1 } else { code };
                if (inside || on_side) && !out[i].contains(&code) {
                    out[i].push(code);
                }
            }
        }
        for codes in &mut out {
            codes.sort();
        }
        out
    }

    #[test]
    fn a_turned_tiles_supertile_is_its_unturned_one_turned_as_drawn() {
        // Both rules' supertiles as their bars are drawn: Penrose's three levels down, Darb-i Imam's one (a tile has
        // some seventy children)
        for (rule, j) in [(Rule::penrose(), 3), (Rule::darb_imam(), 1)] {
            let style = if rule.name == "penrose" { "hankin54" } else { "girih" };
            let Some((outlined, _cores)) = crate::motif::rule_motifs(&rule, style, 0.007, 0.25) else { panic!("{} has no {style} motif", rule.name) };
            let motif: Vec<LevelBars> =
                (0..rule.kinds).flat_map(|kind| [false, true].map(|mirror| outlined.kinds[kind].level(kind as i64, mirror))).collect();
            for kind in 0..rule.kinds {
                for mirror in [false, true] {
                    let unturned = super_bars(&rule, &motif, &descendants(&rule, kind, 0, mirror, j).unwrap(), [0.0, 0.0]);
                    // (Darb-i Imam's at three turns: its supertiles are ten thousand bars each)
                    let turns: Vec<u8> = if rule.name == "darb_imam" { vec![1, 3, 7] } else { (0..rule.n as u8).collect() };
                    for rot in turns {
                        let turned = super_bars(&rule, &motif, &descendants(&rule, kind, rot, mirror, j).unwrap(), [0.0, 0.0]);
                        // (points over the supertile, a hundred-thousandth of a unit off any lattice: a polygon's side is
                        // never on one)
                        let r = unturned.radius;
                        let points: Vec<[f64; 2]> =
                            (0..40).flat_map(|i| (0..40).map(move |k| [-r + 2.0 * r * (i as f64 + 0.50001) / 40.0, -r + 2.0 * r * (k as f64 + 0.50003) / 40.0])).collect();
                        let identity = [[1.0, 0.0], [0.0, 1.0]];
                        let (here, there) = (covering(&turned, identity, &points), covering(&unturned, rule.orient[rot as usize][0], &points));
                        let undecided = |codes: &Vec<i8>| codes.contains(&-1);
                        let differ = (0..points.len()).filter(|&i| !undecided(&here[i]) && !undecided(&there[i]) && here[i] != there[i]).count();
                        assert_eq!(differ, 0, "{} kind {kind} turned {rot} mirrored {mirror}: {differ} of {} points", rule.name, points.len());
                    }
                }
            }
        }
    }

    #[test]
    fn a_supertiles_bars_are_its_descendants_bars() {
        // Every bar of every descendant, each where a build puts it: as many polygons as the tiles' motifs have, and
        // each the tile's own bars moved to its place
        let rule = Rule::penrose();
        let (outlined, _cores) = crate::motif::rule_motifs(&rule, "hankin54", 0.007, 0.25).unwrap();
        let motif: Vec<LevelBars> =
            (0..rule.kinds).flat_map(|kind| [false, true].map(|mirror| outlined.kinds[kind].level(kind as i64, mirror))).collect();
        let tiles = descendants(&rule, 1, 0, false, 2).unwrap();
        let bars = super_bars(&rule, &motif, &tiles, [0.0, 0.0]);
        let per = |kind: i8, mirror: bool| motif.iter().find(|b| b.kind == kind as i64 && b.mirror == mirror).unwrap().counts.iter().filter(|&&c| c >= 3).count();
        let wanted: usize = (0..tiles.len()).map(|t| per(tiles.kind[t], tiles.mirror[t])).sum();
        assert_eq!(bars.sizes.len(), wanted);
        assert_eq!(bars.corners.len(), bars.sizes.iter().sum::<usize>());
        // The first tile's first bar, by hand
        let rel = places(&rule, &tiles.coef[..4])[0];
        let own = motif.iter().find(|b| b.kind == tiles.kind[0] as i64 && b.mirror == tiles.mirror[0]).unwrap();
        let turn = rule.orient[tiles.rot[0] as usize][tiles.mirror[0] as usize];
        let c = [own.polygons[0], own.polygons[1]];
        let first = [turn[0][0] * c[0] + turn[0][1] * c[1] + rel[0], turn[1][0] * c[0] + turn[1][1] * c[1] + rel[1]];
        assert_eq!(bars.corners[0], first);
        assert!(bars.radius > 0.0 && bars.radius.is_finite());
    }
}

