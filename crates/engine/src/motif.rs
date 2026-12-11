//! The floors' motifs: what a floor draws on each of its tiles, the same on every tile of a kind at every level (the
//! add-on's motif.py, with the rules' own lines and what surface_substitution.py makes of a motif for a build).
//!
//! A motif is flat pieces per kind of tile: convex polygons in the kind's prototile frame (the tile's own units), each
//! a bar's core or one of its outline strips, each painted one of the motif's paints. Two families:
//! - Strapwork on a substitution rule's prototiles ([`Motif::hankin`]: girih strapwork by Hankin's method, bars along
//!   the lines that meet the tiles' edges at a contact angle, [`lines`]; [`Motif::edges`]: each prototile's first two
//!   sides as bars), every bar cut to its own tile ([`tile_pieces`]), since two tiles' bars meet at an edge and would
//!   overlap in one plane. With an outline each bar is a core between two strips ([`outlined`]).
//! - Pieces on a lattice's cells ([`Motif::cells`]): convex polygons given in a cell's units, each with a paint, cut to
//!   the unit square and to its two halves (a triangle face's cells, [`CELLS`]), what sticks out of a cell drawn by
//!   the cell it sticks into.
//!
//! Every motif is laid out alike ([`Laid`]): padded corner arrays, the same with each polygon's corners the other
//! way round for mirrored tiles, whether each polygon is an outline strip, its paint and its bounding box. From
//! there a level's build takes [`Laid::level`] (a [`crate::bars::Bars`]: codes, the longest bar, the outermost
//! corners), and the question of which bar a point is in takes [`Motif::inside`].
//!
//! The arithmetic is the add-on's, term for term and in its order, so the polygons come out in its order with its
//! corners first; what its numpy hands to a BLAS (dot products, a polygon's area) is summed here left to right, so a
//! number can differ from the add-on's in its last bits. The tangent, arc cosine and hypotenuse are the platform's.

use crate::bars;
use crate::inside;
use crate::rule::Rule;
use std::collections::BTreeMap;

/// A point of a prototile or a cell: x and y in the tile's own units
pub type Point = [f64; 2];
/// A bar's middle line, from one end to the other
pub type Segment = [Point; 2];

/// A face's code in a level's build (the add-on's surface_substitution.CORE, STRIP, BLEND): a bar's core, an outline
/// strip, a far bar drawn whole in the mean of its core's and strips' colors; plus [`CODES`] times its paint
pub const CORE: i8 = 0;
pub const STRIP: i8 = 1;
pub const BLEND: i8 = 2;
pub const CODES: i8 = 3;

/// A square lattice's kinds of cell ([`Motif::cells`]): the square, and its halves either side of its diagonal, up
/// and down (a triangle face's cells, in its own (u, v))
pub const CELLS: [&[Point]; 3] =
    [&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], &[[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]], &[[1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]];
/// A piece cut to its cell smaller than this (cell units squared) is left out: a sliver where it only touches the cell
pub const PIECE_SLIVER: f64 = 1e-12;
/// [`outlined`]: how close (prototile units) two ends are to be one joint, and a point to be on a piece's edge
pub const JOINT: f64 = 1e-9;
/// A bar's end on its piece's edge reaches this many half widths past it before it's cut there, so a bar that meets
/// the edge at a slant still fills to it (20 is enough down to 3 degrees)
pub const REACH_PAST: f64 = 20.0;

fn add(a: Point, b: Point) -> Point {
    [a[0] + b[0], a[1] + b[1]]
}

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}

fn times(a: Point, k: f64) -> Point {
    [a[0] * k, a[1] * k]
}

fn over(a: Point, k: f64) -> Point {
    [a[0] / k, a[1] / k]
}

fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn length(a: Point) -> f64 {
    a[0].hypot(a[1])
}

/// A vector turned a quarter turn to its left
fn perp(a: Point) -> Point {
    [-a[1], a[0]]
}

/// Python's max of two: the first unless the second is greater
fn py_max(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}

/// Python's min of two: the first unless the second is less
fn py_min(a: f64, b: f64) -> f64 {
    if b < a { b } else { a }
}

// ----- cutting -----

/// A convex polygon cut to the left of the line from a to b. Its corners stay in their order, from the first one
/// kept; a corner on the line is kept.
pub fn clip_to_left(polygon: &[Point], a: Point, b: Point) -> Vec<Point> {
    let e = sub(b, a);
    let side = |p: Point| e[0] * (p[1] - a[1]) - e[1] * (p[0] - a[0]);
    let mut out = Vec::with_capacity(polygon.len() + 1);
    for (i, &p) in polygon.iter().enumerate() {
        let q = polygon[(i + 1) % polygon.len()];
        let (sp, sq) = (side(p), side(q));
        if sp >= 0.0 {
            out.push(p);
        }
        if (sp >= 0.0) != (sq >= 0.0) {
            out.push(add(p, times(sub(q, p), sp / (sp - sq))));
        }
    }
    out
}

