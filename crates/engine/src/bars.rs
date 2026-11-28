//! A floor level's bars: each tile's share of its motif, as polygons of map points for the host to draw.
//!
//! [`plain_bars`] draws the tiles whose bars can stay whole: each one's place and frame on the surface (its chart's
//! expansion about it, to its second terms) times its prototile's bars, the corners of a kind's bars one product for
//! all its tiles. The tiles it can't draw so (a bar too long for how the surface bends there, a tile across its
//! face's side, an expansion that strays from the surface) are named, for whoever cuts bars into pieces.

// (Comparisons are written as numpy's: `!(a <= b)` takes a number that isn't one as not within, where `a > b`
// would take it as within.)
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use crate::chart::{Bilinear, V3};
use crate::smooth::{Smooth, Stop};

/// The shape the tiles are on: a mesh's flat or twisted faces, or its smooth limit surface.
pub enum Chart<'a> {
    Flat(&'a Bilinear),
    Smooth(&'a Smooth),
}

/// A level's tiles, each with what its face gives it: its kind, turn and mirroring, its place from its face's root in
/// level units (`rel`), the root's map place and (u, v) (`place`, `ur`, `vr`), the face's frame (`ev_x`, `ev_y`: its
/// second side's direction), the most a step of its parameters moves its point (`sigma_hi`) and how much it bends
/// (`twist`), and, on a mesh whose tiles are cut to their faces, the face's sides as half planes in level units from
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

/// Where the level is drawn: within `window` of `center`; for the drone's camera (if any), its tiles within
/// `outline_within` of it outlined; cut for a drone `height` high.
pub struct View {
    pub center: V3,
    pub window: f64,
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

/// What [`plain_bars`] drew: polygons as corners in a row (three numbers each), how many corners each has, each
/// one's code; how far the camera may come down before a bar stands off toward it by more than the layer over it
/// has room for (`lift`: -inf where none was measured); and the tiles left (`left`: rows of the level's tiles).
pub struct Plain {
    pub corners: Vec<f64>,
    pub sizes: Vec<i64>,
    pub codes: Vec<i8>,
    pub lift: f64,
    pub left: Vec<usize>,
}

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

impl Chart<'_> {
    fn flat(&self) -> bool {
        matches!(self, Chart::Flat(_))
    }

    /// Tiles' points (their faces' roots at `ur`, `vr`) `per` steps (du, dv) each of `small` from their roots,
    /// over `small`: three numbers a point.
    #[allow(clippy::too_many_arguments)]
    fn steps(&self, face: &[i64], ur: &[f64], vr: &[f64], du: &[f64], dv: &[f64], per: usize, level: &Level) -> Result<Vec<f64>, Stop> {
        match self {
            Chart::Smooth(chart) => chart.step(face, ur, vr, du, dv, per, level.small, level.unit),
            Chart::Flat(chart) => {
                let mut out = Vec::with_capacity(du.len() * 3);
                for t in 0..face.len() {
                    for q in t * per..(t + 1) * per {
                        out.extend_from_slice(&chart.step(face[t] as usize, ur[t], vr[t], du[q], dv[q], level.small));
                    }
                }
                Ok(out)
            }
        }
    }

    /// Faces' first and second derivatives at (u, v): d/du, d/dv, d2/du2, d2/du dv, d2/dv2, three numbers a point
    /// each.
    fn derivatives(&self, face: &[i64], u: &[f64], v: &[f64]) -> Result<Vec<Vec<f64>>, Stop> {
        match self {
            Chart::Smooth(chart) => chart.evaluate(face, u, v, &[(1, 0), (0, 1), (2, 0), (1, 1), (0, 2)], None),
            Chart::Flat(chart) => {
                let mut out: Vec<Vec<f64>> = (0..5).map(|_| Vec::with_capacity(face.len() * 3)).collect();
                for t in 0..face.len() {
                    let (ju, jv) = chart.jacobian(face[t] as usize, u[t], v[t]);
                    let (uu, uv, vv) = chart.hessian(face[t] as usize);
                    for (k, vector) in [ju, jv, uu, uv, vv].iter().enumerate() {
                        out[k].extend_from_slice(vector);
                    }
                }
                Ok(out)
            }
        }
    }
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
type Measured = (Vec<Frame>, Vec<f64>, Vec<f64>, Vec<f64>);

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
        let steps = self.chart.steps(&face, &ur, &vr, &du, &dv, per, self.level)?;
        let mut out = Vec::with_capacity(ideal.len());
        for (i, &t) in rows.iter().enumerate() {
            for q in i * per..(i + 1) * per {
                out.push([0, 1, 2].map(|k| tiles.place[3 * t + k] + self.level.scale * steps[3 * q + k]));
            }
        }
        Ok(out)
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

/// For a tile's frame: the room its bars have toward the camera (come down by `drop`), how fast a straight piece
/// across it rises off the surface toward the camera at most, and the camera's height over it as it is, in layers.
fn push_rooms(m: &Measures, frame: &Frame, camera: V3, distance: f64, height: f64, drop: f64) -> (f64, f64, f64) {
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
    (room, rise, over)
}

/// The level's bars whose tiles can be drawn whole (see the module's notes), within `view.window` of its center:
/// `outlined` for the tiles within `view.outline_within` of the camera and `cores` for the rest (None: `outlined`
/// for all).
#[allow(clippy::too_many_arguments)]
pub fn plain_bars(
    chart: &Chart, tiles: &Tiles, tables: &Tables, level: &Level, outlined: &[Bars], cores: Option<&[Bars]>, view: &View, m: &Measures,
) -> Result<Plain, Stop> {
    let n = tiles.face.len();
    let fits = [tiles.kind.len(), tiles.rot.len(), tiles.mirror.len(), tiles.ur.len(), tiles.vr.len(), tiles.ev_x.len(), tiles.ev_y.len(), tiles.sigma_hi.len(), tiles.twist.len()]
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
    let mut out = Plain { corners: Vec::new(), sizes: Vec::new(), codes: Vec::new(), lift: f64::NEG_INFINITY, left: Vec::new() };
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
                if !(away(places[i], view.center) - reach <= view.window) {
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
            let mut measured: Option<Measured> = None;
            if let Some(camera) = view.camera {
                if bend.iter().any(|&b| b > 0.0) {
                    let frames = job.frames(&which)?;
                    let (mut allowed, mut rise, mut over) = (Vec::with_capacity(count), Vec::with_capacity(count), Vec::with_capacity(count));
                    for j in 0..count {
                        let (room, up, layers) = push_rooms(m, &frames[j], camera, distance[j], view.height, view.height * (1.0 / m.split_ahead - 1.0));
                        let by_push = if up > 0.0 { (4.0 * room / up).sqrt() } else { f64::INFINITY };
                        if by_push < longest[j] {
                            longest[j] = by_push;
                        }
                        allowed.push(least(m.bar_flatness * distance[j], room));
                        rise.push(up);
                        over.push(layers);
                    }
                    measured = Some((frames, allowed, rise, over));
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
                let (whole, rest): (Vec<usize>, Vec<usize>) = picked.iter().partition(|&&j| !(longest[j] < bars.span) && !crossing[j]);
                out.left.extend(rest.iter().map(|&j| which[j]));
                if whole.is_empty() {
                    continue;
                }
                let frames: Vec<Frame> = match &measured {
                    Some((frames, _allowed, rise, over)) => {
                        // A whole tile's longest bar rises rise span^2 / 4 off the surface toward the camera at most
                        let mut top = f64::NEG_INFINITY;
                        for &j in &whole {
                            top = most(top, rise[j] * (bars.span * bars.span) / 4.0 / (m.push_share * m.push_step) - over[j]);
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
                let corner = |p: usize| [bars.polygons[2 * p], bars.polygons[2 * p + 1]];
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
                            out.left.push(which[j]);
                        }
                    }
                }
                // Each polygon's middle (of its own corners), and whether it's in the window
                let polygons = bars.counts.len();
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
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One flat unit square in the xy plane, its frame the square's own; a level of unit tiles, one map unit each.
    fn drawn(rel: [f64; 2], sides: Option<(&[f64], &[f64])>, window: f64) -> Plain {
        let chart = Bilinear::new(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]], &[vec![0, 1, 2, 3]]).unwrap();
        let tiles = Tiles {
            face: &[0], kind: &[0], rot: &[0], mirror: &[0], rel: &rel, place: &[0.0, 0.0, 0.0], ur: &[0.0], vr: &[0.0], ev_x: &[0.0], ev_y: &[1.0],
            sigma_hi: &[1.0], twist: &[0.0], sides,
        };
        let tables = Tables { kinds: &[0], rots: 1, orient: &[1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, -1.0], middles: &[0.5, 0.5], radii: &[0.75] };
        // A square bar and a triangle, in the prototile's units
        let polygons = [0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 0.25, 0.25, 0.75, 0.25, 0.5, 0.75, f64::NAN, f64::NAN];
        let bars = [Bars { kind: 0, mirror: false, polygons: &polygons, counts: &[4, 3], codes: &[0, 4], width: 4, span: 2.0f64.sqrt(), probe: &[0, 2] }];
        let view = View { center: [0.0; 3], window, camera: Some([0.5, 0.5, 5.0]), outline_within: 0.0, height: 2.5 };
        let measures = Measures { bar_flatness: 2e-3, push_share: 0.5, push_step: 100000.0 / 16777216.0, push_least_height: 0.25, push_least_sin: 0.017, split_ahead: 0.5 };
        plain_bars(&Chart::Flat(&chart), &tiles, &tables, &Level { scale: 0.125, small: 0.125, unit: None }, &bars, None, &view, &measures).unwrap()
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
    fn a_tile_across_its_faces_side_is_left() {
        // The face's side x <= 2.25 level units: the tile's middle is 2.5, a quarter past it, within its reach
        let normals = [1.0, 0.0, -1.0, 0.0, 0.0, 1.0, 0.0, -1.0];
        let out = drawn([2.0, 0.0], Some((&normals, &[2.25, 0.0, 8.0, 0.0])), 10.0);
        assert!(out.sizes.is_empty());
        assert_eq!(out.left, vec![0]);
        // Far past it (more than its reach): not the level's to draw at all
        let out = drawn([2.0, 0.0], Some((&normals, &[1.0, 0.0, 8.0, 0.0])), 10.0);
        assert!(out.sizes.is_empty() && out.left.is_empty());
    }
}
