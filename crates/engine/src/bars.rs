//! A floor level's bars: each tile's share of its motif, as polygons of map points for the host to draw.
//!
//! [`level_bars`] draws a level: a plain one, within a window round the drone, or a coarse one (its tiles bigger
//! than the view: `View::boxed`), every bar that comes within the box of half side `window` round the center cut to
//! it, and whether one of them holds the whole view (`Plain::cover`). The tiles whose bars can stay
//! whole: each one's place and frame on the surface (its chart's expansion about it, to its second terms) times its
//! prototile's bars, the corners of a kind's bars one product for all its tiles. The rest (a bar too long for how
//! the surface bends there, a tile across its face's side, an expansion that strays from the surface) a polygon at
//! a time: cut to its face, cut across its long way into pieces short enough for their distance from the camera,
//! each piece's corners put on the surface, and a piece that still stands off it halved until it doesn't.

// (Comparisons are written as numpy's: `!(a <= b)` takes a number that isn't one as not within, where `a > b`
// would take it as within.)
#![allow(clippy::neg_cmp_op_on_partial_ord)]

pub use crate::chart::Chart;
use crate::chart::V3;
use crate::smooth::Stop;

/// A level's tiles, each with what its face gives it: its kind, turn and mirroring, its place from its face's root in
/// level units (`rel`), the root's map place and (u, v) (`place`, `ur`, `vr`), the face's frame (`ev_x`, `ev_y`: its
/// second side's direction), the most a step of its parameters moves its point (`sigma_hi`) and how much it bends
/// (`twist`; `sigma`: how far such a step moves it where the drone is), and, on a mesh whose tiles are cut to their faces, the face's sides as half planes in level units from
/// its root (`sides`: four outward unit normals and four offsets a tile).
pub struct Tiles<'a> {
    pub face: &'a [i64],
    pub kind: &'a [i64],
    pub rot: &'a [i64],
    pub mirror: &'a [u8],
    pub rel: &'a [f64],
    pub place: &'a [f64],
    pub ur: &'a [f64],
    pub vr: &'a [f64],
    pub ev_x: &'a [f64],
    pub ev_y: &'a [f64],
    pub sigma: &'a [f64],
    pub sigma_hi: &'a [f64],
    pub twist: &'a [f64],
    pub sides: Option<(&'a [f64], &'a [f64])>,
}

/// A rule's tables: its kinds in order, each turn and mirroring's matrix (`orient`: four numbers for each of `rots`
/// turns times two mirrorings), and each kind's middle and how far its corners reach from it (level units).
pub struct Tables<'a> {
    pub kinds: &'a [i64],
    pub rots: usize,
    pub orient: &'a [f64],
    pub middles: &'a [f64],
    pub radii: &'a [f64],
}

/// The level: a level unit in map units (`scale`) and in its faces' parameters (`small`), and the world's unit in
/// those parameters (`unit`: see [`Smooth::step`]).
pub struct Level {
    pub scale: f64,
    pub small: f64,
    pub unit: Option<f64>,
}

/// A motif's bars for a kind and mirroring: `counts.len()` polygons of `width` corners (two numbers each, level
/// units in the prototile; past a polygon's count, padding), each one's color code, the longest any is (`span`), and
/// the prototile's outermost corners (`probe`: which of all the corners, padding counted), where an expansion is
/// held against the surface.
pub struct Bars<'a> {
    pub kind: i64,
    pub mirror: bool,
    pub polygons: &'a [f64],
    pub counts: &'a [i64],
    pub codes: &'a [i8],
    pub width: usize,
    pub span: f64,
    pub probe: &'a [usize],
}

/// Where the level is drawn: within `window` of `center` (`boxed`: in the box of that half side, every bar cut to
/// it; with `cover_reach`, a bar that holds the disk of that radius round the center is looked for); for the
/// drone's camera (if any), its tiles within `outline_within` of it outlined; cut for a drone `height` high.
pub struct View {
    pub center: V3,
    pub window: f64,
    pub boxed: bool,
    pub cover_reach: Option<f64>,
    pub camera: Option<V3>,
    pub outline_within: f64,
    pub height: f64,
}

/// The host's measures: how far a bar may stray from the surface (a share of its distance), and the layers' push.
pub struct Measures {
    pub bar_flatness: f64,
    pub push_share: f64,
    pub push_step: f64,
    pub push_least_height: f64,
    pub push_least_sin: f64,
    pub split_ahead: f64,
}

/// What [`level_bars`] drew: polygons as corners in a row (three numbers each), how many corners each has, each
/// one's code; how far the camera may come down before a bar stands off toward it by more than the layer over it
/// has room for (`lift`: -inf where none was measured); whether any bar was cut into pieces (its geometry then
/// holds for a camera this near); and the tiles left undrawn, for the caller (`left`: rows of the level's tiles;
/// none as it is).
pub struct Plain {
    pub corners: Vec<f64>,
    pub sizes: Vec<i64>,
    pub codes: Vec<i8>,
    pub lift: f64,
    pub split: bool,
    /// (a coarse level's: the code of a bar that holds the view, as cut to the box before it's cut into pieces)
    pub cover: Option<i8>,
    pub left: Vec<usize>,
}

/// A polygon left where a bar's side lies along a face's side is dropped under this area (level units squared).
const SLIVER: f64 = 1e-9;
/// Cutting a bar along its length: at most this many pieces a band, and bands.
const MAX_PIECES: f64 = 64.0;
const MAX_BANDS: usize = 8;
/// Halving pieces that stand off the surface: at most this many rounds, and this many times the pieces given
/// (HALVED_LEAST at least).
const HALVINGS: usize = 16;
const HALVED_MOST: usize = 4;
const HALVED_LEAST: usize = 64;

fn bad<T>(message: impl Into<String>) -> Result<T, Stop> {
    Err(Stop::Bad(message.into()))
}

/// numpy's maximum and minimum: not a number if either is.
fn most(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }
}

fn least(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) }
}

fn norm(a: V3) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn away(a: V3, b: V3) -> f64 {
    norm([a[0] - b[0], a[1] - b[1], a[2] - b[2]])
}

/// A tile's frame on the surface: the point p of its prototile is at `place + g0 p0 + g1 p1`, and further, with
/// (du, dv) = b p its (u, v) parts, `bent`'s rows times (du^2, du dv, dv^2).
#[derive(Clone, Copy)]
struct Frame {
    place: V3,
    g: [V3; 2],
    bent: [V3; 3],
    b: [[f64; 2]; 2],
}

impl Frame {
    fn point(&self, p: [f64; 2], second: u8) -> V3 {
        let mut out = [0.0; 3];
        for k in 0..3 {
            out[k] = self.place[k] + (p[0] * self.g[0][k] + p[1] * self.g[1][k]);
        }
        if second > 0 {
            let (du, dv) = (p[0] * self.b[0][0] + p[1] * self.b[0][1], p[0] * self.b[1][0] + p[1] * self.b[1][1]);
            for k in 0..3 {
                out[k] += (du * dv) * self.bent[1][k];
            }
            if second > 1 {
                for k in 0..3 {
                    out[k] += (du * du) * self.bent[0][k];
                    out[k] += (dv * dv) * self.bent[2][k];
                }
            }
        }
        out
    }
}