/// A polygon's area, positive counterclockwise.
pub fn polygon_area(polygon: &[Point]) -> f64 {
    let n = polygon.len();
    let (mut forward, mut back) = (0.0, 0.0);
    for i in 0..n {
        let next = polygon[(i + 1) % n];
        forward += polygon[i][0] * next[1];
        back += polygon[i][1] * next[0];
    }
    0.5 * (forward - back)
}

/// A convex polygon less a convex hole (both counterclockwise), as convex polygons: the part outside each of the
/// hole's edges in turn, inside the ones before it (the polygon itself if the two don't overlap).
pub fn subtract_convex(polygon: &[Point], hole: &[Point]) -> Vec<Vec<Point>> {
    let mut common = polygon.to_vec();
    for k in 0..hole.len() {
        common = clip_to_left(&common, hole[k], hole[(k + 1) % hole.len()]);
        if common.len() < 3 {
            return vec![polygon.to_vec()];
        }
    }
    if polygon_area(&common) <= 1e-12 * py_max(polygon_area(polygon), 1e-300) {
        return vec![polygon.to_vec()];
    }
    let (mut out, mut rest) = (Vec::new(), polygon.to_vec());
    for k in 0..hole.len() {
        let (a, b) = (hole[k], hole[(k + 1) % hole.len()]);
        let outside = clip_to_left(&rest, b, a);
        if outside.len() >= 3 && polygon_area(&outside) > 0.0 {
            out.push(outside);
        }
        rest = clip_to_left(&rest, a, b);
        if rest.len() < 3 {
            return out;
        }
    }
    out
}

/// The strip of a quad whose corners 0 to 1 and 3 to 2 run along it, from `start` to `end` of the way across it (0
/// the side through corners 0 and 1, 1 the other): for a mitered outline quad, a narrower one with the same miters,
/// so the strips of neighboring quads still meet edge to edge.
pub fn across(quad: &[Point; 4], start: f64, end: f64) -> [Point; 4] {
    let (side, other) = ([quad[0], quad[1]], [quad[3], quad[2]]);
    let at = |k: usize, share: f64| add(side[k], times(sub(other[k], side[k]), share));
    [at(0, start), at(1, start), at(1, end), at(0, end)]
}

/// How one end of a bar is treated ([`outlined`]): how far past the end the bar reaches, and the half plane it's cut
/// to there, if any (the left of the line through the two points)
type End = (f64, Option<(Point, Point)>);

/// A tile's bars with outlines, cut to its pieces: (polygons, whether each is an outline strip). Each bar (a
/// segment, `half_width` either side) is a core (half width `(1 - 2 outline) half_width`) and two strips from there
/// to its full width, one each side. So that nothing overlaps in one plane but polygons of one color:
/// - Two bars ending at the same point inside the tile (a star's tip) are cut on the angle's bisector there: the
///   cores and both pairs of strips meet in clean miters.
/// - A bar ending on a piece's edge (where its line runs on into the next tile, or a half's base) reaches well past
///   it and is cut there, so it runs on seamlessly from the next tile's, cut the same way.
/// - Where bars cross, the cores win: each strip has every other bar's core cut out of it (convex differences), so
///   crossing strands meet in a plain patch of the level's color, the same from both tiles at a crossing on an edge.
///
/// The cores come first, in the segments' order, then each bar's strips (its right one, then its left), each cut
/// to the pieces in their order.
pub fn outlined(segments: &[Segment], pieces: &[Vec<Point>], half_width: f64, outline: f64) -> (Vec<Vec<Point>>, Vec<bool>) {
    let (h, h_c) = (half_width, half_width * (1.0 - 2.0 * outline));
    let edges: Vec<(Point, Point)> =
        pieces.iter().flat_map(|piece| (0..piece.len()).map(move |i| (piece[i], piece[(i + 1) % piece.len()]))).collect();
    let on_edge = |p: Point| {
        edges.iter().any(|&(a, b)| {
            let e = sub(b, a);
            let t = dot(sub(p, a), e) / dot(e, e);
            (-JOINT..=1.0 + JOINT).contains(&t) && (e[0] * (p[1] - a[1]) - e[1] * (p[0] - a[0])).abs() <= JOINT * length(e)
        })
    };
    // Each end's treatment
    let mut ends: Vec<[End; 2]> = Vec::with_capacity(segments.len());
    for (i, &[a, b]) in segments.iter().enumerate() {
        let treat = |p: Point, away: Point| -> End {
            // Along the bar, out past this end
            let out = over(sub(p, away), length(sub(p, away)));
            // The other bars' ends at this one: each one's far end
            let mut others = Vec::new();
            for (j, &[q0, q1]) in segments.iter().enumerate() {
                if j != i {
                    for (q, r) in [(q0, q1), (q1, q0)] {
                        if length(sub(q, p)) <= JOINT {
                            others.push(r);
                        }
                    }
                }
            }
            if on_edge(p) {
                return (REACH_PAST * h, None);
            }
            if others.len() == 1 {
                let theirs = over(sub(others[0], p), length(sub(others[0], p)));
                if dot(out, theirs).abs() < 1.0 - 1e-9 {
                    // The bisector of the angle between the two bars: this bar keeps the side its own body is on
                    let mine = [-out[0], -out[1]];
                    let bisector = add(mine, theirs);
                    let half_angle = py_max(-1.0, py_min(1.0, dot(mine, theirs))).acos() / 2.0;
                    let reach = h / py_max(half_angle.tan(), 1e-3) + h;
                    // clip_to_left() keeps the left of a line: the line along the bisector, turned so the body is
                    // on its left
                    let (a_line, b_line) = (p, add(p, bisector));
                    let side = bisector[0] * mine[1] - bisector[1] * mine[0];
                    return (reach, Some(if side >= 0.0 { (a_line, b_line) } else { (b_line, a_line) }));
                }
            }
            (h, None)
        };
        ends.push([treat(a, b), treat(b, a)]);
    }
    // Bar i's strip between offsets lo and hi (left of its direction), its ends as treated: one convex polygon
    let band = |i: usize, lo: f64, hi: f64| -> Vec<Point> {
        let [a, b] = segments[i];
        let u = over(sub(b, a), length(sub(b, a)));
        let n = perp(u);
        let [(reach_a, cut_a), (reach_b, cut_b)] = ends[i];
        let (a, b) = (sub(a, times(u, reach_a)), add(b, times(u, reach_b)));
        let mut polygon = vec![add(a, times(n, lo)), add(b, times(n, lo)), add(b, times(n, hi)), add(a, times(n, hi))];
        for (from, to) in [cut_a, cut_b].into_iter().flatten() {
            if polygon.len() >= 3 {
                polygon = clip_to_left(&polygon, from, to);
            }
        }
        polygon
    };
    let cores: Vec<Vec<Point>> = (0..segments.len()).map(|i| band(i, -h_c, h_c)).collect();
    let mut shapes: Vec<(Vec<Point>, bool)> = cores.iter().map(|core| (core.clone(), false)).collect();
    for i in 0..segments.len() {
        for (lo, hi) in [(-h, -h_c), (h_c, h)] {
            let mut parts = vec![band(i, lo, hi)];
            for (j, core) in cores.iter().enumerate() {
                if j != i && core.len() >= 3 {
                    parts = parts.iter().flat_map(|part| subtract_convex(part, core)).collect();
                }
            }
            shapes.extend(parts.into_iter().map(|part| (part, true)));
        }
    }
    let (mut polygons, mut flags) = (Vec::new(), Vec::new());
    for (polygon, edge) in &shapes {
        for piece in pieces {
            let mut cut = polygon.clone();
            for k in 0..piece.len() {
                if cut.len() < 3 {
                    break;
                }
                cut = clip_to_left(&cut, piece[k], piece[(k + 1) % piece.len()]);
            }
            if cut.len() >= 3 && polygon_area(&cut) > 1e-6 * h * h {
                polygons.push(cut);
                flags.push(*edge);
            }
        }
    }
    (polygons, flags)
}

