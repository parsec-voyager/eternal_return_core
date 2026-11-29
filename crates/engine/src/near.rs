//! A level's corners and edges near a point: what a substitution map's frames stand on (a post on each corner of
//! its tiles, a beam along each of their edges).
//!
//! A level's tiles ([`crate::level::Tiles`]) each list their corners, so a corner has many copies: one from every
//! tile round it, and across a mesh edge, from tiles of both faces, each in its own face's frame. Which copies are
//! one corner is decided in whole numbers:
//! - On a rhomb mesh ([`Rhombs`]: Penrose's, a tile a half rhomb, its legs the rhombs' edges), a corner inside a
//!   face is its ring point from the face's root; one on a face's side is the mesh's edge and how far along it is
//!   (as `P + Q phi`, which the matching rule makes the same from both faces), and one at a mesh corner is the
//!   mesh's vertex. Which side a corner is on is whole-number work too: the ideal rhomb's sides are lines whose
//!   points have `Im(zeta^a z)` fixed.
//! - On a girih mesh ([`Girih`]: any rule whose tiles are cut to their faces), faces whose frames agree are one
//!   group with one frame; a corner is its ring point in its group's frame, and one past its group's edge is the
//!   next group's, through the gluing there.
//!
//! Each corner's first neighbor (a post's x axis) is picked exactly too, the least of its edges' directions in its
//! home face, so a level built again round another point turns no post. Places, normals and slopes are floats, from
//! the copy that holds the corner.

use crate::chart::{Bilinear, Chart, V3};
use crate::keep::{BadLevel, Ctx, Frames, Level, World, bad_of, sides_from};
use crate::smooth::Stop;
use crate::numbers::{Element, ring_im, ring_re2};
use crate::rule::Rule;
use dashu::integer::IBig;
use std::cmp::Ordering;
use crate::hash::{Map, map_with};
use std::collections::{BTreeMap, HashMap};

/// Whole numbers of a level's sides are worked with in int64 while they're under this (deep levels' are far
/// bigger: their corners on a face's side go one at a time).
pub const FIT: i64 = 1 << 60;
/// A corner within this many of its tiles' edges of its face counts as on it.
pub const ON_SIDE: f64 = 1e-6;
/// A corner's faces' normals cancel when their sum is shorter than this a face: it takes its first face's then.
pub const NORMALS_CANCEL: f64 = 1e-6;

const VERTEX: i64 = 0;
const EDGE: i64 = 1;

/// A rhomb mesh as its level's corners need it. Tiles' tables are by pose: `(kind * n + rot) * 2 + mirror`.
#[derive(Debug, Clone)]
pub struct Rhombs {
    /// Each pose's corners A, B, C as ring coefficients
    pub corners: Vec<[[i64; 4]; 3]>,
    /// Each pose's legs AB and AC's directions, powers of zeta
    pub legs: Vec<[i64; 2]>,
    /// Each face's sides' mesh edges, and whether each runs from its edge's smaller vertex
    pub side_edge: Vec<[i64; 4]>,
    pub side_forward: Vec<[bool; 4]>,
    /// Each mesh edge's vertices, and the lowest numbered face on each edge and vertex
    pub edges: Vec<[i64; 2]>,
    pub edge_home: Vec<i64>,
    pub vertex_home: Vec<i64>,
    /// Each face's A' direction: zeta^4 for a thin rhomb, zeta^2 for a thick one
    pub k2: Vec<i64>,
    /// Whether corners on a face's side are worked out in int64 where their numbers fit ([`FIT`]). Without it they
    /// all go one at a time in whole numbers of any size, as a deep level's do near a mesh edge (and are numbered
    /// as they're met, not in their keys' order): for testing that way on shallow levels
    pub quick: bool,
}

/// A girih mesh as its level's corners need it. Tiles' tables are by pose, as [`Rhombs`]'.
#[derive(Debug, Clone)]
pub struct Girih {
    /// The most corners a tile has
    pub width: usize,
    /// Each pose's corners as ring coefficients (`width` of them, the last repeated), and each side's direction
    /// (corner i to i + 1, a power of zeta; -1 for a side that isn't one of the tiling's edges)
    pub corners: Vec<Vec<[i64; 4]>>,
    pub directions: Vec<Vec<i64>>,
    /// Each kind's corner count
    pub count: Vec<usize>,
    /// Each face's group (faces in one frame), its frame's turn there and its first corner's label
    pub group: Vec<i64>,
    pub turn: Vec<i64>,
    pub label: Vec<Element>,
    /// The gluings between groups: (face, side) to (the face across, the turn k, the shift c): z -> zeta^k z + c
    pub crossing: HashMap<(i64, usize), (i64, i64, Element)>,
    /// Faces with a side on a gluing, and each face's side count
    pub glued: Vec<bool>,
    pub sides: Vec<usize>,
}

/// Which kind of mesh a map's is.
#[derive(Debug, Clone)]
pub enum Mesh {
    Rhombs(Rhombs),
    Girih(Girih),
}

/// A level's corners and edges near a point.
#[derive(Debug, Clone, PartialEq)]
pub struct Near {
    /// Each corner's map place, normal and slope (the tangent of its steepest face's tilt from its normal)
    pub places: Vec<V3>,
    pub normals: Vec<V3>,
    pub slopes: Vec<f64>,
    /// How to place each exactly: a face it's on and its ring point there, from the face's root
    pub copy_face: Vec<i64>,
    pub copy_rel: Vec<[i64; 4]>,
    /// Each corner's home face
    pub home: Vec<i64>,
    /// The edges, each once (pairs of corners, the lower first)
    pub edges: Vec<[i64; 2]>,
    /// Each corner's neighbors, `width` a corner, -1 for none; the first one picked exactly
    pub neighbors: Vec<i64>,
    pub width: usize,
    /// The roots placed on the way (their faces)
    pub placed: Vec<i64>,
}


