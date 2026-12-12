//! A cells map's floor levels where they need no build: the lattice under the drone, level by level.
//!
//! Deep in a face a level's cells are one prototile's pattern on a lattice, the same at every level but for its size:
//! each level's point nearest the drone, and a cell's two sides there, place a patch of cells a host has made once
//! (the cells' motif in their own units) as that level, this frame, whatever the drone's speed. A level's build is
//! a window of its cells round where the drone was expected when it was asked for, a fraction of a second before: in
//! the user's fastest dives (16 levels a second while crossing 40 of the drone's heights a second, 10 December 2026)
//! no fine level was ever where the drone was, and the floor showed the coarse levels' flat colors, or nothing.
//!
//! [`Ground`] is the face under the drone as one tick sees it: the point below (its base, a point of the world's own
//! level, and the foot from it in steps), the foot's place, and the chart's first derivatives at the foot, a step of
//! the world's level along each of the face's parameters. (At the foot, not the base: a walk keeps its base for as
//! long as it can, the foot up to a million steps from it, and a frame taken there put the levels a height off on
//! the smooth monkey.) [`Ground::level`] is a level's lattice there by that one frame: its point nearest the foot, a cell's
//! sides, how far the face's sides are, and how far a patch of so many cells strays from the surface (the chart's
//! second derivatives: a bilinear face's twist, a smooth chart's bend). Every level from the one frame, so the levels'
//! lattices nest exactly whatever the chart: a host draws a level this way only where the patch stays on the
//! surface, and builds it as before elsewhere.
//!
//! Near a side of the face the faces across it are in sight as well, round a corner every face there:
//! [`grounds`] is the drone's face and those, each a [`Ground`] of its own (its frame where it's nearest the foot,
//! the foot as its own parameters have it, off the face), and a level is each one's patch cut at its face's sides
//! ([`Lattice::sides`]): a dive down a mesh's edge, where a torus of flat faces starts its drone, needs no builds
//! either. What limits a level then is a side with a face across it that isn't among them (`open`).

use crate::below::{Below, World};
use crate::chart::{Chart, V3};
use crate::mesh::Mesh;
use crate::numbers::quotient;
use crate::smooth::Stop;
use dashu::base::DivRemEuclid;
use dashu::integer::IBig;

/// The face under the drone for the levels' lattices: see the module's notes. `place`: the foot's, map units from
/// the anchor's point; `eu` and `ev` a step of the world's level along the face's u and v there; `bend` the most the
/// surface strays from the frame a step out, over the step's square (map units).
#[derive(Debug, Clone)]
pub struct Ground {
    pub face: usize,
    /// The face's sides: 4 (square cells) or 3 (the cells' two halves, up and down)
    pub sides: usize,
    pub base: (IBig, IBig),
    /// The foot from the base, in steps
    pub foot: [f64; 2],
    pub place: V3,
    pub eu: V3,
    pub ev: V3,
    pub bend: f64,
    /// The world's level and its cells across a face (k to the level), and k
    pub levels: i64,
    pub n: IBig,
    pub k: i64,
    /// Each side of the face (the mesh's order): whether what's across it is drawn too, by a ground of its own (or
    /// nothing is there, the mesh's rim). A level reaching past a side that isn't wants a face nobody draws.
    pub open: [bool; 4],
}

/// A level's lattice under the drone ([`Ground::level`]): its point nearest the foot (`origin`, map units from the
/// anchor's point), a cell's sides from there (`eu`, `ev`), the foot from that point in cells, how many cells each
/// of the face's sides is from the point (`sides`, the mesh's order of sides; under 0 where the point is past it,
/// off the face; a triangle's fourth infinite) and from the foot (`foot_sides`), the least of those among the sides
/// that aren't open (`room`, `foot_room`: infinite if all are), and how far the surface strays from the frame a cell
/// out (`bend`, map units: times the square of how many cells out).
///
/// The face in the point's own cells (x along `eu`, y along `ev`): a square's y >= -sides[0], x <= sides[1],
/// y <= sides[2], x >= -sides[3]; a triangle's y >= -sides[0], x + y <= sides[1], x >= -sides[2].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lattice {
    pub origin: V3,
    pub eu: V3,
    pub ev: V3,
    pub foot: [f64; 2],
    pub sides: [f64; 4],
    pub foot_sides: [f64; 4],
    pub room: f64,
    pub foot_room: f64,
    pub bend: f64,
}