/// A group's tiles' frames, with each one's allowance, rise and the camera's height over it in layers.
/// A level's tiles as measured for the camera: their frames, the room their bars are allowed, how fast a straight piece
/// across each rises toward the camera, and the camera's height over each along its normal (map units)
type Measured = (Vec<Frame>, Vec<f64>, Vec<f64>, Vec<f64>);

/// A convex polygon of level units cut to `normal . p <= offset` (tiling::clip_half_planes's arithmetic).
fn clip(polygon: &[[f64; 2]], normal: [f64; 2], offset: f64) -> Vec<[f64; 2]> {
    let past = |p: &[f64; 2]| 0.0 + p[0] * normal[0] + p[1] * normal[1] - offset;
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

fn area(polygon: &[[f64; 2]]) -> f64 {
    let mut sum = 0.0;
    for k in 0..polygon.len() {
        let (a, b) = (polygon[k], polygon[if k + 1 < polygon.len() { k + 1 } else { 0 }]);
        sum += a[0] * b[1] - b[0] * a[1];
    }
    0.5 * sum
}

/// A polygon's longest side's direction (the first of the longest), a unit vector.
fn long_way(polygon: &[[f64; 2]]) -> [f64; 2] {
    let mut best = ([0.0, 0.0], f64::NEG_INFINITY);
    for k in 0..polygon.len() {
        let (a, b) = (polygon[k], polygon[(k + 1) % polygon.len()]);
        let edge = [b[0] - a[0], b[1] - a[1]];
        let length = edge[0].hypot(edge[1]);
        // (numpy's argmax: the first that isn't a number, else the first of the greatest)
        if !best.1.is_nan() && (length.is_nan() || length > best.1) {
            best = (edge, length);
        }
    }
    let length = most(best.0[0].hypot(best.0[1]), 1e-300);
    [best.0[0] / length, best.0[1] / length]
}

/// How far a polygon reaches along a direction, from and to (numpy's nanmin and nanmax: a corner that isn't a
/// number is passed over).
fn along(polygon: &[[f64; 2]], direction: [f64; 2]) -> (f64, f64) {
    let mut reach = (f64::NAN, f64::NAN);
    for p in polygon {
        let at = p[0] * direction[0] + p[1] * direction[1];
        if !at.is_nan() {
            reach = if reach.0.is_nan() { (at, at) } else { (reach.0.min(at), reach.1.max(at)) };
        }
    }
    reach
}

/// A convex polygon cut across its long way into pieces `spacing` long where the camera is nearest (`seen`, its
/// point in level units, taken onto that way), each band further out twice as long: band j reaches 4^j `step` from
/// there. The cuts are whole multiples of each band's length along the way, so a bar's core and its strips are cut
/// in the same places. None: it stays whole.
fn split_along(polygon: &[[f64; 2]], spacing: f64, seen: [f64; 2], step: f64, span: f64) -> Option<Vec<Vec<[f64; 2]>>> {
    if !(spacing.is_finite() && spacing > 0.0 && spacing < span && step.is_finite()) || polygon.is_empty() {
        return None;
    }
    let mut direction = long_way(polygon);
    if direction[0] < 0.0 || (direction[0] == 0.0 && direction[1] < 0.0) {
        direction = [-direction[0], -direction[1]];
    }
    let (lo, hi) = along(polygon, direction);
    let mid = seen[0] * direction[0] + seen[1] * direction[1];
    if !(spacing < hi - lo) {
        return None;
    }
    let spacing = most(spacing, (hi - lo) / MAX_PIECES);
    let mut cuts = Vec::new();
    for j in 0..MAX_BANDS {
        let s = spacing * 2.0f64.powi(j as i32);
        let inner = if j == 0 { 0.0 } else { step * 4.0f64.powi(j as i32 - 1) };
        let outer = if j < MAX_BANDS - 1 { step * 4.0f64.powi(j as i32) } else { f64::INFINITY };
        for (a, b) in [(mid + inner, mid + outer), (mid - outer, mid - inner)] {
            let (a, b) = (most(a, lo), least(b, hi));
            let (first, last) = ((a / s).ceil(), (b / s).floor());
            let n = if b > a && first.is_finite() && last.is_finite() { last - first + 1.0 } else { 0.0 };
            let n = if n.is_nan() { 0 } else { n.clamp(0.0, MAX_PIECES) as usize };
            for index in 0..n {
                let at = (first + index as f64) * s;
                if at > lo && at < hi {
                    cuts.push(at);
                }
            }
        }
    }
    if cuts.is_empty() {
        return None;
    }
    cuts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    cuts.dedup();
    let mut pieces = Vec::with_capacity(cuts.len() + 1);
    for p in 0..=cuts.len() {
        let low = if p == 0 { f64::NEG_INFINITY } else { cuts[p - 1] };
        let high = if p == cuts.len() { f64::INFINITY } else { cuts[p] };
        let piece = clip(&clip(polygon, [-direction[0], -direction[1]], -low), direction, high);
        if piece.len() >= 3 {
            pieces.push(piece);
        }
    }
    Some(pieces)
}

/// A polygon of map points from a center with its level units carried along (five numbers a corner), cut to
/// `sign x[axis] <= window`.
fn clip5(polygon: &[[f64; 5]], axis: usize, sign: f64, window: f64) -> Vec<[f64; 5]> {
    let past = |p: &[f64; 5]| sign * p[axis] - window;
    let mut out = Vec::with_capacity(polygon.len() + 1);
    for k in 0..polygon.len() {
        let (corner, previous) = (&polygon[k], &polygon[(k + polygon.len() - 1) % polygon.len()]);
        let (f, g) = (past(corner), past(previous));
        if (f <= 0.0) != (g <= 0.0) {
            let t = g / (g - f);
            out.push([0, 1, 2, 3, 4].map(|i| previous[i] + t * (corner[i] - previous[i])));
        }
        if f <= 0.0 {
            out.push(*corner);
        }
    }
    out
}

/// Whether one of the polygons (map points, each with its code) holds the disk of radius `reach` round `center`
/// (in its plane): which, as its code. Those with the fewest corners first, in their order.
fn covering(polygons: &[(Vec<V3>, i8)], center: V3, reach: f64) -> Option<i8> {
    let mut sizes: Vec<usize> = polygons.iter().map(|(corners, _)| corners.len()).collect();
    sizes.sort_unstable();
    sizes.dedup();
    for size in sizes {
        for (corners, code) in polygons.iter().filter(|(corners, _)| corners.len() == size) {
            let c: Vec<V3> = corners.iter().map(|p| [p[0] - center[0], p[1] - center[1], p[2] - center[2]]).collect();
            let cross = |a: V3, b: V3| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
            let mut normal = [0.0; 3];
            for k in 0..size {
                let x = cross(c[k], c[(k + 1) % size]);
                normal = [normal[0] + x[0], normal[1] + x[1], normal[2] + x[2]];
            }
            let length = norm(normal);
            if !(length > 0.0) {
                continue;
            }
            let over = most(length, 1e-300);
            let normal = normal.map(|x| x / over);
            // The center's distance inside each side's line (the center is at 0)
            let holds = (0..size).all(|k| {
                let next = c[(k + 1) % size];
                let mut inward = cross(normal, [next[0] - c[k][0], next[1] - c[k][1], next[2] - c[k][2]]);
                let long = most(norm(inward), 1e-300);
                inward = inward.map(|x| x / long);
                -(c[k][0] * inward[0] + c[k][1] * inward[1] + c[k][2] * inward[2]) >= reach
            });
            if holds {
                return Some(*code);
            }
        }
    }
    None
}

/// A bar's piece: its tile (its row among the level's, and its place in its group), its code, its corners in level
/// units and on the surface.
struct Piece {
    tile: usize,
    j: usize,
    code: i8,
    ideal: Vec<[f64; 2]>,
    places: Vec<V3>,
}

/// A number, or 0 for what isn't one (numpy's nan_to_num, of numbers that aren't infinite).
fn number(x: f64) -> f64 {
    if x.is_nan() { 0.0 } else { x }
}

struct Job<'a> {
    chart: &'a Chart<'a>,
    tiles: &'a Tiles<'a>,
    tables: &'a Tables<'a>,
    level: &'a Level,
}

