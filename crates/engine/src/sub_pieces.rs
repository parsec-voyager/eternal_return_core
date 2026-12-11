//! A substitution map's (Penrose's, Darb-i Imam's) 3D frames level built round the lattice point below the drone, in
//! one call (the add-on's parts_substitution `SubstitutionPieces`, `built_pieces`, `tiles_pieces` and what
//! `SubstitutionLattice` says of the levels): the level's tiles as the kept levels have them ([`Levels::tiles`], or a
//! whole level cut from the faces), re-rooted so every corner is a few tiles from its root, the level's corners and
//! edges near the point ([`crate::near::lattice_near`]), the pieces laid out on them ([`crate::layout::lay_out`]: a post
//! on each inner corner, a beam on each edge between them), each in the level's own units from the corner nearest the
//! point, which is where the level stands in the map.
//!
//! Which corners are one corner, and which edges they share, is decided in whole numbers from the tiles
//! ([`crate::near`]); what that needs of the mesh beyond its faces' tiles is [`lattice`]: a rhomb mesh's sides, or a
//! girih mesh's faces joined into frames of the tiling's plane ([`Labels`]: where each face's frame is in it).
//!
//! The pieces come out as a cells map's do ([`mesh_pieces::Pieces`]): kinds (posts, then beams), places, sizes,
//! frames, ups, tops and the points their distances are measured from, all from the corner built round, so a host
//! draws a level as instances placed by one transform; the corner is the level's lattice point below the drone.

use crate::chart::V3;
use crate::keep::{self, FLOAT_N};
use crate::kept::{In, Kept};
use crate::layout::{BadLayout, Solids, lay_out};
use crate::levels::{Here, Levels, Map};
use crate::mesh::Mesh;
use crate::mesh_pieces::Pieces;
use crate::near::{self, Girih, Near, Rhombs};
use crate::numbers::{Element, numpy_sum};
use crate::rule::{Rule, Tile};
use crate::smooth::Stop;
use dashu::integer::IBig;
use std::collections::HashMap;

/// A level's faces are re-rooted before its pieces are built at a tile among theirs once any of their tiles is this
/// far from its root, in ring coefficients (a kept level's can be 2^40 of its tiles from it, and float64 then places a
/// corner a ten-thousandth of a tile off, a different way for each root: a level built again turned pieces by that)
pub const REROOT: i64 = 64;
/// Frames are on levels at least this many times finer than the next coarser with them
pub const FRAME_SPACING: f64 = 2.5;
/// A level 0 a frames map shows whole has at most this many corners (the add-on's WHOLE_POINTS)
pub const WHOLE_POINTS: f64 = 20000.0;

/// What a build's error begins with where the level has no corner near the point (the add-on raises: its giant levels
/// leave such a level out, its instanced ones are built again)
pub const NO_CORNERS: &str = "no corners near the drone";

/// What a girih mesh's faces need to be joined into frames of the tiling's plane: each face's frame's turn there and
/// its first corner's label (a ring point). A face's corners' labels are its frame's polygon ([`keep::Frames::polygon`])
/// turned by it and put at the first one: `z -> zeta^turn z + first`.
#[derive(Debug, Clone)]
pub struct Labels {
    pub turn: Vec<i64>,
    pub first: Vec<Element>,
}

/// Why a mesh's lattice can't be made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadLattice(pub String);