fn norm3(a: V3) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// Floats in order, those that aren't numbers last (as numpy sorts them).
fn float_order(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or_else(|| a.is_nan().cmp(&b.is_nan()))
}

fn fits(value: &IBig) -> bool {
    let limit = IBig::from(FIT);
    value < &limit && value > &-limit
}

fn small(value: &IBig) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn element_of(c: &[i64; 4]) -> Element {
    [IBig::from(c[0]), IBig::from(c[1]), IBig::from(c[2]), IBig::from(c[3])]
}

/// zeta^a times a ring element, for small coefficients: `z zeta^a = z @ table`.
fn turn_table(rule: &Rule, a: i64) -> [[i64; 4]; 4] {
    [0, 1, 2, 3].map(|j| rule.ring.power(a + j).map(|c| small(&c)))
}

fn turned(z: &[i64; 4], table: &[[i64; 4]; 4]) -> [i64; 4] {
    [0, 1, 2, 3].map(|l| (0..4).fold(0i64, |sum, j| sum.wrapping_add(z[j].wrapping_mul(table[j][l]))))
}

/// The distinct rows among `rows` (whole-number keys), in order: each row's distinct one's number, and each distinct
/// one's first row.
fn distinct<K: Ord + Clone + std::hash::Hash>(keys: &[K]) -> (Vec<usize>, Vec<usize>) {
    // Each key's first row by a hash, then only the distinct keys sorted (a corner's three or four copies sorted
    // with it were a third of a smooth map's corner finding)
    let mut seen: Map<&K, usize> = map_with(keys.len());
    let mut firsts: Vec<usize> = Vec::new();
    let provisional: Vec<usize> = keys
        .iter()
        .enumerate()
        .map(|(row, key)| {
            *seen.entry(key).or_insert_with(|| {
                firsts.push(row);
                firsts.len() - 1
            })
        })
        .collect();
    let mut order: Vec<usize> = (0..firsts.len()).collect();
    order.sort_unstable_by(|&a, &b| keys[firsts[a]].cmp(&keys[firsts[b]]));
    let mut rank = vec![0usize; firsts.len()];
    for (r, &p) in order.iter().enumerate() {
        rank[p] = r;
    }
    let number = provisional.iter().map(|&p| rank[p]).collect();
    let first = order.iter().map(|&p| firsts[p]).collect();
    (number, first)
}

/// What every copy of a corner carries: its face, its ring point from the face's root, its map place and the
/// surface's normal there as its face has it.
struct Copies {
    face: Vec<i64>,
    rel: Vec<[i64; 4]>,
    ideal: Vec<[f64; 2]>,
    place: Vec<V3>,
    normal: Vec<V3>,
}

/// Where the copies' places and normals come from: the map's chart here (a flat one), or given (a smooth chart's,
/// worked out by whoever has it: every copy's, in the copies' order).
enum Source<'a> {
    Chart(&'a Ctx<'a>, &'a BTreeMap<i64, (V3, f64, f64)>),
    Given(&'a [V3], &'a [V3]),
}

impl Copies {
    fn new(rule: &Rule, level: &Level, source: &Source, face: Vec<i64>, rel: Vec<[i64; 4]>) -> Result<Copies, Stop> {
        let (bx, by) = (rule.basis_x, rule.basis_y);
        let dot = |c: &[i64; 4], b: &[f64; 4]| c[0] as f64 * b[0] + c[1] as f64 * b[1] + c[2] as f64 * b[2] + c[3] as f64 * b[3];
        let ideal: Vec<[f64; 2]> = rel.iter().map(|c| [dot(c, &bx), dot(c, &by)]).collect();
        let (ctx, params) = match source {
            Source::Chart(ctx, params) => (ctx, params),
            Source::Given(places, normals) => {
                if places.len() != face.len() || normals.len() != face.len() {
                    return Err(Stop::Bad(format!("{} corners' copies, {} places and {} normals given", face.len(), places.len(), normals.len())));
                }
                return Ok(Copies { face, rel, ideal, place: places.to_vec(), normal: normals.to_vec() });
            }
        };
        // A corner is three or four tiles' copies of one ring point from one face's root, so one place and one
        // normal: each worked out once, for the first of its copies (every copy's own were three times the chart's
        // work, a smooth chart's tree walks the most of it), and handed to them all
        let mut first: Map<(i64, [i64; 4]), usize> = map_with(face.len());
        let mut own = Vec::new();
        let copy_of: Vec<usize> = (0..face.len())
            .map(|c| {
                *first.entry((face[c], rel[c])).or_insert_with(|| {
                    own.push(c);
                    own.len() - 1
                })
            })
            .collect();
        // Their places, and normals at their (u, v), kept on their faces (a smooth chart's moved off its
        // extraordinary corners), each from the chart in one walk
        let own_face: Vec<i64> = own.iter().map(|&c| face[c]).collect();
        let own_ideal: Vec<[f64; 2]> = own.iter().map(|&c| ideal[c]).collect();
        let places = ctx.map_points(level, &own_face, params, &own_ideal)?;
        let (mut u, mut v) = (Vec::with_capacity(own.len()), Vec::with_capacity(own.len()));
        for (i, &f) in own_face.iter().enumerate() {
            let at = params[&f];
            let fi = f as usize;
            let dv = own_ideal[i][1] / ctx.frames.ev_y[fi];
            let du = own_ideal[i][0] - dv * ctx.frames.ev_x[fi];
            u.push((at.1 + ctx.small * du).clamp(0.0, 1.0));
            v.push((at.2 + ctx.small * dv).clamp(0.0, 1.0));
        }
        let normals = ctx.chart.normals(&own_face, &u, &v)?;
        let place = copy_of.iter().map(|&i| places[i]).collect();
        let normal = copy_of.iter().map(|&i| normals[i]).collect();
        Ok(Copies { face, rel, ideal, place, normal })
    }
}