impl Job<'_> {
    fn turn(&self, t: usize) -> [[f64; 2]; 2] {
        let at = (self.tiles.rot[t] as usize * 2 + (self.tiles.mirror[t] != 0) as usize) * 4;
        let m = &self.tables.orient[at..at + 4];
        [[m[0], m[1]], [m[2], m[3]]]
    }

    /// Tiles' map points at `per` ideal points each (level units from their faces' roots).
    fn map(&self, rows: &[usize], ideal: &[[f64; 2]], per: usize) -> Result<Vec<V3>, Stop> {
        let tiles = self.tiles;
        let face: Vec<i64> = rows.iter().map(|&t| tiles.face[t]).collect();
        let ur: Vec<f64> = rows.iter().map(|&t| tiles.ur[t]).collect();
        let vr: Vec<f64> = rows.iter().map(|&t| tiles.vr[t]).collect();
        let (mut du, mut dv) = (Vec::with_capacity(ideal.len()), Vec::with_capacity(ideal.len()));
        for (i, &t) in rows.iter().enumerate() {
            for p in &ideal[i * per..(i + 1) * per] {
                let y = p[1] / tiles.ev_y[t];
                dv.push(y);
                du.push(p[0] - y * tiles.ev_x[t]);
            }
        }
        let steps = self.chart.steps(&face, &ur, &vr, &du, &dv, per, self.level.small, self.level.unit)?;
        let mut out = Vec::with_capacity(ideal.len());
        for (i, &t) in rows.iter().enumerate() {
            for q in i * per..(i + 1) * per {
                out.push([0, 1, 2].map(|k| tiles.place[3 * t + k] + self.level.scale * steps[3 * q + k]));
            }
        }
        Ok(out)
    }

    /// Pieces' corners put on the surface.
    fn place(&self, pieces: &mut [Piece]) -> Result<(), Stop> {
        let (mut tiles, mut ideal) = (Vec::new(), Vec::new());
        for piece in pieces.iter() {
            for p in &piece.ideal {
                tiles.push(piece.tile);
                ideal.push([number(p[0]), number(p[1])]);
            }
        }
        let mut places = self.map(&tiles, &ideal, 1)?.into_iter();
        for piece in pieces.iter_mut() {
            piece.places = places.by_ref().take(piece.ideal.len()).collect();
        }
        Ok(())
    }

    /// Bar pieces (on the surface at their corners, flat between) halved across their long way, again and again,
    /// while a piece's middle stands off the surface toward the camera by more than the layer over it has room for
    /// there, or strays either way by more than `bar_flatness` of its distance (its nearest point's): the pieces
    /// as measured. Only those `check` says are measured; each round, only the halves it made. Returns them,
    /// whether any was halved, and the lift (see [`Plain`]).
    fn halve_off(&self, pieces: Vec<Piece>, check: &[bool], camera: V3, height: f64, m: &Measures) -> Result<(Vec<Piece>, bool, f64), Stop> {
        let given = pieces.len();
        let (mut done, mut now): (Vec<Piece>, Vec<Piece>) = (Vec::new(), Vec::new());
        for (piece, &checked) in pieces.into_iter().zip(check) {
            if checked {
                now.push(piece);
            } else {
                done.push(piece);
            }
        }
        let (mut halved, mut lift) = (false, f64::NEG_INFINITY);
        if now.is_empty() {
            return Ok((done, halved, lift));
        }
        for _ in 0..HALVINGS {
            let middles: Vec<[f64; 2]> = now
                .iter()
                .map(|piece| {
                    let weight = 1.0 / most(piece.ideal.len() as f64, 1.0);
                    piece.ideal.iter().fold([0.0, 0.0], |sum, p| [sum[0] + weight * number(p[0]), sum[1] + weight * number(p[1])])
                })
                .collect();
            let truth = self.map(&now.iter().map(|piece| piece.tile).collect::<Vec<_>>(), &middles, 1)?;
            let mut bad = vec![false; now.len()];
            let (mut up, mut room) = (vec![0.0; now.len()], vec![0.0; now.len()]);
            let (mut towards, mut distances) = (vec![0.0; now.len()], vec![0.0; now.len()]);
            for (i, piece) in now.iter().enumerate() {
                let n = piece.places.len();
                let weight = 1.0 / most(n as f64, 1.0);
                let mut flat = [0.0; 3];
                for p in &piece.places {
                    for k in 0..3 {
                        flat[k] += weight * number(p[k]);
                    }
                }
                let c: Vec<V3> = piece.places.iter().map(|p| [0, 1, 2].map(|k| number(p[k]) - flat[k])).collect();
                // The piece's normal (Newell's), toward the camera
                let mut normal = [0.0; 3];
                for k in 0..n {
                    let (a, b) = (c[k], c[(k + 1) % n]);
                    normal = [normal[0] + (a[1] * b[2] - a[2] * b[1]), normal[1] + (a[2] * b[0] - a[0] * b[2]), normal[2] + (a[0] * b[1] - a[1] * b[0])];
                }
                let length = most(norm(normal), 1e-300);
                normal = normal.map(|x| x / length);
                let toward = dot(normal, [camera[0] - truth[i][0], camera[1] - truth[i][1], camera[2] - truth[i][2]]);
                let off = [flat[0] - truth[i][0], flat[1] - truth[i][1], flat[2] - truth[i][2]];
                up[i] = dot(off, normal) * if toward < 0.0 { -1.0 } else { 1.0 };
                // A piece's distance is its nearest point's (its middle's less its reach), not its middle's
                let reach = c.iter().map(|p| dot(*p, *p)).fold(f64::NEG_INFINITY, most).sqrt();
                let distance = most(away(truth[i], camera) - reach, height);
                room[i] = push_room(m, toward.abs(), distance, height);
                (towards[i], distances[i]) = (toward.abs(), distance);
                // Cut for the drone come down to height, measured for it as it is
                let ahead = push_room(m, most(toward.abs() - height * (1.0 / m.split_ahead - 1.0), 0.0), distance, height);
                bad[i] = (up[i] > ahead || norm(off) > m.bar_flatness * distance) && n >= 3;
            }
            // At most HALVED_MOST times the pieces it was given (HALVED_LEAST at least), the worst halved first
            let room_for = (HALVED_MOST * given).max(HALVED_LEAST).saturating_sub(done.len() + now.len());
            let mut worst: Vec<usize> = (0..now.len()).filter(|&i| bad[i]).collect();
            if worst.len() > room_for {
                worst.sort_by(|&a, &b| (-(up[a] / room[a])).partial_cmp(&-(up[b] / room[b])).unwrap_or(std::cmp::Ordering::Equal));
                worst.truncate(room_for);
                bad = vec![false; now.len()];
                for &i in &worst {
                    bad[i] = true;
                }
            }
            let mut margin = f64::NEG_INFINITY;
            let mut kept = false;
            for i in (0..now.len()).filter(|&i| !bad[i]) {
                margin = most(margin, -descent_room(m, towards[i], distances[i], camera_height(m, height), up[i]));
                kept = true;
            }
            if kept && margin > lift {
                lift = margin;
            }
            let mut cut = Vec::new();
            for (piece, &is_bad) in now.into_iter().zip(&bad) {
                if is_bad {
                    cut.push(piece);
                } else {
                    done.push(piece);
                }
            }
            if cut.is_empty() {
                return Ok((done, halved, lift));
            }
            halved = true;
            // Across its longest side's direction, at the middle of its reach along it
            let (mut low, mut high) = (Vec::with_capacity(cut.len()), Vec::with_capacity(cut.len()));
            for piece in &cut {
                let direction = long_way(&piece.ideal);
                let (lo, hi) = along(&piece.ideal, direction);
                let at = (lo + hi) / 2.0;
                low.push(Piece { tile: piece.tile, j: piece.j, code: piece.code, ideal: clip(&piece.ideal, direction, at), places: Vec::new() });
                high.push(Piece { tile: piece.tile, j: piece.j, code: piece.code, ideal: clip(&piece.ideal, [-direction[0], -direction[1]], -at), places: Vec::new() });
            }
            now = low.into_iter().chain(high).filter(|piece| piece.ideal.len() >= 3).collect();
            self.place(&mut now)?;
        }
        // Still off after HALVINGS rounds: kept as they are
        done.extend(now);
        Ok((done, halved, lift))
    }

    /// The tiles' frames (the chart's expansion about each, to its second terms).
    fn frames(&self, rows: &[usize]) -> Result<Vec<Frame>, Stop> {
        let (tiles, level) = (self.tiles, self.level);
        let face: Vec<i64> = rows.iter().map(|&t| tiles.face[t]).collect();
        let (mut at_u, mut at_v, mut rel) = (Vec::with_capacity(rows.len()), Vec::with_capacity(rows.len()), Vec::with_capacity(rows.len()));
        for &t in rows {
            let (sin, cos) = (tiles.ev_y[t], tiles.ev_x[t]);
            let dv0 = tiles.rel[2 * t + 1] / sin;
            let du0 = tiles.rel[2 * t] - dv0 * cos;
            at_u.push(tiles.ur[t] + level.small * du0);
            at_v.push(tiles.vr[t] + level.small * dv0);
            rel.push([tiles.rel[2 * t], tiles.rel[2 * t + 1]]);
        }
        let d = self.chart.derivatives(&face, &at_u, &at_v)?;
        let places = self.map(rows, &rel, 1)?;
        let vector = |k: usize, i: usize| -> V3 { [d[k][3 * i], d[k][3 * i + 1], d[k][3 * i + 2]] };
        let second = level.scale * level.small;
        let mut out = Vec::with_capacity(rows.len());
        for (i, &t) in rows.iter().enumerate() {
            let (sin, cos) = (tiles.ev_y[t], tiles.ev_x[t]);
            let turn = self.turn(t);
            let (a, c) = (-cos / sin, 1.0 / sin);
            // (du, dv) = to_uv turn p, to_uv the ideal (x, y) as (du, dv): dv = y / sin, du = x - dv cos
            let b = [[turn[0][0] + a * turn[1][0], turn[0][1] + a * turn[1][1]], [c * turn[1][0], c * turn[1][1]]];
            let (ju, jv) = (vector(0, i), vector(1, i));
            let g = [0, 1].map(|j| [0, 1, 2].map(|k| level.scale * (ju[k] * b[0][j] + jv[k] * b[1][j])));
            let (uu, uv, vv) = (vector(2, i), vector(3, i), vector(4, i));
            let bent = [uu.map(|x| second * (x / 2.0)), uv.map(|x| second * x), vv.map(|x| second * (x / 2.0))];
            out.push(Frame { place: places[i], g, bent, b });
        }
        Ok(out)
    }
}