/// The tables [`near::lattice_near`] needs of a map's mesh (the add-on's core_lattice()): a rhomb mesh's (its tiles are
/// half rhombs: Penrose's, on faces that are quads) or, where the rule's tiles are cut to the faces (`frames.clip`), a
/// girih mesh's, with `labels`. The rule's prototiles, turned and mirrored every way, are corners of ring points; each
/// edge's direction is the power of zeta it runs along, or -1 where it isn't one of the tiling's edges (a Penrose half's
/// base).
pub fn lattice(rule: &Rule, mesh: &Mesh, faces: &crate::faces::Faces, labels: Option<&Labels>) -> Result<near::Mesh, BadLattice> {
    let ring = &rule.ring;
    let n = ring.n as i64;
    let poses = rule.kinds * n as usize * 2;
    let pose = |index: usize| Tile { kind: index / (2 * n as usize), rot: ((index / 2) % n as usize) as u8, mirror: index % 2 == 1, tau: [IBig::ZERO, IBig::ZERO, IBig::ZERO, IBig::ZERO] };
    // A tile's corners as the rule places them; a girih mesh's of a rule with mirrored tiles go counterclockwise (the
    // add-on's penrose.polygon(): a mirrored tile's the other way round; a rule without mirrors places them as they
    // are), a rhomb mesh's are the kind's A, B, C
    let corners_of = |index: usize| -> Vec<Element> {
        let tile = pose(index);
        let mut corners: Vec<Element> = rule.prototile[tile.kind].iter().map(|v| rule.place(&tile, v)).collect();
        if faces.frames.clip && rule.mirrors && tile.mirror {
            corners.reverse();
        }
        corners
    };
    let direction = |a: &Element, b: &Element| ring.unit_index(&ring.sub(b, a)).map_or(-1, |k| k as i64);
    let count = faces.tiles.len();
    if mesh.len() != count || faces.frames.ev_x.len() != count {
        return Err(BadLattice(format!("a mesh of {} faces, tiles for {count}", mesh.len())));
    }
    if !faces.frames.clip {
        let to_i64 = |z: &Element| -> Result<[i64; 4], BadLattice> {
            let mut out = [0i64; 4];
            for (o, c) in out.iter_mut().zip(z) {
                *o = i64::try_from(c).map_err(|_| BadLattice("a prototile's corner past int64".into()))?;
            }
            Ok(out)
        };
        let mut corners = Vec::with_capacity(poses);
        let mut legs = Vec::with_capacity(poses);
        for index in 0..poses {
            let c = corners_of(index);
            if c.len() != 3 {
                return Err(BadLattice("a rhomb mesh's tiles are half rhombs (three corners)".into()));
            }
            corners.push([to_i64(&c[0])?, to_i64(&c[1])?, to_i64(&c[2])?]);
            let leg = |i: usize| ring.unit_index(&ring.sub(&c[i], &c[0])).map(|k| k as i64).ok_or_else(|| BadLattice("a half rhomb's leg isn't a unit".into()));
            legs.push([leg(1)?, leg(2)?]);
        }
        let (side_edge, side_forward, edges, edge_home, vertex_home) =
            mesh.quad_sides().ok_or_else(|| BadLattice("a rhomb mesh's faces are quads".into()))?;
        // A face's A' direction: zeta^4 for a thin rhomb (kind 0, 144 degrees), zeta^2 for a thick one (72)
        let k2 = faces
            .tiles
            .iter()
            .map(|tiles| match tiles.first().map(|t| t.kind) {
                Some(0) => Ok(4),
                Some(1) => Ok(2),
                _ => Err(BadLattice("a rhomb mesh's face with no thin or thick tile".into())),
            })
            .collect::<Result<Vec<i64>, _>>()?;
        return Ok(near::Mesh::Rhombs(Rhombs { corners, legs, side_edge, side_forward, edges, edge_home, vertex_home, k2, quick: true }));
    }
    let labels = labels.ok_or_else(|| BadLattice("a girih mesh needs its faces' labels".into()))?;
    if labels.turn.len() != count || labels.first.len() != count || faces.frames.polygon.len() != count {
        return Err(BadLattice("labels that don't fit the faces".into()));
    }
    let width = (0..rule.kinds).map(|kind| rule.prototile[kind].len()).max().unwrap_or(0);
    let mut corners = Vec::with_capacity(poses);
    let mut directions = Vec::with_capacity(poses);
    for index in 0..poses {
        let c = corners_of(index);
        let sides = c.len();
        let mut padded = Vec::with_capacity(width);
        for i in 0..width {
            let z = &c[i.min(sides - 1)];
            padded.push(<[i64; 4]>::try_from(z.iter().map(|x| i64::try_from(x).unwrap_or(i64::MAX)).collect::<Vec<_>>()).unwrap());
        }
        corners.push(padded);
        directions.push((0..width).map(|i| if i < sides { direction(&c[i], &c[(i + 1) % sides]) } else { 0 }).collect());
    }
    let counts = (0..rule.kinds).map(|kind| rule.prototile[kind].len()).collect();
    // Each face's corners' labels: its frame's polygon turned and put at its first corner's
    let label_of = |f: usize, i: usize| ring.add(&ring.rot(&faces.frames.polygon[f][i], labels.turn[f]), &labels.first[f]);
    let mut parent: Vec<usize> = (0..count).collect();
    let find = |parent: &mut Vec<usize>, mut a: usize| {
        while parent[a] != a {
            parent[a] = parent[parent[a]];
            a = parent[a];
        }
        a
    };
    let mut glued = Vec::new();
    for f in 0..count {
        let sides = mesh.sides(f);
        let around = mesh.face_corners(f);
        if faces.frames.polygon[f].len() != sides {
            return Err(BadLattice(format!("face {f}: {} corners in its polygon, {sides} sides", faces.frames.polygon[f].len())));
        }
        for s in 0..sides {
            let Some(g) = mesh.across(f, s) else { continue };
            let (a, b) = (around[s], around[(s + 1) % sides]);
            let other = mesh.face_corners(g);
            let at = |v: usize| other.iter().position(|&c| c == v);
            let (Some(ga), Some(gb)) = (at(a), at(b)) else { return Err(BadLattice(format!("faces {f} and {g} don't share side {s}"))) };
            let (fa, fb) = (label_of(f, s), label_of(f, (s + 1) % sides));
            let (ga, gb) = (label_of(g, ga), label_of(g, gb));
            if fa == ga && fb == gb {
                let (root_f, root_g) = (find(&mut parent, f), find(&mut parent, g));
                parent[root_f] = root_g;
                continue;
            }
            let (along_f, along_g) = (ring.sub(&fb, &fa), ring.sub(&gb, &ga));
            let Some(k) = (0..n).find(|&k| ring.rot(&along_f, k) == along_g) else {
                return Err(BadLattice(format!("faces {f} and {g} meet along sides of different lengths")));
            };
            glued.push((f, s, g, k, ring.sub(&ga, &ring.rot(&fa, k))));
        }
    }
    let roots: Vec<usize> = (0..count).map(|f| find(&mut parent, f)).collect();
    let mut distinct = roots.clone();
    distinct.sort_unstable();
    distinct.dedup();
    let group = roots.iter().map(|r| distinct.binary_search(r).unwrap() as i64).collect();
    let mut crossing = HashMap::new();
    let mut on_gluing = vec![false; count];
    for (f, s, g, k, c) in glued {
        crossing.insert((f as i64, s), (g as i64, k, c));
        on_gluing[f] = true;
    }
    Ok(near::Mesh::Girih(Girih {
        width,
        corners,
        directions,
        count: counts,
        group,
        turn: labels.turn.clone(),
        label: labels.first.clone(),
        crossing,
        glued: on_gluing,
        sides: (0..count).map(|f| mesh.sides(f).min(4)).collect(),
    }))
}