/// A Near's normals, slopes, edges and neighbors from its corners' copies (`vertex_of`: each copy's corner, -1 for
/// none) and its tiles' edges (`legs`: pairs of corners, each one's direction from its first, a power of zeta in its
/// face's frame). Normals and slopes: each face a corner is on once. A corner's first neighbor is along the least of
/// its edges' directions among its home face's (or, with `group`, among the faces in its home's group).
#[allow(clippy::too_many_arguments)]
fn finish(
    out: &mut Near, n: i64, vertex_of: &[i64], copies: &Copies, legs: &[[i64; 2]], directions: &[i64], leg_faces: &[i64],
    group: Option<&[i64]>,
) {
    let count = out.home.len();
    // Each (corner, face) once, in order: the first copy of each
    let held: Vec<usize> = (0..vertex_of.len()).filter(|&c| vertex_of[c] >= 0).collect();
    let pair_keys: Vec<(i64, i64)> = held.iter().map(|&c| (vertex_of[c], copies.face[c])).collect();
    let (_number, first) = distinct(&pair_keys);
    let pairs: Vec<(usize, V3)> = first.iter().map(|&i| (vertex_of[held[i]] as usize, copies.normal[held[i]])).collect();
    let mut total = vec![[0.0f64; 3]; count];
    let mut faces_on = vec![0usize; count];
    let mut first_normal: Vec<Option<V3>> = vec![None; count];
    for &(v, normal) in &pairs {
        for k in 0..3 {
            total[v][k] += normal[k];
        }
        faces_on[v] += 1;
        first_normal[v].get_or_insert(normal);
    }
    out.normals = (0..count)
        .map(|v| {
            let length = norm3(total[v]);
            if length > NORMALS_CANCEL * faces_on[v] as f64 {
                let over = length.max(1e-300);
                [total[v][0] / over, total[v][1] / over, total[v][2] / over]
            } else {
                first_normal[v].unwrap_or([0.0; 3])
            }
        })
        .collect();
    out.slopes = vec![0.0; count];
    for &(v, normal) in &pairs {
        let c = out.normals[v][0] * normal[0] + out.normals[v][1] * normal[1] + out.normals[v][2] * normal[2];
        let tilt = if faces_on[v] > 1 { (1.0 - c * c).max(0.0).sqrt() / c.max(0.2) } else { 0.0 };
        let now = out.slopes[v];
        out.slopes[v] = if tilt.is_nan() || now.is_nan() { f64::NAN } else { now.max(tilt) };
    }
    // Edges, each once
    let sorted: Vec<[i64; 2]> = legs.iter().map(|l| [l[0].min(l[1]), l[0].max(l[1])]).collect();
    let (_number, first) = distinct(&sorted);
    out.edges = first.iter().map(|&i| sorted[i]).collect();
    // Each corner's first neighbor: along the least of the directions (zeta^k, from it) of its edges in its home face
    // (each leg from either end: its tail, whether it's away from the tail's home, its direction, its place in the
    // list, its head; in that order)
    let away = |tail: i64, face: i64| -> bool {
        let home = out.home[tail as usize];
        match group {
            None => face != home,
            Some(group) => group[face as usize] != group[home as usize],
        }
    };
    // (each corner's least (away, direction, which leg end) in one pass: what sorting them all and taking each
    // corner's first gave)
    let legs_count = legs.len();
    let mut least: Vec<Option<(bool, i64, usize, i64)>> = vec![None; count];
    let mut offer = |tail: i64, candidate: (bool, i64, usize, i64)| {
        let slot = &mut least[tail as usize];
        if slot.is_none_or(|now| candidate < now) {
            *slot = Some(candidate);
        }
    };
    for (i, leg) in legs.iter().enumerate() {
        offer(leg[0], (away(leg[0], leg_faces[i]), directions[i], i, leg[1]));
    }
    for (i, leg) in legs.iter().enumerate() {
        offer(leg[1], (away(leg[1], leg_faces[i]), (directions[i] + n / 2).rem_euclid(n), legs_count + i, leg[0]));
    }
    let first_neighbor: Vec<i64> = least.iter().map(|found| found.map_or(-1, |(_, _, _, head)| head)).collect();
    // Every neighbor from the edges, the first one first, then by number: each corner's row, its ends gathered by
    // corner and each corner's few sorted
    let mut starts = vec![0usize; count + 1];
    for e in &out.edges {
        starts[e[0] as usize + 1] += 1;
        starts[e[1] as usize + 1] += 1;
    }
    for c in 0..count {
        starts[c + 1] += starts[c];
    }
    let mut filled = starts.clone();
    let mut heads = vec![0i64; starts[count]];
    for e in &out.edges {
        for (tail, head) in [(e[0], e[1]), (e[1], e[0])] {
            heads[filled[tail as usize]] = head;
            filled[tail as usize] += 1;
        }
    }
    for c in 0..count {
        heads[starts[c]..starts[c + 1]].sort_unstable_by_key(|&head| (head != first_neighbor[c], head));
    }
    out.width = (0..count).map(|c| starts[c + 1] - starts[c]).max().unwrap_or(0).max(1);
    out.neighbors = vec![-1; count * out.width];
    for c in 0..count {
        for (rank, &head) in heads[starts[c]..starts[c + 1]].iter().enumerate() {
            out.neighbors[c * out.width + rank] = head;
        }
    }
}

/// A face's sides at a level, for corners given from its root: for each side (corner s to s + 1, the loop being B,
/// A, C, A'), a corner `root + rel` is on it when `Im(zeta^a rel)` is the target (a: 0 or -k2); and how far along
/// such a corner is: `2 t = sign 2 Re(zeta^a rel) + base`.
struct FaceSides {
    bases: [(IBig, IBig); 4],
    /// The targets, and the bases again, in int64 (where they fit: valid, quick)
    targets_small: [[i64; 2]; 4],
    bases_small: [[i64; 2]; 4],
    /// Which sides' targets, and bases too, fit int64
    valid: [bool; 4],
    quick: [bool; 4],
}

const SIGNS: [i64; 4] = [1, 1, -1, -1];