// ----- a rule's tiles: their corners, convex pieces and lines -----

/// A kind of a rule's prototile as floats, counterclockwise: None for a kind the rule hasn't.
pub fn corners(rule: &Rule, kind: usize) -> Option<Vec<Point>> {
    Some(rule.prototile.get(kind)?.iter().map(|v| rule.ring.xy_small(v)).map(|(x, y)| [x, y]).collect())
}

/// Whether a rule's tiles are halves of rhombs, as Penrose's are (Robinson triangles, each the half of the rhomb its
/// mirror image completes across its base, the side from corner 1 to corner 2): a rule of mirrored triangles
fn half_rhombs(rule: &Rule, tile: &[Point]) -> bool {
    rule.mirrors && tile.len() == 3
}

/// A kind of tile as convex polygons, for cutting its bars to it (the add-on's rules' pieces()): the tile itself if
/// it's convex; a tile with two corners turning the other way (Darb-i Imam's bowtie, at its waist) cut from one to
/// the other. None for a kind the rule hasn't, or a tile of another shape.
pub fn tile_pieces(rule: &Rule, kind: usize) -> Option<Vec<Vec<Point>>> {
    let tile = corners(rule, kind)?;
    let n = tile.len();
    if n < 3 {
        return None;
    }
    // The corners where the outline turns right (counterclockwise, a convex tile has none)
    let reflex: Vec<usize> = (0..n)
        .filter(|&i| {
            let (before, after) = (sub(tile[i], tile[(i + n - 1) % n]), sub(tile[(i + 1) % n], tile[i]));
            before[0] * after[1] - before[1] * after[0] < -JOINT
        })
        .collect();
    match reflex[..] {
        [] => Some(vec![tile]),
        [i, j] => Some(vec![(0..=i).chain(j..n).map(|k| tile[k]).collect(), (i..=j).map(|k| tile[k]).collect()]),
        _ => None,
    }
}