/// Which levels have frames: every `level_step`-th (the add-on's SubstitutionLattice.level_step), at least
/// FRAME_SPACING times finer than the next coarser with them (Penrose's every other level, Darb-i Imam's every one)
pub fn level_step(rule: &Rule) -> i64 {
    ((FRAME_SPACING.ln() / rule.log_loop - 1e-9).ceil() as i64).max(1)
}

/// A level's cells' size on the face under the drone (map units): rho times that face's tile edge (`edge`: the chart's
/// size of the world's face, its eu and ev's geometric mean) times the level's shrink (the add-on's cell_sizes())
pub fn cell_size(rule: &Rule, rho: f64, edge: f64, levels: i64, d: i64) -> f64 {
    rho * edge * rule.shrink_float(d, levels)
}

/// How far round its center (map units) a build out to `radius` cells needs a level's tiles: with room for faces
/// stretched more than the anchor's (the add-on's tiles_window(), `cell` the level's cells' size)
pub fn tiles_window(radius: f64, cell: f64) -> f64 {
    (radius + 4.0) * cell * 1.2
}

/// How far out level d's first build goes: the whole level (infinite) while its corners are few and the map shallow
/// (it's then never built again as the drone moves), else the next power of 2 of the cells wanted, at most
/// `first_reach` (the add-on's first_radius(); `faces` the map's face count, `build` the usual radius, `wanted` the
/// cells the view needs, `first_reach` surface.FIRST_REACH)
pub fn first_radius(rule: &Rule, levels: i64, faces: usize, level: i64, build: f64, wanted: f64, first_reach: f64) -> f64 {
    if levels < FLOAT_N && faces as f64 * rule.loop_factor.powi(2 * level as i32) <= WHOLE_POINTS {
        return f64::INFINITY;
    }
    if !(wanted > build) {
        return build;
    }
    (2f64.powf(wanted.min(2f64.powi(30)).log2().ceil())).min(first_reach.max(build))
}