fn face_sides(rule: &Rule, k2: i64, root: &Element, length: &Element, length2: &(IBig, IBig), quick: bool) -> FaceSides {
    let ring = &rule.ring;
    let zero: Element = [IBig::ZERO, IBig::ZERO, IBig::ZERO, IBig::ZERO];
    let turns = [0, -k2, 0, -k2];
    let constants = [zero.clone(), ring.rot(length, -k2), ring.rot(length, k2), zero];
    let targets = [0, 1, 2, 3].map(|s| {
        let (kp, kq) = ring_im(&constants[s]);
        let (rp, rq) = ring_im(&ring.rot(root, turns[s]));
        (kp - rp, kq - rq)
    });
    let r0 = ring_re2(root);
    let rk = ring_re2(&ring.rot(root, -k2));
    let far2 = ring_re2(&ring.add(length, &ring.rot(length, k2)));
    // Side 1 starts at A = L, which turned by zeta^-k2 is L zeta^-k2 (a side's start is where 2 t is 0)
    let a2 = ring_re2(&ring.rot(length, -k2));
    let bases = [
        r0.clone(),
        (&rk.0 - &a2.0, &rk.1 - &a2.1),
        (&far2.0 - &r0.0, &far2.1 - &r0.1),
        (&length2.0 - &rk.0, &length2.1 - &rk.1),
    ];
    let valid = [0, 1, 2, 3].map(|s| fits(&targets[s].0) && fits(&targets[s].1));
    let long = quick && fits(&length2.0) && fits(&length2.1);
    let quick = [0, 1, 2, 3].map(|s| valid[s] && long && fits(&bases[s].0) && fits(&bases[s].1));
    let targets_small = [0, 1, 2, 3].map(|s| [small(&targets[s].0), small(&targets[s].1)]);
    let bases_small = [0, 1, 2, 3].map(|s| [small(&bases[s].0), small(&bases[s].1)]);
    FaceSides { bases, targets_small, bases_small, valid, quick }
}

