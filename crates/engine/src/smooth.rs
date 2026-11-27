//! A smooth chart's points in floats: a mesh's subdivision limit surface (Catmull-Clark among quads, Loop's among
//! triangles), each face its own (u, v).
//!
//! A *regular* face (every corner of its kind's valence, its neighbors of its kind) is one polynomial patch. An
//! *irregular* one is a tree: split in four again and again, each child regular (a leaf: a patch of its own on its
//! part of the face) or split again, on toward the face's extraordinary corners forever. A point is found by walking
//! down to the leaf that holds it. Right at an extraordinary corner there's no leaf: the patch beside it stands in,
//! moved to meet the corner's limit point (a *corner leaf*); nearer one than the walk goes deep, the patch beside it
//! does (a *stand-in*). By a border (between quads and triangles, or a mesh's open rim) no piece is ever regular: past
//! a depth a piece is its corners' limit points' blend (a *rough leaf*).
//!
//! What a node's points make is linear in them, so a node is a *shape* (its local mesh as a pattern, the same for
//! every node alike anywhere) and its points; a child's points are the shape's matrix for it times the node's. The
//! shapes are found by splitting meshes, which this module doesn't do: they're given to it as they're wanted
//! ([`Need`]), a few dozen for a whole mesh, and from then on every point is worked out here.
//!
//! A point past its face's sides is the surface's beyond them: across the side the way from the face's middle
//! leaves by, into the face there (a face's own polynomial carried on past its sides is nowhere near the surface).

use crate::chart::V3;
use crate::patch;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

/// How many levels toward an extraordinary corner floats look.
pub const FLOAT_DEPTH: usize = 40;
/// How many levels toward an extraordinary corner a point right at it looks for its derivatives' stand-in.
pub const CORNER_DEPTH: usize = 8;
/// How many levels down floats look for a regular piece by a border, unless told.
pub const BORDER_DEPTH: usize = 24;
/// A point is past a face's side by more than this (in its parameters, times the side's length).
pub const PAST_SIDE: f64 = 1e-12;
/// A point goes across at most this many sides to the face it's on.
pub const MOST_HOPS: usize = 8;
/// How many nodes the trees keep before they're let go of (the roots and the corner leaves stay).
pub const NODES_KEPT: usize = 60000;

/// What a face is: a quad (Catmull-Clark's) or a triangle (Loop's).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Quad,
    Triangle,
}

impl Kind {
    /// The corners' places in a face's own parameters, in its loop's order.
    pub fn corners(self) -> &'static [(f64, f64)] {
        match self {
            Kind::Quad => &[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
            Kind::Triangle => &[(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)],
        }
    }

    /// Each child's corner 0's place in its parent's parameters, in halves, and its sign (-1: turned half round).
    pub fn children(self) -> [((f64, f64), f64); 4] {
        match self {
            Kind::Quad => [((0.0, 0.0), 1.0), ((1.0, 0.0), 1.0), ((1.0, 1.0), 1.0), ((0.0, 1.0), 1.0)],
            Kind::Triangle => [((0.0, 0.0), 1.0), ((1.0, 0.0), 1.0), ((0.0, 1.0), 1.0), ((1.0, 1.0), -1.0)],
        }
    }

    /// Which child the point (s, t) of a face's own parameters is in.
    pub fn child(self, s: f64, t: f64) -> usize {
        match self {
            Kind::Quad => [[0, 3], [1, 2]][(s >= 0.5) as usize][(t >= 0.5) as usize],
            Kind::Triangle => {
                if s >= 0.5 {
                    1
                } else if t >= 0.5 {
                    2
                } else if s + t < 0.5 {
                    0
                } else {
                    3
                }
            }
        }
    }

    /// The child standing in for the one at an extraordinary corner.
    pub fn across(self, corner: usize) -> usize {
        match self {
            Kind::Quad => (corner + 2) % 4,
            Kind::Triangle => (corner + 1) % 3,
        }
    }