/// Hankin strapwork of a convex polygon (counterclockwise), contact angle theta (degrees): from each edge's
/// midpoint two rays at theta to the edge, one toward each end, each corner's pair meeting (the add-on's
/// penrose.hankin()). Two segments a corner, from the midpoint before it to where they meet and on to the midpoint
/// after it; one where the two rays run head on.
pub fn convex_lines(polygon: &[Point], theta: f64) -> Vec<Segment> {
    let n = polygon.len();
    let tan = theta.to_radians().tan();
    let mids: Vec<Point> = (0..n).map(|i| over(add(polygon[i], polygon[(i + 1) % n]), 2.0)).collect();
    let mut segments = Vec::with_capacity(2 * n);
    for i in 0..n {
        let before = (i + n - 1) % n;
        let (m1, m2) = (mids[before], mids[i]);
        let e1 = sub(polygon[i], polygon[before]);
        let d1 = add(e1, times(perp(e1), tan));
        let e2 = sub(polygon[i], polygon[(i + 1) % n]);
        let d2 = sub(e2, times(perp(e2), tan));
        let c = d1[0] * d2[1] - d1[1] * d2[0];
        if c.abs() < 1e-12 {
            segments.push([m1, m2]);
            continue;
        }
        let gap = sub(m2, m1);
        let s = (gap[0] * d2[1] - gap[1] * d2[0]) / c;
        let meet = add(m1, times(d1, s));
        segments.push([m1, meet]);
        segments.push([meet, m2]);
    }
    segments
}

/// A half rhomb's share of its rhomb's strapwork (the add-on's penrose.lines()): the rhomb's lines
/// ([`convex_lines`]) on the half's side of its base, those crossing the base cut there. a is the half's apex, b
/// and c its base's ends.
pub fn half_rhomb_lines(a: Point, b: Point, c: Point, theta: f64) -> Vec<Segment> {
    let rhomb = [a, b, sub(add(b, c), a), c];
    let edge = sub(c, b);
    let mut normal = perp(edge);
    if dot(sub(a, b), normal) < 0.0 {
        normal = [-normal[0], -normal[1]];
    }
    let mut out = Vec::new();
    for [mut p, mut q] in convex_lines(&rhomb, theta) {
        let (fp, fq) = (dot(sub(p, b), normal), dot(sub(q, b), normal));
        if fp <= 1e-12 && fq <= 1e-12 {
            continue;
        }
        if fp < -1e-12 || fq < -1e-12 {
            let cut = add(p, times(sub(q, p), fp / (fp - fq)));
            if fp > 0.0 {
                q = cut;
            } else {
                p = cut;
            }
        }
        out.push([p, q]);
    }
    out
}

/// Whether a point is in a polygon (convex or not): the crossings of a ray from it, counted
fn point_in(p: Point, polygon: &[Point]) -> bool {
    let (x, y, mut hit) = (p[0], p[1], false);
    for i in 0..polygon.len() {
        let ([ax, ay], [bx, by]) = (polygon[i], polygon[(i + 1) % polygon.len()]);
        if (ay > y) != (by > y) && x < (bx - ax) * (y - ay) / (by - ay) + ax {
            hit = !hit;
        }
    }
    hit
}

/// Hankin strapwork of a polygon that needn't be convex (the add-on's darb_imam.lines()): from each edge's midpoint
/// two rays leave, each turned theta (degrees) inward from the edge, one toward each end, and rays pair up shortest
/// first (Kaplan 2005): of two rays that meet inside the polygon, the pair whose longer leg is shortest goes first.
/// In a convex tile that's always the two rays heading for the same corner; at a waist those two part, and each
/// meets its mirror image from the other side instead. Rays meeting head on (as at a 72 degree corner, at 54
/// degrees) are one straight segment. None if a ray finds no partner (an angle the polygon has no strapwork at).
///
/// Which pairs are taken is decided by their legs' lengths, the first of two equal ones winning: the lengths are
/// worked out as the add-on's are, so the pairs are its own wherever the hypotenuse is the same function.
pub fn paired_lines(polygon: &[Point], theta: f64) -> Option<Vec<Segment>> {
    let n = polygon.len();
    let tan = theta.to_radians().tan();
    // Each ray: where it leaves from, its direction, and its edge
    let mut rays: Vec<(Point, Point, usize)> = Vec::with_capacity(2 * n);
    for i in 0..n {
        let (a, b) = (polygon[i], polygon[(i + 1) % n]);
        let m = over(add(a, b), 2.0);
        let (forward, back) = (sub(b, a), sub(a, b));
        rays.push((m, add(forward, times(perp(forward), tan)), i));
        rays.push((m, sub(back, times(perp(back), tan)), i));
    }
    // The pairs that could be: (their longer leg, the two rays, where they meet if not head on)
    let mut pairs: Vec<(f64, usize, usize, Option<Point>)> = Vec::new();
    for i in 0..rays.len() {
        for j in i + 1..rays.len() {
            let ((m1, d1, e1), (m2, d2, e2)) = (rays[i], rays[j]);
            if e1 == e2 {
                continue;
            }
            let c = d1[0] * d2[1] - d1[1] * d2[0];
            let dm = sub(m2, m1);
            if c.abs() < 1e-12 {
                if (dm[0] * d1[1] - dm[1] * d1[0]).abs() < 1e-9 && dot(dm, d1) > 0.0 && dot(dm, d2) < 0.0 {
                    pairs.push((length(dm) / 2.0, i, j, None));
                }
                continue;
            }
            let s = (dm[0] * d2[1] - dm[1] * d2[0]) / c;
            let t = (dm[0] * d1[1] - dm[1] * d1[0]) / c;
            if s <= 1e-9 || t <= 1e-9 {
                continue;
            }
            let meet = add(m1, times(d1, s));
            if !point_in(meet, polygon) {
                continue;
            }
            pairs.push((py_max(s * length(d1), t * length(d2)), i, j, Some(meet)));
        }
    }
    // (A stable sort, as Python's: of two pairs as long, the one found first. A tile's mirror-image pairs are as
    // long but for their lengths' last bit, which is the machine's math library's (the tangent's, the hypotenuse's):
    // the add-on pairs them as that bit falls, and so does this, so a machine with another library can pair a
    // tile's lines the other way round. The recorded motifs are macOS's.)
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut used = vec![false; rays.len()];
    let mut segments = Vec::with_capacity(rays.len());
    for (_length, i, j, meet) in pairs {
        if used[i] || used[j] {
            continue;
        }
        (used[i], used[j]) = (true, true);
        match meet {
            None => segments.push([rays[i].0, rays[j].0]),
            Some(meet) => {
                segments.push([rays[i].0, meet]);
                segments.push([meet, rays[j].0]);
            }
        }
    }
    used.iter().all(|&u| u).then_some(segments)
}

