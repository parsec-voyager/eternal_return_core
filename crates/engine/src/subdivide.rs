//! A few faces of a mesh split by their subdivision scheme's own rules, exactly (the add-on's subdivision.LocalMesh
//! and LoopMesh): what a smooth chart's faces with an extraordinary corner are made of, split again and again toward
//! the corner, and what its shapes' matrices are worked out from.
//!
//! - Quads: one Catmull-Clark split. A face's point is its corners' mean; an edge's the mean of its ends and its two
//!   faces' points; a vertex of n faces (Q + 2 R + (n - 3) P) / n, Q its faces' points' mean, R its edges' middles'.
//! - Triangles: one Loop split with Warren's weights (a vertex's new point 5/8 itself and 3/(8n) each of its n
//!   neighbors, 7/16 and 3/16 where three triangles meet; an edge's 3/8 its ends, 1/8 the two corners across):
//!   rational, where Loop's own cos(2 pi / n) weights aren't.
//! - The whole mesh's open edges (its boundary) split and smoothed along themselves, by the rim's cubic B-spline.
//!
//! A mesh's points are whole numbers over one whole scale (exactly: a split's are whole numbers over that scale times
//! every rule's denominator), or floats; any number of coordinates (a shape's are unit vectors). A vertex has its
//! whole ring here when as many of its faces are as it has in the whole mesh (its valence): only then can its split
//! and its limit be worked out. New vertices are numbered as they're made: the faces' points (quads), then the
//! edges', in the order the faces' sides first meet them, then the vertices', in the order the faces first meet them.

use dashu::integer::IBig;
use dashu::rational::RBig;
use std::collections::{BTreeSet, HashMap};

/// A coordinate: a whole number (over the mesh's scale), or a float
pub trait Coordinate: Clone + PartialEq + std::fmt::Debug {
    /// The coordinate of a limit point: a fraction, or a float
    type Limit: Clone + PartialEq + std::fmt::Debug;
    const EXACT: bool;
    fn zero() -> Self;
    fn plus(&self, other: &Self) -> Self;
    /// Times a small whole number
    fn times(&self, k: i64) -> Self;
    /// A rule's sum over its denominator: exactly, times common / under (common: every rule's denominator's common
    /// multiple, which the split's scale takes); in floats, times 1 / under
    fn weighted(&self, common: &IBig, under: u64) -> Self;
    /// A limit rule's sum over scale times under
    fn over(&self, scale: &IBig, under: u64) -> Self::Limit;
    /// A limit mask's sum: each coordinate times its fraction, all over scale
    fn mix(terms: &[(&Self, &RBig)], scale: &IBig) -> Self::Limit;
}

impl Coordinate for IBig {
    type Limit = RBig;
    const EXACT: bool = true;

    fn zero() -> Self {
        IBig::ZERO
    }

    fn plus(&self, other: &Self) -> Self {
        self + other
    }

    fn times(&self, k: i64) -> Self {
        self * IBig::from(k)
    }

    fn weighted(&self, common: &IBig, under: u64) -> Self {
        self * (common / IBig::from(under))
    }

    fn over(&self, scale: &IBig, under: u64) -> RBig {
        let below = scale * IBig::from(under);
        let (below, sign) = if below < IBig::ZERO { (-below, -1) } else { (below, 1) };
        RBig::from_parts(self * IBig::from(sign), below.try_into().unwrap_or_default())
    }

    fn mix(terms: &[(&Self, &RBig)], scale: &IBig) -> RBig {
        let sum = terms.iter().fold(RBig::ZERO, |sum, (c, m)| sum + RBig::from((*c).clone()) * *m);
        sum / RBig::from(scale.clone())
    }
}

impl Coordinate for f64 {
    type Limit = f64;
    const EXACT: bool = false;

    fn zero() -> Self {
        0.0
    }

    fn plus(&self, other: &Self) -> Self {
        self + other
    }

    fn times(&self, k: i64) -> Self {
        self * k as f64
    }

    fn weighted(&self, _common: &IBig, under: u64) -> Self {
        self * (1.0 / under as f64)
    }

    fn over(&self, _scale: &IBig, under: u64) -> f64 {
        self / under as f64
    }

    fn mix(terms: &[(&Self, &RBig)], _scale: &IBig) -> f64 {
        terms.iter().map(|(c, m)| m.to_f64().value() * **c).sum()
    }
}

fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 { a } else { gcd(b, a % b) }
}

fn lcm(a: u64, b: u64) -> u64 {
    a / gcd(a, b) * b
}

/// A regular triangle's 12 control points, as places on its triangular lattice (its corners at (0, 0), (1, 0), (0, 1),
/// the point across an edge from a corner its ends' sum less the corner): its corners, then their other neighbors
pub const CONTROL12: [(i32, i32); 12] =
    [(0, 0), (1, 0), (0, 1), (-1, 0), (-1, 1), (0, -1), (1, -1), (2, -1), (2, 0), (1, 1), (0, 2), (-1, 2)];

/// A few faces of a mesh, all quads (sides 4) or all triangles (sides 3): their corners' points (by vertex id), each
/// vertex's valence in the whole mesh, the faces (loops of ids) and the scale the points are over
#[derive(Clone, Debug)]
pub struct LocalMesh<N: Coordinate> {
    pub sides: usize,
    pub points: HashMap<usize, Vec<N>>,
    pub valence: HashMap<usize, usize>,
    pub loops: Vec<Vec<usize>>,
    pub scale: IBig,
    /// Each vertex's faces here, in order, and the vertices in the order the faces first meet them
    faces_of: HashMap<usize, Vec<usize>>,
    order: Vec<usize>,
    /// The whole mesh's open edges here (a local mesh's own rim isn't one), as (least, greatest) ids, and each vertex
    /// on one its neighbors along them
    pub boundary: BTreeSet<(usize, usize)>,
    rim: HashMap<usize, Vec<usize>>,
}

/// What made a split's vertex: a face's point, an edge's (its ends, least first), a vertex's
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Made {
    Face(usize),
    Edge(usize, usize),
    Vertex(usize),
}