fn norm(a: V3) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// The ground under the drone: the point below (of `world`, whose level is `levels`: k to it cells across a face)
/// and the chart's derivatives at its base.
pub fn ground(mesh: &Mesh, chart: &Chart, world: &World, levels: i64, k: i64, below: &Below) -> Result<Ground, Stop> {
    let inv_n = quotient(&IBig::ONE, &world.n);
    let u = (quotient(&below.base.0, &world.n) + below.d[0] * inv_n).clamp(0.0, 1.0);
    let v = (quotient(&below.base.1, &world.n) + below.d[1] * inv_n).clamp(0.0, 1.0);
    let found = chart.derivatives(&[below.face as i64], &[u], &[v])?;
    let vector = |which: usize| [found[which][0], found[which][1], found[which][2]];
    // (the mesh's units to the map's: a step is 1 / N of the face's parameter, and a unit 1 / N of the mesh's)
    let rho = world.rho;
    let scaled = |a: V3| [rho * a[0], rho * a[1], rho * a[2]];
    let second = [2, 3, 4].map(|which| norm(vector(which))).into_iter().fold(0.0, f64::max);
    Ok(Ground {
        face: below.face,
        sides: mesh.sides(below.face),
        base: below.base.clone(),
        foot: below.d,
        place: scaled(below.foot),
        eu: scaled(vector(0)),
        ev: scaled(vector(1)),
        // (a step each way: the three second derivatives' most, twice over, halved)
        bend: rho * second * inv_n,
        levels,
        n: world.n.clone(),
        k,
        open: [false; 4],
    })
}

/// The ground under the drone and the faces beside it there: [`ground`]'s, and one for each face across a side
/// of it that's within `reach` (map units) of the foot, and for every face round the corner between two such
/// sides. Each of those has its base where it's nearest the foot (the point of the shared side nearest it, or the
/// corner), its frame there, and the foot as that frame has it: off the face, past the shared side. `open` is set
/// on them all: a side with one of the others across it, or nothing.
pub fn grounds(mesh: &Mesh, chart: &Chart, world: &World, levels: i64, k: i64, below: &Below, reach: f64) -> Result<Vec<Ground>, Stop> {
    let first = ground(mesh, chart, world, levels, k, below)?;
    let (f, sides, n) = (first.face, first.sides, &world.n);
    // How far the foot is from each side, in steps, and a step's size (the lesser: a side counts as near sooner)
    let from = first.from_sides(below.d[0], below.d[1]);
    let step = norm(first.eu).min(norm(first.ev));
    let near: Vec<usize> = (0..sides).filter(|&s| from[s] * step <= reach).collect();
    let mut out = vec![first];
    if !near.is_empty() {
        // The foot's own lattice point, kept on the face
        let whole = |x: f64| IBig::from(x.round().clamp(-9.0e18, 9.0e18) as i64);
        let clamp = |x: IBig| x.max(IBig::ZERO).min(n.clone());
        let (i, j) = (clamp(&below.base.0 + whole(below.d[0])), clamp(&below.base.1 + whole(below.d[1])));
        let place = out[0].place;
        // The face across each near side, its frame at the side's point nearest the foot (along the lattice). By
        // that point and no other: a foot on one side has the corner for its nearest point of the next, and a
        // face framed from there, a sight or more along the side, had its cells a few of the fine ones off
        // where the face isn't a parallelogram (a torus's: one half of the floor changed when the faces drawn did).
        for &s in &near {
            let Some(g) = mesh.across(f, s) else { continue };
            if out.iter().any(|ground| ground.face == g) {
                continue;
            }
            let (pi, pj) = match (sides, s) {
                (4, 0) => (i.clone(), IBig::ZERO),
                (4, 1) => (n.clone(), j.clone()),
                (4, 2) => (i.clone(), n.clone()),
                (4, _) => (IBig::ZERO, j.clone()),
                (_, 0) => (i.clone(), IBig::ZERO),
                (_, 1) => {
                    let t = clamp((&j - &i + n) / IBig::from(2));
                    (n - &t, t)
                }
                _ => (IBig::ZERO, j.clone()),
            };
            if let Some(base) = mesh.param_in(&mesh.key(f, &pi, &pj, n), n, g) {
                out.push(beside(mesh, chart, world, levels, k, g, base, place)?);
            }
        }
        // And every other face round the corner between two near sides (side s runs from corner s to the next),
        // its frame at the corner
        for &s in &near {
            if !near.contains(&((s + 1) % sides)) {
                continue;
            }
            let (ci, cj) = Mesh::corner_point(sides, (s + 1) % sides, n);
            for (g, gi, gj) in mesh.params(&mesh.key(f, &ci, &cj, n), n) {
                if out.iter().any(|ground| ground.face == g) {
                    continue;
                }
                out.push(beside(mesh, chart, world, levels, k, g, (gi, gj), place)?);
            }
        }
    }
    let faces: Vec<usize> = out.iter().map(|ground| ground.face).collect();
    for ground in &mut out {
        for s in 0..ground.sides {
            ground.open[s] = mesh.across(ground.face, s).is_none_or(|g| faces.contains(&g));
        }
    }
    Ok(out)
}