/// A kind of a rule's girih strapwork in prototile coordinates, as segments, at contact angle theta (degrees; girih
/// tiles' own lines cross every edge at its midpoint at 54: Lu and Steinhardt 2007). Across every edge the lines
/// carry straight on, so a level's lines are one strapwork. A rule of half rhombs draws each half's share of its
/// rhomb's lines ([`half_rhomb_lines`]), any other its tiles' own ([`paired_lines`]). None for a kind the rule
/// hasn't, or where a ray finds no partner.
pub fn lines(rule: &Rule, kind: usize, theta: f64) -> Option<Vec<Segment>> {
    let tile = corners(rule, kind)?;
    if half_rhombs(rule, &tile) {
        Some(half_rhomb_lines(tile[0], tile[1], tile[2], theta))
    } else {
        paired_lines(&tile, theta)
    }
}

/// A number as Python's float() reads it, as far as a style's angle goes: spaces round it and an underscore
/// between two digits are passed over ("hankin 54", "hankin5_4")
fn python_float(text: &str) -> Option<f64> {
    let text: Vec<char> = text.trim().chars().collect();
    let mut plain = String::with_capacity(text.len());
    for (i, &c) in text.iter().enumerate() {
        if c == '_' {
            let digit = |at: Option<&char>| at.is_some_and(|c| c.is_ascii_digit());
            if !(i > 0 && digit(text.get(i - 1)) && digit(text.get(i + 1))) {
                return None;
            }
        } else {
            plain.push(c);
        }
    }
    plain.parse::<f64>().ok()
}

// ----- a motif, laid out -----

/// A kind's pieces as every motif lays them out (the add-on's Motif.lay_out()).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Laid {
    /// How many corners a polygon has room for: the most any has, 3 at least
    pub width: usize,
    /// The polygons: `width` corners each, two numbers a corner, the first `counts[i]` its own and zeros after
    pub polygons: Vec<f64>,
    /// The same with each polygon's corners the other way round: a mirrored tile's
    pub reversed: Vec<f64>,
    pub counts: Vec<i64>,
    /// Whether each polygon is an outline strip
    pub edges: Vec<bool>,
    /// Each polygon's paint: which of the motif's `paint_names`
    pub paints: Vec<i64>,
    /// Each polygon's bounding box, to pass over those far from the view
    pub lo: Vec<Point>,
    pub hi: Vec<Point>,
}

/// A kind and mirroring's bars as a level's build takes them, owned (the add-on's motif_bars(), bar_span() and
/// outermost() together): [`LevelBars::borrowed`] is a [`crate::bars::Bars`].
#[derive(Debug, Clone, PartialEq)]
pub struct LevelBars {
    pub kind: i64,
    pub mirror: bool,
    pub polygons: Vec<f64>,
    pub counts: Vec<i64>,
    pub codes: Vec<i8>,
    pub width: usize,
    pub span: f64,
    pub probe: Vec<usize>,
}

impl LevelBars {
    pub fn borrowed(&self) -> bars::Bars<'_> {
        bars::Bars {
            kind: self.kind,
            mirror: self.mirror,
            polygons: &self.polygons,
            counts: &self.counts,
            codes: &self.codes,
            width: self.width,
            span: self.span,
            probe: &self.probe,
        }
    }
}