    pub fn middle(self) -> (f64, f64) {
        match self {
            Kind::Quad => (0.5, 0.5),
            Kind::Triangle => (1.0 / 3.0, 1.0 / 3.0),
        }
    }

    /// The face's point nearest (u, v).
    pub fn clamp(self, u: f64, v: f64) -> (f64, f64) {
        match self {
            Kind::Quad => (u.max(0.0).min(1.0), v.max(0.0).min(1.0)),
            Kind::Triangle => {
                let (mut u, mut v) = (u.max(0.0), v.max(0.0));
                let mut over = u + v - 1.0;
                if over > 0.0 {
                    (u, v) = ((u - over / 2.0).max(0.0), (v - over / 2.0).max(0.0));
                    over = u + v - 1.0;
                    if over > 0.0 {
                        (u, v) = if u > v { (u - over, v) } else { (u, v - over) };
                    }
                }
                (u, v)
            }
        }
    }
}

/// A node's way down its face's tree: its children's numbers from the root.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
struct Path {
    len: u8,
    bits: u128,
}

impl Path {
    fn with(self, child: usize) -> Path {
        Path { len: self.len + 1, bits: self.bits | ((child as u128) << (2 * self.len as u32)) }
    }

    fn parent(self) -> (Path, usize) {
        let len = self.len - 1;
        let shift = 2 * len as u32;
        (Path { len, bits: self.bits & !(3u128 << shift) }, ((self.bits >> shift) & 3) as usize)
    }

    fn children(self) -> impl Iterator<Item = usize> {
        (0..self.len as u32).map(move |k| ((self.bits >> (2 * k)) & 3) as usize)
    }
}

/// A piece of a face with a patch of its own: where it is in the face's parameters (its corner 0, its size, its
/// sign: its own s = sign (u - u0) / size) and its patch's coefficients.
#[derive(Debug, Clone, PartialEq)]
pub struct Leaf {
    pub u0: f64,
    pub v0: f64,
    pub size: f64,
    pub sign: f64,
    pub q: Vec<f64>,
}

/// A child of a shape: not asked for yet, one that can't be worked out from the node's rings, or its shape and the
/// matrix (its points' count by the node's) taking the node's points to its.
#[derive(Debug, Clone)]
enum Child {
    Unknown,
    None,
    Is { shape: usize, matrix: Arc<Vec<f64>> },
}

#[derive(Debug, Clone)]
struct Shape {
    /// How many points a node of this shape has
    n: usize,
    /// Its regular patch's control points (their numbers), or None if it isn't regular
    control: Option<Vec<usize>>,
    children: [Child; 4],
    /// Its corners' limit masks (corners by n), once given
    limits: Option<Arc<Vec<f64>>>,
}

#[derive(Debug, Clone)]
struct Node {
    shape: usize,
    points: Vec<V3>,
}

#[derive(Debug, Default)]
struct Trees {
    shapes: Vec<Shape>,
    /// Each irregular face's root, and which of its corners are regular
    roots: HashMap<usize, (Arc<Node>, Vec<bool>)>,
    nodes: HashMap<(usize, Path), Arc<Node>>,
    leaves: HashMap<(usize, Path), Option<Arc<Leaf>>>,
    rough: HashMap<(usize, Path), Arc<Leaf>>,
    corner_leaves: HashMap<(usize, usize), Option<Arc<Leaf>>>,
}

/// What an evaluation needs that hasn't been given yet: asked for, given ([`Smooth::set_root`],
/// [`Smooth::set_child`], [`Smooth::set_limits`]), and the evaluation made again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Need {
    /// An irregular face's root
    Root(usize),
    /// A shape's child
    Child(usize, usize),
    /// A shape's corners' limit masks
    Limits(usize),
}

/// Why an evaluation stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    Need(Need),
    /// Arrays that don't fit, a face the chart hasn't, a tree that can't be walked
    Bad(String),
}