/// Face g as a ground beside the drone's: its frame at its point `base` (a point of the world's level on its rim),
/// and the foot (`foot_place`, map units from the anchor's point) as that frame has it, dropped on the frame's plane.
fn beside(mesh: &Mesh, chart: &Chart, world: &World, levels: i64, k: i64, g: usize, base: (IBig, IBig), foot_place: V3) -> Result<Ground, Stop> {
    let inv_n = quotient(&IBig::ONE, &world.n);
    let (u, v) = (quotient(&base.0, &world.n).clamp(0.0, 1.0), quotient(&base.1, &world.n).clamp(0.0, 1.0));
    let found = chart.derivatives(&[g as i64], &[u], &[v])?;
    let vector = |which: usize| [found[which][0], found[which][1], found[which][2]];
    let rho = world.rho;
    let scaled = |a: V3| [rho * a[0], rho * a[1], rho * a[2]];
    let (eu, ev) = (scaled(vector(0)), scaled(vector(1)));
    let at = scaled(world.offset(chart, g, &base.0, &base.1)?);
    // The foot in steps along the frame (least squares: what's off the plane dropped)
    let dot = |p: V3, q: V3| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
    let r = [foot_place[0] - at[0], foot_place[1] - at[1], foot_place[2] - at[2]];
    let (a11, a12, a22, b1, b2) = (dot(eu, eu), dot(eu, ev), dot(ev, ev), dot(eu, r), dot(ev, r));
    let det = (a11 * a22 - a12 * a12).max(1e-300);
    let foot = [(a22 * b1 - a12 * b2) / det, (a11 * b2 - a12 * b1) / det];
    let second = [2, 3, 4].map(|which| norm(vector(which))).into_iter().fold(0.0, f64::max);
    Ok(Ground {
        face: g,
        sides: mesh.sides(g),
        base,
        foot,
        place: [0, 1, 2].map(|c| at[c] + foot[0] * eu[c] + foot[1] * ev[c]),
        eu,
        ev,
        bend: rho * second * inv_n,
        levels,
        n: world.n.clone(),
        k,
        open: [false; 4],
    })
}

impl Ground {
    /// How many steps each of the face's sides is from the base and so many steps on (the mesh's order of sides;
    /// a triangle's fourth infinite): the base from each side exactly (near a side the number is small, and far
    /// from one its last digits don't matter)
    fn from_sides(&self, du: f64, dv: f64) -> [f64; 4] {
        let steps = |x: &IBig| quotient(x, &IBig::ONE);
        let (i, j) = (&self.base.0, &self.base.1);
        if self.sides == 3 {
            // (a triangle's second side: where u + v is all of the face)
            [steps(j) + dv, steps(&(&self.n - i - j)) - du - dv, steps(i) + du, f64::INFINITY]
        } else {
            [steps(j) + dv, steps(&(&self.n - i)) - du, steps(&(&self.n - j)) - dv, steps(i) + du]
        }
    }

    /// Level d's lattice under the drone (k to the d cells across a face).
    pub fn level(&self, d: i64) -> Lattice {
        // A cell of the level in steps of the world's
        let cell = (self.k as f64).powi((self.levels - d).clamp(-1000, 1000) as i32);
        // Along each parameter: the foot in the level's cells from the lattice point at or before the base, the
        // lattice point nearest it, and that point from the base in steps
        let along = |base: &IBig, foot: f64| -> (f64, f64) {
            let before = if d < self.levels {
                // (the base's place in its cell, in steps: under a cell's, however big the base)
                let (_, rest) = base.div_rem_euclid(IBig::from(self.k).pow((self.levels - d) as usize));
                quotient(&IBig::from(rest), &IBig::ONE)
            } else {
                0.0
            };
            let at = (before + foot) / cell;
            let nearest = at.round();
            (at - nearest, nearest * cell - before)
        };
        let ((fu, du), (fv, dv)) = (along(&self.base.0, self.foot[0]), along(&self.base.1, self.foot[1]));
        // (the level's point: the foot's place less the foot's own place in its cell)
        let origin = [0, 1, 2].map(|c| self.place[c] - cell * (fu * self.eu[c] + fv * self.ev[c]));
        // How many cells the face's sides are from the point and from the foot
        let (sides, foot_sides) = (self.from_sides(du, dv).map(|x| x / cell), self.from_sides(self.foot[0], self.foot[1]).map(|x| x / cell));
        let closed = |from: &[f64; 4]| (0..4).filter(|&s| !self.open[s]).map(|s| from[s]).fold(f64::INFINITY, f64::min);
        Lattice {
            origin,
            eu: self.eu.map(|x| x * cell),
            ev: self.ev.map(|x| x * cell),
            foot: [fu, fv],
            sides,
            foot_sides,
            room: closed(&sides),
            foot_room: closed(&foot_sides),
            bend: self.bend * cell * cell,
        }
    }
}

/// A coarse level's bars near the drone ([`near`]): polygons in a row, each corner from the foot in cells (two
/// numbers), how many corners each has and each one's code; and whether one of them holds the whole box
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Near {
    pub corners: Vec<[f64; 2]>,
    pub sizes: Vec<usize>,
    pub codes: Vec<i8>,
    pub cover: bool,
    /// How much of the box is on the face (cells, squared): 0 where none of it is, and nothing is cut
    pub inside: f64,
}

/// How far a place in a level's lattice is from its point, in cells: a triangle's cells are a lattice at 60 degrees
pub fn away(x: f64, y: f64, triangle: bool) -> f64 {
    if triangle { (x * x + y * y + x * y).sqrt() } else { x.hypot(y) }
}