/// What a level's pieces stand on, kept for the giant levels: the corners and edges near the point ([`Near`]), the
/// inner corners' rows in order (the posts'), the beams' rows (pairs of inner corners), how many posts there are, every
/// corner's place in the level's units from the corner built round (`points`) and which row that is
#[derive(Debug, Clone)]
pub struct Laid {
    pub near: Near,
    /// Each beam's ends' posts' sizes over its length
    pub edge_scales: Vec<[f64; 2]>,
    pub inner: Vec<usize>,
    pub edges: Vec<[usize; 2]>,
    pub posts: usize,
    pub points: Vec<V3>,
    pub middle: usize,
}

impl Laid {
    /// The lattice rows piece `row` stands on (the add-on's piece_rows()): a post's corner then its neighbors, a beam's
    /// two ends
    pub fn piece_rows(&self, row: usize) -> Vec<usize> {
        if row < self.posts {
            let r = self.inner[row];
            let width = self.near.width;
            let around = self.near.neighbors[r * width..(r + 1) * width].iter().filter(|&&n| n >= 0).map(|&n| n as usize);
            std::iter::once(r).chain(around).collect()
        } else {
            self.edges[row - self.posts].to_vec()
        }
    }
}

/// A level's pieces as built, with what they stand on and the lattice point they're round (its face and ring offset
/// from that face's root at the level: the corner nearest the point below, whose place in the map is `pieces.origin`)
#[derive(Debug, Clone)]
pub struct Built {
    pub pieces: Pieces,
    pub laid: Laid,
    pub corner: (i64, [i64; 4]),
}