fn bad<T>(text: impl Into<String>) -> Result<T, Stop> {
    Err(Stop::Bad(text.into()))
}

/// A scheme's regular patch: a coefficient is `sum_i M[a][b][i] P_i / D` over the control points.
#[derive(Debug, Clone)]
pub struct Patch {
    /// order x order x controls
    pub m: Vec<f64>,
    pub d: f64,
    pub controls: usize,
}

/// A mesh's faces' sides, for points past them: each side (padded to four) as a half-plane of its face's parameters
/// (outward normal, a point), the face beyond it (-1: none), and the affine map from this face's parameters to that
/// one's (two rows of three).
#[derive(Debug, Clone, Default)]
pub struct Sides {
    pub normal: Vec<[[f64; 2]; 4]>,
    pub point: Vec<[[f64; 2]; 4]>,
    pub beyond: Vec<[i64; 4]>,
    pub map: Vec<[[[f64; 3]; 2]; 4]>,
}

/// A smooth chart, for points in floats.
#[derive(Debug)]
pub struct Smooth {
    /// One more than the patches' degree in either parameter
    pub order: usize,
    /// Whether the surface has pieces no split makes regular (see the module's notes)
    pub border: bool,
    pub kinds: Vec<Kind>,
    pub regular: Vec<bool>,
    /// Every face's patch's coefficients (order x order x 3 each; an irregular face's aren't looked at)
    pub patches: Vec<f64>,
    pub sides: Sides,
    pub quad: Option<Patch>,
    pub triangle: Option<Patch>,
    trees: RwLock<Trees>,
}

impl Smooth {
    pub fn new(
        order: usize, border: bool, kinds: Vec<Kind>, regular: Vec<bool>, patches: Vec<f64>, sides: Sides, quad: Option<Patch>,
        triangle: Option<Patch>,
    ) -> Result<Smooth, Stop> {
        let faces = kinds.len();
        if order == 0 || regular.len() != faces || patches.len() != faces * order * order * 3 {
            return bad("a smooth chart's patches don't fit its faces");
        }
        if sides.normal.len() != faces || sides.point.len() != faces || sides.beyond.len() != faces || sides.map.len() != faces {
            return bad("a smooth chart's sides don't fit its faces");
        }
        if sides.beyond.iter().flatten().any(|&g| g >= faces as i64) {
            return bad("a smooth chart's sides name faces it hasn't");
        }
        for patch in quad.iter().chain(triangle.iter()) {
            if patch.controls == 0 || patch.m.len() != order * order * patch.controls {
                return bad("a scheme's patch doesn't fit the chart's order");
            }
        }
        Ok(Smooth { order, border, kinds, regular, patches, sides, quad, triangle, trees: RwLock::new(Trees::default()) })
    }

    pub fn len(&self) -> usize {
        self.kinds.len()
    }

    pub fn is_empty(&self) -> bool {
        self.kinds.is_empty()
    }

    // ----- what's given as it's wanted -----

    /// A new shape: how many points its nodes have, and its regular patch's control points if it's regular. Its
    /// number.
    pub fn add_shape(&self, n: usize, control: Option<Vec<usize>>) -> Result<usize, Stop> {
        if control.as_ref().is_some_and(|c| c.iter().any(|&x| x >= n)) {
            return bad("a shape's control points aren't its own");
        }
        let mut trees = self.trees.write().unwrap();
        trees.shapes.push(Shape { n, control, children: [Child::Unknown, Child::Unknown, Child::Unknown, Child::Unknown], limits: None });
        Ok(trees.shapes.len() - 1)
    }