/// A convex polygon split at every multiple of `step` along each axis: its parts, none more than a step across.
/// A patch of big cells is drawn in such parts: a bar a cell long, corners thousands of the drone's heights away,
/// had its depth under the drone a float's digits of that distance off (see near()).
pub fn split(polygon: &[[f64; 2]], step: f64) -> Vec<Vec<[f64; 2]>> {
    let span = |part: &[[f64; 2]], axis: usize| {
        let lo = part.iter().map(|p| p[axis]).fold(f64::INFINITY, f64::min);
        let hi = part.iter().map(|p| p[axis]).fold(f64::NEG_INFINITY, f64::max);
        let from = (lo / step).floor() as i64;
        (from, ((hi / step).ceil() as i64).max(from + 1))
    };
    let between = |part: &[[f64; 2]], axis: usize, i: i64| cut(&cut(part, axis, 1.0, (i + 1) as f64 * step), axis, -1.0, -(i as f64) * step);
    let mut out = Vec::new();
    let (from, to) = span(polygon, 0);
    for i in from..to {
        let strip = between(polygon, 0, i);
        if strip.len() < 3 {
            continue;
        }
        let (from, to) = span(&strip, 1);
        for j in from..to {
            let part = between(&strip, 1, j);
            if part.len() >= 3 {
                out.push(part);
            }
        }
    }
    out
}

/// A convex polygon cut to `sign x[axis] <= side`
fn cut(polygon: &[[f64; 2]], axis: usize, sign: f64, side: f64) -> Vec<[f64; 2]> {
    let mut along = [0.0; 2];
    along[axis] = sign;
    cut_line(polygon, along, side)
}

/// A face's sides as lines from where its distances to them are measured ([`Lattice::sides`], or `foot_sides`):
/// the face is where `a . p <= c` for each (a, c)
pub fn face_lines(from: &[f64; 4], triangle: bool) -> Vec<([f64; 2], f64)> {
    let lines: Vec<([f64; 2], f64)> = if triangle {
        vec![([0.0, -1.0], from[0]), ([1.0, 1.0], from[1]), ([-1.0, 0.0], from[2])]
    } else {
        vec![([0.0, -1.0], from[0]), ([1.0, 0.0], from[1]), ([0.0, 1.0], from[2]), ([-1.0, 0.0], from[3])]
    };
    lines.into_iter().filter(|(_, c)| c.is_finite()).collect()
}

fn area(polygon: &[[f64; 2]]) -> f64 {
    let n = polygon.len();
    (0..n).map(|k| polygon[k][0] * polygon[(k + 1) % n][1] - polygon[(k + 1) % n][0] * polygon[k][1]).sum::<f64>().abs() / 2.0
}

/// A convex polygon cut to `a . p <= c`
fn cut_line(polygon: &[[f64; 2]], a: [f64; 2], c: f64) -> Vec<[f64; 2]> {
    let past = |p: &[f64; 2]| a[0] * p[0] + a[1] * p[1] - c;
    let mut out = Vec::with_capacity(polygon.len() + 1);
    for k in 0..polygon.len() {
        let (corner, previous) = (&polygon[k], &polygon[(k + polygon.len() - 1) % polygon.len()]);
        let (f, g) = (past(corner), past(previous));
        if (f <= 0.0) != (g <= 0.0) {
            let t = g / (g - f);
            out.push([previous[0] + t * (corner[0] - previous[0]), previous[1] + t * (corner[1] - previous[1])]);
        }
        if f <= 0.0 {
            out.push(*corner);
        }
    }
    out
}

/// A level's bars within `half` cells of the foot each way along its lattice, cut to that box: the level whose cells
/// are bigger than the view, drawn from a few of them. Every corner is from the foot, so a host's single-precision
/// places hold however far the cell's own corners are (a level a million views across is drawn, and its lattice
/// point is half of that from the drone: placed whole, its bars' edges would be wherever a float's last digits put
/// them). `foot`: the foot from the level's lattice point, in cells ([`Lattice::foot`]); `bars`: the motif's, of the
/// cells' kinds (a square face's 0; a triangle's 1 and 2, its cells' two halves), a cell their unit; `far`: the
/// bars of a cell whose middle is further than so many cells from the lattice point, if the map draws those apart
/// (the cores alone, past the outlines' reach: the same cells as a patch round that point draws so, [`away`]).
///
/// Each polygon is cut again at the squares of half side `fine`, 4 `fine`, 16 `fine`... round the foot (cells), so a
/// bar's part near the drone has its corners near: a bar that holds the view is the whole box, corners twice the
/// sight away, and drawn as one polygon its depth under the drone was a float's digits of that distance, more than
/// the layers' push apart, so it came out over the finer levels it lies under (a floor all its color for a frame).
///
/// `bounds`: the face's sides from the foot ([`Lattice::foot_sides`]), where the box may reach past them: the bars
/// are cut to the face as well (the faces across its sides drawn by grounds of their own).
pub fn near(
    foot: [f64; 2], half: f64, fine: f64, bars: &[crate::bars::Bars], far: Option<(&[crate::bars::Bars], f64)>, triangle: bool,
    bounds: Option<&[f64; 4]>,
) -> Near {
    let lines = bounds.map(|from| face_lines(from, triangle)).unwrap_or_default();
    let Some(mut cutter) = Cutter::new(half, fine, lines) else { return Near::default() };
    let reach = |x: f64| ((x - half).floor() as i64, (x + half).floor() as i64);
    let ((i0, i1), (j0, j1)) = (reach(foot[0]), reach(foot[1]));
    // (a box across more cells than a coarse level's ever is: nothing, for the caller to draw another way)
    if i1 - i0 > 64 || j1 - j0 > 64 {
        return cutter.out;
    }
    for i in i0..=i1 {
        for j in j0..=j1 {
            let motif = match far {
                Some((cores, within)) if away(i as f64 + 0.5, j as f64 + 0.5, triangle) > within => cores,
                _ => bars,
            };
            for kind in motif {
                for (p, &count) in kind.counts.iter().enumerate() {
                    let polygon: Vec<[f64; 2]> = (0..count.max(0) as usize)
                        .map(|c| {
                            let at = 2 * (p * kind.width + c);
                            [kind.polygons[at] + i as f64 - foot[0], kind.polygons[at + 1] + j as f64 - foot[1]]
                        })
                        .collect();
                    cutter.add(polygon, kind.codes[p]);
                }
            }
        }
    }
    cutter.out
}