/// A rhomb mesh's corners and edges: each half's corners A, B, C and its legs AB and AC, the rhombs' edges (its base
/// BC is the rhomb's inside).
fn rhombs_near(rule: &Rule, mesh: &Rhombs, level: &Level, source: &Source, rows: &[usize]) -> Result<Near, Stop> {
    let tiles = level.tiles;
    let n = rule.ring.n as i64;
    let pose = |t: usize| (tiles.kind[t] as usize * n as usize + tiles.rot[t] as usize) * 2 + tiles.mirror[t] as usize;
    let coef = |t: usize| [tiles.coef[4 * t], tiles.coef[4 * t + 1], tiles.coef[4 * t + 2], tiles.coef[4 * t + 3]];
    let mut fu = Vec::with_capacity(3 * rows.len());
    let mut rel = Vec::with_capacity(3 * rows.len());
    for &t in rows {
        let (own, corners) = (coef(t), mesh.corners.get(pose(t)).ok_or_else(|| Stop::Bad("a tile the mesh's table hasn't".into()))?);
        for corner in corners {
            fu.push(tiles.face[t]);
            rel.push([0, 1, 2, 3].map(|j| own[j].wrapping_add(corner[j])));
        }
    }
    let copies = Copies::new(rule, level, source, fu, rel)?;
    let total = copies.face.len();
    // Which corners are on a face's side, exactly: Im(zeta^a rel) at the side's target
    let length = rule.power(level.d);
    if length.shift != 0 {
        return Err(Stop::Bad(format!("level {} has no whole power of the loop factor", level.d)));
    }
    let length2 = ring_re2(&length.c);
    let long = [small(&length2.0), small(&length2.1)];
    let mut sides: BTreeMap<i64, FaceSides> = BTreeMap::new();
    for &f in &copies.face {
        if !sides.contains_key(&f) {
            let k2 = *mesh.k2.get(f as usize).ok_or_else(|| Stop::Bad(format!("face {f} of the mesh's {}", mesh.k2.len())))?;
            let root = &level.roots.get(&f).ok_or_else(|| Stop::Bad(format!("no root for face {f}")))?.tau;
            sides.insert(f, face_sides(rule, k2, root, &length.c, &length2, mesh.quick));
        }
    }
    let tables: BTreeMap<i64, [[i64; 4]; 4]> = [2i64, 4].iter().map(|&k2| (k2, turn_table(rule, -k2))).collect();
    let about = |c: usize, s: usize| -> [i64; 4] {
        // The copy's ring point turned as side s wants it
        if s % 2 == 0 { copies.rel[c] } else { turned(&copies.rel[c], &tables[&mesh.k2[copies.face[c] as usize]]) }
    };
    let mut side_of = vec![-1i64; total];
    for c in 0..total {
        let face = &sides[&copies.face[c]];
        let both = [about(c, 0), about(c, 1)];
        for s in 0..4 {
            let z = both[s % 2];
            if face.valid[s] && [z[1], z[2].wrapping_add(z[3])] == face.targets_small[s] {
                side_of[c] = s as i64;
                break;
            }
        }
    }
    // Corners inside their faces, by their face and ring coefficients; the ones on sides by their keys
    let inside: Vec<usize> = (0..total).filter(|&c| side_of[c] < 0).collect();
    let inside_keys: Vec<(i64, [i64; 4])> = inside.iter().map(|&c| (copies.face[c], copies.rel[c])).collect();
    let (number, first) = distinct(&inside_keys);
    let mut vertex_of = vec![-1i64; total];
    for (i, &c) in inside.iter().enumerate() {
        vertex_of[c] = number[i] as i64;
    }
    let mut first_copy: Vec<usize> = first.iter().map(|&i| inside[i]).collect();
    let mut homes: Vec<i64> = first_copy.iter().map(|&c| copies.face[c]).collect();
    let boundary: Vec<usize> = (0..total).filter(|&c| side_of[c] >= 0).collect();
    if !boundary.is_empty() {
        let home_of = |code: i64, id: i64| -> Result<i64, Stop> {
            let table = if code == EDGE { &mesh.edge_home } else { &mesh.vertex_home };
            table.get(id as usize).copied().ok_or_else(|| Stop::Bad(format!("no mesh edge or vertex {id}")))
        };
        // Along their sides in int64, where the numbers fit: 2 t = sign 2 Re(zeta^a rel) + base, from the side's
        // start, then from its mesh edge's smaller vertex
        let mut by_key: Map<(i64, i64, IBig, IBig), i64> = Map::default();
        let quick: Vec<usize> = boundary.iter().copied().filter(|&c| sides[&copies.face[c]].quick[side_of[c] as usize]).collect();
        let mut codes = Vec::with_capacity(quick.len());
        for &c in &quick {
            let (f, s) = (copies.face[c] as usize, side_of[c] as usize);
            let face = &sides[&copies.face[c]];
            let z = about(c, s);
            let re2 = [2i64.wrapping_mul(z[0]).wrapping_sub(z[2]).wrapping_add(z[3]), z[1].wrapping_add(z[2]).wrapping_sub(z[3])];
            let base = face.bases_small[s];
            let mut t = [SIGNS[s].wrapping_mul(re2[0]).wrapping_add(base[0]), SIGNS[s].wrapping_mul(re2[1]).wrapping_add(base[1])];
            let (e, forward) = (mesh.side_edge[f][s], mesh.side_forward[f][s]);
            if !forward {
                t = [long[0].wrapping_sub(t[0]), long[1].wrapping_sub(t[1])];
            }
            let ends = mesh.edges.get(e as usize).ok_or_else(|| Stop::Bad(format!("no mesh edge {e}")))?;
            codes.push(if t == [0, 0] {
                [VERTEX, ends[0], 0, 0]
            } else if t == long {
                [VERTEX, ends[1], 0, 0]
            } else {
                [EDGE, e, t[0], t[1]]
            });
        }
        let (number, first) = distinct(&codes);
        let base = first_copy.len() as i64;
        for &i in &first {
            let code = codes[i];
            by_key.insert((code[0], code[1], IBig::from(code[2]), IBig::from(code[3])), first_copy.len() as i64);
            first_copy.push(quick[i]);
            homes.push(home_of(code[0], code[1])?);
        }
        for (i, &c) in quick.iter().enumerate() {
            vertex_of[c] = base + number[i] as i64;
        }
        // The rest one at a time, in whole numbers of any size (a deep level's, near a mesh edge)
        for &c in &boundary {
            let (f, s) = (copies.face[c] as usize, side_of[c] as usize);
            let face = &sides[&copies.face[c]];
            if face.quick[s] {
                continue;
            }
            let turn = if s % 2 == 0 { 0 } else { -mesh.k2[f] };
            let (p, q) = ring_re2(&rule.ring.rot(&element_of(&copies.rel[c]), turn));
            let mut t = (IBig::from(SIGNS[s]) * p + &face.bases[s].0, IBig::from(SIGNS[s]) * q + &face.bases[s].1);
            let (e, forward) = (mesh.side_edge[f][s], mesh.side_forward[f][s]);
            if !forward {
                t = (&length2.0 - t.0, &length2.1 - t.1);
            }
            let ends = mesh.edges.get(e as usize).ok_or_else(|| Stop::Bad(format!("no mesh edge {e}")))?;
            let key = if t.0 == IBig::ZERO && t.1 == IBig::ZERO {
                (VERTEX, ends[0], IBig::ZERO, IBig::ZERO)
            } else if t == length2 {
                (VERTEX, ends[1], IBig::ZERO, IBig::ZERO)
            } else {
                (EDGE, e, t.0, t.1)
            };
            let row = match by_key.get(&key) {
                Some(&row) => row,
                None => {
                    let row = first_copy.len() as i64;
                    first_copy.push(c);
                    homes.push(home_of(key.0, key.1)?);
                    by_key.insert(key, row);
                    row
                }
            };
            vertex_of[c] = row;
        }
    }
    let mut out = Near {
        places: first_copy.iter().map(|&c| copies.place[c]).collect(),
        normals: Vec::new(),
        slopes: Vec::new(),
        copy_face: first_copy.iter().map(|&c| copies.face[c]).collect(),
        copy_rel: first_copy.iter().map(|&c| copies.rel[c]).collect(),
        home: homes,
        edges: Vec::new(),
        neighbors: Vec::new(),
        width: 1,
        placed: Vec::new(),
    };
    // Edges: each half's legs AB and AC, with their directions in their tiles' faces
    let count = rows.len();
    let mut legs = Vec::with_capacity(2 * count);
    let mut directions = Vec::with_capacity(2 * count);
    let mut leg_faces = Vec::with_capacity(2 * count);
    for leg in 0..2 {
        for (i, &t) in rows.iter().enumerate() {
            legs.push([vertex_of[3 * i], vertex_of[3 * i + 1 + leg]]);
            directions.push(mesh.legs[pose(t)][leg]);
            leg_faces.push(tiles.face[t]);
        }
    }
    finish(&mut out, n, &vertex_of, &copies, &legs, &directions, &leg_faces, None);
    Ok(out)
}