    /// A shape's child: None if it can't be worked out from the node's rings, else its shape and the matrix taking
    /// the node's points to its (the child's points' count by the node's, row by row).
    pub fn set_child(&self, shape: usize, child: usize, found: Option<(usize, Vec<f64>)>) -> Result<(), Stop> {
        let mut trees = self.trees.write().unwrap();
        if shape >= trees.shapes.len() || child >= 4 {
            return bad("no such shape or child");
        }
        let entry = match found {
            None => Child::None,
            Some((to, matrix)) => {
                if to >= trees.shapes.len() || matrix.len() != trees.shapes[to].n * trees.shapes[shape].n {
                    return bad("a child's matrix doesn't fit the two shapes");
                }
                Child::Is { shape: to, matrix: Arc::new(matrix) }
            }
        };
        trees.shapes[shape].children[child] = entry;
        Ok(())
    }

    /// A shape's corners' limit masks: a corner's limit point is its row times the node's points.
    pub fn set_limits(&self, shape: usize, limits: Vec<f64>) -> Result<(), Stop> {
        let mut trees = self.trees.write().unwrap();
        let Some(entry) = trees.shapes.get_mut(shape) else { return bad("no such shape") };
        if entry.n == 0 || limits.len() % entry.n != 0 || limits.len() / entry.n < 3 {
            return bad("a shape's limit masks don't fit its points");
        }
        entry.limits = Some(Arc::new(limits));
        Ok(())
    }

    /// An irregular face's root: its shape, its points, and which of its corners are regular.
    pub fn set_root(&self, face: usize, shape: usize, points: Vec<V3>, corner_regular: Vec<bool>) -> Result<(), Stop> {
        let mut trees = self.trees.write().unwrap();
        if face >= self.len() || shape >= trees.shapes.len() || points.len() != trees.shapes[shape].n {
            return bad("a root that doesn't fit its face or its shape");
        }
        if corner_regular.len() != self.kinds[face].corners().len() {
            return bad("a root's corners aren't its face's");
        }
        trees.roots.insert(face, (Arc::new(Node { shape, points }), corner_regular));
        Ok(())
    }

    // ----- the trees -----

    fn patch_of(&self, face: usize) -> Result<&Patch, Stop> {
        let found = match self.kinds[face] {
            Kind::Quad => &self.quad,
            Kind::Triangle => &self.triangle,
        };
        found.as_ref().ok_or_else(|| Stop::Bad(format!("face {face}'s kind has no patch")))
    }

    fn root(&self, face: usize) -> Result<(Arc<Node>, Vec<bool>), Stop> {
        self.trees.read().unwrap().roots.get(&face).cloned().ok_or(Stop::Need(Need::Root(face)))
    }

    /// The node down a face's path.
    fn node(&self, face: usize, path: Path) -> Result<Arc<Node>, Stop> {
        if path.len == 0 {
            return Ok(self.root(face)?.0);
        }
        if let Some(found) = self.trees.read().unwrap().nodes.get(&(face, path)) {
            return Ok(found.clone());
        }
        let (up, child) = path.parent();
        let parent = self.node(face, up)?;
        let (shape, matrix, n) = {
            let trees = self.trees.read().unwrap();
            match &trees.shapes[parent.shape].children[child] {
                Child::Unknown => return Err(Stop::Need(Need::Child(parent.shape, child))),
                Child::None => return bad(format!("face {face}: a child down its tree can't be worked out from its rings")),
                Child::Is { shape, matrix } => (*shape, matrix.clone(), trees.shapes[*shape].n),
            }
        };
        let width = parent.points.len();
        let points = (0..n)
            .map(|row| {
                let mut point = [0.0; 3];
                for (weight, from) in matrix[row * width..(row + 1) * width].iter().zip(&parent.points) {
                    for k in 0..3 {
                        point[k] += weight * from[k];
                    }
                }
                point
            })
            .collect();
        let found = Arc::new(Node { shape, points });
        let mut trees = self.trees.write().unwrap();
        if trees.nodes.len() > NODES_KEPT {
            trees.nodes.clear();
            trees.leaves.clear();
            trees.rough.clear();
        }
        trees.nodes.insert((face, path), found.clone());
        Ok(found)
    }