impl Laid {
    /// Polygons (each a list of corners), whether each is an outline strip, and each one's paint (all the first if
    /// None), laid out. Edges or paints short of the polygons count as no strip and the first paint.
    pub fn lay_out(polygons: &[Vec<Point>], edges: &[bool], paints: Option<&[i64]>) -> Laid {
        let width = polygons.iter().map(Vec::len).fold(3, usize::max);
        let mut laid = Laid { width, polygons: vec![0.0; polygons.len() * width * 2], ..Laid::default() };
        laid.reversed = laid.polygons.clone();
        for (i, polygon) in polygons.iter().enumerate() {
            let count = polygon.len();
            let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
            for (k, corner) in polygon.iter().enumerate() {
                for axis in 0..2 {
                    laid.polygons[2 * (i * width + k) + axis] = corner[axis];
                    laid.reversed[2 * (i * width + count - 1 - k) + axis] = corner[axis];
                    // (numpy's min and max: not a number if any corner's isn't)
                    lo[axis] = if corner[axis] < lo[axis] || corner[axis].is_nan() { corner[axis] } else { lo[axis] };
                    hi[axis] = if corner[axis] > hi[axis] || corner[axis].is_nan() { corner[axis] } else { hi[axis] };
                }
            }
            laid.counts.push(count as i64);
            laid.edges.push(edges.get(i).copied().unwrap_or(false));
            laid.paints.push(paints.and_then(|paints| paints.get(i).copied()).unwrap_or(0));
            laid.lo.push(lo);
            laid.hi.push(hi);
        }
        laid
    }

    /// How many polygons the kind has
    pub fn len(&self) -> usize {
        self.counts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.counts.is_empty()
    }

    /// The polygons as a tile mirrored or not draws them (counterclockwise either way)
    pub fn bars(&self, mirror: bool) -> &[f64] {
        if mirror { &self.reversed } else { &self.polygons }
    }

    /// Polygon i's corners, as a tile mirrored or not draws them
    pub fn polygon(&self, i: usize, mirror: bool) -> Vec<Point> {
        let count = self.counts.get(i).map_or(0, |&c| c.max(0) as usize).min(self.width);
        let from = &self.bars(mirror)[2 * i * self.width..];
        (0..count).map(|k| [from[2 * k], from[2 * k + 1]]).collect()
    }

    /// Each polygon's code in a level's build: a core's or a strip's, plus [`CODES`] times its paint (a number that
    /// doesn't fit wraps, as the add-on's does)
    pub fn codes(&self) -> Vec<i8> {
        self.edges
            .iter()
            .zip(&self.paints)
            .map(|(&edge, &paint)| (CODES as i64).wrapping_mul(paint).wrapping_add(if edge { STRIP } else { CORE } as i64) as i8)
            .collect()
    }

    /// Each polygon's middle: its corners' mean
    pub fn middles(&self, mirror: bool) -> Vec<Point> {
        (0..self.len())
            .map(|i| {
                let sum = self.polygon(i, mirror).iter().fold([0.0, 0.0], |sum, &corner| add(sum, corner));
                over(sum, self.counts[i].max(1) as f64)
            })
            .collect()
    }

    /// Which polygons have each number of corners
    pub fn by_size(&self) -> BTreeMap<usize, Vec<usize>> {
        let mut found: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (i, &count) in self.counts.iter().enumerate() {
            found.entry(count.max(0) as usize).or_default().push(i);
        }
        found
    }

    /// The longest any of the polygons is, between two of its corners (the add-on's bar_span()): no piece is cut
    /// from a bar whose pieces may be longer
    pub fn span(&self, mirror: bool) -> f64 {
        let mut found = 0.0;
        for i in 0..self.len() {
            let corners = self.polygon(i, mirror);
            for a in &corners {
                for b in &corners {
                    let gap = sub(*a, *b);
                    found = py_max(found, (gap[0] * gap[0] + gap[1] * gap[1]).sqrt());
                }
            }
        }
        found
    }

    /// The outermost of all the corners, padding counted (which of them, in order: the add-on's outermost()): the
    /// furthest out in eight directions, the first of those as far, where a level's build holds an expansion against
    /// the surface
    pub fn probe(&self, mirror: bool) -> Vec<usize> {
        let flat = self.bars(mirror);
        let mut found = Vec::new();
        for k in 0..8 {
            let angle = k as f64 * (std::f64::consts::PI / 4.0);
            let (cos, sin) = (angle.cos(), angle.sin());
            // (numpy's argmax: the first that isn't a number, else the first of the greatest)
            let mut best: Option<(usize, f64)> = None;
            for (i, corner) in flat.chunks_exact(2).enumerate() {
                let reach = corner[0] * cos + corner[1] * sin;
                match best {
                    Some((_, most)) if most.is_nan() || !(reach > most || reach.is_nan()) => {}
                    _ => best = Some((i, reach)),
                }
            }
            found.extend(best.map(|(i, _)| i));
        }
        found.sort_unstable();
        found.dedup();
        found
    }

    /// The kind's bars for a level's build, of tiles mirrored or not
    pub fn level(&self, kind: i64, mirror: bool) -> LevelBars {
        LevelBars {
            kind,
            mirror,
            polygons: self.bars(mirror).to_vec(),
            counts: self.counts.clone(),
            codes: self.codes(),
            width: self.width,
            span: self.span(mirror),
            probe: self.probe(mirror),
        }
    }

    /// The kind's bars for the question of which one a point is in ([`crate::inside`])
    pub fn inside(&self) -> inside::Bars {
        inside::Bars {
            polygons: self.polygons.clone(),
            reversed: self.reversed.clone(),
            width: self.width,
            counts: self.counts.clone(),
            edges: self.edges.clone(),
        }
    }
}