/// How far a flat piece of a layer may stand off the surface toward the camera and keep under the layer over it.
fn push_room(m: &Measures, height_over: f64, distance: f64, near: f64) -> f64 {
    let low = most(m.push_least_height * near, m.push_least_sin * distance);
    m.push_share * m.push_step * most(least(height_over, distance), low)
}

/// How far the camera may come down (map units) before a bar standing `up` off the surface toward it, `toward` the
/// camera along the surface's normal and `distance` from it, has more than its room (push_room()). Each of the
/// room's three terms falls as the camera comes down, at its own rate: the camera's height over the bar and its
/// distance by as much as it comes down at most, the floor of a share of the drone's height (push_least_height) by
/// that share of it, the floor of a share of the distance (push_least_sin) by that share; the room is the most of
/// them. (It was taken as the room less the bar's rise, as if each term fell as fast as the camera: on a bent face,
/// where a bar's room is a floor's, a build was due again a sixth of the way down instead of the whole way, and the
/// smooth triangles' monkey's top levels were built again every tick of a slow dive, 11 December 2026.)
fn descent_room(m: &Measures, toward: f64, distance: f64, height: f64, up: f64) -> f64 {
    let r = up / (m.push_share * m.push_step);
    let mut down = least(toward, distance) - r;
    if m.push_least_height > 0.0 {
        down = most(down, height - r / m.push_least_height);
    }
    if m.push_least_sin > 0.0 {
        down = most(down, distance - r / m.push_least_sin);
    }
    down
}