    /// Where the node down a face's path is in its parameters: (u0, v0, size, sign).
    fn place(&self, face: usize, path: Path) -> (f64, f64, f64, f64) {
        let children = self.kinds[face].children();
        let (mut u0, mut v0, mut size, mut sign) = (0.0, 0.0, 1.0, 1.0);
        for c in path.children() {
            let ((ou, ov), turn) = children[c];
            u0 += sign * size * ou / 2.0;
            v0 += sign * size * ov / 2.0;
            size /= 2.0;
            sign *= turn;
        }
        (u0, v0, size, sign)
    }

    /// A face's leaf down a path, or None if the node there isn't regular.
    fn leaf(&self, face: usize, path: Path) -> Result<Option<Arc<Leaf>>, Stop> {
        if let Some(found) = self.trees.read().unwrap().leaves.get(&(face, path)) {
            return Ok(found.clone());
        }
        let node = self.node(face, path)?;
        let control = self.trees.read().unwrap().shapes[node.shape].control.clone();
        let found = match control {
            None => None,
            Some(control) => {
                let patch = self.patch_of(face)?;
                if control.len() != patch.controls {
                    return bad(format!("face {face}: a regular piece of {} control points, its patch of {}", control.len(), patch.controls));
                }
                let n = self.order;
                let mut q = vec![0.0; n * n * 3];
                for cell in 0..n * n {
                    for (i, &x) in control.iter().enumerate() {
                        let weight = patch.m[cell * patch.controls + i];
                        if weight != 0.0 {
                            for k in 0..3 {
                                q[cell * 3 + k] += weight * node.points[x][k];
                            }
                        }
                    }
                    for k in 0..3 {
                        q[cell * 3 + k] /= patch.d;
                    }
                }
                let (u0, v0, size, sign) = self.place(face, path);
                Some(Arc::new(Leaf { u0, v0, size, sign, q }))
            }
        };
        self.trees.write().unwrap().leaves.insert((face, path), found.clone());
        Ok(found)
    }

    /// A node's corners' limit points.
    fn limits(&self, node: &Node, corners: usize) -> Result<Vec<V3>, Stop> {
        let masks = self.trees.read().unwrap().shapes[node.shape].limits.clone().ok_or(Stop::Need(Need::Limits(node.shape)))?;
        let n = node.points.len();
        if masks.len() < corners * n {
            return bad("a shape's limit masks are fewer than its face's corners");
        }
        Ok((0..corners)
            .map(|corner| {
                let mut point = [0.0; 3];
                for (weight, from) in masks[corner * n..(corner + 1) * n].iter().zip(&node.points) {
                    for k in 0..3 {
                        point[k] += weight * from[k];
                    }
                }
                point
            })
            .collect())
    }

    /// The node down a path as its corners' limit points' blend (bilinear, or a triangle's linear).
    fn rough_leaf(&self, face: usize, path: Path) -> Result<Arc<Leaf>, Stop> {
        if let Some(found) = self.trees.read().unwrap().rough.get(&(face, path)) {
            return Ok(found.clone());
        }
        let node = self.node(face, path)?;
        let corners = self.kinds[face].corners().len();
        let c = self.limits(&node, corners)?;
        let n = self.order;
        let mut q = vec![0.0; n * n * 3];
        let mut set = |a: usize, b: usize, value: V3| q[(a * n + b) * 3..(a * n + b) * 3 + 3].copy_from_slice(&value);
        set(0, 0, c[0]);
        set(1, 0, [0, 1, 2].map(|k| c[1][k] - c[0][k]));
        if corners == 4 {
            set(0, 1, [0, 1, 2].map(|k| c[3][k] - c[0][k]));
            set(1, 1, [0, 1, 2].map(|k| c[0][k] - c[1][k] + c[2][k] - c[3][k]));
        } else {
            set(0, 1, [0, 1, 2].map(|k| c[2][k] - c[0][k]));
        }
        let (u0, v0, size, sign) = self.place(face, path);
        let found = Arc::new(Leaf { u0, v0, size, sign, q });
        let mut trees = self.trees.write().unwrap();
        if trees.rough.len() > 65536 {
            trees.rough.clear();
        }
        trees.rough.insert((face, path), found.clone());
        Ok(found)
    }