/// A coarse level's bars cut near the drone, a polygon at a time ([`near`]'s, and a substitution map's
/// [`crate::sub_ground`]): each cut to the box of half side `half` round the foot (the polygons' corners from it, a
/// level's units) and to the face's sides (`lines`: the face is where `a . p <= c` for each), and cut again at the
/// squares of half side `fine`, 4 `fine`, 16 `fine`... round the foot so a bar's part near the drone has its corners
/// near (see [`near`]); whether one of them holds the box (or all the face has of it) is the cut's `cover`.
pub struct Cutter {
    half: f64,
    fine: f64,
    lines: Vec<([f64; 2], f64)>,
    cut_to_face: bool,
    pub out: Near,
}

impl Cutter {
    /// None if none of the box is on the face: nothing of the level is drawn there
    pub fn new(half: f64, fine: f64, lines: Vec<([f64; 2], f64)>) -> Option<Cutter> {
        let mut out = Near::default();
        // The box on the face: all of it, if no side comes into it
        let mut whole = vec![[-half, -half], [half, -half], [half, half], [-half, half]];
        for &(a, c) in &lines {
            if whole.len() < 3 {
                break;
            }
            whole = cut_line(&whole, a, c);
        }
        out.inside = if whole.len() < 3 { 0.0 } else { area(&whole) };
        if !(out.inside > 0.0) {
            return None;
        }
        let cut_to_face = out.inside < 4.0 * half * half * (1.0 - 1e-12);
        Some(Cutter { half, fine, lines, cut_to_face, out })
    }