fn norm3(a: V3) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// The pieces of `level` round the corner nearest `center` (map units), out to `radius` of its cells (the mean distance
/// from that corner to its neighbors; infinite: every corner and edge the level has), laid out for `solids`; posts if
/// `posts`, beams if `beams` (the add-on's SubstitutionPieces). A finite radius first re-roots the level's faces
/// ([`REROOT`]), so the level's roots are placed and moved: give it a copy of its own. Corners are looked for out to
/// `radius + 2` cells. A level with no corner near is an error (the add-on raises: the build is made again).
#[allow(clippy::too_many_arguments)]
pub fn lay(
    map: &Map, lattice: &near::Mesh, world: &keep::World, level: &mut Kept, center: V3, radius: f64, solids: &Solids, posts: bool,
    beams: bool,
) -> Result<Built, Stop> {
    let rule = map.rule;
    if radius.is_finite() {
        level.reroot(rule, REROOT);
    }
    let found = {
        let mut state = keep::Level { d: level.d, scale: level.scale, tiles: &level.tiles, rel: &level.rel, roots: std::mem::take(&mut level.roots) };
        let found = near::lattice_near(rule, map.chart, &map.faces.frames, lattice, world, &mut state, center, radius + 2.0);
        level.roots = state.roots;
        found?
    };
    if found.places.is_empty() {
        return Err(Stop::Bad(format!("{NO_CORNERS} (level {}, {} tiles, radius {radius} cells of {})", level.d, level.tiles.len(), level.scale)));
    }
    // (A giant level's far tiles are further than a float's square holds: infinitely far, for finding the nearest)
    let away: Vec<f64> = found.places.iter().map(|p| norm3([p[0] - center[0], p[1] - center[1], p[2] - center[2]])).collect();
    let middle = (0..away.len()).find(|&r| away[r].is_nan()).unwrap_or_else(|| (0..away.len()).fold(0, |best, r| if away[r] < away[best] { r } else { best }));
    let middle_place = found.places[middle];
    let scale = level.scale;
    let points: Vec<V3> = found.places.iter().map(|p| [(p[0] - middle_place[0]) / scale, (p[1] - middle_place[1]) / scale, (p[2] - middle_place[2]) / scale]).collect();
    // Within radius of the mean step from the middle corner to its neighbors
    let width = found.width;
    let around: Vec<f64> = found.neighbors[middle * width..(middle + 1) * width].iter().filter(|&&r| r >= 0).map(|&r| norm3(points[r as usize])).collect();
    let step = if around.is_empty() { 1.0 } else { numpy_sum(&around) / around.len() as f64 };
    let reach = radius * step;
    let inside: Vec<bool> = (0..points.len()).map(|r| r == middle || norm3(points[r]) <= reach).collect();
    let inner: Vec<usize> = (0..points.len()).filter(|&r| inside[r]).collect();
    let edges: Vec<[usize; 2]> = found
        .edges
        .iter()
        .filter(|e| inside[e[0] as usize] && inside[e[1] as usize])
        .map(|e| [e[0] as usize, e[1] as usize])
        .collect();
    let laid = lay_out(&points, &found.normals, &inner, &found.neighbors, width, &edges, middle, posts.then_some(&found.slopes[..]), solids)
        .map_err(|BadLayout(why)| Stop::Bad(why))?;
    let mut out = Pieces {
        level: level.d,
        radius,
        origin: middle_place,
        scale,
        places: Vec::new(),
        ups: Vec::new(),
        sizes: Vec::new(),
        frames: Vec::new(),
        kinds: Vec::new(),
        tops: Vec::new(),
        bends: Vec::new(),
        distance_points: Vec::new(),
        center: (points[inner[laid.middle]], found.normals[inner[laid.middle]], laid.sizes[laid.middle]),
    };
    if posts {
        for (n, &r) in inner.iter().enumerate() {
            out.places.push(laid.places[n]);
            out.ups.push(found.normals[r]);
            out.sizes.push(laid.sizes[n]);
            out.frames.push(laid.frames[n]);
            out.kinds.push(0);
            out.tops.push(solids.vertex_top);
            out.bends.push(0.0);
            out.distance_points.push(points[r]);
        }
    }
    if beams {
        for (n, e) in edges.iter().enumerate() {
            let (a, b) = (points[e[0]], points[e[1]]);
            out.places.push(laid.edge_places[n]);
            out.ups.push(laid.edge_ups[n]);
            out.sizes.push(laid.edge_lengths[n]);
            out.frames.push(laid.edge_frames[n]);
            out.kinds.push(1);
            out.tops.push(laid.edge_tops[n]);
            // (on a smooth chart only: mesh_pieces' reason)
            out.bends.push(if map.chart.flat() { 0.0 } else { laid.edge_bends[n] });
            out.distance_points.push([0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1]), 0.5 * (a[2] + b[2])]);
        }
    }
    let corner = (found.copy_face[middle], found.copy_rel[middle]);
    let posts_made = if posts { inner.len() } else { 0 };
    let edge_scales = laid.edge_scales;
    Ok(Built { pieces: out, laid: Laid { near: found, edge_scales, inner, edges, posts: posts_made, points, middle }, corner })
}