/// A girih mesh's corners and edges: each tile's corners and sides, the tiles cut to their faces. A tile is listed by
/// every face it reaches into, each in its own frame, so a corner has copies: they're one corner by their ring point
/// in their group's frame, placed from the copy whose face holds it, and a corner past its group's edge is the next
/// group's, through the gluing (its own tiles have it too, if they're kept). A corner on a gluing is the lowest
/// group's.
fn pieces_near(rule: &Rule, frames: &Frames, mesh: &Girih, level: &Level, source: &Source, rows: &[usize]) -> Result<Near, Stop> {
    let tiles = level.tiles;
    let ring = &rule.ring;
    let n = ring.n as i64;
    let width = mesh.width;
    let pose = |t: usize| (tiles.kind[t] as usize * n as usize + tiles.rot[t] as usize) * 2 + tiles.mirror[t] as usize;
    let count_of = |t: usize| mesh.count.get(tiles.kind[t] as usize).copied().unwrap_or(0);
    let mut fu = Vec::with_capacity(width * rows.len());
    let mut rel = Vec::with_capacity(width * rows.len());
    let mut real = Vec::with_capacity(width * rows.len());
    for &t in rows {
        let corners = mesh.corners.get(pose(t)).filter(|c| c.len() == width).ok_or_else(|| Stop::Bad("a tile the mesh's table hasn't".into()))?;
        for (i, corner) in corners.iter().enumerate() {
            fu.push(tiles.face[t]);
            rel.push([0, 1, 2, 3].map(|j| tiles.coef[4 * t + j].wrapping_add(corner[j])));
            real.push(i < count_of(t));
        }
    }
    let copies = Copies::new(rule, level, source, fu, rel)?;
    let total = copies.face.len();
    // How far each copy is past each of its face's sides (level units; a triangle's third side twice)
    let grow = rule.power(level.d);
    if grow.shift != 0 {
        return Err(Stop::Bad(format!("level {} has no whole power of the loop factor", level.d)));
    }
    let level_faces: Vec<i64> = {
        let mut found = copies.face.clone();
        found.sort_unstable();
        found.dedup();
        found
    };
    let mut offsets: BTreeMap<i64, [f64; 4]> = BTreeMap::new();
    // Each copy in its group's frame, from a point of that frame near the drone (the first face's root): level d's
    // point Z of face f's frame is zeta^turn Z + labels[0] LAMBDA^d there
    let mut frame_of: BTreeMap<i64, Element> = BTreeMap::new();
    let mut shifts: BTreeMap<i64, [i64; 4]> = BTreeMap::new();
    for &f in &level_faces {
        let fi = f as usize;
        if fi >= mesh.group.len() || fi >= frames.side_normals.len() {
            return Err(Stop::Bad(format!("face {f} of the mesh's {}", mesh.group.len())));
        }
        let root = &level.roots.get(&f).ok_or_else(|| Stop::Bad(format!("no root for face {f}")))?.tau;
        offsets.insert(f, sides_from(rule, frames, f, root, &grow.c)?);
        let z = ring.add(&ring.rot(root, mesh.turn[fi]), &ring.mul(&mesh.label[fi], &grow.c));
        let frame = frame_of.entry(mesh.group[fi]).or_insert_with(|| z.clone());
        let shift = ring.sub(&z, frame);
        if !shift.iter().all(fits) {
            return Err(Stop::Bad(format!("parts_substitution: face {f}'s root is too far from its group's ({})", level.d)));
        }
        shifts.insert(f, shift.map(|c| small(&c)));
    }
    let mut past = Vec::with_capacity(total);
    let mut outside = Vec::with_capacity(total);
    for c in 0..total {
        let (normals, offset) = (&frames.side_normals[copies.face[c] as usize], offsets[&copies.face[c]]);
        let each = [0, 1, 2, 3].map(|s| normals[s][0] * copies.ideal[c][0] + normals[s][1] * copies.ideal[c][1] - offset[s]);
        outside.push(each.iter().fold(f64::NEG_INFINITY, |most, &p| if p.is_nan() || most.is_nan() { f64::NAN } else { most.max(p) }));
        past.push(each);
    }
    let tables: Vec<[[i64; 4]; 4]> = (0..n).map(|a| turn_table(rule, a)).collect();
    let keys: Vec<[i64; 4]> = (0..total)
        .map(|c| {
            let f = copies.face[c];
            let (z, shift) = (turned(&copies.rel[c], &tables[mesh.turn[f as usize].rem_euclid(n) as usize]), shifts[&f]);
            [0, 1, 2, 3].map(|l| z[l].wrapping_add(shift[l]))
        })
        .collect();
    let group = |c: usize| mesh.group[copies.face[c] as usize];
    let real_copies: Vec<usize> = (0..total).filter(|&c| real[c]).collect();
    let corner_keys: Vec<(i64, [i64; 4])> = real_copies.iter().map(|&c| (group(c), keys[c])).collect();
    let (number, first) = distinct(&corner_keys);
    let mut count = first.len();
    let mut corner_of = vec![-1i64; total];
    let mut of_corner: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (i, &c) in real_copies.iter().enumerate() {
        corner_of[c] = number[i] as i64;
        of_corner[number[i]].push(c);
    }
    // Each corner's best copy: the one most inside its face
    let best: Vec<usize> =
        of_corner.iter().map(|list| *list.iter().min_by(|&&a, &&b| float_order(outside[a], outside[b]).then(a.cmp(&b))).unwrap()).collect();
    let mut target: Vec<usize> = (0..count).collect();
    let mut keep = vec![true; count];
    let beyond: Vec<bool> = best.iter().map(|&c| outside[c] > ON_SIDE).collect();
    if mesh.crossing.is_empty() {
        for i in 0..count {
            keep[i] = !beyond[i];
        }
    } else {
        // Corners past a gluing, or on one to a lower group, are the other group's (if it has them here): through the
        // gluing of a side any copy of theirs is on, or past (the nearest past first)
        let by_key: Map<(i64, [i64; 4]), usize> = best.iter().enumerate().map(|(i, &c)| ((group(c), keys[c]), i)).collect();
        for i in 0..count {
            let on_side = outside[best[i]].abs() <= ON_SIDE;
            let glued = of_corner[i].iter().any(|&c| mesh.glued[copies.face[c] as usize]);
            if beyond[i] && !glued {
                keep[i] = false;
            }
            if !((beyond[i] || on_side) && glued) {
                continue;
            }
            let own = group(best[i]);
            let mut candidates = Vec::new();
            for &c in &of_corner[i] {
                let f = copies.face[c];
                for s in 0..mesh.sides[f as usize].min(4) {
                    if let Some(found) = mesh.crossing.get(&(f, s)) {
                        let p = past[c][s];
                        if if beyond[i] { p > -ON_SIDE } else { p.abs() <= ON_SIDE } {
                            candidates.push((p, found));
                        }
                    }
                }
            }
            candidates.sort_by(|a, b| float_order(a.0, b.0));
            let mut moved = false;
            for (_p, (g, k, glue)) in candidates {
                let other_group = mesh.group[*g as usize];
                let Some(frame) = frame_of.get(&other_group) else { continue };
                if !beyond[i] && other_group > own {
                    continue;
                }
                // zeta^k (key + frame) + glue LAMBDA^d - the other frame
                let constant = ring.sub(&ring.add(&ring.rot(&frame_of[&own], *k), &ring.mul(glue, &grow.c)), frame);
                let other = ring.add(&ring.rot(&element_of(&keys[best[i]]), *k), &constant);
                if !other.iter().all(|c| i64::try_from(c).is_ok()) {
                    continue;
                }
                if let Some(&j) = by_key.get(&(other_group, other.map(|c| small(&c)))) {
                    if !beyond[j] {
                        target[i] = j;
                        moved = true;
                        break;
                    }
                }
            }
            if beyond[i] && !moved {
                keep[i] = false;
            }
        }
    }
    // Merged and dropped corners renumbered (a corner where three groups meet may be merged twice over)
    let mut last = target.clone();
    while (0..count).any(|i| last[last[i]] != last[i]) {
        last = (0..count).map(|i| last[last[i]]).collect();
    }
    let alive: Vec<bool> = (0..count).map(|i| keep[i] && last[i] == i).collect();
    let mut numbers = vec![-1i64; count];
    let mut kept = 0i64;
    for i in 0..count {
        if alive[i] {
            numbers[i] = kept;
            kept += 1;
        }
    }
    let vertex_of: Vec<i64> = (0..total)
        .map(|c| if corner_of[c] >= 0 && alive[last[corner_of[c] as usize]] { numbers[last[corner_of[c] as usize]] } else { -1 })
        .collect();
    count = kept as usize;
    // Places from each corner's best copy over all its copies; homes: the lowest face holding it
    let mut first_copy: Vec<Option<usize>> = vec![None; count];
    let mut home = vec![i64::MAX; count];
    let holds: Vec<bool> = (0..total).map(|c| vertex_of[c] >= 0 && outside[c] <= ON_SIDE).collect();
    for c in 0..total {
        if vertex_of[c] < 0 {
            continue;
        }
        let v = vertex_of[c] as usize;
        // (how far outside in whole ON_SIDEs: a corner on a side two faces share is on it from both, to within
        // rounding of 0, which mustn't pick the copy it's placed from: the first of them)
        let steps = |c: usize| (outside[c] / ON_SIDE).round();
        if first_copy[v].is_none_or(|b| float_order(steps(c), steps(b)) == Ordering::Less) {
            first_copy[v] = Some(c);
        }
        if holds[c] {
            home[v] = home[v].min(copies.face[c]);
        }
    }
    let first_copy: Vec<usize> = first_copy.into_iter().map(|c| c.expect("a corner kept has a copy")).collect();
    let copy_face: Vec<i64> = first_copy.iter().map(|&c| copies.face[c]).collect();
    let mut out = Near {
        places: first_copy.iter().map(|&c| copies.place[c]).collect(),
        normals: Vec::new(),
        slopes: Vec::new(),
        copy_rel: first_copy.iter().map(|&c| copies.rel[c]).collect(),
        home: (0..count).map(|v| if home[v] == i64::MAX { copy_face[v] } else { home[v] }).collect(),
        copy_face,
        edges: Vec::new(),
        neighbors: Vec::new(),
        width: 1,
        placed: Vec::new(),
    };
    // Edges: each tile's sides, corner i to i + 1, their directions in their group's frame
    let mut legs = Vec::new();
    let mut directions = Vec::new();
    let mut leg_faces = Vec::new();
    for (i, &t) in rows.iter().enumerate() {
        let (sides, own) = (count_of(t), &mesh.directions[pose(t)]);
        for corner in 0..sides {
            let leg = [vertex_of[i * width + corner], vertex_of[i * width + (corner + 1) % sides]];
            if leg[0] >= 0 && leg[1] >= 0 && own[corner] >= 0 {
                legs.push(leg);
                directions.push((own[corner] + mesh.turn[tiles.face[t] as usize]).rem_euclid(n));
                leg_faces.push(tiles.face[t]);
            }
        }
    }
    let held: Vec<i64> = (0..total).map(|c| if holds[c] { vertex_of[c] } else { -1 }).collect();
    finish(&mut out, n, &held, &copies, &legs, &directions, &leg_faces, Some(&mesh.group));
    Ok(out)
}