    /// A bar's polygon (its corners from the foot) of that code, cut
    pub fn add(&mut self, polygon: Vec<[f64; 2]>, code: i8) {
        let (half, fine) = (self.half, self.fine);
        let mut polygon = polygon;
        for (axis, sign) in [(0, 1.0), (0, -1.0), (1, 1.0), (1, -1.0)] {
            if polygon.len() < 3 {
                break;
            }
            polygon = cut(&polygon, axis, sign, half);
        }
        if self.cut_to_face {
            for &(a, c) in &self.lines {
                if polygon.len() < 3 {
                    break;
                }
                polygon = cut_line(&polygon, a, c);
            }
        }
        if polygon.len() < 3 {
            return;
        }
        let out = &mut self.out;
        // (a polygon that holds the box is the box itself once cut: its four corners, each a corner of the box; or,
        // the box cut to the face, all that's left of it)
        let on_box = |c: &[f64; 2]| (c[0].abs() - half).abs() <= 1e-9 * half && (c[1].abs() - half).abs() <= 1e-9 * half;
        let holds = if self.cut_to_face { area(&polygon) >= out.inside * (1.0 - 1e-9) } else { polygon.len() == 4 && polygon.iter().all(on_box) };
        if holds && code % crate::motif::CODES == crate::motif::CORE {
            out.cover = true;
        }
        let mut keep = |part: Vec<[f64; 2]>| {
            if part.len() >= 3 {
                out.sizes.push(part.len());
                out.codes.push(code);
                out.corners.extend(part);
            }
        };
        // The part in the innermost square, then in each square less the one inside it: four bands, either side of
        // it and over and under it
        let within = |polygon: &[[f64; 2]], cuts: &[(usize, f64, f64)]| {
            let mut part = polygon.to_vec();
            for &(axis, sign, side) in cuts {
                if part.len() < 3 {
                    break;
                }
                part = cut(&part, axis, sign, side);
            }
            part
        };
        if !(fine > 0.0) || fine >= half {
            keep(polygon);
            return;
        }
        // (a polygon all inside the innermost square, or all in one square and outside the one inside it, is as
        // small as its distance asks already: most of them, and none is cut)
        let (mut nearest, mut furthest) = (f64::INFINITY, 0.0f64);
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for c in &polygon {
            furthest = furthest.max(c[0].abs()).max(c[1].abs());
            for a in 0..2 {
                lo[a] = lo[a].min(c[a]);
                hi[a] = hi[a].max(c[a]);
            }
        }
        for a in 0..2 {
            // (how far the polygon's box is from the foot along this axis: 0 if it's either side of it)
            let off = lo[a].max(-hi[a]).max(0.0);
            nearest = if nearest.is_finite() { nearest.max(off) } else { off };
        }
        let square = |x: f64| if x <= fine { fine } else { fine * 4f64.powf((x / fine).log(4.0).ceil()) };
        if furthest <= fine || (nearest > 0.0 && square(nearest * (1.0 + 1e-12)) >= furthest && square(nearest * (1.0 + 1e-12)) / 4.0 <= nearest) {
            keep(polygon);
            return;
        }
        keep(within(&polygon, &[(0, 1.0, fine), (0, -1.0, fine), (1, 1.0, fine), (1, -1.0, fine)]));
        let mut inner = fine;
        while inner < half {
            let outer = 4.0 * inner;
            keep(within(&polygon, &[(0, -1.0, -inner), (0, 1.0, outer), (1, 1.0, outer), (1, -1.0, outer)]));
            keep(within(&polygon, &[(0, 1.0, -inner), (0, -1.0, outer), (1, 1.0, outer), (1, -1.0, outer)]));
            keep(within(&polygon, &[(0, 1.0, inner), (0, -1.0, inner), (1, -1.0, -inner), (1, 1.0, outer)]));
            keep(within(&polygon, &[(0, 1.0, inner), (0, -1.0, inner), (1, 1.0, -inner), (1, -1.0, outer)]));
            inner = outer;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ground_of(base: (i64, i64), foot: [f64; 2], levels: i64) -> Ground {
        Ground {
            face: 0,
            sides: 4,
            base: (IBig::from(base.0), IBig::from(base.1)),
            foot,
            // (the base at 10, 20, half a unit a step each way)
            place: [10.0 + 0.5 * foot[0], 20.0 + 0.5 * foot[1], 0.0],
            eu: [0.5, 0.0, 0.0],
            ev: [0.0, 0.5, 0.0],
            bend: 0.0,
            levels,
            n: IBig::from(2).pow(levels as usize),
            k: 2,
            open: [false; 4],
        }
    }

    #[test]
    fn a_levels_lattice_point_is_the_one_nearest_the_foot() {
        // The world's level 10 (1024 steps across); the base 300, 517 with the foot 0.3 and -0.2 steps on
        let ground = ground_of((300, 517), [0.3, -0.2], 10);
        for d in 4..=14 {
            let found = ground.level(d);
            let cell = 2f64.powi((10 - d) as i32);
            // The foot in steps from the face's corner, and the level's point nearest it
            let foot = [300.3, 516.8];
            let nearest = foot.map(|x: f64| (x / cell).round() * cell);
            let wanted = [10.0 + 0.5 * (nearest[0] - 300.0), 20.0 + 0.5 * (nearest[1] - 517.0), 0.0];
            for c in 0..3 {
                assert!((found.origin[c] - wanted[c]).abs() < 1e-12, "level {d}: its point {:?}, not {wanted:?}", found.origin);
            }
            assert_eq!(found.eu, [0.5 * cell, 0.0, 0.0], "level {d}: a cell's side");
            for c in 0..2 {
                assert!((found.foot[c] - (foot[c] - nearest[c]) / cell).abs() < 1e-12 && found.foot[c].abs() <= 0.5, "level {d}: the foot in the cell");
            }
            // The nearest side: the face's u = 0 side, or v = all of it
            let room = (nearest[0] / cell).min((1024.0 - nearest[1]) / cell).min(nearest[1] / cell).min((1024.0 - nearest[0]) / cell);
            assert!((found.room - room).abs() < 1e-9, "level {d}: {} cells to a side, not {room}", found.room);
        }
    }

    #[test]
    fn the_face_across_a_near_side_is_a_ground_of_its_own() {
        // Two unit squares side by side in one plane, 1024 steps across each; the drone over the first, 3.7 steps
        // from the side they share
        let positions = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0], [2.0, 1.0, 0.0]];
        let faces = vec![vec![0, 1, 4, 3], vec![1, 2, 5, 4]];
        let flat = crate::chart::Bilinear::new(&positions, &faces).unwrap();
        let mesh = Mesh::new(faces, flat.sigma_lo.clone(), flat.sigma_hi.clone(), vec![0.0; 2]).unwrap();
        let chart = Chart::Flat(&flat);
        let n = IBig::from(1024);
        let world = World::new(n.clone(), 1.0, 0, IBig::from(512), IBig::from(512));
        let base = (IBig::from(1020), IBig::from(500));
        let base_offset = world.offset(&chart, 0, &base.0, &base.1).unwrap();
        let below = Below {
            face: 0,
            base,
            d: [0.3, 0.2],
            base_offset,
            foot: [base_offset[0] + 0.3, base_offset[1] + 0.2, base_offset[2]],
            normal: Some([0.0, 0.0, 1.0]),
            height: 5.0,
        };
        // (far from every side as the reach has it: the one ground, no side of it open but the rim's)
        let alone = grounds(&mesh, &chart, &world, 10, 2, &below, 2.0).unwrap();
        assert!(alone.len() == 1 && alone[0].open == [true, false, true, true], "{:?}", alone[0].open);
        assert_eq!(alone[0].level(8).room, 1.0, "a cell of 4 steps from the shared side");
        let found = grounds(&mesh, &chart, &world, 10, 2, &below, 10.0).unwrap();
        assert_eq!(found.iter().map(|ground| ground.face).collect::<Vec<_>>(), [0, 1]);
        assert!(found.iter().all(|ground| ground.open == [true; 4]), "every side the other face's or the rim");
        // The second's base is the shared side's point nearest the foot, and the foot is off it, 3.7 steps before
        assert_eq!(found[1].base, (IBig::from(0), IBig::from(500)));
        assert!((found[1].foot[0] + 3.7).abs() < 1e-9 && (found[1].foot[1] - 0.2).abs() < 1e-9, "{:?}", found[1].foot);
        // In one plane the two lattices are one: the same point, the side a cell from it, on and off the face
        let (here, there) = (found[0].level(8), found[1].level(8));
        for c in 0..3 {
            assert!((here.origin[c] - there.origin[c]).abs() < 1e-9, "{:?} and {:?}", here.origin, there.origin);
        }
        assert!((here.sides[1] - 1.0).abs() < 1e-9 && (there.sides[3] + 1.0).abs() < 1e-9, "{:?} and {:?}", here.sides, there.sides);
        assert!(here.room.is_infinite() && there.room.is_infinite());
        // A foot on the shared side, three steps from the next side along: that side's nearest point is the corner,
        // and the face across the shared side is framed at the shared side's point all the same
        let base = (IBig::from(1024), IBig::from(3));
        let base_offset = world.offset(&chart, 0, &base.0, &base.1).unwrap();
        let on_side = Below { face: 0, base, d: [0.0, 0.2], base_offset, foot: [base_offset[0], base_offset[1] + 0.2, base_offset[2]], normal: Some([0.0, 0.0, 1.0]), height: 5.0 };
        let found = grounds(&mesh, &chart, &world, 10, 2, &on_side, 10.0).unwrap();
        assert_eq!(found.iter().map(|ground| ground.face).collect::<Vec<_>>(), [0, 1]);
        assert_eq!(found[1].base, (IBig::from(0), IBig::from(3)));
    }