/// A cell motif's piece: a convex polygon of (u, v) corners in the cell's units, counterclockwise, and its paint's
/// name.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub polygon: Vec<Point>,
    pub paint: String,
}

/// A motif: each kind's pieces laid out (a rule's kinds in its order; a lattice's three kinds of cell, [`CELLS`]),
/// and its paints' names (a strapwork motif has one).
#[derive(Debug, Clone, PartialEq)]
pub struct Motif {
    pub kinds: Vec<Laid>,
    pub paint_names: Vec<String>,
}

impl Motif {
    /// Bars along segments, `half_width` either side, in tile units (the add-on's motif.Strapwork): `segments[kind]`
    /// cut to `pieces[kind]` (the tile as convex polygons: two tiles' bars meet at edge midpoints and would overlap in
    /// one plane; a bar across two pieces is cut in two). With an outline (a share of the bar's width, 0 to 0.5),
    /// each bar is a core with a strip along each side ([`outlined`]: every level's drawing has the outline's dark
    /// in it, so diving into a bar never leaves the dark behind). As many kinds as there are of both.
    pub fn strapwork(pieces: &[Vec<Vec<Point>>], segments: &[Vec<Segment>], half_width: f64, outline: f64) -> Motif {
        let mut kinds = Vec::new();
        for (pieces, segments) in pieces.iter().zip(segments) {
            let (polygons, edges) = if outline > 0.0 {
                outlined(segments, pieces, half_width, outline)
            } else {
                let mut polygons = Vec::new();
                for &[a, b] in segments {
                    let u = over(sub(b, a), length(sub(b, a)));
                    let n = times(perp(u), half_width);
                    let (a, b) = (sub(a, times(u, half_width)), add(b, times(u, half_width)));
                    for piece in pieces {
                        let mut polygon = vec![sub(a, n), sub(b, n), add(b, n), add(a, n)];
                        for i in 0..piece.len() {
                            polygon = clip_to_left(&polygon, piece[i], piece[(i + 1) % piece.len()]);
                        }
                        if polygon.len() >= 3 {
                            polygons.push(polygon);
                        }
                    }
                }
                let edges = vec![false; polygons.len()];
                (polygons, edges)
            };
            kinds.push(Laid::lay_out(&polygons, &edges, None));
        }
        Motif { kinds, paint_names: vec!["bar".to_owned()] }
    }

    /// Girih strapwork by Hankin's method on a rule's tiles (the add-on's motif.Hankin): a style "hankin<angle>"
    /// draws the rule's lines meeting each tile's edges at that contact angle ([`lines`]); any other style, 54
    /// degrees. None for a style whose angle can't be read, a rule whose tiles can't be cut to convex pieces
    /// ([`tile_pieces`]), or an angle one of them has no strapwork at.
    pub fn hankin(rule: &Rule, style: &str, half_width: f64, outline: f64) -> Option<Motif> {
        let theta = match style.strip_prefix("hankin") {
            Some(angle) => python_float(angle)?,
            None => 54.0,
        };
        let pieces = (0..rule.kinds).map(|kind| tile_pieces(rule, kind)).collect::<Option<Vec<_>>>()?;
        let segments = (0..rule.kinds).map(|kind| lines(rule, kind, theta)).collect::<Option<Vec<_>>>()?;
        Some(Motif::strapwork(&pieces, &segments, half_width, outline))
    }

    /// The "edges" style (the add-on's motif.Edges, Penrose's): each tile's sides from its corner 0 to its corners
    /// 1 and 2 as bars. For a half rhomb those are its legs, its rhomb's edges (the base, inside the rhomb, isn't
    /// drawn), so each level's rhombs show, split by the next level's. None for a rule whose tiles can't be cut to
    /// convex pieces.
    pub fn edges(rule: &Rule, half_width: f64, outline: f64) -> Option<Motif> {
        let pieces = (0..rule.kinds).map(|kind| tile_pieces(rule, kind)).collect::<Option<Vec<_>>>()?;
        let segments = (0..rule.kinds)
            .map(|kind| corners(rule, kind).filter(|tile| tile.len() >= 3).map(|tile| vec![[tile[0], tile[1]], [tile[0], tile[2]]]))
            .collect::<Option<Vec<_>>>()?;
        Some(Motif::strapwork(&pieces, &segments, half_width, outline))
    }

    /// A rule's motif by its style, as a map's settings name it: "edges", or Hankin's ("hankin54" the default).
    pub fn of_rule(rule: &Rule, style: &str, half_width: f64, outline: f64) -> Option<Motif> {
        if style == "edges" { Motif::edges(rule, half_width, outline) } else { Motif::hankin(rule, style, half_width, outline) }
    }