/// A level's corners and edges whose tiles come within `reach` of `center` (map units): reach in the level's ideal
/// units (its tiles' edges), as far in map units as the face nearest center stretches them at most, and a tenth
/// more. An infinite reach: every tile the level has. On a smooth chart a call may stop at [`Stop::Need`]: given
/// what it names, it's made again.
#[allow(clippy::too_many_arguments)]
pub fn lattice_near(
    rule: &Rule, chart: &Chart, frames: &Frames, mesh: &Mesh, world: &World, level: &mut Level, center: V3, reach: f64,
) -> Result<Near, Stop> {
    let tiles = level.tiles;
    tiles.validate(rule).map_err(|error| Stop::Bad(error.0))?;
    if level.rel.len() != tiles.len() {
        return Err(Stop::Bad(format!("{} tiles, {} places", tiles.len(), level.rel.len())));
    }
    if let Some(bad) = tiles.face.iter().find(|&&f| f < 0 || f as usize >= chart.len() || f as usize >= frames.ev_y.len()) {
        return Err(Stop::Bad(format!("face {bad} of {}", chart.len())));
    }
    let ctx = Ctx::new(rule, chart, frames, world, level.d);
    // Every face's root placed (the faces of all the level's tiles)
    let mut placed = Vec::new();
    let mut params = BTreeMap::new();
    let mut faces = tiles.face.clone();
    faces.sort_unstable();
    faces.dedup();
    for &f in &faces {
        params.insert(f, ctx.place_root(level, f, &mut placed)?);
    }
    let mut rows: Vec<usize> = (0..tiles.len()).collect();
    if !rows.is_empty() && reach.is_finite() {
        // Every tile's middle, all in one walk of the chart
        let cents: Vec<[f64; 2]> = rows
            .iter()
            .map(|&t| {
                let turn = rule.orient[tiles.rot[t] as usize][tiles.mirror[t] as usize];
                let middle = rule.middles[tiles.kind[t] as usize];
                [
                    level.rel[t][0] + (turn[0][0] * middle[0] + turn[0][1] * middle[1]),
                    level.rel[t][1] + (turn[1][0] * middle[0] + turn[1][1] * middle[1]),
                ]
            })
            .collect();
        let faces_of: Vec<i64> = rows.iter().map(|&t| tiles.face[t]).collect();
        let places = ctx.map_points(level, &faces_of, &params, &cents)?;
        let away: Vec<f64> = places.iter().map(|place| norm3([place[0] - center[0], place[1] - center[1], place[2] - center[2]])).collect();
        // (the nearest: the first that isn't a number, if any, as numpy's argmin has it)
        let nearest = (0..away.len()).find(|&t| away[t].is_nan()).unwrap_or_else(|| (0..away.len()).fold(0, |best, t| if away[t] < away[best] { t } else { best }));
        let stretch = level.scale * frames.sigma_hi[tiles.face[nearest] as usize];
        rows.retain(|&t| {
            let size = level.scale * frames.sigma_hi[tiles.face[t] as usize];
            away[t] - rule.radii[tiles.kind[t] as usize] * size <= 1.1 * reach * stretch
        });
    }
    let level = &*level;
    let source = Source::Chart(&ctx, &params);
    let mut near = match mesh {
        Mesh::Rhombs(mesh) => rhombs_near(rule, mesh, level, &source, &rows)?,
        Mesh::Girih(mesh) => pieces_near(rule, frames, mesh, level, &source, &rows)?,
    };
    near.placed = placed;
    Ok(near)
}