/// Level `d` whole: every face's tiles at level 0, each level down from the one above (the add-on's level_zero() and
/// level_below(), asked for the whole level: never kept by the store)
pub fn whole_level(map: &Map, here: &Here, world: &keep::World, d: i64, center: V3) -> Result<Kept, Stop> {
    let rule = map.rule;
    let within = In { text: here.text, levels: here.levels, rho: here.world.rho };
    let bad = |error: crate::level::BadTiles| Stop::Bad(error.0);
    let near = map.faces.near(world, center, f64::INFINITY);
    let mut level = Kept::zero(rule, &within, center, &map.faces.tiles, &near, !map.chart.flat()).map_err(bad)?;
    for _ in 0..d {
        level = level.below(rule, &within, center).map_err(bad)?;
    }
    Ok(level)
}

/// A frames build of level `d` asks the kept levels for its tiles for the window it needs (the add-on's
/// SubstitutionLattice.pieces_job() does it in the tick: a level builds are asked of then are cut as wide as every
/// build lately asking for it needs): round `center` (map units, `here`'s world) out to `tiles_window(radius, cell)`.
/// A whole level (infinite radius) takes none of the store's.
pub fn want(levels: &Levels, here: &Here, d: i64, center: V3, radius: f64, cell: f64, now: f64) {
    if radius.is_finite() {
        levels.want_tiles("parts", d, here.text, center, tiles_window(radius, cell), now);
    }
}

/// Level `d`'s pieces out to `radius` cells round the corner nearest `center` (map units: the drone's foot), in `here`'s
/// world, in one call (the add-on's tiles_pieces() and built_pieces(), or for a whole level SubstitutionLattice.pieces()):
/// the level's tiles from the kept levels covering [`tiles_window`] (`cell`: the level's cells' size where the drone
/// is), their copy re-rooted and given back to the store if it still holds all the kept level did, the pieces laid out
/// ([`lay`]). A level none of whose corners is near is an error; so is a smooth chart's need: the call is made again.
#[allow(clippy::too_many_arguments)]
pub fn build(
    map: &Map, lattice: &near::Mesh, levels: &Levels, here: &Here, solids: &Solids, posts: bool, beams: bool, d: i64, center: V3,
    radius: f64, cell: f64, now: f64,
) -> Result<Built, Stop> {
    let world = keep::World::of(here.world, map.chart, here.levels)?;
    if !radius.is_finite() {
        let mut whole = whole_level(map, here, &world, d, center)?;
        return lay(map, lattice, &world, &mut whole, center, radius, solids, posts, beams);
    }
    // (not waiting for a cut of the level the floor's builds are making: Levels::tiles_apart())
    let mut taken = if CUT_APART.load(std::sync::atomic::Ordering::Relaxed) {
        levels.tiles_apart(map, here, d, center, tiles_window(radius, cell), now)?
    } else {
        levels.tiles(map, here, d, center, tiles_window(radius, cell), now)?
    };
    let built = lay(map, lattice, &world, &mut taken.level, center, radius, solids, posts, beams)?;
    levels.keep_copy(taken);
    Ok(built)
}

/// Whether a frames build cuts its level's tiles without waiting for another build's cut ([`Levels::tiles_apart`]):
/// a host's test may switch it off, for a flight flown both ways
pub static CUT_APART: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