    #[test]
    fn a_coarse_levels_bars_are_cut_to_the_face() {
        // A cell that's all one bar; the box 0.05 each way round the foot, and the face's second side 0.02 on
        let polygons = [0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0];
        let bars = crate::bars::Bars { kind: 0, mirror: false, polygons: &polygons, counts: &[4], codes: &[0], width: 4, span: 1.0, probe: &[] };
        let found = near([0.3, 0.1], 0.05, 0.0, &[bars], None, false, Some(&[9.0, 0.02, 9.0, 9.0]));
        assert!((found.inside - 0.07 * 0.1).abs() < 1e-12 && found.cover && found.sizes == [4], "{found:?}");
        assert!(found.corners.iter().all(|c| c[0] <= 0.02 + 1e-12 && c[0] >= -0.05 - 1e-12));
        // (a triangle's long side: what's left is the box's corner under it)
        let bars = crate::bars::Bars { kind: 0, mirror: false, polygons: &polygons, counts: &[4], codes: &[0], width: 4, span: 1.0, probe: &[] };
        let found = near([0.3, 0.1], 0.05, 0.0, &[bars], None, true, Some(&[9.0, 0.0, 9.0, f64::INFINITY]));
        assert!((found.inside - 0.005).abs() < 1e-12 && found.cover && found.sizes == [3], "{found:?}");
        // (and the face nowhere in the box: nothing)
        let bars = crate::bars::Bars { kind: 0, mirror: false, polygons: &polygons, counts: &[4], codes: &[0], width: 4, span: 1.0, probe: &[] };
        let found = near([0.3, 0.1], 0.05, 0.0, &[bars], None, false, Some(&[9.0, -0.2, 9.0, 9.0]));
        assert!(found.inside == 0.0 && found.sizes.is_empty() && !found.cover);
    }