/// The places and normals of the copies of the tiles `rows` of a level as the map's flat chart has them, in the
/// order [`lattice_given`] takes them: what a map with another kind of chart works out its own way.
pub fn copies_placed(
    rule: &Rule, chart: &Bilinear, frames: &Frames, mesh: &Mesh, world: &World, level: &mut Level, rows: &[usize],
) -> Result<(Vec<V3>, Vec<V3>), BadLevel> {
    let tiles = level.tiles;
    tiles.validate(rule).map_err(|error| BadLevel(error.0))?;
    if let Some(bad) = tiles.face.iter().find(|&&f| f < 0 || f as usize >= chart.len() || f as usize >= frames.ev_y.len()) {
        return Err(BadLevel(format!("face {bad} of {}", chart.len())));
    }
    let flat = Chart::Flat(chart);
    let ctx = Ctx::new(rule, &flat, frames, world, level.d);
    let mut params = BTreeMap::new();
    let mut faces = tiles.face.clone();
    faces.sort_unstable();
    faces.dedup();
    for &f in &faces {
        params.insert(f, ctx.place_root(level, f, &mut Vec::new()).map_err(bad_of)?);
    }
    let n = rule.ring.n as usize;
    let mut face = Vec::new();
    let mut rel = Vec::new();
    for &t in rows {
        if t >= tiles.len() {
            return Err(BadLevel(format!("tile {t} of {}", tiles.len())));
        }
        let pose = (tiles.kind[t] as usize * n + tiles.rot[t] as usize) * 2 + tiles.mirror[t] as usize;
        let corners: Vec<[i64; 4]> = match mesh {
            Mesh::Rhombs(mesh) => mesh.corners.get(pose).map(|c| c.to_vec()),
            Mesh::Girih(mesh) => mesh.corners.get(pose).cloned(),
        }
        .ok_or_else(|| BadLevel("a tile the mesh's table hasn't".into()))?;
        for corner in corners {
            face.push(tiles.face[t]);
            rel.push([0, 1, 2, 3].map(|j| tiles.coef[4 * t + j].wrapping_add(corner[j])));
        }
    }
    let copies = Copies::new(rule, level, &Source::Chart(&ctx, &params), face, rel).map_err(bad_of)?;
    Ok((copies.place, copies.normal))
}

/// [`lattice_near`]'s corners and edges of the tiles `rows` of a level, their copies' places and normals given
/// (every corner of every one of those tiles, in the tiles' order: three a half rhomb, a girih mesh's `width` a
/// tile, the padding too): for a map whose chart isn't worked out here (a smooth one). The level's `rel` isn't
/// looked at, and no root is placed.
pub fn lattice_given(
    rule: &Rule, frames: &Frames, mesh: &Mesh, level: &Level, rows: &[usize], places: &[V3], normals: &[V3],
) -> Result<Near, BadLevel> {
    let tiles = level.tiles;
    tiles.validate(rule).map_err(|error| BadLevel(error.0))?;
    if let Some(row) = rows.iter().find(|&&t| t >= tiles.len()) {
        return Err(BadLevel(format!("tile {row} of {}", tiles.len())));
    }
    if let Some(bad) = tiles.face.iter().find(|&&f| f < 0 || f as usize >= frames.ev_y.len()) {
        return Err(BadLevel(format!("face {bad} of {}", frames.ev_y.len())));
    }
    let source = Source::Given(places, normals);
    match mesh {
        Mesh::Rhombs(mesh) => rhombs_near(rule, mesh, level, &source, rows),
        Mesh::Girih(mesh) => pieces_near(rule, frames, mesh, level, &source, rows),
    }
    .map_err(bad_of)
}