/// The camera's height now, for a level cut for it come down to `height` (split_ahead of it: the bars are cut for the
/// drone that low, and measured as it is, `height (1 / split_ahead - 1)` higher)
fn camera_height(m: &Measures, height: f64) -> f64 {
    if m.split_ahead > 0.0 { height / m.split_ahead } else { height }
}

/// For a tile's frame: the room its bars have toward the camera (come down by `drop`), how fast a straight piece
/// across it rises off the surface toward the camera at most, the camera's height over it as it is, in layers, and
/// along the surface's normal (map units).
fn push_rooms(m: &Measures, frame: &Frame, camera: V3, distance: f64, height: f64, drop: f64) -> (f64, f64, f64, f64) {
    let (g0, g1) = (frame.g[0], frame.g[1]);
    let mut normal = [g0[1] * g1[2] - g0[2] * g1[1], g0[2] * g1[0] - g0[0] * g1[2], g0[0] * g1[1] - g0[1] * g1[0]];
    let length = most(norm(normal), 1e-300);
    normal = normal.map(|x| x / length);
    let toward = dot(normal, [camera[0] - frame.place[0], camera[1] - frame.place[1], camera[2] - frame.place[2]]);
    if toward < 0.0 {
        normal = normal.map(|x| -x);
    }
    let q = [dot(normal, frame.bent[0]), dot(normal, frame.bent[1]), dot(normal, frame.bent[2])];
    let form = [[q[0], q[1] / 2.0], [q[1] / 2.0, q[2]]];
    let b = frame.b;
    // B^T form B
    let fb = [[form[0][0] * b[0][0] + form[0][1] * b[1][0], form[0][0] * b[0][1] + form[0][1] * b[1][1]], [form[1][0] * b[0][0] + form[1][1] * b[1][0], form[1][0] * b[0][1] + form[1][1] * b[1][1]]];
    let (a, bb, c) = (b[0][0] * fb[0][0] + b[1][0] * fb[1][0], b[0][0] * fb[0][1] + b[1][0] * fb[1][1], b[0][1] * fb[0][1] + b[1][1] * fb[1][1]);
    let rise = most((a + c) / 2.0 + (((a - c) / 2.0) * ((a - c) / 2.0) + bb * bb).sqrt(), 0.0);
    let room = push_room(m, most(toward.abs() - drop, 0.0), distance, height);
    let over = push_room(m, toward.abs(), distance, height) / (m.push_share * m.push_step);
    (room, rise, over, toward.abs())
}