    #[test]
    fn a_coarse_levels_bars_cut_to_the_box_round_the_foot() {
        // A cell with one bar along its lower side (a quarter of it high), and the foot 0.3 and 0.1 from the point
        let polygons = [0.0, 0.0, 1.0, 0.0, 1.0, 0.25, 0.0, 0.25];
        let bars = crate::bars::Bars { kind: 0, mirror: false, polygons: &polygons, counts: &[4], codes: &[0], width: 4, span: 1.0, probe: &[] };
        let found = near([0.3, 0.1], 0.05, 0.0, &[bars], None, false, None);
        // (the box is inside the bar: the box itself, and it holds the view)
        assert!(found.cover && found.sizes == [4]);
        for corner in &found.corners {
            assert!((corner[0].abs() - 0.05).abs() < 1e-12 && (corner[1].abs() - 0.05).abs() < 1e-12, "{corner:?}");
        }
        // A box across the bar's upper side: cut there, and the cell under it gives its own bar's part, none
        let bars = crate::bars::Bars { kind: 0, mirror: false, polygons: &polygons, counts: &[4], codes: &[0], width: 4, span: 1.0, probe: &[] };
        let found = near([0.3, 0.2], 0.1, 0.0, &[bars], None, false, None);
        assert!(!found.cover && found.sizes == [4]);
        let top = found.corners.iter().map(|c| c[1]).fold(f64::NEG_INFINITY, f64::max);
        assert!((top - 0.05).abs() < 1e-12, "the bar's side is 0.05 over the foot: {top}");
        // The foot by the point itself: the bars of the cells round it, each its own part
        let bars = crate::bars::Bars { kind: 0, mirror: false, polygons: &polygons, counts: &[4], codes: &[0], width: 4, span: 1.0, probe: &[] };
        let found = near([0.0, 0.0], 0.1, 0.0, &[bars], None, false, None);
        assert_eq!(found.sizes, [4, 4], "the two cells over the point's line: {found:?}");
        // Cut at the squares round the foot: the same area in more pieces, none wider than its distance allows
        let bars = crate::bars::Bars { kind: 0, mirror: false, polygons: &polygons, counts: &[4], codes: &[0], width: 4, span: 1.0, probe: &[] };
        let whole = near([0.3, 0.1], 0.08, 0.0, &[bars], None, false, None);
        let bars = crate::bars::Bars { kind: 0, mirror: false, polygons: &polygons, counts: &[4], codes: &[0], width: 4, span: 1.0, probe: &[] };
        let split = near([0.3, 0.1], 0.08, 0.005, &[bars], None, false, None);
        let area = |found: &Near| {
            let (mut sum, mut at) = (0.0, 0);
            for &size in &found.sizes {
                let c = &found.corners[at..at + size];
                sum += (0..size).map(|k| c[k][0] * c[(k + 1) % size][1] - c[(k + 1) % size][0] * c[k][1]).sum::<f64>().abs() / 2.0;
                at += size;
            }
            sum
        };
        assert!(split.cover && split.sizes.len() == 1 + 4 * 2 && (area(&split) - area(&whole)).abs() < 1e-12, "{:?} pieces, area {} of {}", split.sizes.len(), area(&split), area(&whole));
        // split(): the same area in parts no more than a step across
        let bar = [[-0.3, 0.1], [1.2, 0.1], [1.2, 0.35], [-0.3, 0.6]];
        let parts = super::split(&bar, 0.25);
        let size = |c: &[[f64; 2]]| (0..c.len()).map(|k| c[k][0] * c[(k + 1) % c.len()][1] - c[(k + 1) % c.len()][0] * c[k][1]).sum::<f64>().abs() / 2.0;
        assert!((parts.iter().map(|part| size(part)).sum::<f64>() - size(&bar)).abs() < 1e-12, "{parts:?}");
        for part in &parts {
            for axis in 0..2 {
                let (lo, hi) = part.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p[axis]), hi.max(p[axis])));
                assert!(hi - lo <= 0.25 + 1e-12, "{part:?}");
            }
        }
        assert_eq!(super::split(&bar, 4.0).len(), 2, "a bar over one line is two parts");
        let mut at = 0;
        for &size in &split.sizes {
            let c = &split.corners[at..at + size];
            at += size;
            let nearest = c.iter().map(|p| p[0].abs().max(p[1].abs())).fold(f64::INFINITY, f64::min);
            let widest = c.iter().flat_map(|p| c.iter().map(move |q| (p[0] - q[0]).abs().max((p[1] - q[1]).abs()))).fold(0.0, f64::max);
            assert!(widest <= 8.0 * nearest.max(0.005) + 1e-12, "a piece {widest} across, {nearest} from the foot");
        }
    }

    #[test]
    fn the_levels_lattices_nest_far_past_a_floats_digits() {
        // A world 300 levels deep: the base's numbers have 90 digits, and each level's point is a point of the next
        let levels = 300;
        let base = IBig::from(3).pow(180) % IBig::from(2).pow(levels as usize);
        let mut ground = ground_of((0, 0), [0.37, 0.12], levels);
        ground.base = (base.clone(), &base / IBig::from(7));
        let mut finer: Option<Lattice> = None;
        for d in (280..=310).rev() {
            let found = ground.level(d);
            assert!(found.foot[0].abs() <= 0.5 && found.foot[1].abs() <= 0.5, "level {d}: the foot {:?} cells off", found.foot);
            assert!(found.room > 1e9, "level {d}: {} cells to a side", found.room);
            if let Some(next) = finer {
                // The finer level's point is a whole number of half cells of this one from its point
                for (side, c) in [(found.eu, 0), (found.ev, 1)] {
                    let apart = (next.origin[c] - found.origin[c]) / (0.5 * side[c]);
                    assert!((apart - apart.round()).abs() < 1e-9, "levels {d} and {}: {apart} half cells apart", d + 1);
                }
            }
            finer = Some(found);
        }
    }
}