    /// The leaf standing in for child c of the node down a path, which isn't regular (right by an extraordinary
    /// corner): the kind's across(c), or any regular child.
    fn stand_in(&self, face: usize, path: Path, c: usize) -> Result<Arc<Leaf>, Stop> {
        let first = self.kinds[face].across(c);
        for d in std::iter::once(first).chain((0..4).filter(|&d| d != c)) {
            if let Some(leaf) = self.leaf(face, path.with(d))? {
                return Ok(leaf);
            }
        }
        bad(format!("face {face}: no regular child by an extraordinary corner"))
    }

    /// The leaf for points in child c of the node down a path, which isn't regular, that deep down.
    fn fallback(&self, face: usize, path: Path, c: usize) -> Result<Arc<Leaf>, Stop> {
        if self.border { self.rough_leaf(face, path.with(c)) } else { self.stand_in(face, path, c) }
    }

    /// For a point right at a face's corner, if it's an extraordinary vertex: the leaf beside it CORNER_DEPTH
    /// levels toward it, moved to meet the vertex's limit point there; else None.
    fn corner_leaf(&self, face: usize, corner: usize) -> Result<Option<Arc<Leaf>>, Stop> {
        if let Some(found) = self.trees.read().unwrap().corner_leaves.get(&(face, corner)) {
            return Ok(found.clone());
        }
        let (root, regular) = self.root(face)?;
        let found = if regular[corner] {
            None
        } else {
            let kind = self.kinds[face];
            let limit = self.limits(&root, kind.corners().len())?[corner];
            let mut path = Path::default();
            while (path.len as usize) < CORNER_DEPTH && self.leaf(face, path)?.is_none() {
                path = path.with(corner);
            }
            let leaf = match self.leaf(face, path)? {
                Some(leaf) => leaf,
                None if self.border => self.rough_leaf(face, path)?,
                None => self.stand_in(face, path.parent().0, corner)?,
            };
            let (cu, cv) = kind.corners()[corner];
            let (s, t) = (leaf.sign * (cu - leaf.u0) / leaf.size, leaf.sign * (cv - leaf.v0) / leaf.size);
            let at = patch::value(&leaf.q, self.order, s, t, 0, 0);
            let mut q = leaf.q.clone();
            for k in 0..3 {
                q[k] += limit[k] - at[k];
            }
            Some(Arc::new(Leaf { u0: leaf.u0, v0: leaf.v0, size: leaf.size, sign: leaf.sign, q }))
        };
        self.trees.write().unwrap().corner_leaves.insert((face, corner), found.clone());
        Ok(found)
    }

    /// An irregular face's leaf for the point (u, v).
    fn float_leaf(&self, face: usize, u: f64, v: f64, depth: usize) -> Result<Arc<Leaf>, Stop> {
        let kind = self.kinds[face];
        if let Some(corner) = kind.corners().iter().position(|&c| c == (u, v)) {
            if let Some(leaf) = self.corner_leaf(face, corner)? {
                return Ok(leaf);
            }
        }
        let children = kind.children();
        let (mut path, mut s, mut t) = (Path::default(), u, v);
        loop {
            if let Some(leaf) = self.leaf(face, path)? {
                return Ok(leaf);
            }
            let c = kind.child(s, t);
            if path.len as usize >= depth && self.leaf(face, path.with(c))?.is_none() {
                // Right by an extraordinary corner: the patch beside it (by a border: the piece's corners')
                return self.fallback(face, path, c);
            }
            if path.len >= 60 {
                return bad(format!("face {face}: a tree with no leaf 60 levels down"));
            }
            let ((ou, ov), turn) = children[c];
            (path, s, t) = (path.with(c), turn * (2.0 * s - ou), turn * (2.0 * t - ov));
        }
    }