/// The level's bars (see the module's notes), within `view.window` of its center or cut to the box of that half
/// side: `outlined` for the tiles within `view.outline_within` of the camera and `cores` for the rest (None:
/// `outlined` for all).
#[allow(clippy::too_many_arguments)]
pub fn level_bars(
    chart: &Chart, tiles: &Tiles, tables: &Tables, level: &Level, outlined: &[Bars], cores: Option<&[Bars]>, view: &View, m: &Measures,
) -> Result<Plain, Stop> {
    let n = tiles.face.len();
    let fits = [tiles.kind.len(), tiles.rot.len(), tiles.mirror.len(), tiles.ur.len(), tiles.vr.len(), tiles.ev_x.len(), tiles.ev_y.len(), tiles.sigma.len(), tiles.sigma_hi.len(), tiles.twist.len()]
        .iter()
        .all(|&len| len == n);
    if !fits || tiles.rel.len() != 2 * n || tiles.place.len() != 3 * n || tiles.sides.is_some_and(|(normals, offsets)| normals.len() != 8 * n || offsets.len() != 4 * n) {
        return bad("a level's tiles whose arrays don't fit");
    }
    if tables.orient.len() != tables.rots * 8 || tables.middles.len() != 2 * tables.radii.len() {
        return bad("a rule's tables that don't fit");
    }
    let kinds = tables.radii.len() as i64;
    if (0..n).any(|t| tiles.kind[t] < 0 || tiles.kind[t] >= kinds || tiles.rot[t] < 0 || tiles.rot[t] as usize >= tables.rots) {
        return bad("a tile of a kind or turn the rule hasn't");
    }
    for bars in outlined.iter().chain(cores.unwrap_or(&[])) {
        let corners = bars.counts.len() * bars.width;
        if bars.polygons.len() != 2 * corners || bars.codes.len() != bars.counts.len() || bars.counts.iter().any(|&c| c < 0 || c as usize > bars.width) || bars.probe.iter().any(|&q| q >= corners) {
            return bad("a motif's bars that don't fit");
        }
    }
    let job = Job { chart, tiles, tables, level };
    let mut out = Plain { corners: Vec::new(), sizes: Vec::new(), codes: Vec::new(), lift: f64::NEG_INFINITY, split: false, cover: None, left: Vec::new() };
    let bars_of = |motif: &'_ [Bars<'_>], kind: i64, mirror: bool| motif.iter().position(|b| b.kind == kind && b.mirror == mirror);
    for &kind in tables.kinds {
        if kind < 0 || kind >= kinds {
            return bad("a kind the rule's tables haven't");
        }
        for mirror in [false, true] {
            let every: Vec<usize> = (0..n).filter(|&t| tiles.kind[t] == kind && (tiles.mirror[t] != 0) == mirror).collect();
            if every.is_empty() {
                continue;
            }
            // Each tile's middle, and how far its corners can be from it (map units): only those that can reach
            // the window go on
            let middle = [tables.middles[2 * kind as usize], tables.middles[2 * kind as usize + 1]];
            let radius = tables.radii[kind as usize];
            let cents: Vec<[f64; 2]> = every
                .iter()
                .map(|&t| {
                    let turn = job.turn(t);
                    [tiles.rel[2 * t] + (turn[0][0] * middle[0] + turn[0][1] * middle[1]), tiles.rel[2 * t + 1] + (turn[1][0] * middle[0] + turn[1][1] * middle[1])]
                })
                .collect();
            let places = job.map(&every, &cents, 1)?;
            // (rows of `every` kept, with what each carries)
            let mut rows = Vec::new();
            let mut crossing = Vec::new();
            for (i, &t) in every.iter().enumerate() {
                let reach = radius * level.scale * tiles.sigma_hi[t];
                let within = if view.boxed {
                    (0..3).all(|k| (places[i][k] - view.center[k]).abs() - reach <= view.window)
                } else {
                    away(places[i], view.center) - reach <= view.window
                };
                if !within {
                    continue;
                }
                let mut across = false;
                if let Some((normals, offsets)) = tiles.sides {
                    // Tiles cut to their faces: those across a side of theirs are left, those past it dropped
                    let mut past = f64::NEG_INFINITY;
                    for s in 0..4 {
                        past = most(past, normals[8 * t + 2 * s] * cents[i][0] + normals[8 * t + 2 * s + 1] * cents[i][1] - offsets[4 * t + s]);
                    }
                    if !(past <= radius) {
                        continue;
                    }
                    across = past > -radius;
                }
                rows.push((i, reach));
                crossing.push(across);
            }
            if rows.is_empty() {
                continue;
            }
            let count = rows.len();
            let which: Vec<usize> = rows.iter().map(|&(i, _)| every[i]).collect();
            // Each tile's distance from the camera, for its outlines and its bars' room
            let mut distance = vec![f64::INFINITY; count];
            let mut close = vec![true; count];
            if let Some(camera) = view.camera {
                for (j, &(i, reach)) in rows.iter().enumerate() {
                    let far = away(places[i], camera);
                    close[j] = far <= view.outline_within;
                    distance[j] = most(far - reach, view.height);
                }
            }
            let two = view.camera.is_some() && cores.is_some();
            // The longest piece where the camera is nearest (level units): by how the face bends, and by the room
            // the layer over this one leaves toward the camera (each tile's frame's)
            let bend: Vec<f64> = which.iter().map(|&t| tiles.twist[t] * level.scale * level.small).collect();
            let mut longest: Vec<f64> = (0..count).map(|j| if bend[j] > 0.0 { (m.bar_flatness * distance[j] / bend[j]).sqrt() } else { f64::INFINITY }).collect();
            // ... and how far along a bar the camera's distance has surely grown fourfold (its bands, split_along())
            let mut step: Vec<f64> = (0..count).map(|j| 4.0 * distance[j] / (level.scale * most(tiles.sigma[which[j]], 1e-300))).collect();
            let mut measured: Option<Measured> = None;
            if let Some(camera) = view.camera {
                if bend.iter().any(|&b| b > 0.0) {
                    let frames = job.frames(&which)?;
                    let (mut allowed, mut rise, mut over) = (Vec::with_capacity(count), Vec::with_capacity(count), Vec::with_capacity(count));
                    for j in 0..count {
                        let (room, up, layers, toward) = push_rooms(m, &frames[j], camera, distance[j], view.height, view.height * (1.0 / m.split_ahead - 1.0));
                        let by_push = if up > 0.0 { (4.0 * room / up).sqrt() } else { f64::INFINITY };
                        if by_push < longest[j] {
                            longest[j] = by_push;
                            // Out along a bar the room grows with the camera's height over the surface: room for
                            // pieces twice as long once the surface's rise is three times the height here
                            step[j] = least(step[j], (3.0 * layers / if up > 0.0 { up } else { 1.0 }).sqrt());
                        }
                        allowed.push(least(m.bar_flatness * distance[j], room));
                        rise.push(up);
                        over.push(toward);
                    }
                    measured = Some((frames, allowed, rise, over));
                }
            }
            // Where any bar is cut: each tile's camera point in its level units (its blend taken as affine there)
            let span = [Some(outlined), if two { cores } else { None }]
                .iter()
                .flatten()
                .filter_map(|motif| bars_of(motif, kind, mirror).map(|found| motif[found].span))
                .fold(f64::NEG_INFINITY, f64::max);
            let mut seen = vec![[0.0, 0.0]; count];
            if let Some(camera) = view.camera {
                if longest.iter().any(|&long| long < span) {
                    let corners: Vec<[f64; 2]> = which
                        .iter()
                        .flat_map(|&t| {
                            let (x, y) = (tiles.rel[2 * t], tiles.rel[2 * t + 1]);
                            [[x + 0.0, y + 0.0], [x + 1.0, y + 0.0], [x + 0.0, y + 1.0]]
                        })
                        .collect();
                    let p = job.map(&which, &corners, 3)?;
                    for (j, &t) in which.iter().enumerate() {
                        let (o, e0, e1) = (p[3 * j], p[3 * j + 1], p[3 * j + 2]);
                        let axes = [[0, 1, 2].map(|k| e0[k] - o[k]), [0, 1, 2].map(|k| e1[k] - o[k])];
                        let to = [0, 1, 2].map(|k| camera[k] - o[k]);
                        let gram = [dot(axes[0], axes[0]), dot(axes[0], axes[1]), dot(axes[1], axes[1])];
                        let rhs = [dot(axes[0], to), dot(axes[1], to)];
                        let det = gram[0] * gram[2] - gram[1] * gram[1];
                        let (a, b) = ((gram[2] * rhs[0] - gram[1] * rhs[1]) / det, (gram[0] * rhs[1] - gram[1] * rhs[0]) / det);
                        // (numpy's nan_to_num: what isn't a number 0, the infinite the greatest float)
                        let finite = |x: f64| if x.is_nan() { 0.0 } else { x.clamp(f64::MIN, f64::MAX) };
                        seen[j] = [tiles.rel[2 * t] + finite(a), tiles.rel[2 * t + 1] + finite(b)];
                    }
                }
            }
            for group in 0..if two { 2 } else { 1 } {
                let motif = if group == 1 { cores.unwrap() } else { outlined };
                let picked: Vec<usize> = (0..count).filter(|&j| !two || close[j] == (group == 0)).collect();
                let Some(found) = bars_of(motif, kind, mirror) else { continue };
                let bars = &motif[found];
                if picked.is_empty() || bars.counts.is_empty() {
                    continue;
                }
                // The tiles whose bars are all short enough to stay whole, and not across a side of their face
                // (cut to a box, none stays whole)
                let (whole, mut rest): (Vec<usize>, Vec<usize>) = picked.iter().partition(|&&j| !view.boxed && !(longest[j] < bars.span) && !crossing[j]);
                let corner = |p: usize| [bars.polygons[2 * p], bars.polygons[2 * p + 1]];
                let polygons = bars.counts.len();
                if !whole.is_empty() {
                let frames: Vec<Frame> = match &measured {
                    Some((frames, _allowed, rise, over)) => {
                        // A whole tile's longest bar rises rise span^2 / 4 off the surface toward the camera at most:
                        // the lift is the least way down before one of them has more than its room (descent_room())
                        let mut top = f64::NEG_INFINITY;
                        for &j in &whole {
                            top = most(top, -descent_room(m, over[j], distance[j], camera_height(m, view.height), rise[j] * (bars.span * bars.span) / 4.0));
                        }
                        if top > out.lift {
                            out.lift = top;
                        }
                        whole.iter().map(|&j| frames[j]).collect()
                    }
                    None => job.frames(&whole.iter().map(|&j| which[j]).collect::<Vec<_>>())?,
                };
                // The patch's bend within a tile, unless it's under a float32 step of the tile by far (deep down)
                let size_of = |pick: &dyn Fn(&Frame) -> f64| frames.iter().map(pick).fold(f64::NEG_INFINITY, most);
                let bent_most = size_of(&|f: &Frame| f.bent.iter().flatten().fold(0.0f64, |a, &x| most(a, x.abs())));
                let g_most = size_of(&|f: &Frame| f.g.iter().flatten().fold(0.0f64, |a, &x| most(a, x.abs())));
                let second = if bent_most > 1e-12 * g_most {
                    if frames.iter().any(|f| f.bent[0].iter().chain(&f.bent[2]).any(|&x| x != 0.0)) { 2 } else { 1 }
                } else {
                    0
                };
                let mut good = vec![true; whole.len()];
                if !chart.flat() && !bars.probe.is_empty() {
                    // A curved patch's expansion held against the surface at the prototile's outermost corners: a
                    // tile it strays from by more than its bars may is left for a polygon at a time
                    let per = bars.probe.len();
                    let mut ideal = Vec::with_capacity(whole.len() * per);
                    for &j in &whole {
                        let t = which[j];
                        let turn = job.turn(t);
                        for &q in bars.probe {
                            let p = corner(q);
                            ideal.push([tiles.rel[2 * t] + (p[0] * turn[0][0] + p[1] * turn[0][1]), tiles.rel[2 * t + 1] + (p[0] * turn[1][0] + p[1] * turn[1][1])]);
                        }
                    }
                    let whole_rows: Vec<usize> = whole.iter().map(|&j| which[j]).collect();
                    let truth = job.map(&whole_rows, &ideal, per)?;
                    for (w, &j) in whole.iter().enumerate() {
                        let mut off = f64::NEG_INFINITY;
                        for (k, &q) in bars.probe.iter().enumerate() {
                            off = most(off, away(truth[w * per + k], frames[w].point(corner(q), second)));
                        }
                        let may = match &measured {
                            Some((_frames, allowed, _rise, _over)) => allowed[j],
                            None => m.bar_flatness * distance[j],
                        };
                        good[w] = off <= may;
                        if !good[w] {
                            rest.push(j);
                        }
                    }
                }
                // Each polygon's middle (of its own corners), and whether it's in the window
                let middles: Vec<[f64; 2]> = (0..polygons)
                    .map(|p| {
                        let own = bars.counts[p] as usize;
                        let mut sum = [0.0, 0.0];
                        for k in 0..own {
                            let c = corner(p * bars.width + k);
                            sum = [sum[0] + c[0], sum[1] + c[1]];
                        }
                        [sum[0] / most(own as f64, 1.0), sum[1] / most(own as f64, 1.0)]
                    })
                    .collect();
                let mut sizes: Vec<i64> = bars.counts.to_vec();
                sizes.sort_unstable();
                sizes.dedup();
                for size in sizes {
                    for (w, frame) in frames.iter().enumerate() {
                        if !good[w] {
                            continue;
                        }
                        for p in (0..polygons).filter(|&p| bars.counts[p] == size) {
                            if !(away(frame.point(middles[p], second), view.center) <= view.window) {
                                continue;
                            }
                            for k in 0..size as usize {
                                out.corners.extend_from_slice(&frame.point(corner(p * bars.width + k), second));
                            }
                            out.sizes.push(size);
                            out.codes.push(bars.codes[p]);
                        }
                    }
                }
                }
                if rest.is_empty() {
                    continue;
                }
                // The rest a polygon at a time: cut to its face, and across into pieces
                rest.sort_unstable();
                // One row a bar polygon: its tile (in its group), its code, its corners in level units
                let mut rows: Vec<(usize, i8, Vec<[f64; 2]>)> = Vec::new();
                for &j in &rest {
                    let t = which[j];
                    let turn = job.turn(t);
                    for p in 0..polygons {
                        let mut polygon: Vec<[f64; 2]> = (0..bars.counts[p] as usize)
                            .map(|k| {
                                let c = corner(p * bars.width + k);
                                [turn[0][0] * c[0] + turn[0][1] * c[1] + tiles.rel[2 * t], turn[1][0] * c[0] + turn[1][1] * c[1] + tiles.rel[2 * t + 1]]
                            })
                            .collect();
                        if let Some((normals, offsets)) = tiles.sides {
                            for s in 0..4 {
                                polygon = clip(&polygon, [normals[8 * t + 2 * s], normals[8 * t + 2 * s + 1]], offsets[4 * t + s]);
                            }
                            // Slivers left where a bar's side lies along a face's side dropped
                            if !(polygon.len() >= 3 && area(&polygon).abs() > SLIVER) {
                                continue;
                            }
                        }
                        rows.push((j, bars.codes[p], polygon));
                    }
                }
                if view.boxed {
                    // Cut to the box first, in map units with the level units carried along (a cut's new corner is
                    // the same mix of the corners in both, so it's put back on the face), then split what's left: a
                    // coarse level's bars are long, and split whole, most of the pieces were cut away after
                    let (mut of, mut flat) = (Vec::new(), Vec::new());
                    for (j, _code, polygon) in &rows {
                        for p in polygon {
                            of.push(which[*j]);
                            flat.push([number(p[0]), number(p[1])]);
                        }
                    }
                    let mut mapped = job.map(&of, &flat, 1)?.into_iter();
                    let (mut inside, mut across) = (Vec::new(), Vec::new());
                    for (j, code, polygon) in rows {
                        let places: Vec<V3> = mapped.by_ref().take(polygon.len()).map(|p| [p[0] - view.center[0], p[1] - view.center[1], p[2] - view.center[2]]).collect();
                        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
                        for p in &places {
                            for k in 0..3 {
                                lo[k] = least(lo[k], p[k]);
                                hi[k] = most(hi[k], p[k]);
                            }
                        }
                        if !(0..3).all(|k| hi[k] >= -view.window && lo[k] <= view.window) {
                            continue;
                        }
                        if (0..3).all(|k| lo[k] >= -view.window && hi[k] <= view.window) {
                            inside.push((j, code, polygon));
                            continue;
                        }
                        let mut mixed: Vec<[f64; 5]> = places.iter().zip(&polygon).map(|(p, q)| [p[0], p[1], p[2], q[0], q[1]]).collect();
                        for axis in 0..3 {
                            for sign in [1.0, -1.0] {
                                mixed = clip5(&mixed, axis, sign, view.window);
                            }
                        }
                        if mixed.len() >= 3 {
                            across.push((j, code, mixed.iter().map(|p| [p[3], p[4]]).collect()));
                        }
                    }
                    inside.extend(across);
                    rows = inside;
                    if let (Some(reach), None) = (view.cover_reach, out.cover) {
                        // Only a bar at least the disk's width across (in level units, at its face's greatest
                        // stretch) can hold it: the rest aren't placed for it
                        let wide: Vec<&(usize, i8, Vec<[f64; 2]>)> = rows
                            .iter()
                            .filter(|(j, _code, polygon)| {
                                let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
                                for p in polygon {
                                    for k in 0..2 {
                                        lo[k] = least(lo[k], p[k]);
                                        hi[k] = most(hi[k], p[k]);
                                    }
                                }
                                least(hi[0] - lo[0], hi[1] - lo[1]) >= 2.0 * reach / (level.scale * most(tiles.sigma_hi[which[*j]], 1e-300))
                            })
                            .collect();
                        if !wide.is_empty() {
                            let (mut of, mut flat) = (Vec::new(), Vec::new());
                            for (j, _code, polygon) in &wide {
                                for p in polygon {
                                    of.push(which[*j]);
                                    flat.push([number(p[0]), number(p[1])]);
                                }
                            }
                            let mut mapped = job.map(&of, &flat, 1)?.into_iter();
                            let cut: Vec<(Vec<V3>, i8)> = wide.iter().map(|(_j, code, polygon)| (mapped.by_ref().take(polygon.len()).collect(), *code)).collect();
                            out.cover = covering(&cut, view.center, reach);
                        }
                    }
                }
                let mut pieces = Vec::new();
                for (j, code, polygon) in &rows {
                    match split_along(polygon, longest[*j], seen[*j], step[*j], span) {
                        Some(cut) => pieces.extend(cut.into_iter().map(|ideal| Piece { tile: which[*j], j: *j, code: *code, ideal, places: Vec::new() })),
                        None => pieces.push(Piece { tile: which[*j], j: *j, code: *code, ideal: polygon.clone(), places: Vec::new() }),
                    }
                }
                out.split |= pieces.len() > rows.len();
                job.place(&mut pieces)?;
                if let (Some((_frames, allowed, rise, _over)), Some(camera)) = (&measured, view.camera) {
                    // Measured: a piece where its tile curves up toward the camera (elsewhere they sag away), unless
                    // the face's bound on its bend already holds it to half its room either way
                    let check: Vec<bool> = pieces
                        .iter()
                        .map(|piece| {
                            let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
                            for p in &piece.ideal {
                                for k in 0..2 {
                                    lo[k] = least(lo[k], p[k]);
                                    hi[k] = most(hi[k], p[k]);
                                }
                            }
                            let size = (hi[0] - lo[0]) * (hi[0] - lo[0]) + (hi[1] - lo[1]) * (hi[1] - lo[1]);
                            (view.boxed || rise[piece.j] > 0.0) && !(bend[piece.j] * size <= 0.5 * allowed[piece.j])
                        })
                        .collect();
                    let (kept, halved, piece_lift) = job.halve_off(pieces, &check, camera, view.height, m)?;
                    pieces = kept;
                    out.split |= halved;
                    if piece_lift > out.lift {
                        out.lift = piece_lift;
                    }
                }
                let mut sizes: Vec<usize> = pieces.iter().map(|piece| piece.places.len()).collect();
                sizes.sort_unstable();
                sizes.dedup();
                for size in sizes {
                    for piece in pieces.iter().filter(|piece| piece.places.len() == size) {
                        let mut middle = [0.0; 3];
                        for p in &piece.places {
                            middle = [middle[0] + p[0], middle[1] + p[1], middle[2] + p[2]];
                        }
                        middle = middle.map(|x| x / size as f64);
                        if !view.boxed && !(away(middle, view.center) <= view.window) {
                            continue;
                        }
                        for p in &piece.places {
                            out.corners.extend_from_slice(p);
                        }
                        out.sizes.push(size as i64);
                        out.codes.push(piece.code);
                    }
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::Bilinear;

    /// One flat unit square in the xy plane, its frame the square's own; a level of unit tiles, one map unit each.
    fn drawn(rel: [f64; 2], sides: Option<(&[f64], &[f64])>, window: f64) -> Plain {
        let chart = Bilinear::new(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]], &[vec![0, 1, 2, 3]]).unwrap();
        let tiles = Tiles {
            face: &[0], kind: &[0], rot: &[0], mirror: &[0], rel: &rel, place: &[0.0, 0.0, 0.0], ur: &[0.0], vr: &[0.0], ev_x: &[0.0], ev_y: &[1.0],
            sigma: &[1.0], sigma_hi: &[1.0], twist: &[0.0], sides,
        };
        let tables = Tables { kinds: &[0], rots: 1, orient: &[1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, -1.0], middles: &[0.5, 0.5], radii: &[0.75] };
        // A square bar and a triangle, in the prototile's units
        let polygons = [0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 0.25, 0.25, 0.75, 0.25, 0.5, 0.75, f64::NAN, f64::NAN];
        let bars = [Bars { kind: 0, mirror: false, polygons: &polygons, counts: &[4, 3], codes: &[0, 4], width: 4, span: 2.0f64.sqrt(), probe: &[0, 2] }];
        let view = View { center: [0.0; 3], window, boxed: false, cover_reach: None, camera: Some([0.5, 0.5, 5.0]), outline_within: 0.0, height: 2.5 };
        let measures = Measures { bar_flatness: 2e-3, push_share: 0.5, push_step: 100000.0 / 16777216.0, push_least_height: 0.25, push_least_sin: 0.017, split_ahead: 0.5 };
        level_bars(&Chart::Flat(&chart), &tiles, &tables, &Level { scale: 0.125, small: 0.125, unit: None }, &bars, None, &view, &measures).unwrap()
    }

    #[test]
    fn a_tile_on_a_flat_face_is_its_place_and_frame_times_its_bars() {
        // The tile two level units along x: its bars an eighth of a map unit a level unit, the triangle first (sizes
        // in order)
        let out = drawn([2.0, 0.0], None, 10.0);
        assert_eq!((out.sizes.clone(), out.codes.clone(), out.left.clone()), (vec![3, 4], vec![4, 0], vec![]));
        let wanted = [0.28125, 0.03125, 0.0, 0.34375, 0.03125, 0.0, 0.3125, 0.09375, 0.0, 0.25, 0.0, 0.0, 0.375, 0.0, 0.0, 0.375, 0.125, 0.0, 0.25, 0.125, 0.0];
        assert_eq!(out.corners.len(), wanted.len());
        assert!(out.corners.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 1e-15), "{:?}", out.corners);
        assert_eq!(out.lift, f64::NEG_INFINITY);
        // Out of the window: nothing, and nothing left
        let out = drawn([2.0, 0.0], None, 0.1);
        assert!(out.sizes.is_empty() && out.left.is_empty());
    }

    #[test]
    fn a_tile_across_its_faces_side_is_cut_to_it() {
        // The face's side x <= 2.25 level units: the tile's middle is 2.5, a quarter past it, within its reach.
        // Its square bar is cut to a quarter of its width, its triangle (from 2.25 on) to nothing
        let normals = [1.0, 0.0, -1.0, 0.0, 0.0, 1.0, 0.0, -1.0];
        let out = drawn([2.0, 0.0], Some((&normals, &[2.25, 0.0, 8.0, 0.0])), 10.0);
        assert_eq!((out.sizes.clone(), out.codes.clone(), out.left.clone(), out.split), (vec![4], vec![0], vec![], false));
        let (xs, ys): (Vec<f64>, Vec<f64>) = out.corners.chunks_exact(3).map(|c| (c[0], c[1])).unzip();
        let reach = |v: &[f64]| (v.iter().cloned().fold(f64::INFINITY, f64::min), v.iter().cloned().fold(f64::NEG_INFINITY, f64::max));
        assert_eq!((reach(&xs), reach(&ys)), ((0.25, 0.28125), (0.0, 0.125)));
        // Far past it (more than its reach): not the level's to draw at all
        let out = drawn([2.0, 0.0], Some((&normals, &[1.0, 0.0, 8.0, 0.0])), 10.0);
        assert!(out.sizes.is_empty() && out.left.is_empty());
    }
}