fn edge(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

impl<N: Coordinate> LocalMesh<N> {
    pub fn new(
        sides: usize,
        points: HashMap<usize, Vec<N>>,
        valence: HashMap<usize, usize>,
        loops: Vec<Vec<usize>>,
        scale: IBig,
        boundary: BTreeSet<(usize, usize)>,
    ) -> LocalMesh<N> {
        let (mut faces_of, mut order): (HashMap<usize, Vec<usize>>, Vec<usize>) = (HashMap::new(), Vec::new());
        for (t, face) in loops.iter().enumerate() {
            for &x in face {
                let faces = faces_of.entry(x).or_insert_with(|| {
                    order.push(x);
                    Vec::new()
                });
                if faces.last() != Some(&t) {
                    faces.push(t);
                }
            }
        }
        let mut rim: HashMap<usize, Vec<usize>> = HashMap::new();
        for &(a, b) in &boundary {
            rim.entry(a).or_default().push(b);
            rim.entry(b).or_default().push(a);
        }
        LocalMesh { sides, points, valence, loops, scale, faces_of, order, boundary, rim }
    }

    fn dims(&self) -> usize {
        self.points.values().next().map_or(0, |p| p.len())
    }

    /// The faces of vertex x here
    pub fn faces(&self, x: usize) -> &[usize] {
        self.faces_of.get(&x).map_or(&[], |f| f.as_slice())
    }

    /// Whether as many of x's faces are here as it has in the whole mesh
    pub fn complete(&self, x: usize) -> bool {
        self.faces(x).len() == self.valence.get(&x).copied().unwrap_or(usize::MAX)
    }

    /// The scheme's regular valence: four quads, six triangles
    fn regular_valence(&self) -> usize {
        if self.sides == 3 { 6 } else { 4 }
    }

    /// Whether x is a regular corner for a face of so many sides. Among quads and triangles both (sides 0: Stam and
    /// Loop's): four quads, or six triangles, and no other kind, its whole ring here; else kind_regular().
    pub fn corner_regular(&self, x: usize, sides: usize) -> bool {
        if self.sides != 0 {
            return self.kind_regular(x);
        }
        self.valence.get(&x) == Some(&if sides == 4 { 4 } else { 6 })
            && self.complete(x)
            && !self.rim.contains_key(&x)
            && self.faces(x).iter().all(|t| self.loops[*t].len() == sides)
    }

    /// Whether x is a regular vertex with its whole ring here (never one on the boundary)
    pub fn regular(&self, x: usize) -> bool {
        self.valence.get(&x) == Some(&self.regular_valence()) && self.complete(x) && !self.rim.contains_key(&x)
    }

    /// Whether x is a regular corner for a face of its scheme, its ring here or not
    pub fn kind_regular(&self, x: usize) -> bool {
        self.valence.get(&x) == Some(&self.regular_valence()) && !self.rim.contains_key(&x)
    }

    /// The faces two vertices share, but one
    fn shared(&self, x: usize, y: usize, not: usize) -> Vec<usize> {
        self.faces(x).iter().copied().filter(|t| *t != not && self.faces(y).contains(t)).collect()
    }

    /// Face t's control points (vertex ids): a quad's 4 x 4, row by row (i * 4 + j, i along its u, j along its v, its
    /// own corners at [1][1], [2][1], [2][2], [1][2]); a triangle's 12, in CONTROL12's order. None unless every corner
    /// is regular with its whole ring here.
    pub fn control(&self, t: usize) -> Option<Vec<usize>> {
        let sides = self.loops[t].len();
        let regular = |x: usize| if self.sides == 0 { self.corner_regular(x, sides) } else { self.regular(x) };
        if sides == 4 { self.quad_control(t, &regular) } else { self.loop_control(t, &regular) }
    }

    fn quad_control(&self, f: usize, regular: &dyn Fn(usize) -> bool) -> Option<Vec<usize>> {
        let face = &self.loops[f];
        let (c0, c1, c2, c3) = (face[0], face[1], face[2], face[3]);
        if !face.iter().all(|c| regular(*c)) {
            return None;
        }
        let mut g: [[Option<usize>; 4]; 4] = [[None; 4]; 4];
        (g[1][1], g[2][1], g[2][2], g[1][2]) = (Some(c0), Some(c1), Some(c2), Some(c3));
        // In a face, the corner beside x that isn't y
        let beside = |face: &[usize], x: usize, not_y: usize| -> Option<usize> {
            let k = face.iter().position(|v| *v == x)?;
            let (a, b) = (face[(k + 1) % 4], face[(k + 3) % 4]);
            Some(if a == not_y { b } else { a })
        };
        // Across each side, the neighbor's two other corners, each next to the side's corner it's beside
        for ((x, y), (px, py)) in [
            ((c0, c1), ((1, 0), (2, 0))),
            ((c1, c2), ((3, 1), (3, 2))),
            ((c2, c3), ((2, 3), (1, 3))),
            ((c3, c0), ((0, 2), (0, 1))),
        ] {
            let across = self.shared(x, y, f);
            if across.len() != 1 {
                return None;
            }
            let other = &self.loops[across[0]];
            g[px.0][px.1] = beside(other, x, y);
            g[py.0][py.1] = beside(other, y, x);
        }
        // The diagonal corners: the fourth vertex of the face round each corner opposite f
        for (corner, a, b, out) in [
            (c0, (1, 0), (0, 1), (0, 0)),
            (c1, (2, 0), (3, 1), (3, 0)),
            (c2, (3, 2), (2, 3), (3, 3)),
            (c3, (1, 3), (0, 2), (0, 3)),
        ] {
            let (ga, gb) = (g[a.0][a.1]?, g[b.0][b.1]?);
            let round: Vec<usize> =
                self.faces(corner).iter().copied().filter(|t| *t != f && self.faces(ga).contains(t) && self.faces(gb).contains(t)).collect();
            if round.len() != 1 {
                return None;
            }
            g[out.0][out.1] = self.loops[round[0]].iter().copied().find(|v| *v != corner && *v != ga && *v != gb);
        }
        let mut out = Vec::with_capacity(16);
        for row in g {
            for x in row {
                out.push(x?);
            }
        }
        Some(out)
    }

    fn loop_control(&self, f: usize, regular: &dyn Fn(usize) -> bool) -> Option<Vec<usize>> {
        let face = &self.loops[f];
        let (a, b, c) = (face[0], face[1], face[2]);
        if !face.iter().all(|x| regular(*x)) {
            return None;
        }
        // The corners' fans placed on the triangular lattice, a triangle across an edge at a time
        let fan: BTreeSet<usize> = [a, b, c].iter().flat_map(|x| self.faces(*x).iter().copied()).collect();
        let mut place: HashMap<usize, (i32, i32)> = HashMap::from([(a, (0, 0)), (b, (1, 0)), (c, (0, 1))]);
        let (mut queue, mut seen) = (vec![f], BTreeSet::from([f]));
        while let Some(g) = queue.pop() {
            let face = self.loops[g].clone();
            for s in 0..3 {
                let (x, y, z) = (face[s], face[(s + 1) % 3], face[(s + 2) % 3]);
                for h in self.shared(x, y, g) {
                    if seen.contains(&h) || !fan.contains(&h) {
                        continue;
                    }
                    let w = self.loops[h].iter().copied().find(|v| *v != x && *v != y)?;
                    let at = (place[&x].0 + place[&y].0 - place[&z].0, place[&x].1 + place[&y].1 - place[&z].1);
                    if *place.entry(w).or_insert(at) != at {
                        return None;
                    }
                    seen.insert(h);
                    queue.push(h);
                }
            }
        }
        let by_place: HashMap<(i32, i32), usize> = place.iter().map(|(v, at)| (*at, *v)).collect();
        if by_place.len() != place.len() {
            return None;
        }
        CONTROL12.iter().map(|at| by_place.get(at).copied()).collect()
    }

    /// The faces within rings of t (sharing a corner, again and again) as a mesh of their own, and t's index there
    pub fn around(&self, t: usize, rings: usize) -> (LocalMesh<N>, usize) {
        let mut keep: BTreeSet<usize> = BTreeSet::from([t]);
        for _ in 0..rings {
            let more: Vec<usize> =
                keep.iter().flat_map(|f| self.loops[*f].iter()).flat_map(|x| self.faces(*x).iter().copied()).collect();
            keep.extend(more);
        }
        let order: Vec<usize> = keep.into_iter().collect();
        let loops: Vec<Vec<usize>> = order.iter().map(|f| self.loops[*f].clone()).collect();
        let used: BTreeSet<usize> = loops.iter().flatten().copied().collect();
        let mesh = LocalMesh::new(
            self.sides,
            used.iter().map(|x| (*x, self.points[x].clone())).collect(),
            used.iter().map(|x| (*x, self.valence[x])).collect(),
            loops,
            self.scale.clone(),
            self.boundary.iter().copied().filter(|e| used.contains(&e.0) && used.contains(&e.1)).collect(),
        );
        let at = order.iter().position(|f| *f == t).unwrap_or(0);
        (mesh, at)
    }

    /// A sum of points, each times a small whole number
    fn sum(&self, terms: &[(usize, i64)]) -> Vec<N> {
        let mut out = vec![N::zero(); self.dims()];
        for (x, k) in terms {
            let p = &self.points[x];
            for (o, c) in out.iter_mut().zip(p) {
                *o = o.plus(&c.times(*k));
            }
        }
        out
    }

    /// A triangle mesh's vertex's neighbors (each once)
    fn ring(&self, x: usize) -> Vec<usize> {
        let all: BTreeSet<usize> =
            self.faces(x).iter().flat_map(|t| self.loops[*t].iter().copied()).filter(|y| *y != x).collect();
        all.into_iter().collect()
    }

    /// Vertex x's point on the limit surface (its ring must be whole here). Quads: Catmull-Clark's
    /// (n^2 v + 4 sum of its edge neighbors + sum of its diagonal ones) / (n (n + 5)); triangles: Warren's
    /// (n v + sum of its neighbors) / (2 n), (2 v + sum) / 5 where three meet; on the boundary, its rim's cubic
    /// B-spline's, (p + 4 x + q) / 6.
    pub fn limit(&self, x: usize) -> Vec<N::Limit> {
        let over = |sums: Vec<N>, under: u64| -> Vec<N::Limit> { sums.iter().map(|c| c.over(&self.scale, under)).collect() };
        if let Some(rim) = self.rim.get(&x) {
            return over(self.sum(&[(rim[0], 1), (x, 4), (rim[1], 1)]), 6);
        }
        let n = self.valence[&x] as i64;
        // Among quads and triangles both: Catmull-Clark's or Warren's among one kind of face, else the vertex's
        // subdivision matrix's left eigenvector (mixed_mask())
        let kind = match self.sides {
            0 => {
                let sizes: BTreeSet<usize> = self.faces(x).iter().map(|t| self.loops[*t].len()).collect();
                if sizes.len() == 1 { sizes.into_iter().next().unwrap_or(4) } else { 0 }
            }
            sides => sides,
        };
        if kind == 0 {
            let Some((mask, roles)) = mixed_mask(self, x) else { return Vec::new() };
            return (0..self.dims())
                .map(|k| {
                    let terms: Vec<(&N, &RBig)> = roles.iter().zip(&mask).map(|(y, m)| (&self.points[y][k], m)).collect();
                    N::mix(&terms, &self.scale)
                })
                .collect();
        }
        if kind == 4 {
            // Each face's next corner after x (each edge once round a whole ring) and its far corner, as lists: where
            // two quads meet on two edges, the corner beside one is two quads' far corner, counted twice
            let mut terms = vec![(x, n * n)];
            for t in self.faces(x) {
                let face = &self.loops[*t];
                let k = face.iter().position(|v| *v == x).unwrap_or(0);
                terms.push((face[(k + 1) % 4], 4));
                terms.push((face[(k + 2) % 4], 1));
            }
            over(self.sum(&terms), (n * (n + 5)) as u64)
        } else {
            let (own, under) = if n == 3 { (2, 5) } else { (n, 2 * n) };
            let mut terms = vec![(x, own)];
            terms.extend(self.ring(x).into_iter().map(|y| (y, 1)));
            over(self.sum(&terms), under as u64)
        }
    }

    /// One split by the scheme's rules: the finer mesh, and for each face its four children's indices there (a quad's:
    /// at its corners in turn; a triangle's: its three corners', then the middle one), None for a child some of whose
    /// corners can't be worked out here: a vertex without its whole ring, an edge without both its faces
    pub fn subdivide(&self) -> (LocalMesh<N>, Vec<[Option<usize>; 4]>) {
        if self.sides == 0 {
            let (finer, children, _) = self.split();
            return (finer, children);
        }
        let whole: Vec<usize> = self.order.iter().copied().filter(|x| self.complete(*x)).collect();
        let quads = self.sides == 4;
        // Every rule's denominator's common multiple: 16 and 4 n^2 (quads), 16 and 8 n (triangles)
        let common: u64 = whole.iter().fold(16, |l, x| {
            let n = self.valence[x] as u64;
            lcm(l, if quads { 4 * n * n } else { 8 * n })
        });
        let common_big = IBig::from(common);
        let scale = if N::EXACT { &self.scale * &common_big } else { IBig::ONE };
        let weighted = |sums: Vec<N>, under: u64| -> Vec<N> { sums.iter().map(|c| c.weighted(&common_big, under)).collect() };
        let (mut points, mut valence, mut ids): (HashMap<usize, Vec<N>>, HashMap<usize, usize>, HashMap<Made, usize>) =
            (HashMap::new(), HashMap::new(), HashMap::new());
        let mut add = |key: Made, point: Vec<N>, n: usize| {
            let id = points.len();
            ids.insert(key, id);
            points.insert(id, point);
            valence.insert(id, n);
        };
        // The edges, in the order the faces' sides first meet them: a quad mesh's with their faces, a triangle
        // mesh's with the corners across
        let mut edges: Vec<(usize, usize)> = Vec::new();
        let mut beside: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
        for (t, face) in self.loops.iter().enumerate() {
            for s in 0..self.sides {
                let key = edge(face[s], face[(s + 1) % self.sides]);
                let list = beside.entry(key).or_insert_with(|| {
                    edges.push(key);
                    Vec::new()
                });
                list.push(if quads { t } else { face[(s + 2) % 3] });
            }
        }
        // A quad's corners' sum
        let face_sum = |t: usize| -> Vec<N> { self.sum(&self.loops[t].iter().map(|x| (*x, 1)).collect::<Vec<_>>()) };
        let plus = |a: Vec<N>, b: &[N]| -> Vec<N> { a.iter().zip(b).map(|(x, y)| x.plus(y)).collect() };
        if quads {
            for t in 0..self.loops.len() {
                add(Made::Face(t), weighted(face_sum(t), 4), 4);
            }
        }
        for &(a, b) in &edges {
            let with = &beside[&(a, b)];
            if with.len() == 2 {
                if quads {
                    let sums = plus(plus(self.sum(&[(a, 4), (b, 4)]), &face_sum(with[0])), &face_sum(with[1]));
                    add(Made::Edge(a, b), weighted(sums, 16), 4);
                } else {
                    add(Made::Edge(a, b), weighted(self.sum(&[(a, 3), (b, 3), (with[0], 1), (with[1], 1)]), 8), 6);
                }
            } else if self.boundary.contains(&(a, b)) {
                // An open edge's middle (the rim's B-spline's), between its face's children
                add(Made::Edge(a, b), weighted(self.sum(&[(a, 1), (b, 1)]), 2), if quads { 2 } else { 3 });
            }
        }
        for &x in &whole {
            let n = self.valence[&x];
            if let Some(rim) = self.rim.get(&x) {
                add(Made::Vertex(x), weighted(self.sum(&[(rim[0], 1), (x, 6), (rim[1], 1)]), 8), n);
                continue;
            }
            let k = n as i64;
            if quads {
                // (Q + 2 R + (n - 3) P) / n, Q the faces' points' mean, R the edges' middles': over 4 n^2
                let mut sums = self.sum(&[(x, 4 * k * (k - 3))]);
                for t in self.faces(x) {
                    let face = &self.loops[*t];
                    let at = face.iter().position(|v| *v == x).unwrap_or(0);
                    // (Each face's next corner after x: each edge once)
                    sums = plus(plus(sums, &face_sum(*t)), &self.sum(&[(x, 4), (face[(at + 1) % 4], 4)]));
                }
                add(Made::Vertex(x), weighted(sums, (4 * k * k) as u64), n);
            } else {
                let (own, under) = if n == 3 { (7, 16) } else { (5 * k, 8 * k) };
                let mut terms = vec![(x, own)];
                terms.extend(self.ring(x).into_iter().map(|y| (y, 3)));
                add(Made::Vertex(x), weighted(self.sum(&terms), under as u64), n);
            }
        }
        let e = |x: usize, y: usize| ids.get(&Made::Edge(x.min(y), x.max(y))).copied();
        let v = |x: usize| ids.get(&Made::Vertex(x)).copied();
        let (mut loops, mut children): (Vec<Vec<usize>>, Vec<[Option<usize>; 4]>) = (Vec::new(), Vec::new());
        for (t, face) in self.loops.iter().enumerate() {
            let made: [Vec<Option<usize>>; 4] = if quads {
                let (a, b, c, d) = (face[0], face[1], face[2], face[3]);
                let f = ids.get(&Made::Face(t)).copied();
                [
                    vec![v(a), e(a, b), f, e(d, a)],
                    vec![e(a, b), v(b), e(b, c), f],
                    vec![f, e(b, c), v(c), e(c, d)],
                    vec![e(d, a), f, e(c, d), v(d)],
                ]
            } else {
                let (a, b, c) = (face[0], face[1], face[2]);
                [
                    vec![v(a), e(a, b), e(c, a)],
                    vec![e(a, b), v(b), e(b, c)],
                    vec![e(c, a), e(b, c), v(c)],
                    vec![e(b, c), e(c, a), e(a, b)],
                ]
            };
            let mut row = [None; 4];
            for (k, child) in made.into_iter().enumerate() {
                if let Some(corners) = child.into_iter().collect::<Option<Vec<usize>>>() {
                    row[k] = Some(loops.len());
                    loops.push(corners);
                }
            }
            children.push(row);
        }
        // The boundary of the split: each open edge's halves
        let mut boundary = BTreeSet::new();
        for &(a, b) in &self.boundary {
            if let Some(m) = ids.get(&Made::Edge(a, b)) {
                for end in [a, b] {
                    if let Some(x) = ids.get(&Made::Vertex(end)) {
                        boundary.insert(edge(*m, *x));
                    }
                }
            }
        }
        (LocalMesh::new(self.sides, points, valence, loops, scale, boundary), children)
    }
}

/// A new vertex's smoothing in a quad/triangle split: its neighbors along edges and across quads (what made each),
/// how many edges and quads it has, and the kinds of faces round it (None: on the boundary, smoothed along its rim)
type Smoothing = (Vec<Made>, Vec<Made>, usize, usize, Option<BTreeSet<usize>>);

impl<N: Coordinate> LocalMesh<N> {
    /// A split of quads and triangles together by Stam and Loop's quad/triangle rules: each edge halved, a quad into
    /// four round its middle, a triangle into four (Loop's way), then every vertex moved to a weighted average of
    /// itself (alpha), its neighbors along edges (beta) and across its quads (gamma): among quads only,
    /// Catmull-Clark's ((n - 3) / n, 2 / n^2, 1 / n^2); among triangles only, Warren's Loop (1/4 and 3 / 4n, -1/8 and
    /// 3/8 where three meet); among both, alpha = 1 / (1 + n_e / 2 + n_q / 4), beta = alpha / 2, gamma = alpha / 4.
    /// The finer mesh, each face's children there, and the new vertices by what made them (vertices first, then
    /// edges, then quads' middles).
    #[allow(clippy::type_complexity)]
    fn split(&self) -> (LocalMesh<N>, Vec<[Option<usize>; 4]>, HashMap<Made, usize>) {
        let dims = self.dims();
        let loops = &self.loops;
        let mut edges: Vec<(usize, usize)> = Vec::new();
        let mut edge_faces: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
        for (t, face) in loops.iter().enumerate() {
            for s in 0..face.len() {
                let key = edge(face[s], face[(s + 1) % face.len()]);
                edge_faces
                    .entry(key)
                    .or_insert_with(|| {
                        edges.push(key);
                        Vec::new()
                    })
                    .push(t);
            }
        }
        let key_e = |a: usize, b: usize| Made::Edge(a.min(b), a.max(b));
        // The linear split's points, four times over (whole numbers: halves and quarters)
        let lin = |key: &Made| -> Vec<N> {
            match key {
                Made::Vertex(x) => self.sum(&[(*x, 4)]),
                Made::Edge(a, b) => self.sum(&[(*a, 2), (*b, 2)]),
                Made::Face(t) => self.sum(&loops[*t].iter().map(|x| (*x, 1)).collect::<Vec<_>>()),
            }
        };
        // Who smooths, in the order they're numbered
        let mut smooth: Vec<(Made, Smoothing)> = Vec::new();
        for &x in &self.order {
            if !self.complete(x) {
                continue;
            }
            if let Some(rim) = self.rim.get(&x) {
                // On the boundary: smoothed along the rim alone (the rim's B-spline, (p + 6 x + q) / 8)
                smooth.push((Made::Vertex(x), (vec![key_e(x, rim[0]), key_e(x, rim[1])], Vec::new(), self.valence[&x], 0, None)));
                continue;
            }
            let (mut along, mut diagonal, mut kinds) = (Vec::new(), Vec::new(), BTreeSet::new());
            for &t in self.faces(x) {
                let face = &loops[t];
                let (k, n) = (face.iter().position(|v| *v == x).unwrap_or(0), face.len());
                kinds.insert(n);
                along.push(key_e(x, face[(k + 1) % n]));
                if n == 4 {
                    diagonal.push(Made::Face(t));
                }
            }
            let quads = diagonal.len();
            smooth.push((Made::Vertex(x), (along, diagonal, self.valence[&x], quads, Some(kinds))));
        }
        for &(a, b) in &edges {
            let faces = &edge_faces[&(a, b)];
            if faces.len() != 2 {
                if self.boundary.contains(&(a, b)) {
                    // An open edge's middle stays one; its faces in the whole mesh: its quad's two children or its
                    // triangle's three
                    let n = if loops[faces[0]].len() == 4 { 2 } else { 3 };
                    smooth.push((Made::Edge(a, b), (vec![Made::Vertex(a), Made::Vertex(b)], Vec::new(), n, 0, None)));
                }
                continue;
            }
            let (mut along, mut diagonal, mut kinds, mut quads) = (vec![Made::Vertex(a), Made::Vertex(b)], Vec::new(), BTreeSet::new(), 0);
            for &t in faces {
                let face = &loops[t];
                let n = face.len();
                kinds.insert(n);
                if n == 4 {
                    along.push(Made::Face(t));
                    let (ka, kb) = (face.iter().position(|v| *v == a).unwrap_or(0), face.iter().position(|v| *v == b).unwrap_or(0));
                    // The quad's other corners: the one beside b, and the one beside a
                    let forward = (kb + 4 - ka) % 4 == 1;
                    let (beside_b, beside_a) =
                        if forward { (face[(kb + 1) % 4], face[(ka + 3) % 4]) } else { (face[(kb + 3) % 4], face[(ka + 1) % 4]) };
                    diagonal.push(key_e(b, beside_b));
                    diagonal.push(key_e(a, beside_a));
                    quads += 2;
                } else if let Some(c) = face.iter().copied().find(|y| *y != a && *y != b) {
                    along.push(key_e(b, c));
                    along.push(key_e(c, a));
                }
            }
            let n = along.len();
            smooth.push((Made::Edge(a, b), (along, diagonal, n, quads, Some(kinds))));
        }
        for (t, face) in loops.iter().enumerate() {
            if face.len() == 4 {
                let along = (0..4).map(|i| key_e(face[i], face[(i + 1) % 4])).collect();
                let diagonal = face.iter().map(|y| Made::Vertex(*y)).collect();
                smooth.push((Made::Face(t), (along, diagonal, 4, 4, Some(BTreeSet::from([4])))));
            }
        }
        // Each one's weights (alpha, beta, gamma) as whole numbers over a whole number
        let weights = |n: usize, quads: usize, kinds: &Option<BTreeSet<usize>>| -> (i64, i64, i64, u64) {
            let n = n as i64;
            match kinds {
                None => (2, 1, 0, 4),
                Some(k) if k.len() == 1 && k.contains(&4) => (n * (n - 3), 2, 1, (n * n) as u64),
                Some(k) if k.len() == 1 && k.contains(&3) => {
                    if n == 3 { (-1, 3, 0, 8) } else { (n, 3, 0, (4 * n) as u64) }
                }
                Some(_) => (4, 2, 1, (4 + 2 * n + quads as i64) as u64),
            }
        };
        let found: Vec<(i64, i64, i64, u64)> = smooth.iter().map(|(_, (_, _, n, quads, kinds))| weights(*n, *quads, kinds)).collect();
        let common = found.iter().fold(1u64, |l, w| lcm(l, w.3));
        let common_big = IBig::from(common);
        let scale = if N::EXACT { &self.scale * IBig::from(4) * &common_big } else { IBig::ONE };
        let (mut ids, mut points, mut valence): (HashMap<Made, usize>, HashMap<usize, Vec<N>>, HashMap<usize, usize>) =
            (HashMap::new(), HashMap::new(), HashMap::new());
        for ((key, (along, diagonal, n, _, _)), (a, b, c, under)) in smooth.iter().zip(&found) {
            let own = lin(key);
            let mut sums: Vec<N> = own.iter().map(|x| x.times(*a)).collect();
            for (others, weight) in [(along, *b), (diagonal, *c)] {
                if weight == 0 {
                    continue;
                }
                for z in others {
                    for (o, x) in sums.iter_mut().zip(lin(z)) {
                        *o = o.plus(&x.times(weight));
                    }
                }
            }
            // (in floats the linear split's four times goes with the weights' denominator)
            let below = if N::EXACT { *under } else { 4 * under };
            let id = points.len();
            ids.insert(*key, id);
            points.insert(id, sums.iter().map(|x| x.weighted(&common_big, below)).collect::<Vec<N>>());
            valence.insert(id, *n);
            let _ = dims;
        }
        let e = |x: usize, y: usize| ids.get(&key_e(x, y)).copied();
        let v = |x: usize| ids.get(&Made::Vertex(x)).copied();
        let (mut out, mut children): (Vec<Vec<usize>>, Vec<[Option<usize>; 4]>) = (Vec::new(), Vec::new());
        for (t, face) in loops.iter().enumerate() {
            let pieces: [Vec<Option<usize>>; 4] = if face.len() == 4 {
                let (a, b, c, d) = (face[0], face[1], face[2], face[3]);
                let f = ids.get(&Made::Face(t)).copied();
                [vec![v(a), e(a, b), f, e(d, a)], vec![e(a, b), v(b), e(b, c), f], vec![f, e(b, c), v(c), e(c, d)], vec![e(d, a), f, e(c, d), v(d)]]
            } else {
                let (a, b, c) = (face[0], face[1], face[2]);
                [vec![v(a), e(a, b), e(c, a)], vec![e(a, b), v(b), e(b, c)], vec![e(c, a), e(b, c), v(c)], vec![e(b, c), e(c, a), e(a, b)]]
            };
            let mut row = [None; 4];
            for (k, piece) in pieces.into_iter().enumerate() {
                if let Some(corners) = piece.into_iter().collect::<Option<Vec<usize>>>() {
                    row[k] = Some(out.len());
                    out.push(corners);
                }
            }
            children.push(row);
        }
        let mut boundary = BTreeSet::new();
        for &(a, b) in &self.boundary {
            if let Some(m) = ids.get(&Made::Edge(a, b)) {
                for end in [a, b] {
                    if let Some(x) = ids.get(&Made::Vertex(end)) {
                        boundary.insert(edge(*m, *x));
                    }
                }
            }
        }
        (LocalMesh::new(0, points, valence, out, scale, boundary), children, ids)
    }
}

/// The limit masks of vertices among quads and triangles both, by the arrangement of faces round them
static MIXED_MASKS: std::sync::Mutex<Option<HashMap<Vec<usize>, Vec<RBig>>>> = std::sync::Mutex::new(None);

/// Vertex x's limit mask among quads and triangles both: the weights (fractions) and the vertices they weigh: its
/// subdivision matrix's left eigenvector for 1, over x, its neighbors along edges and across its quads, worked out
/// once for each arrangement of faces round a vertex (round it in order, from the turn whose sizes read least) on a
/// fan of its own whose points are unit vectors (a row of the matrix each new vertex of its split)
fn mixed_mask<N: Coordinate>(mesh: &LocalMesh<N>, x: usize) -> Option<(Vec<RBig>, Vec<usize>)> {
    // The faces round x in order: each one's corner after x (its edge to the next face) and its diagonal
    let mut after: HashMap<usize, (usize, usize, Option<usize>)> = HashMap::new();
    for &t in mesh.faces(x) {
        let face = &mesh.loops[t];
        let (k, n) = (face.iter().position(|v| *v == x)?, face.len());
        after.insert(face[(k + n - 1) % n], (t, face[(k + 1) % n], (n == 4).then(|| face[(k + 2) % 4])));
    }
    let mut ring: Vec<(usize, usize, Option<usize>)> = Vec::new();
    let mut y = *after.keys().min()?;
    for _ in 0..after.len() {
        let (t, next, diagonal) = *after.get(&y)?;
        ring.push((y, mesh.loops[t].len(), diagonal));
        y = next;
    }
    let sizes: Vec<usize> = ring.iter().map(|r| r.1).collect();
    let turned = |r: usize| -> Vec<usize> { sizes[r..].iter().chain(&sizes[..r]).copied().collect() };
    let turn = (0..ring.len()).min_by_key(|r| turned(*r))?;
    ring.rotate_left(turn);
    let key: Vec<usize> = ring.iter().map(|r| r.1).collect();
    let mut roles = vec![x];
    roles.extend(ring.iter().map(|r| r.0));
    roles.extend(ring.iter().filter(|r| r.1 == 4).filter_map(|r| r.2));
    let mut masks = MIXED_MASKS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(found) = masks.get_or_insert_with(HashMap::new).get(&key) {
        return Some((found.clone(), roles));
    }
    let m = ring.len();
    // The fan: center 0, edge neighbors 1..m, diagonals after; face i between edges i and i + 1
    let quads: Vec<usize> = (0..m).filter(|i| key[*i] == 4).collect();
    let diag: HashMap<usize, usize> = quads.iter().enumerate().map(|(j, i)| (*i, m + 1 + j)).collect();
    let loops: Vec<Vec<usize>> = (0..m)
        .map(|i| {
            let (e0, e1) = (1 + i, 1 + (i + 1) % m);
            if key[i] == 4 { vec![0, e1, diag[&i], e0] } else { vec![0, e1, e0] }
        })
        .collect();
    let count = 1 + m + quads.len();
    let points: HashMap<usize, Vec<IBig>> = (0..count).map(|r| (r, (0..count).map(|c| IBig::from((r == c) as u8)).collect())).collect();
    let mut valence: HashMap<usize, usize> = (0..count).map(|r| (r, 99)).collect();
    valence.insert(0, m);
    let (finer, _, ids) = LocalMesh::new(0, points, valence, loops, IBig::ONE, BTreeSet::new()).split();
    let mut new = vec![*ids.get(&Made::Vertex(0))?];
    for i in 0..m {
        new.push(*ids.get(&Made::Edge(0, 1 + i))?);
    }
    for i in &quads {
        new.push(*ids.get(&Made::Face(*i))?);
    }
    let below: dashu::integer::UBig = finer.scale.clone().try_into().ok()?;
    let rows: Vec<Vec<RBig>> = new.iter().map(|y| finer.points[y].iter().map(|c| RBig::from_parts(c.clone(), below.clone())).collect()).collect();
    // l S = l, sum l = 1: (S^T - I) l = 0, the last row swapped for the sum
    let one = RBig::ONE;
    let mut a: Vec<Vec<RBig>> = (0..count).map(|i| (0..count).map(|j| if i == j { &rows[j][i] - &one } else { rows[j][i].clone() }).collect()).collect();
    a[count - 1] = vec![RBig::ONE; count];
    let mut b = vec![vec![RBig::ZERO]; count];
    b[count - 1] = vec![RBig::ONE];
    let found: Vec<RBig> = solve_exactly(&a, &b)?.into_iter().map(|row| row[0].clone()).collect();
    masks.get_or_insert_with(HashMap::new).insert(key, found.clone());
    Some((found, roles))
}

/// A X = B for square A, B with any number of columns: X, exactly (Gaussian elimination); None if A is singular
pub fn solve_exactly(a: &[Vec<RBig>], b: &[Vec<RBig>]) -> Option<Vec<Vec<RBig>>> {
    let n = a.len();
    let mut rows: Vec<Vec<RBig>> = a.iter().zip(b).map(|(x, y)| x.iter().chain(y).cloned().collect()).collect();
    for col in 0..n {
        let pivot = (col..n).find(|r| rows[*r][col] != RBig::ZERO)?;
        rows.swap(col, pivot);
        let p = rows[col][col].clone();
        for x in rows[col].iter_mut() {
            *x = &*x / &p;
        }
        let lead = rows[col].clone();
        for (r, row) in rows.iter_mut().enumerate() {
            if r != col && row[col] != RBig::ZERO {
                let k = row[col].clone();
                for (x, y) in row.iter_mut().zip(&lead) {
                    *x = &*x - &k * y;
                }
            }
        }
    }
    Some(rows.into_iter().map(|row| row[n..].to_vec()).collect())
}

/// A scheme's regular patch: (M, D, how many control points), a face's coefficient of s^a t^b being
/// sum_i M[(a * order + b) * controls + i] P_i / D over its control points P
pub type SchemePatch = (Vec<IBig>, IBig, usize);

/// The uniform cubic B-spline's basis in powers of u, times 6: B_i(u) = sum_a BASIS[a][i] u^a / 6
const BASIS: [[i64; 4]; 4] = [[1, 4, 1, 0], [-3, 0, 3, 0], [3, -6, 3, 0], [-1, 3, -3, 1]];

/// The regular Catmull-Clark patch (order 4, 16 control points, row by row): the uniform bicubic B-spline's
pub fn catmull_clark_patch() -> SchemePatch {
    let mut m = Vec::with_capacity(4 * 4 * 16);
    for a in 0..4 {
        for b in 0..4 {
            for i in 0..4 {
                for j in 0..4 {
                    m.push(IBig::from(BASIS[a][i] * BASIS[b][j]));
                }
            }
        }
    }
    (m, IBig::from(36), 16)
}

/// The regular Loop patch (order 5: a + b <= 4; 12 control points, CONTROL12's order). Worked out from the scheme
/// itself, exactly: a regular triangular lattice whose points are the control points' indicator vectors (and their
/// lattice places, which Loop's rules keep: they reproduce what's linear) split twice, and the quartic through the
/// limit points of the 15 quarter points of the triangle (0, 0), (1, 0), (0, 1).
pub fn loop_patch() -> Option<SchemePatch> {
    let mut ids: HashMap<(i32, i32), usize> = HashMap::new();
    let mut places: Vec<(i32, i32)> = Vec::new();
    let mut vid = |i: i32, j: i32| -> usize {
        *ids.entry((i, j)).or_insert_with(|| {
            places.push((i, j));
            places.len() - 1
        })
    };
    let mut loops = Vec::new();
    for i in -4..7 {
        for j in -4..7 {
            loops.push(vec![vid(i, j), vid(i + 1, j), vid(i, j + 1)]);
            loops.push(vec![vid(i + 1, j), vid(i + 1, j + 1), vid(i, j + 1)]);
        }
    }
    let mut points: HashMap<usize, Vec<IBig>> = HashMap::new();
    for (x, (i, j)) in places.iter().enumerate() {
        let mut p = vec![IBig::from(*i), IBig::from(*j)];
        p.extend(CONTROL12.iter().map(|at| IBig::from((at == &(*i, *j)) as u8)));
        points.insert(x, p);
    }
    let valence = (0..places.len()).map(|x| (x, 6)).collect();
    let mut mesh = LocalMesh::new(3, points, valence, loops, IBig::ONE, BTreeSet::new());
    for _ in 0..2 {
        mesh = mesh.subdivide().0;
    }
    // The split's vertices by their lattice places, in quarters (the two splits' scale is its quarters' times 4)
    let quarter = &mesh.scale / IBig::from(4);
    let by_place: HashMap<(IBig, IBig), usize> =
        mesh.points.iter().filter(|(_, p)| &p[0] % &quarter == IBig::ZERO && &p[1] % &quarter == IBig::ZERO).map(|(x, p)| ((&p[0] / &quarter, &p[1] / &quarter), *x)).collect();
    let monomials: Vec<(u32, u32)> = (0..5).flat_map(|a| (0..5 - a).map(move |b| (a, b))).collect();
    let power = |x: &RBig, k: u32| (0..k).fold(RBig::ONE, |p, _| p * x);
    let (mut rows, mut values) = (Vec::new(), Vec::new());
    for i in 0..5 {
        for j in 0..5 - i {
            let (s, t) = (RBig::from_parts(IBig::from(i), 4u8.into()), RBig::from_parts(IBig::from(j), 4u8.into()));
            rows.push(monomials.iter().map(|(a, b)| power(&s, *a) * power(&t, *b)).collect::<Vec<RBig>>());
            let x = *by_place.get(&(IBig::from(i), IBig::from(j)))?;
            if !mesh.complete(x) {
                return None;
            }
            values.push(mesh.limit(x));
        }
    }
    let solved = solve_exactly(&rows, &values)?;
    // Every coefficient's denominator's common multiple
    let mut d = IBig::ONE;
    for c in solved.iter().flatten() {
        let below = IBig::from(c.denominator().clone());
        let mut a = d.clone();
        let mut b = below.clone();
        while b != IBig::ZERO {
            (a, b) = (b.clone(), &a % &b);
        }
        d = &d / a * below;
    }
    let mut m = vec![IBig::ZERO; 5 * 5 * 12];
    for ((a, b), row) in monomials.iter().zip(&solved) {
        // The lattice places' own rows must come out as s and t
        let is = |on: bool| RBig::from(IBig::from(on as u8));
        if row[0] != is((*a, *b) == (1, 0)) || row[1] != is((*a, *b) == (0, 1)) {
            return None;
        }
        for (i, c) in row[2..].iter().enumerate() {
            m[((*a * 5 + *b) * 12) as usize + i] = c.numerator() * (&d / IBig::from(c.denominator().clone()));
        }
    }
    Some((m, d, 12))
}

/// A node's pattern (canonical()): its sides, its faces as loops of its own vertex numbers, its vertices' valences
/// and its open edges: the same for every node alike, anywhere in any mesh and at any depth
pub type ShapeKey = (usize, Vec<Vec<usize>>, Vec<usize>, Vec<(usize, usize)>);

/// Mesh's vertices numbered from its face t: t's corners first, in its loop's order, then each face's new corners as
/// the faces are reached across edges, a face's loop read from its corner numbered least. The key, and the mesh's
/// vertices in that order; None if the faces aren't joined by their edges.
pub fn canonical<N: Coordinate>(mesh: &LocalMesh<N>, t: usize) -> Option<(ShapeKey, Vec<usize>)> {
    let loops = &mesh.loops;
    let mut edge_faces: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for (g, face) in loops.iter().enumerate() {
        for i in 0..face.len() {
            edge_faces.entry(edge(face[i], face[(i + 1) % face.len()])).or_default().push(g);
        }
    }
    let (mut number, mut order): (HashMap<usize, usize>, Vec<usize>) = (HashMap::new(), Vec::new());
    let (mut seen, mut queue, mut out) = (BTreeSet::from([t]), vec![t], Vec::new());
    let mut at = 0;
    while at < queue.len() {
        let g = queue[at];
        at += 1;
        let face = &loops[g];
        let n = face.len();
        // (the first of the corners numbered least: none numbered, the first)
        let first = if g == t {
            0
        } else {
            (0..n).min_by_key(|i| number.get(&face[*i]).copied().unwrap_or(usize::MAX)).unwrap_or(0)
        };
        let turned: Vec<usize> = (0..n).map(|i| face[(first + i) % n]).collect();
        for x in &turned {
            if !number.contains_key(x) {
                number.insert(*x, order.len());
                order.push(*x);
            }
        }
        out.push(turned.iter().map(|x| number[x]).collect::<Vec<usize>>());
        for i in 0..n {
            for &h in &edge_faces[&edge(turned[i], turned[(i + 1) % n])] {
                if seen.insert(h) {
                    queue.push(h);
                }
            }
        }
    }
    if queue.len() != loops.len() {
        return None;
    }
    let mut boundary: Vec<(usize, usize)> = mesh.boundary.iter().map(|(a, b)| edge(number[a], number[b])).collect();
    boundary.sort();
    let valence = order.iter().map(|x| mesh.valence[x]).collect();
    Some(((mesh.sides, out, valence, boundary), order))
}

/// A tree's node as a pattern (the add-on's subdivision.Shape). What a node's points make is linear in them, so a
/// child's points are the shape's matrix for it times the node's, and its corners' limit points likewise, each worked
/// out once from a split of unit vectors (the shape as a mesh whose vertex k is the k-th unit vector).
#[derive(Clone, Debug)]
pub struct Shape {
    pub key: ShapeKey,
    /// How many vertices it has
    pub n: usize,
    /// Its regular patch's control points (vertex numbers), or None if it isn't one
    pub control: Option<Vec<usize>>,
}

/// A node's child: its shape's key, and the matrix (its n rows of this node's n) taking this node's points to its
pub type ShapeChild = Option<(ShapeKey, Vec<Vec<f64>>)>;

impl Shape {
    pub fn new(key: ShapeKey) -> Shape {
        let n = key.2.len();
        let mut shape = Shape { key, n, control: None };
        shape.control = shape.unit().control(0);
        shape
    }

    /// The shape of a mesh about its face t, and the mesh's vertices in its order
    pub fn of<N: Coordinate>(mesh: &LocalMesh<N>, t: usize) -> Option<(Shape, Vec<usize>)> {
        let (key, order) = canonical(mesh, t)?;
        Some((Shape::new(key), order))
    }

    /// The shape as a mesh of unit vectors
    pub fn unit(&self) -> LocalMesh<f64> {
        let n = self.n;
        let (sides, loops, valence, boundary) = &self.key;
        LocalMesh::new(
            *sides,
            (0..n).map(|x| (x, (0..n).map(|y| if y == x { 1.0 } else { 0.0 }).collect())).collect(),
            valence.iter().copied().enumerate().collect(),
            loops.clone(),
            IBig::ONE,
            boundary.iter().copied().collect(),
        )
    }

    /// The node's four children: each one's shape and matrix, or None if it can't be worked out from the node's rings
    pub fn children(&self) -> Vec<ShapeChild> {
        let (finer, children) = self.unit().subdivide();
        children[0]
            .iter()
            .map(|index| {
                let (mesh, t) = finer.around((*index)?, 2);
                let (key, order) = canonical(&mesh, t)?;
                Some((key, order.iter().map(|x| mesh.points[x].clone()).collect()))
            })
            .collect()
    }

    /// The node's corners' limit masks (a row a corner, n long): a corner's limit point is its row times the points
    pub fn limits(&self) -> Vec<Vec<f64>> {
        let unit = self.unit();
        self.key.1[0].iter().map(|x| unit.limit(*x)).collect()
    }
}