    // ----- past a face's sides -----

    fn past_sides(&self, face: usize, u: f64, v: f64) -> bool {
        let (normal, point) = (&self.sides.normal[face], &self.sides.point[face]);
        (0..4).any(|k| normal[k][0] * (u - point[k][0]) + normal[k][1] * (v - point[k][1]) > PAST_SIDE)
    }

    /// A point (u, v) of a face past its sides as a point of the face it's on: across the side the way from the
    /// face's middle leaves by, into the face beyond, again while past one of its (MOST_HOPS at most, then clamped
    /// to the face). (face, u, v, L): L the map from the first face's parameters to the last's.
    pub fn relocated(&self, face: usize, u: f64, v: f64) -> (usize, f64, f64, [[f64; 2]; 2]) {
        let (mut f, mut u, mut v) = (face, u, v);
        let mut l = [[1.0, 0.0], [0.0, 1.0]];
        for _ in 0..MOST_HOPS {
            if !self.past_sides(f, u, v) {
                return (f, u, v, l);
            }
            let (mu, mv) = self.kinds[f].middle();
            let (normal, point) = (&self.sides.normal[f], &self.sides.point[f]);
            // The side the way from the middle leaves by: the least room / toward
            let mut side = 0;
            let mut least = f64::INFINITY;
            let mut none = true;
            for k in 0..4 {
                let toward = normal[k][0] * (u - mu) + normal[k][1] * (v - mv);
                let room = normal[k][0] * (point[k][0] - mu) + normal[k][1] * (point[k][1] - mv);
                let at = if toward > 0.0 { room / toward } else { f64::INFINITY };
                // (the first of the least; one that isn't a number is the least, as numpy's argmin has it)
                if none || (at.is_nan() && !least.is_nan()) || at < least {
                    (side, least, none) = (k, at, false);
                }
            }
            let beyond = self.sides.beyond[f][side];
            if beyond < 0 {
                continue;
            }
            let a = self.sides.map[f][side];
            let (nu, nv) = (a[0][0] * u + a[0][1] * v + a[0][2], a[1][0] * u + a[1][1] * v + a[1][2]);
            l = [
                [a[0][0] * l[0][0] + a[0][1] * l[1][0], a[0][0] * l[0][1] + a[0][1] * l[1][1]],
                [a[1][0] * l[0][0] + a[1][1] * l[1][0], a[1][0] * l[0][1] + a[1][1] * l[1][1]],
            ];
            (f, u, v) = (beyond as usize, nu, nv);
        }
        if self.past_sides(f, u, v) {
            (u, v) = self.kinds[f].clamp(u, v);
        }
        (f, u, v, l)
    }

    // ----- points -----

    /// A point in its face (not past its sides): each of `wanted`'s derivatives there.
    fn at(&self, face: usize, u: f64, v: f64, wanted: &[(usize, usize)], depth: usize, out: &mut [V3]) -> Result<(), Stop> {
        let n = self.order;
        if self.regular[face] {
            let size = n * n * 3;
            let patch = &self.patches[face * size..(face + 1) * size];
            for (slot, &(a, b)) in out.iter_mut().zip(wanted) {
                *slot = patch::value(patch, n, u, v, a, b);
            }
            return Ok(());
        }
        let leaf = self.float_leaf(face, u, v, depth)?;
        let step = leaf.sign / leaf.size;
        let (s, t) = ((u - leaf.u0) * step, (v - leaf.v0) * step);
        for (slot, &(a, b)) in out.iter_mut().zip(wanted) {
            let value = patch::value(&leaf.q, n, s, t, a, b);
            let scale = step.powi((a + b) as i32);
            *slot = [scale * value[0], scale * value[1], scale * value[2]];
        }
        Ok(())
    }