    /// A square lattice's motif on the unit cell [0, 1] x [0, 1] (the add-on's motif.Pieces): pieces as the plane
    /// maps' motifs are given, laid out for the three kinds of cell ([`CELLS`]: the square, and its up and down
    /// halves, a triangle face's cells: the triangle maps' motifs are drawn on square cells sheared into two
    /// triangles).
    ///
    /// With an outline (a share of a strip's width each side), each piece of four corners (its corners 0 to 1 and 3
    /// to 2 run along it: a bar, or an outline's quad) is a core between two outline strips ([`across`]), and with
    /// `cores`, the cores alone (as a level's far cells are drawn). Every polygon is cut to the cell: what sticks out
    /// of it is drawn by the cell it sticks into (each piece shifted a cell each way and cut again: the motif
    /// repeats), so a cell's pieces stay on its own face of a mesh, and two faces' cells meet seamlessly at a fold.
    /// A motif that draws its own outlines names the paints of its strips (`strips`): those pieces are outline
    /// strips as they are (left out with `cores`), and no quad is outlined again.
    pub fn cells(pieces: &[Piece], outline: f64, cores: bool, strips: &[&str]) -> Motif {
        let is_strip = |paint: &str| strips.contains(&paint);
        // (the paints as the whole design has them, its strips' too: the cores alone are drawn in one build with the
        // outlined pieces, colored by paint from the one table)
        let mut paint_names: Vec<String> = Vec::new();
        for piece in pieces {
            if !paint_names.contains(&piece.paint) {
                paint_names.push(piece.paint.clone());
            }
        }
        let pieces: Vec<&Piece> = pieces.iter().filter(|piece| !(cores && is_strip(&piece.paint))).collect();
        // (A motif with strips of its own isn't outlined again)
        let outline = if strips.is_empty() { outline } else { 0.0 };
        let mut kinds = Vec::new();
        for region in CELLS {
            let (mut polygons, mut edges, mut paints) = (Vec::new(), Vec::new(), Vec::new());
            for piece in &pieces {
                let paint = paint_names.iter().position(|name| *name == piece.paint).unwrap_or(0) as i64;
                let mut parts: Vec<(Vec<Point>, bool)> = Vec::new();
                match piece.polygon[..] {
                    _ if is_strip(&piece.paint) => parts.push((piece.polygon.clone(), true)),
                    [a, b, c, d] if outline > 0.0 => {
                        let quad = [a, b, c, d];
                        parts.push((across(&quad, outline, 1.0 - outline).to_vec(), false));
                        if !cores {
                            parts.push((across(&quad, 0.0, outline).to_vec(), true));
                            parts.push((across(&quad, 1.0 - outline, 1.0).to_vec(), true));
                        }
                    }
                    _ => parts.push((piece.polygon.clone(), false)),
                }
                for (part, strip) in &parts {
                    for dx in [-1.0, 0.0, 1.0] {
                        for dy in [-1.0, 0.0, 1.0] {
                            let mut cut: Vec<Point> = part.iter().map(|&corner| add(corner, [dx, dy])).collect();
                            for i in 0..region.len() {
                                cut = clip_to_left(&cut, region[i], region[(i + 1) % region.len()]);
                                if cut.len() < 3 {
                                    break;
                                }
                            }
                            if cut.len() >= 3 && polygon_area(&cut) > PIECE_SLIVER {
                                polygons.push(cut);
                                edges.push(*strip);
                                paints.push(paint);
                            }
                        }
                    }
                }
            }
            kinds.push(Laid::lay_out(&polygons, &edges, Some(&paints)));
        }
        Motif { kinds, paint_names }
    }

    /// Every kind's bars for the question of which one a point is in (the add-on's bars_by_kind(), and a cells map's
    /// [`crate::inside::CellMotif`]'s)
    pub fn inside(&self) -> BTreeMap<i64, inside::Bars> {
        self.kinds.iter().enumerate().map(|(kind, laid)| (kind as i64, laid.inside())).collect()
    }

    /// A cells map's motif for [`crate::inside::cell`]: its kinds' pieces and their paints
    pub fn cell_motif(&self) -> inside::CellMotif {
        inside::CellMotif { bars: self.inside(), paints: self.kinds.iter().enumerate().map(|(kind, laid)| (kind as i64, laid.paints.clone())).collect() }
    }
}

/// A rule map's two motifs for a level's build (the add-on's motifs_of()): its bars as its settings say (style,
/// half width, outline), and their cores alone (plain bars as wide as an outlined bar's core), which the tiles far
/// from the camera are drawn with. No second one (None) where they'd be the same, a motif with no outline.
pub fn rule_motifs(rule: &Rule, style: &str, half_width: f64, outline: f64) -> Option<(Motif, Option<Motif>)> {
    let core = half_width * (1.0 - 2.0 * outline);
    let outlined = Motif::of_rule(rule, style, half_width, outline)?;
    // (The add-on's two are one where their settings are: the same width, no outline)
    let cores = if core == half_width && outline == 0.0 { None } else { Some(Motif::of_rule(rule, style, core, 0.0)?) };
    Some((outlined, cores))
}

/// A cells map's two motifs for a level's build (the add-on's motifs_of(), of a map with pieces): its pieces
/// outlined as its settings say, and their cores alone. No second one (None) for a motif with no outline.
pub fn cell_motifs(pieces: &[Piece], outline: f64, strips: &[&str]) -> (Motif, Option<Motif>) {
    let cores = outline <= 0.0;
    let outlined = Motif::cells(pieces, outline, cores, strips);
    (outlined, if cores { None } else { Some(Motif::cells(pieces, outline, true, strips)) })
}