    /// Faces' points at (u, v), or their derivatives: for each (du, dv) of `wanted` (to the second, past a face's
    /// sides), three numbers a point. `depth`: by a border, how many levels down a regular piece is looked for
    /// (BORDER_DEPTH unless given); elsewhere FLOAT_DEPTH whatever it says. A point past its face's sides is the
    /// surface's beyond them, its derivatives still in its own face's parameters.
    pub fn evaluate(&self, faces: &[i64], u: &[f64], v: &[f64], wanted: &[(usize, usize)], depth: Option<usize>) -> Result<Vec<Vec<f64>>, Stop> {
        if u.len() != faces.len() || v.len() != faces.len() {
            return bad(format!("{} faces, {} and {} parameters", faces.len(), u.len(), v.len()));
        }
        if let Some(face) = faces.iter().find(|&&f| f < 0 || f as usize >= self.len()) {
            return bad(format!("face {face} of {}", self.len()));
        }
        let depth = if self.border { depth.unwrap_or(BORDER_DEPTH) } else { FLOAT_DEPTH };
        let mut outs: Vec<Vec<f64>> = wanted.iter().map(|_| Vec::with_capacity(3 * faces.len())).collect();
        let past = (0..faces.len()).any(|i| self.past_sides(faces[i] as usize, u[i], v[i]));
        if !past {
            let mut found = vec![[0.0; 3]; wanted.len()];
            for i in 0..faces.len() {
                self.at(faces[i] as usize, u[i], v[i], wanted, depth, &mut found)?;
                for (out, value) in outs.iter_mut().zip(&found) {
                    out.extend_from_slice(value);
                }
            }
            return Ok(outs);
        }
        // Some past their faces' sides: every point where it is on the surface, its derivatives back in its own
        // face's parameters (d/dp_i = sum_x d/dq_x L[x][i], q the new face's parameters, L = dq/dp)
        let most = wanted.iter().map(|&(a, b)| a + b).max().unwrap_or(0);
        if most > 2 {
            return bad("derivatives past a face's sides only to the second");
        }
        let mut needed: Vec<(usize, usize)> = Vec::new();
        for &(a, b) in wanted {
            for first in 0..=a + b {
                if !needed.contains(&(first, a + b - first)) {
                    needed.push((first, a + b - first));
                }
            }
        }
        let slot = |a: usize, b: usize| needed.iter().position(|&x| x == (a, b)).unwrap();
        let mut found = vec![[0.0; 3]; needed.len()];
        for i in 0..faces.len() {
            let (g, gu, gv, l) = self.relocated(faces[i] as usize, u[i], v[i]);
            self.at(g, gu, gv, &needed, depth, &mut found)?;
            for (out, &(a, b)) in outs.iter_mut().zip(wanted) {
                let value: V3 = match a + b {
                    0 => found[slot(0, 0)],
                    1 => {
                        let i = if a == 1 { 0 } else { 1 };
                        let (by_u, by_v) = (found[slot(1, 0)], found[slot(0, 1)]);
                        [0, 1, 2].map(|k| l[0][i] * by_u[k] + l[1][i] * by_v[k])
                    }
                    _ => {
                        let (i, j) = if a == 2 { (0, 0) } else if b == 2 { (1, 1) } else { (0, 1) };
                        let second = [[found[slot(2, 0)], found[slot(1, 1)]], [found[slot(1, 1)], found[slot(0, 2)]]];
                        let mut sum = [0.0; 3];
                        for x in 0..2 {
                            for y in 0..2 {
                                for k in 0..3 {
                                    sum[k] += l[x][i] * l[y][j] * second[x][y][k];
                                }
                            }
                        }
                        sum
                    }
                };
                out.extend_from_slice(&value);
            }
        }
        Ok(outs)
    }
}
