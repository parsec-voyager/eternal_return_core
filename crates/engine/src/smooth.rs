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

use crate::chart::{Nearest, V3};
use crate::numbers::{Q5, int_float, integer_ratio, quotient};
use crate::hash::Map;
use crate::patch;
use dashu::base::BitTest;
use dashu::integer::IBig;
use dashu::rational::RBig;
use std::collections::BTreeMap;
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
/// How many nodes the trees keep before those not used since the last time there were as many are let go (the roots
/// and the corner leaves stay).
pub const NODES_KEPT: usize = 60000;
/// How many levels an exact walk goes at most.
pub const EXACT_DEPTH: usize = 1 << 16;
/// How many levels down floats look for a regular piece by a border, for points in bulk.
pub const COARSE_DEPTH: usize = 10;
/// How many levels down floats look for a regular piece by a border, for a normal a point at a time ([`Smooth::normal`]).
pub const NORMAL_DEPTH: usize = 14;
/// By a border, a normal's walk that comes right to a corner of a piece goes this many levels further toward it, and
/// down to the second level at least, before it takes the piece there (or its rough blend): a lattice point of level
/// 2^k is a corner of a piece k levels down, and a coarse level's corners' normals from pieces three levels down were
/// a degree off.
pub const CORNER_NORMAL: (usize, usize) = (3, 8);
/// By a border, a step's float points come from pieces this many levels finer than its tiles.
pub const STEP_EXTRA: usize = 6;
/// The least step floats hold a face's points apart at: under it, a tile's steps come from its leaf's patch or
/// exactly.
pub const FLOAT_STEP: f64 = 1.0 / (1u64 << 24) as f64;
/// A tile of an irregular face is stepped from its float leaf's patch if it's at most this share of the leaf across,
/// the leaf at least LEAF_LEAST of the face across, and its point in the leaf to within LEAF_SLACK of its size.
pub const LEAF_SHARE: f64 = 1.0 / 64.0;
pub const LEAF_LEAST: f64 = 1.0 / 16384.0;
pub const LEAF_SLACK: f64 = 1e-9;
/// A point of a triangle is on its long side when its offsets add up to the side's room to within this share of it.
pub const ON_LONG_SIDE: f64 = 1e-12;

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
    /// Whether it's a regular piece's own patch (not a corner leaf's moved one, nor a rough leaf's blend)
    pub proper: bool,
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

/// A patch exactly: its coefficients are whole numbers over one denominator, `c[(a n + b) 3 + k] / d`.
#[derive(Debug, Clone, PartialEq)]
pub struct ExactPatch {
    pub d: IBig,
    pub c: Vec<IBig>,
}

/// What's at a node of an irregular face's exact tree: a leaf (a regular piece: its patch), or a split (and,
/// where there are no borders, its corner that's an extraordinary vertex, if one is, with the vertex's limit point).
#[derive(Debug, Clone)]
enum ExactNode {
    Leaf(Arc<ExactPatch>),
    Split(Option<(usize, [RBig; 3])>),
}

#[derive(Debug, Default)]
struct Trees {
    /// The exact trees' nodes, as given: by face and path (the children's numbers from the root)
    exact: Map<(usize, Vec<u8>), ExactNode>,
    /// Regular faces' patches exactly, as given
    exact_patches: Map<usize, Arc<ExactPatch>>,
    /// By a border: nodes' corners' limit points, as given
    exact_corners: Map<(usize, Vec<u8>, usize), [RBig; 3]>,
    shapes: Vec<Shape>,
    /// Each irregular face's root, and which of its corners are regular
    roots: Map<usize, (Arc<Node>, Vec<bool>)>,
    nodes: Map<(usize, Path), Arc<Node>>,
    leaves: Map<(usize, Path), Option<Arc<Leaf>>>,
    rough: Map<(usize, Path), Arc<Leaf>>,
    /// The nodes, leaves and rough leaves kept before the last time there were too many (Trees::turn()): what's
    /// found here goes back among today's, the rest goes at the next turn
    old_nodes: Map<(usize, Path), Arc<Node>>,
    old_leaves: Map<(usize, Path), Option<Arc<Leaf>>>,
    old_rough: Map<(usize, Path), Arc<Leaf>>,
    corner_leaves: Map<(usize, usize), Option<Arc<Leaf>>>,
    /// Deep searches' bases on irregular faces (face, I, J, N): the base's exact point and its patches' expansions
    /// (Smooth::nearest()); the tick asks from the same base, the anchor's, until it moves
    searches: Map<(usize, IBig, IBig, IBig), Base>,
}

impl Trees {
    /// With more nodes than are kept, today's become the old ones and the old ones are let go. (They were all let go
    /// at once: on the smooth Darb torus near its top, where a level's tiles reach over many irregular faces, that
    /// was every half second of the user's flight of 10 December 2026 followed again, 135 times in 75 s, the four
    /// builders and the surface's working the same nodes out over and over, a build a second or more.)
    fn turn(&mut self) {
        if self.nodes.len() > NODES_KEPT {
            self.old_nodes = std::mem::take(&mut self.nodes);
            self.old_leaves = std::mem::take(&mut self.leaves);
            self.old_rough = std::mem::take(&mut self.rough);
        }
    }
}

/// A deep search's base on an irregular face: its exact point, the expansions about it of the patches searched
/// in, by their paths in the exact tree (None: the one by an extraordinary vertex), and the last few answers from it,
/// by their targets' bits (and vertex_fix, which a chart's owner may turn on or off between them)
#[derive(Debug, Clone)]
struct Base {
    s0: [RBig; 3],
    expansions: Expansions,
    answers: Vec<(([u64; 3], bool), Nearest)>,
}

/// How many answers a deep search's base keeps (Base::answers)
const ANSWERS_KEPT: usize = 4;

type Expansions = Vec<(Option<Vec<u8>>, (Vec<f64>, V3))>;

/// How many deep searches' bases are kept (Trees::searches) before they're all let go
const SEARCHES_KEPT: usize = 256;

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
    /// A regular face's patch exactly
    Patch(usize),
    /// What's at a node of an irregular face's exact tree (the face, the path)
    Node(usize, Vec<u8>),
    /// By a border: the limit point of a corner of a node of a face's exact tree (the face, the path, the corner)
    Corner(usize, Vec<u8>, usize),
}

/// Why an evaluation stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    Need(Need),
    /// A case this module leaves to whoever has the rest of the chart (by a border, an expansion fitted to exact
    /// points round a lattice point where no piece is regular)
    NotHere,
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
    /// Which side of the face beyond each side that is (-1: none): for the exact questions, whose maps are worked
    /// out from the two faces' corners
    pub beyond_side: Vec<[i64; 4]>,
}

/// Where a normal is taken near a face's extraordinary corners: each face's corners' (u, v) (padded to four with
/// its last), its middle's, and how near each corner a point is moved off it (0: a regular corner, left alone). At
/// an extraordinary vertex the surface has a normal, but its derivatives in a face's own (u, v) are 0 or unbounded
/// there, and their cross product rounding: a little way off, the normal is the vertex's to within the surface's
/// bend over that way.
#[derive(Debug, Clone, Default)]
pub struct OffCorners {
    pub corner: Vec<[[f64; 2]; 4]>,
    pub middle: Vec<[f64; 2]>,
    pub nudge: Vec<[f64; 4]>,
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
    /// Where normals are taken near extraordinary corners (none given: wherever they're asked for)
    pub off_corners: Option<OffCorners>,
    /// Whether a nearest point near an extraordinary corner is looked for the robust way (starts a few cells off the
    /// corner, only steps that bring the surface no further from the target, and the point below looking at every face
    /// round a corner it lands on): both hosts set it (Godot's map, the Python binding Blender's add-on uses). Off, the
    /// searches are the add-on's Python reference's, question by question, as the parity vectors check them; on, they
    /// differ from it only by a rounding (the reference's own point near such a corner is only good to some 1e-9) or
    /// where the reference is wrong (the smooth Darb torus's dive onto a vertex, tests/darb_surface_deep.rs)
    pub vertex_fix: bool,
    trees: RwLock<Trees>,
    /// This chart among every one made (the threads' last leaves are kept by it: LAST_LEAVES)
    id: u64,
}

/// Charts made so far (a chart's id)
static CHARTS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// How many of the leaves a thread last found are kept ([`Smooth::float_leaf_toward`])
const LAST_KEPT: usize = 8;

thread_local! {
    /// The leaves this thread's last walks ended on: each one's chart, face and how far down its tree it is. A
    /// point strictly inside one's piece is on it again, with no walk: a build's points are next to one another, and
    /// each walk took the trees' lock some ten times over, with six threads at it and the writers among them (the
    /// frames' builder in a dive on the smooth Darb torus: most of a build's time, 11 December 2026).
    static LAST_LEAVES: std::cell::RefCell<Vec<(u64, usize, usize, Arc<Leaf>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// From this many bits of a level's cells across a face, an irregular face's nearest point is searched on the exact
/// leaves (with vertex_fix; without, from 2^40). The name is from when that was by a corner only.
pub const CORNER_BITS: usize = 32;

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
        if sides.beyond.iter().flatten().any(|&g| g >= faces as i64) || sides.beyond_side.len() != faces {
            return bad("a smooth chart's sides name faces it hasn't");
        }
        if sides.beyond_side.iter().flatten().any(|&j| j >= 4) {
            return bad("a smooth chart's sides name sides a face hasn't");
        }
        for patch in quad.iter().chain(triangle.iter()) {
            if patch.controls == 0 || patch.m.len() != order * order * patch.controls {
                return bad("a scheme's patch doesn't fit the chart's order");
            }
        }
        Ok(Smooth { order, border, kinds, regular, patches, sides, quad, triangle, off_corners: None, vertex_fix: false, trees: RwLock::new(Trees::default()), id: CHARTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) })
    }

    pub fn len(&self) -> usize {
        self.kinds.len()
    }

    /// A point (u, v) of face f as a normal is taken at it ([`OffCorners`]): one nearer an extraordinary corner of
    /// its face than that corner's nudge (in either parameter) is moved that far from it, the way it lies from the
    /// corner (right at it: toward the face's middle); the first such corner.
    pub fn off_corner(&self, f: usize, u: f64, v: f64) -> (f64, f64) {
        let Some(off) = &self.off_corners else { return (u, v) };
        let (Some(corners), Some(middle), Some(nudge)) = (off.corner.get(f), off.middle.get(f), off.nudge.get(f)) else {
            return (u, v);
        };
        for k in 0..4 {
            let way = [u - corners[k][0], v - corners[k][1]];
            let reach = way[0].abs().max(way[1].abs());
            if reach < nudge[k] {
                let toward = if reach > 0.0 {
                    let over = reach.max(1e-300);
                    [way[0] / over, way[1] / over]
                } else {
                    let inward = [middle[0] - corners[k][0], middle[1] - corners[k][1]];
                    let most = inward[0].abs().max(inward[1].abs());
                    [inward[0] / most, inward[1] / most]
                };
                return (corners[k][0] + nudge[k] * toward[0], corners[k][1] + nudge[k] * toward[1]);
            }
        }
        (u, v)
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

    // ----- what's been given (for the supplier's giving ahead: supply::Supplier::give_ahead) -----

    /// Face's root's shape, if its root has been given
    pub(crate) fn root_shape(&self, face: usize) -> Option<usize> {
        self.trees.read().unwrap().roots.get(&face).map(|(root, _)| root.shape)
    }

    /// A shape's child as given: None while it hasn't been, Some(None) if it can't be worked out, else its shape
    pub(crate) fn child_given(&self, shape: usize, child: usize) -> Option<Option<usize>> {
        match self.trees.read().unwrap().shapes.get(shape)?.children.get(child)? {
            Child::Unknown => None,
            Child::None => Some(None),
            Child::Is { shape, .. } => Some(Some(*shape)),
        }
    }

    /// Whether a shape's limit masks have been given
    pub(crate) fn has_limits(&self, shape: usize) -> bool {
        self.trees.read().unwrap().shapes.get(shape).is_some_and(|s| s.limits.is_some())
    }

    /// The node down face's path in its exact tree as given: None while it hasn't been, else whether it's a split
    pub(crate) fn exact_split(&self, face: usize, path: &[u8]) -> Option<bool> {
        self.trees.read().unwrap().exact.get(&(face, path.to_vec())).map(|node| matches!(node, ExactNode::Split(_)))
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
        let old = {
            let trees = self.trees.read().unwrap();
            if let Some(found) = trees.nodes.get(&(face, path)) {
                return Ok(found.clone());
            }
            trees.old_nodes.get(&(face, path)).cloned()
        };
        if let Some(found) = old {
            let mut trees = self.trees.write().unwrap();
            trees.turn();
            trees.nodes.insert((face, path), found.clone());
            return Ok(found);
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
        trees.turn();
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
        let old = {
            let trees = self.trees.read().unwrap();
            if let Some(found) = trees.leaves.get(&(face, path)) {
                return Ok(found.clone());
            }
            trees.old_leaves.get(&(face, path)).cloned()
        };
        if let Some(found) = old {
            self.trees.write().unwrap().leaves.insert((face, path), found.clone());
            return Ok(found);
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
                Some(Arc::new(Leaf { u0, v0, size, sign, q, proper: true }))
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
        let old = {
            let trees = self.trees.read().unwrap();
            if let Some(found) = trees.rough.get(&(face, path)) {
                return Ok(found.clone());
            }
            trees.old_rough.get(&(face, path)).cloned()
        };
        if let Some(found) = old {
            self.trees.write().unwrap().rough.insert((face, path), found.clone());
            return Ok(found);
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
        let found = Arc::new(Leaf { u0, v0, size, sign, q, proper: false });
        let mut trees = self.trees.write().unwrap();
        if trees.rough.len() > 65536 {
            trees.old_rough = std::mem::take(&mut trees.rough);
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
            Some(Arc::new(Leaf { u0: leaf.u0, v0: leaf.v0, size: leaf.size, sign: leaf.sign, q, proper: false }))
        };
        self.trees.write().unwrap().corner_leaves.insert((face, corner), found.clone());
        Ok(found)
    }

    /// An irregular face's leaf for the point (u, v).
    fn float_leaf(&self, face: usize, u: f64, v: f64, depth: usize) -> Result<Arc<Leaf>, Stop> {
        self.float_leaf_toward(face, u, v, depth, None)
    }

    /// An irregular face's leaf for the point (u, v); with corner, by a border, a walk that comes right to a corner of
    /// a piece goes on toward it ([`CORNER_NORMAL`]: so many levels further, and down to so many at least) and takes
    /// the piece there, or its rough blend
    fn float_leaf_toward(&self, face: usize, u: f64, v: f64, depth: usize, corner: Option<(usize, usize)>) -> Result<Arc<Leaf>, Stop> {
        let kind = self.kinds[face];
        if let Some(corner) = kind.corners().iter().position(|&c| c == (u, v)) {
            if let Some(leaf) = self.corner_leaf(face, corner)? {
                return Ok(leaf);
            }
        }
        // (one of the thread's last leaves, if the point is strictly inside its piece and the walk would have come as
        // far down: the walk stops at the first regular piece on the point's way down, which is that one for every
        // point inside it, and gives up for a rougher answer only where it's `depth` down with no regular piece next)
        if corner.is_none() {
            let found = LAST_LEAVES.with(|last| {
                last.borrow().iter().find_map(|(chart, of, down, leaf)| {
                    if *chart != self.id || *of != face || *down > depth + 1 {
                        return None;
                    }
                    let step = leaf.sign / leaf.size;
                    let (a, b) = ((u - leaf.u0) * step, (v - leaf.v0) * step);
                    let inside = match kind {
                        Kind::Quad => 0.0 < a && a < 1.0 && 0.0 < b && b < 1.0,
                        Kind::Triangle => 0.0 < a && 0.0 < b && a + b < 1.0,
                    };
                    inside.then(|| leaf.clone())
                })
            });
            if let Some(leaf) = found {
                return Ok(leaf);
            }
        }
        let children = kind.children();
        let (mut path, mut s, mut t) = (Path::default(), u, v);
        loop {
            if let Some(leaf) = self.leaf(face, path)? {
                if corner.is_none() && leaf.proper {
                    LAST_LEAVES.with(|last| {
                        let mut last = last.borrow_mut();
                        if last.len() >= LAST_KEPT {
                            last.remove(0);
                        }
                        last.push((self.id, face, path.len as usize, leaf.clone()));
                    });
                }
                return Ok(leaf);
            }
            if let (Some((extra, least)), true) = (corner, self.border) {
                if let Some(k) = kind.corners().iter().position(|&c| c == (s, t)) {
                    for _ in 0..extra.max(least.saturating_sub(path.len as usize)) {
                        if self.leaf(face, path)?.is_some() {
                            break;
                        }
                        path = path.with(k);
                    }
                    return match self.leaf(face, path)? {
                        Some(leaf) => Ok(leaf),
                        None => self.rough_leaf(face, path),
                    };
                }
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

    /// Face f's unit normal at (u, v), a point at a time, as the add-on's SubdivisionChart.normal() works it out: off
    /// the face's nudged corners, from a regular face's patch or an irregular one's float leaf ([`NORMAL_DEPTH`] down
    /// by a border, with the [`CORNER_NORMAL`] walk), its derivatives summed term by term in its order. The same to
    /// the bit but just off an irregular face's extraordinary corners, where the derivatives are small and the last
    /// bits of the leaf's coefficients (numpy's are a BLAS product's) show: there within some 1e-8. (The batch normals, [`crate::chart::Chart::normals`], are the coarse levels' lattices', taken
    /// COARSE_DEPTH down: a giant piece's are this way.)
    pub fn normal(&self, f: usize, u: f64, v: f64) -> Result<V3, Stop> {
        if f >= self.len() {
            return bad(format!("face {f} of {}", self.len()));
        }
        let (u, v) = self.off_corner(f, u, v);
        let n = self.order;
        let size = n * n * 3;
        let leaf;
        let (q, s, t, scale): (&[f64], f64, f64, f64) = if self.regular[f] {
            (&self.patches[f * size..(f + 1) * size], u, v, 1.0)
        } else {
            leaf = self.float_leaf_toward(f, u, v, if self.border { NORMAL_DEPTH } else { FLOAT_DEPTH }, Some(CORNER_NORMAL))?;
            let scale = leaf.sign / leaf.size;
            (&leaf.q, (u - leaf.u0) * scale, (v - leaf.v0) * scale, scale)
        };
        let (mut sp, mut tp) = (vec![1.0], vec![1.0]);
        for k in 1..n {
            sp.push(sp[k - 1] * s);
            tp.push(tp[k - 1] * t);
        }
        let dsp: Vec<f64> = (0..n).map(|k| if k == 0 { 0.0 } else { k as f64 * sp[k - 1] }).collect();
        let dtp: Vec<f64> = (0..n).map(|k| if k == 0 { 0.0 } else { k as f64 * tp[k - 1] }).collect();
        let (mut a, mut b) = ([0.0; 3], [0.0; 3]);
        for i in 0..n {
            for j in 0..n {
                let c = &q[(i * n + j) * 3..(i * n + j) * 3 + 3];
                let (ka, kb) = (dsp[i] * tp[j], sp[i] * dtp[j]);
                for m in 0..3 {
                    a[m] += ka * c[m];
                    b[m] += kb * c[m];
                }
            }
        }
        let (a, b) = (a.map(|x| scale * x), b.map(|x| scale * x));
        let normal = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
        let length = if length == 0.0 { 1e-300 } else { length };
        Ok(normal.map(|x| x / length))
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

// ----- exactly -----

/// A number the exact questions are asked in: a fraction, or `a + b sqrt 5` (a Penrose or girih point of a face).
pub trait Number: Clone {
    fn of(r: &RBig) -> Self;
    fn plus(&self, y: &Self) -> Self;
    fn minus(&self, y: &Self) -> Self;
    fn times(&self, k: &RBig) -> Self;
    fn product(&self, y: &Self) -> Self;
    fn less(&self, y: &Self) -> bool;
    /// How many halvings its denominator holds at most
    fn den_bits(&self) -> usize;
    /// A patch's point at (s, t): in whole numbers over one denominator, brought to lowest terms once at the end
    /// (as fractions, each of a quartic's few hundred products and sums was brought to lowest terms: with numbers
    /// of a thousand digits that was most of an exact point, and more than the Python took)
    fn value(patch: &ExactPatch, n: usize, s: &Self, t: &Self) -> [Self; 3];
}

/// (p, q) with x = p / q, q > 0.
fn parts(x: &RBig) -> (IBig, IBig) {
    (x.numerator().clone(), IBig::from(x.denominator().clone()))
}

/// p^a q^(n - 1 - a) for a = 0 .. n - 1: the powers of p / q over one denominator, q^(n - 1).
fn level_powers<T: Clone>(p: &T, q: &IBig, n: usize, one: T, times: impl Fn(&T, &T) -> T, scale: impl Fn(&T, &IBig) -> T) -> Vec<T> {
    let mut ps = vec![one];
    let mut qs = vec![IBig::ONE];
    for k in 1..n {
        ps.push(times(&ps[k - 1], p));
        qs.push(&qs[k - 1] * q);
    }
    (0..n).map(|a| scale(&ps[a], &qs[n - 1 - a])).collect()
}

impl Number for RBig {
    fn of(r: &RBig) -> RBig {
        r.clone()
    }
    fn plus(&self, y: &RBig) -> RBig {
        self + y
    }
    fn minus(&self, y: &RBig) -> RBig {
        self - y
    }
    fn times(&self, k: &RBig) -> RBig {
        self * k
    }
    fn product(&self, y: &RBig) -> RBig {
        self * y
    }
    fn less(&self, y: &RBig) -> bool {
        self < y
    }
    fn den_bits(&self) -> usize {
        self.denominator().bit_len()
    }
    fn value(patch: &ExactPatch, n: usize, s: &RBig, t: &RBig) -> [RBig; 3] {
        let ((ps, qs), (pt, qt)) = (parts(s), parts(t));
        let sp = level_powers(&ps, &qs, n, IBig::ONE, |a, b| a * b, |a, k| a * k);
        let tp = level_powers(&pt, &qt, n, IBig::ONE, |a, b| a * b, |a, k| a * k);
        let mut total = [IBig::ZERO, IBig::ZERO, IBig::ZERO];
        for a in 0..n {
            for b in 0..n {
                let cell = &patch.c[(a * n + b) * 3..(a * n + b) * 3 + 3];
                if cell.iter().all(|c| *c == IBig::ZERO) {
                    continue;
                }
                let power = &sp[a] * &tp[b];
                for k in 0..3 {
                    total[k] += &power * &cell[k];
                }
            }
        }
        let under = RBig::from(&patch.d * qs.pow(n - 1) * qt.pow(n - 1));
        total.map(|x| RBig::from(x) / &under)
    }
}

/// a + b sqrt 5 in whole numbers over one denominator: ((A, B), q) with x = (A + B sqrt 5) / q.
fn q5_parts(x: &Q5) -> ((IBig, IBig), IBig) {
    let ((pa, qa), (pb, qb)) = (parts(&x.a), parts(&x.b));
    ((&pa * &qb, &pb * &qa), qa * qb)
}

/// The sign of `a + b sqrt 5`, exactly.
fn q5_sign(x: &Q5) -> i8 {
    let zero = RBig::ZERO;
    if x.a >= zero && x.b >= zero {
        return if x.a == zero && x.b == zero { 0 } else { 1 };
    }
    if x.a <= zero && x.b <= zero {
        return -1;
    }
    // Opposite signs: whichever of a^2 and 5 b^2 is bigger wins
    let big = &x.a * &x.a - RBig::from(5) * &x.b * &x.b;
    if big > zero {
        if x.a > zero { 1 } else { -1 }
    } else if big < zero {
        if x.b > zero { 1 } else { -1 }
    } else {
        0
    }
}

impl Number for Q5 {
    fn of(r: &RBig) -> Q5 {
        Q5::new(r.clone(), RBig::ZERO)
    }
    fn plus(&self, y: &Q5) -> Q5 {
        self.add(y)
    }
    fn minus(&self, y: &Q5) -> Q5 {
        self.sub(y)
    }
    fn times(&self, k: &RBig) -> Q5 {
        self.scale(k)
    }
    fn product(&self, y: &Q5) -> Q5 {
        self.mul(y)
    }
    fn less(&self, y: &Q5) -> bool {
        q5_sign(&self.sub(y)) < 0
    }
    fn den_bits(&self) -> usize {
        self.a.denominator().bit_len().max(self.b.denominator().bit_len())
    }
    fn value(patch: &ExactPatch, n: usize, s: &Q5, t: &Q5) -> [Q5; 3] {
        // In Z[sqrt 5]: (A, B) (C, D) = (A C + 5 B D, A D + B C)
        type Pair = (IBig, IBig);
        let times = |x: &Pair, y: &Pair| -> Pair { (&x.0 * &y.0 + IBig::from(5) * &x.1 * &y.1, &x.0 * &y.1 + &x.1 * &y.0) };
        let scale = |x: &Pair, k: &IBig| -> Pair { (&x.0 * k, &x.1 * k) };
        let ((ps, qs), (pt, qt)) = (q5_parts(s), q5_parts(t));
        let one: Pair = (IBig::ONE, IBig::ZERO);
        let sp = level_powers(&ps, &qs, n, one.clone(), times, scale);
        let tp = level_powers(&pt, &qt, n, one, times, scale);
        let mut total = [(IBig::ZERO, IBig::ZERO), (IBig::ZERO, IBig::ZERO), (IBig::ZERO, IBig::ZERO)];
        for a in 0..n {
            for b in 0..n {
                let cell = &patch.c[(a * n + b) * 3..(a * n + b) * 3 + 3];
                if cell.iter().all(|c| *c == IBig::ZERO) {
                    continue;
                }
                let power = times(&sp[a], &tp[b]);
                for k in 0..3 {
                    total[k].0 += &power.0 * &cell[k];
                    total[k].1 += &power.1 * &cell[k];
                }
            }
        }
        let under = RBig::from(&patch.d * qs.pow(n - 1) * qt.pow(n - 1));
        total.map(|(a, b)| Q5::new(RBig::from(a) / &under, RBig::from(b) / &under))
    }
}

fn whole(x: i64) -> RBig {
    RBig::from(x)
}

fn half() -> RBig {
    RBig::from_parts(IBig::ONE, dashu::integer::UBig::from(2u8))
}

impl Kind {
    /// The corners' places as whole numbers.
    fn corners_whole(self) -> &'static [(i64, i64)] {
        match self {
            Kind::Quad => &[(0, 0), (1, 0), (1, 1), (0, 1)],
            Kind::Triangle => &[(0, 0), (1, 0), (0, 1)],
        }
    }

    /// Whether the face holds the exact point (s, t) of its parameters.
    fn holds<N: Number>(self, s: &N, t: &N) -> bool {
        let (zero, one) = (N::of(&RBig::ZERO), N::of(&RBig::ONE));
        match self {
            Kind::Quad => !(s.less(&zero) || t.less(&zero) || one.less(s) || one.less(t)),
            Kind::Triangle => !(s.less(&zero) || t.less(&zero) || one.less(&s.plus(t))),
        }
    }

    /// [`Kind::child`] for exact numbers.
    fn child_exactly<N: Number>(self, s: &N, t: &N) -> usize {
        let half = N::of(&half());
        match self {
            Kind::Quad => [[0, 3], [1, 2]][!s.less(&half) as usize][!t.less(&half) as usize],
            Kind::Triangle => {
                if !s.less(&half) {
                    1
                } else if !t.less(&half) {
                    2
                } else if s.plus(t).less(&half) {
                    0
                } else {
                    3
                }
            }
        }
    }
}

/// The affine map from a face's parameters to those of the face beyond its side k, whose side j that is: ((L, a
/// 2 x 2), t), q = L p + t, exactly. The two joined as the regular lattice joins them: a quad's neighbor the square
/// beside it, a triangle's the triangle completing a parallelogram; a triangle beside a quad stands on its side, as
/// far out as the quad's other side is in.
fn side_map(here: Kind, k: usize, there: Kind, j: usize) -> ([[RBig; 2]; 2], [RBig; 2]) {
    let corners = |kind: Kind| -> Vec<[RBig; 2]> { kind.corners_whole().iter().map(|&(a, b)| [whole(a), whole(b)]).collect() };
    let (p, g) = (corners(here), corners(there));
    let (m, n) = (p.len(), g.len());
    let (a, b) = (&p[k], &p[(k + 1) % m]);
    let half = half();
    let out: [RBig; 2] = if m == 4 {
        let before = &p[(k + m - 1) % m];
        [&a[0] - &before[0], &a[1] - &before[1]]
    } else {
        let third = &p[(k + 2) % m];
        [(&a[0] + &b[0]) * &half - &third[0], (&a[1] + &b[1]) * &half - &third[1]]
    };
    let far: [RBig; 2] = if n == 4 { [&a[0] + &out[0], &a[1] + &out[1]] } else { [(&a[0] + &b[0]) * &half + &out[0], (&a[1] + &b[1]) * &half + &out[1]] };
    // Columns: the side back (a - b) and out to the far corner (far - b), here; their images there
    let (f00, f10, f01, f11) = (&a[0] - &b[0], &a[1] - &b[1], &far[0] - &b[0], &far[1] - &b[1]);
    let (g0, g1, g2) = (&g[j], &g[(j + 1) % n], &g[(j + 2) % n]);
    let (h00, h10, h01, h11) = (&g1[0] - &g0[0], &g1[1] - &g0[1], &g2[0] - &g0[0], &g2[1] - &g0[1]);
    let det = &f00 * &f11 - &f01 * &f10;
    let (i00, i01, i10, i11) = (&f11 / &det, -&f01 / &det, -&f10 / &det, &f00 / &det);
    let l = [[&h00 * &i00 + &h01 * &i10, &h00 * &i01 + &h01 * &i11], [&h10 * &i00 + &h11 * &i10, &h10 * &i01 + &h11 * &i11]];
    let t = [&g0[0] - &l[0][0] * &b[0] - &l[0][1] * &b[1], &g0[1] - &l[1][0] * &b[0] - &l[1][1] * &b[1]];
    (l, t)
}

/// A leaf of an exact tree where a walk found it: its patch, and where it is in the face's parameters (its own
/// s = sign (u - u0) / size).
#[derive(Debug, Clone)]
pub struct ExactLeaf {
    pub patch: Arc<ExactPatch>,
    pub u0: RBig,
    pub v0: RBig,
    pub size: RBig,
    pub sign: i64,
}

impl ExactLeaf {
    /// The face's exact (u, v) in the leaf's own parameters.
    fn local<N: Number>(&self, u: &N, v: &N) -> (N, N) {
        let scale = whole(self.sign) / &self.size;
        (u.minus(&N::of(&self.u0)).times(&scale), v.minus(&N::of(&self.v0)).times(&scale))
    }
}

/// A patch's point at exact (s, t).
fn exact_value<N: Number>(patch: &ExactPatch, n: usize, s: &N, t: &N) -> [N; 3] {
    N::value(patch, n, s, t)
}

impl Smooth {
    // ----- what the exact questions are given -----

    fn patch_fits(&self, d: &IBig, c: &[IBig]) -> Result<(), Stop> {
        if *d == IBig::ZERO || c.len() != self.order * self.order * 3 {
            return bad("an exact patch that doesn't fit the chart's order");
        }
        Ok(())
    }

    /// A regular face's patch exactly: its coefficients times d.
    pub fn set_patch(&self, face: usize, d: IBig, c: Vec<IBig>) -> Result<(), Stop> {
        self.patch_fits(&d, &c)?;
        if face >= self.len() {
            return bad("no such face");
        }
        self.trees.write().unwrap().exact_patches.insert(face, Arc::new(ExactPatch { d, c }));
        Ok(())
    }

    /// What's at a node of an irregular face's exact tree: its patch (its coefficients times d) if it's a regular
    /// piece; else, where there are no borders, its corner that's an extraordinary vertex and the vertex's limit
    /// point, if it has one.
    pub fn set_node(&self, face: usize, path: &[u8], leaf: Option<(IBig, Vec<IBig>)>, corner: Option<(usize, [RBig; 3])>) -> Result<(), Stop> {
        if face >= self.len() || path.iter().any(|&c| c >= 4) || corner.as_ref().is_some_and(|(k, _)| *k >= self.kinds[face].corners().len()) {
            return bad("no such face, child or corner");
        }
        let node = match leaf {
            Some((d, c)) => {
                self.patch_fits(&d, &c)?;
                ExactNode::Leaf(Arc::new(ExactPatch { d, c }))
            }
            None => ExactNode::Split(corner),
        };
        self.trees.write().unwrap().exact.insert((face, path.to_vec()), node);
        Ok(())
    }

    /// By a border: the limit point of a corner of a node of a face's exact tree.
    pub fn set_corner(&self, face: usize, path: &[u8], corner: usize, point: [RBig; 3]) -> Result<(), Stop> {
        if face >= self.len() || corner >= self.kinds[face].corners().len() {
            return bad("no such face or corner");
        }
        self.trees.write().unwrap().exact_corners.insert((face, path.to_vec(), corner), point);
        Ok(())
    }

    // ----- the exact questions -----

    /// [`Smooth::relocated`] exactly: face f's point (u, v) as (the face it's on, its u and v there).
    pub fn relocated_exactly<N: Number>(&self, face: usize, u: &N, v: &N) -> Result<(usize, N, N), Stop> {
        let (mut f, mut u, mut v) = (face, u.clone(), v.clone());
        let zero = N::of(&RBig::ZERO);
        for _ in 0..=MOST_HOPS {
            let kind = self.kinds[f];
            if kind.holds(&u, &v) {
                return Ok((f, u, v));
            }
            let p = kind.corners_whole();
            let m = p.len();
            let (mu, mv) = (whole(p.iter().map(|c| c.0).sum::<i64>()) / whole(m as i64), whole(p.iter().map(|c| c.1).sum::<i64>()) / whole(m as i64));
            // The side the way from the middle leaves by: the least room / toward
            let mut best: Option<(usize, N, RBig)> = None;
            for k in 0..m {
                let (a, b) = (p[k], p[(k + 1) % m]);
                let (n0, n1) = (whole(b.1 - a.1), whole(a.0 - b.0));
                let toward = u.minus(&N::of(&mu)).times(&n0).plus(&v.minus(&N::of(&mv)).times(&n1));
                if !zero.less(&toward) {
                    continue;
                }
                let room = &n0 * (whole(a.0) - &mu) + &n1 * (whole(a.1) - &mv);
                if best.as_ref().is_none_or(|(_, most, least)| most.times(&room).less(&toward.times(least))) {
                    best = Some((k, toward, room));
                }
            }
            let Some((k, _, _)) = best else { return bad(format!("face {f}: a point off it past no side")) };
            let g = self.sides.beyond[f][k];
            if g < 0 {
                break;
            }
            let j = self.sides.beyond_side[f][k];
            if j < 0 || j as usize >= self.kinds[g as usize].corners().len() {
                return bad(format!("face {f}: no side of the face beyond its side {k}"));
            }
            let (l, t) = side_map(kind, k, self.kinds[g as usize], j as usize);
            let moved = (u.times(&l[0][0]).plus(&v.times(&l[0][1])).plus(&N::of(&t[0])), u.times(&l[1][0]).plus(&v.times(&l[1][1])).plus(&N::of(&t[1])));
            (u, v) = moved;
            f = g as usize;
        }
        bad(format!("face {f}: a point past its sides too far to place"))
    }

    /// An irregular face's point at exact (u, v): the leaf it's in, or its point if it's an extraordinary vertex's.
    fn exact_at<N: Number>(&self, face: usize, u: &N, v: &N) -> Result<(Option<ExactLeaf>, Option<[RBig; 3]>), Stop> {
        let kind = self.kinds[face];
        if !kind.holds(u, v) {
            // Off the face, the walk toward an extraordinary corner beside it never ends
            return bad(format!("face {face}: a point that is off it"));
        }
        // A split puts a vertex at every multiple of its pieces' size: by a border a point a whole number over 2^k
        // is a corner by k levels down or in a regular piece before; any other may walk along a border for ever
        let deepest = if self.border { u.den_bits().max(v.den_bits()) + 64 } else { EXACT_DEPTH };
        let same = |a: &N, b: &N| !a.less(b) && !b.less(a);
        let (two, children) = (whole(2), kind.children());
        let (mut path, mut s, mut t) = (Vec::new(), u.clone(), v.clone());
        let (mut u0, mut v0, mut size, mut sign) = (RBig::ZERO, RBig::ZERO, RBig::ONE, 1i64);
        while path.len() < deepest {
            let node = self.trees.read().unwrap().exact.get(&(face, path.clone())).cloned().ok_or_else(|| Stop::Need(Need::Node(face, path.clone())))?;
            match node {
                ExactNode::Leaf(patch) => return Ok((Some(ExactLeaf { patch, u0, v0, size, sign }), None)),
                ExactNode::Split(corner) => {
                    if self.border {
                        for (k, &(cs, ct)) in kind.corners_whole().iter().enumerate() {
                            if same(&s, &N::of(&whole(cs))) && same(&t, &N::of(&whole(ct))) {
                                let point = self.trees.read().unwrap().exact_corners.get(&(face, path.clone(), k)).cloned();
                                return Ok((None, Some(point.ok_or(Stop::Need(Need::Corner(face, path, k)))?)));
                            }
                        }
                    } else if let Some((k, point)) = corner {
                        let (cs, ct) = kind.corners_whole()[k];
                        if same(&s, &N::of(&whole(cs))) && same(&t, &N::of(&whole(ct))) {
                            return Ok((None, Some(point)));
                        }
                    }
                }
            }
            let c = kind.child_exactly(&s, &t);
            let ((ou, ov), turn) = children[c];
            let (ou, ov, turn) = (whole(ou as i64), whole(ov as i64), whole(turn as i64));
            s = s.times(&two).minus(&N::of(&ou)).times(&turn);
            t = t.times(&two).minus(&N::of(&ov)).times(&turn);
            let step = whole(sign) * &size / &two;
            u0 += &step * &ou;
            v0 += &step * &ov;
            size /= &two;
            sign *= turn_sign(&turn);
            path.push(c as u8);
        }
        if self.border {
            return bad(format!("face {face}: no exact point there: near a border between quads and triangles, only at halves, quarters, ... of the face"));
        }
        bad(format!("face {face}: no leaf within {EXACT_DEPTH} levels"))
    }

    fn exact_patch(&self, face: usize) -> Result<Arc<ExactPatch>, Stop> {
        self.trees.read().unwrap().exact_patches.get(&face).cloned().ok_or(Stop::Need(Need::Patch(face)))
    }

    /// Face f's point at exact (u, v), in fractions or in Q(sqrt 5): past its sides, the surface's there.
    pub fn exact_point<N: Number>(&self, face: usize, u: &N, v: &N) -> Result<[N; 3], Stop> {
        if face >= self.len() {
            return bad(format!("face {face} of {}", self.len()));
        }
        let (f, u, v) = self.relocated_exactly(face, u, v)?;
        if self.regular[f] {
            return Ok(exact_value(&*self.exact_patch(f)?, self.order, &u, &v));
        }
        match self.exact_at(f, &u, &v)? {
            (Some(leaf), _) => {
                let (s, t) = leaf.local(&u, &v);
                Ok(exact_value(&leaf.patch, self.order, &s, &t))
            }
            (None, Some(point)) => Ok(point.map(|c| N::of(&c))),
            (None, None) => bad("an exact walk that found nothing"),
        }
    }
}

impl Smooth {
    /// Face f's Jacobian's columns at its point (I, J) of a level of M cells across, and its mixed second derivative
    /// there (the add-on's SubdivisionChart.frame(); a flat chart's is [`crate::chart::Bilinear::frame`]): how a step
    /// of its parameters moves its point. Right at an extraordinary vertex there is no such thing (the surface's
    /// parameters pinch there: a piece deep by it has columns of any size): its are the leaf's beside it, half a
    /// step of the level in toward the face's middle, carried to the vertex. What a level's cells are sized by
    /// where the drone is, and the drone is over a face's corner as often as not.
    pub fn frame(&self, face: usize, i: &IBig, j: &IBig, m: &IBig) -> Result<(V3, V3, V3), Stop> {
        if face >= self.len() || *m <= IBig::ZERO {
            return bad(format!("face {face} of {}, or a level of no cells", self.len()));
        }
        let (u, v) = (RBig::from(i.clone()) / RBig::from(m.clone()), RBig::from(j.clone()) / RBig::from(m.clone()));
        let float_at = |u: &RBig, v: &RBig| -> Result<(V3, V3, V3), Stop> {
            let d = self.evaluate(&[face as i64], &[to_float(u)], &[to_float(v)], &[(1, 0), (0, 1), (1, 1)], None)?;
            Ok(([d[0][0], d[0][1], d[0][2]], [d[1][0], d[1][1], d[1][2]], [d[2][0], d[2][1], d[2][2]]))
        };
        if self.regular[face] {
            return float_at(&u, &v);
        }
        let h = RBig::ONE / RBig::from(m.clone());
        let (mut leaf, _point) = self.exact_at(face, &u, &v)?;
        if leaf.is_none() {
            let middle = match self.kinds[face] {
                Kind::Quad => half(),
                Kind::Triangle => RBig::ONE / whole(3),
            };
            let inward = |x: &RBig| if *x < middle { x + &h * half() } else { x - &h * half() };
            leaf = self.exact_at(face, &inward(&u), &inward(&v))?.0;
        }
        let Some(leaf) = leaf else {
            let fit = self.difference_fit(face, &u, &v, &h)?;
            let scale = crate::numbers::int_float(m);
            return Ok((fit[0], fit[1], fit[3].map(|x| x * scale)));
        };
        let n = self.order;
        let s0 = self.exact_point(face, &u, &v)?;
        let (e, _c) = leaf.expansion(n, &u, &v, &h, &s0, [0.0, 0.0])?;
        let at = |a: usize, b: usize| [0, 1, 2].map(|x| e[(a * n + b) * 3 + x]);
        let scale = crate::numbers::int_float(m);
        Ok((at(1, 0), at(0, 1), at(1, 1).map(|x| x * scale)))
    }
}

impl Smooth {
    /// By a border between quads and triangles (no polynomial piece there): the surface about face f's point (U, V)
    /// in steps of h, its terms up to the second (of gi, gj, gi^2, gi gj, gj^2: three numbers each), a quadratic
    /// fitted to its exact points a step or two round it, on the face (in toward it at a side): the add-on's
    /// _difference_expansion(). Steps of h, or halves of it till a stencil of them fits on the face (a coarse
    /// level's step is the face's side).
    fn difference_fit(&self, face: usize, u: &RBig, v: &RBig, h: &RBig) -> Result<[V3; 5], Stop> {
        let kind = self.kinds[face];
        let mut stencils: Vec<Vec<(i64, i64)>> = vec![[-1, 0, 1].iter().flat_map(|&i| [-1, 0, 1].map(|j| (i, j))).collect()];
        for d1 in [(1, 0), (-1, 0), (-1, 1), (1, -1)] {
            for d2 in [(0, 1), (0, -1), (-1, 1), (1, -1)] {
                if d1 != d2 && d1.0 * d2.1 - d1.1 * d2.0 != 0 {
                    let points = (0..3i64).flat_map(|i| (0..3i64).filter(move |j| i + j <= 2).map(move |j| (i, j)));
                    stencils.push(points.map(|(i, j)| (i * d1.0 + j * d2.0, i * d1.1 + j * d2.1)).collect());
                }
            }
        }
        let at = |i: i64, j: i64, delta: &RBig| (u + whole(i) * delta, v + whole(j) * delta);
        let mut delta = h.clone();
        let points = loop {
            let fits = |stencil: &&Vec<(i64, i64)>| {
                stencil.iter().all(|&(i, j)| {
                    let (s, t) = at(i, j, &delta);
                    kind.holds(&s, &t)
                })
            };
            if let Some(stencil) = stencils.iter().find(fits) {
                break stencil;
            }
            delta /= whole(2);
        };
        let s0 = self.exact_point(face, u, v)?;
        // The normal equations of the fit (five unknowns, five to eight points)
        let (mut gram, mut right) = ([[0.0f64; 5]; 5], [[0.0f64; 3]; 5]);
        for &(i, j) in points.iter().filter(|&&p| p != (0, 0)) {
            let (s, t) = at(i, j, &delta);
            let p = self.exact_point(face, &s, &t)?;
            let (gi, gj) = (to_float(&(whole(i) * &delta / h)), to_float(&(whole(j) * &delta / h)));
            let row = [gi, gj, gi * gi, gi * gj, gj * gj];
            let value = [0, 1, 2].map(|k| to_float(&((&p[k] - &s0[k]) / h)));
            for a in 0..5 {
                for b in 0..5 {
                    gram[a][b] += row[a] * row[b];
                }
                for k in 0..3 {
                    right[a][k] += row[a] * value[k];
                }
            }
        }
        // (Gauss's elimination, the biggest pivot first; a column with none left is a term the points don't tell: 0)
        let mut fit = [[0.0f64; 3]; 5];
        let mut order = Vec::new();
        for column in 0..5 {
            let from = order.len();
            let Some(pivot) = (from..5).max_by(|&a, &b| gram[a][column].abs().total_cmp(&gram[b][column].abs())) else { break };
            if !(gram[pivot][column].abs() > 1e-12) {
                continue;
            }
            gram.swap(from, pivot);
            right.swap(from, pivot);
            for row in 0..5 {
                if row != from {
                    let factor = gram[row][column] / gram[from][column];
                    for c in 0..5 {
                        gram[row][c] -= factor * gram[from][c];
                    }
                    for k in 0..3 {
                        right[row][k] -= factor * right[from][k];
                    }
                }
            }
            order.push(column);
        }
        for (row, &column) in order.iter().enumerate() {
            fit[column] = right[row].map(|x| x / gram[row][column]);
        }
        Ok(fit)
    }
}

fn turn_sign(turn: &RBig) -> i64 {
    if *turn < RBig::ZERO { -1 } else { 1 }
}

// ----- a lattice's steps, exactly -----

/// A fraction as the nearest float.
fn to_float(x: &RBig) -> f64 {
    quotient(x.numerator(), &IBig::from(x.denominator().clone()))
}

/// A float as the fraction it is.
pub(crate) fn of_float(x: f64) -> Result<RBig, Stop> {
    let (top, shift) = integer_ratio(x).ok_or_else(|| Stop::Bad("an offset that isn't a number".into()))?;
    Ok(RBig::from(top) / RBig::from(IBig::ONE << shift))
}

/// A polynomial's coefficients (of u^a v^b, n x n x 3) about (u0, v0): the coefficients of du^a dv^b.
pub(crate) fn shifted(coefficients: &[f64], n: usize, u0: f64, v0: f64) -> Vec<f64> {
    let binomial = |i: usize, a: usize| -> f64 { (0..a).fold(1.0, |c, k| c * (i - k) as f64 / (k + 1) as f64).round() };
    let up: Vec<f64> = (0..n).map(|k| u0.powf(k as f64)).collect();
    let vp: Vec<f64> = (0..n).map(|k| v0.powf(k as f64)).collect();
    let mut out = vec![0.0; n * n * 3];
    for i in 0..n {
        for j in 0..n {
            let c = &coefficients[(i * n + j) * 3..(i * n + j) * 3 + 3];
            if c.iter().all(|&x| x == 0.0) {
                continue;
            }
            for a in 0..=i {
                let ka = binomial(i, a) * up[i - a];
                for b in 0..=j {
                    let k = ka * binomial(j, b) * vp[j - b];
                    for (x, value) in c.iter().enumerate() {
                        out[(a * n + b) * 3 + x] += k * value;
                    }
                }
            }
        }
    }
    out
}

impl ExactLeaf {
    /// The patch's coefficients as floats (each a whole number over a whole number, rounded once).
    fn floats(&self) -> Vec<f64> {
        self.patch.c.iter().map(|c| quotient(c, &self.patch.d)).collect()
    }

    /// About the face's point (U, V) + h anchor (a point of this leaf's near the points asked), in steps of h: (E, c),
    /// so the point h (gi, gj) from (U, V) is S0 + h (c + sum E[a][b] (gi - anchor_0)^a (gj - anchor_1)^b): this
    /// patch's Taylor coefficients at the anchor in floats (about a point inside the piece nothing cancels), and
    /// the exact difference of its value there from the surface's at (U, V) (S0), over h, rounded once: a few steps
    /// of h, as small as 2^-1000 of the face.
    fn expansion(&self, n: usize, u: &RBig, v: &RBig, h: &RBig, s0: &[RBig; 3], anchor: [f64; 2]) -> Result<(Vec<f64>, V3), Stop> {
        let (s, t) = self.local(&(u + h * of_float(anchor[0])?), &(v + h * of_float(anchor[1])?));
        let mut e = shifted(&self.floats(), n, to_float(&s), to_float(&t));
        // h^(a + b - 1) step^(a + b), as step times (h step)^(a + b - 1): h step, the lattice's step in the piece's
        // own parameters, is a number of ordinary size, where step's powers alone overflow (a piece 2^-130 of its
        // face across, a quartic's eighth power)
        let step = self.sign as f64 / to_float(&self.size);
        let ratio = to_float(&(h * whole(self.sign) / &self.size));
        for a in 0..n {
            for b in 0..n {
                let k = if a + b > 0 { step * ratio.powf((a + b) as f64 - 1.0) } else { 0.0 };
                for x in 0..3 {
                    e[(a * n + b) * 3 + x] *= k;
                }
            }
        }
        let value = exact_value(&self.patch, n, &s, &t);
        let c = [0, 1, 2].map(|i| to_float(&((&value[i] - &s0[i]) / h)));
        Ok((e, c))
    }
}

impl Smooth {
    /// What's at a node of a face's exact tree: its leaf (None: a split).
    fn exact_leaf(&self, face: usize, path: &[u8]) -> Result<Option<Arc<ExactPatch>>, Stop> {
        match self.trees.read().unwrap().exact.get(&(face, path.to_vec())) {
            Some(ExactNode::Leaf(patch)) => Ok(Some(patch.clone())),
            Some(ExactNode::Split(_)) => Ok(None),
            None => Err(Stop::Need(Need::Node(face, path.to_vec()))),
        }
    }

    /// An irregular face's points (U, V) + h (gi, gj) (exact base and step, small float offsets in steps) from its
    /// point at (U, V), over h: three floats each. A leaf's points from its patch's expansion about a point of its
    /// own among them; a point within h / 8 of an extraordinary vertex exactly, on its own.
    pub fn offsets(&self, face: usize, u: &RBig, v: &RBig, h: &RBig, gi: &[f64], gj: &[f64]) -> Result<Vec<V3>, Stop> {
        if face >= self.len() || gj.len() != gi.len() {
            return bad("a face the chart hasn't, or offsets that don't pair");
        }
        if *h == RBig::ZERO {
            return bad("a lattice with no step");
        }
        let (kind, n) = (self.kinds[face], self.order);
        let s0 = self.exact_point(face, u, v)?;
        let mut out = vec![[0.0; 3]; gi.len()];
        let (half, two, four) = (half(), whole(2), whole(4));
        // Down the tree: a node's own parameters of the points are A + B (gi, gj), A exact, B its step: which child
        // each is in, from the middle's place in steps, (1/2 - A) / B, exactly, then against the floats
        let mut stack: Vec<(Vec<u8>, Vec<usize>, RBig, RBig, RBig, ExactPlace)> = vec![(Vec::new(), (0..gi.len()).collect(), u.clone(), v.clone(), h.clone(), ExactPlace::root())];
        while let Some((path, rows, a_s, a_t, b, place)) = stack.pop() {
            if rows.is_empty() {
                continue;
            }
            if let Some(patch) = self.exact_leaf(face, &path)? {
                // Expanded about a point of the leaf's own among these (the middle one asked, in whole steps)
                let leaf = place.leaf(patch);
                let middle = rows[rows.len() / 2];
                let anchor = [gi[middle].round_ties_even(), gj[middle].round_ties_even()];
                let (mut e, c) = leaf.expansion(n, u, v, h, &s0, anchor)?;
                e[..3].fill(0.0);
                for &row in &rows {
                    let sum = patch::value(&e, n, gi[row] - anchor[0], gj[row] - anchor[1], 0, 0);
                    out[row] = [c[0] + sum[0], c[1] + sum[1], c[2] + sum[2]];
                }
                continue;
            }
            let positive = b > RBig::ZERO;
            let sign = if positive { 1.0 } else { -1.0 };
            let (middle_s, middle_t) = (to_float(&((&half - &a_s) / &b)), to_float(&((&half - &a_t) / &b)));
            let size = if positive { b.clone() } else { -b.clone() };
            let half_steps = to_float(&(&half / &size));
            let mut parts: [Vec<usize>; 4] = Default::default();
            for &row in &rows {
                let (ds, dt) = (sign * (gi[row] - middle_s), sign * (gj[row] - middle_t));
                let c = match kind {
                    Kind::Quad => match (ds >= 0.0, dt >= 0.0) {
                        (true, true) => 2,
                        (true, false) => 1,
                        (false, true) => 3,
                        (false, false) => 0,
                    },
                    Kind::Triangle => {
                        if ds >= 0.0 {
                            1
                        } else if dt >= 0.0 {
                            2
                        } else if ds + dt < -half_steps {
                            0
                        } else {
                            3
                        }
                    }
                };
                parts[c].push(row);
            }
            for (c, ((ou, ov), turn)) in kind.children().into_iter().enumerate() {
                let sub = std::mem::take(&mut parts[c]);
                if sub.is_empty() {
                    continue;
                }
                let mut down = path.clone();
                down.push(c as u8);
                // (A child under h / 8: |B|, h over the node's size, past 4)
                if size > four && self.exact_leaf(face, &down)?.is_none() {
                    // Within h / 8 of an extraordinary vertex (at it, on a lattice): exactly, a point at a time
                    for row in sub {
                        let p = self.exact_point(face, &(u + h * of_float(gi[row])?), &(v + h * of_float(gj[row])?))?;
                        out[row] = [0, 1, 2].map(|k| to_float(&((&p[k] - &s0[k]) / h)));
                    }
                    continue;
                }
                let (ou, ov, turn) = (whole(ou as i64), whole(ov as i64), whole(turn as i64));
                stack.push((down, sub, &turn * (&two * &a_s - &ou), &turn * (&two * &a_t - &ov), &two * &turn * &b, place.child(&ou, &ov, &turn)));
            }
        }
        Ok(out)
    }
}

/// Where a node of an exact tree is in its face's parameters.
#[derive(Debug, Clone)]
struct ExactPlace {
    u0: RBig,
    v0: RBig,
    size: RBig,
    sign: i64,
}

impl ExactPlace {
    fn root() -> ExactPlace {
        ExactPlace { u0: RBig::ZERO, v0: RBig::ZERO, size: RBig::ONE, sign: 1 }
    }

    fn child(&self, ou: &RBig, ov: &RBig, turn: &RBig) -> ExactPlace {
        let step = whole(self.sign) * &self.size / whole(2);
        ExactPlace { u0: &self.u0 + &step * ou, v0: &self.v0 + &step * ov, size: &self.size / whole(2), sign: self.sign * turn_sign(turn) }
    }

    fn leaf(&self, patch: Arc<ExactPatch>) -> ExactLeaf {
        ExactLeaf { patch, u0: self.u0.clone(), v0: self.v0.clone(), size: self.size.clone(), sign: self.sign }
    }
}

// ----- tiles' steps -----

impl Smooth {
    fn point(&self, face: usize, u: f64, v: f64, depth: usize) -> Result<V3, Stop> {
        let found = self.evaluate(&[face as i64], &[u], &[v], &[(0, 0)], Some(depth))?;
        Ok([found[0][0], found[0][1], found[0][2]])
    }

    /// Faces' points at (ur + small du, vr + small dv) from their points at (ur, vr), over small: for each face
    /// (a tile's) `per` offsets, three numbers each. A regular face's from its patch's Taylor expansion about
    /// (ur, vr) (an end past its sides, where floats hold small: the surface's there); an irregular face's, where
    /// floats hold small, from its points; deeper, from the patch of the leaf the tile is in if that's far bigger
    /// than the tile, else exactly ([`Smooth::offsets`]).
    ///
    /// `unit`: the size the points are looked at from, in the faces' parameters (a world's unit: the drone's
    /// scale), if that may be finer than the tiles. An irregular face's points in floats are good to some 1e-15 of
    /// the face whatever the step: a tenth of the height of a drone 2^-45 of it. Where floats don't hold `unit`,
    /// an irregular face's steps are exact whatever `small`, the tiles stepped from one point of it all at once.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &self, faces: &[i64], ur: &[f64], vr: &[f64], du: &[f64], dv: &[f64], per: usize, small: f64, unit: Option<f64>,
    ) -> Result<Vec<f64>, Stop> {
        let tiles = faces.len();
        if ur.len() != tiles || vr.len() != tiles || du.len() != tiles * per || dv.len() != tiles * per {
            return bad("tiles' steps that don't fit their tiles");
        }
        if let Some(face) = faces.iter().find(|&&f| f < 0 || f as usize >= self.len()) {
            return bad(format!("face {face} of {}", self.len()));
        }
        let n = self.order;
        let size = n * n * 3;
        let coarse = small >= FLOAT_STEP;
        let exact = coarse && unit.is_some_and(|unit| unit < FLOAT_STEP);
        // A level's tiles on a face are stepped from one point of it, its root: each root's tiles together, its
        // expansion worked out once for all their points (a tile's own, every time, was most of a level's steps: a
        // plain level is 15,000 tiles of one point or six each, on a few dozen roots, in no order of them)
        let mut roots: Map<(usize, u64, u64), Vec<usize>> = Map::default();
        let mut order: Vec<(usize, u64, u64)> = Vec::new();
        for t in 0..tiles {
            let key = (faces[t] as usize, ur[t].to_bits(), vr[t].to_bits());
            roots.entry(key).or_insert_with(|| {
                order.push(key);
                Vec::new()
            }).push(t);
        }
        // (Each root's tiles left to the exact way: where they are in the answer)
        let mut by_root: BTreeMap<(usize, u64, u64), Vec<usize>> = BTreeMap::new();
        let mut out = vec![0.0; tiles * per * 3];
        // A root's tiles' points (du, dv), gathered, and their steps put back where each tile's go
        let gather = |rows: &[usize]| -> (Vec<f64>, Vec<f64>) {
            let (mut gu, mut gv) = (Vec::with_capacity(rows.len() * per), Vec::with_capacity(rows.len() * per));
            for &t in rows {
                gu.extend_from_slice(&du[t * per..(t + 1) * per]);
                gv.extend_from_slice(&dv[t * per..(t + 1) * per]);
            }
            (gu, gv)
        };
        let scatter = |out: &mut Vec<f64>, rows: &[usize], steps: &[f64]| {
            for (k, &t) in rows.iter().enumerate() {
                out[t * per * 3..(t + 1) * per * 3].copy_from_slice(&steps[k * per * 3..(k + 1) * per * 3]);
            }
        };
        for key in order {
            let rows = &roots[&key];
            let (f, u0, v0) = (key.0, f64::from_bits(key.1), f64::from_bits(key.2));
            if exact && !self.regular[f] {
                by_root.entry(key).or_default().extend_from_slice(rows);
                continue;
            }
            if self.regular[f] {
                let (gu, gv) = gather(rows);
                let count = rows.len() * per;
                let mut steps = patch::taylor_steps(&self.patches[f * size..(f + 1) * size], n, &[u0], &[v0], &gu, &gv, count, small).map_err(|error| Stop::Bad(error.0))?;
                if coarse {
                    // Ends past the face's sides: the surface's there, not the patch's carried on
                    let mut start = None;
                    for q in 0..count {
                        let (u, v) = (u0 + small * gu[q], v0 + small * gv[q]);
                        if self.past_sides(f, u, v) {
                            let end = self.point(f, u, v, COARSE_DEPTH)?;
                            let from = match start {
                                Some(from) => from,
                                None => *start.insert(self.point(f, u0, v0, COARSE_DEPTH)?),
                            };
                            for k in 0..3 {
                                steps[q * 3 + k] = (end[k] - from[k]) / small;
                            }
                        }
                    }
                }
                scatter(&mut out, rows, &steps);
            } else if coarse {
                // (By a border, every piece is a split: as deep as the tiles need, STEP_EXTRA levels under them)
                let depth = BORDER_DEPTH.min((-small.log2()).ceil().max(0.0) as usize + STEP_EXTRA);
                let from = self.point(f, u0, v0, depth)?;
                for &t in rows {
                    for q in t * per..(t + 1) * per {
                        let end = self.point(f, u0 + small * du[q], v0 + small * dv[q], depth)?;
                        out[q * 3..q * 3 + 3].copy_from_slice(&[(end[0] - from[0]) / small, (end[1] - from[1]) / small, (end[2] - from[2]) / small]);
                    }
                }
            } else {
                // Deeper than floats hold the tile's points: from its float leaf's patch, where that's a regular
                // piece far bigger than the tile with the tile's point well in it (the patch's polynomial carried a
                // tile's size past its piece is the surface's there to within the tile's size squared over the
                // piece's); else exactly. The leaf and its expansion are the root's, whether a tile's points
                // stay in it the tile's own.
                let leaf = self.float_leaf(f, u0, v0, if self.border { COARSE_DEPTH } else { FLOAT_DEPTH })?;
                let q = leaf.sign / leaf.size;
                let (s, w) = (q * (u0 - leaf.u0), q * (v0 - leaf.v0));
                let within = match self.kinds[f] {
                    Kind::Triangle => s + w <= 1.0 + LEAF_SLACK,
                    Kind::Quad => s <= 1.0 + LEAF_SLACK && w <= 1.0 + LEAF_SLACK,
                };
                let usable = leaf.proper && s >= -LEAF_SLACK && w >= -LEAF_SLACK && leaf.size >= LEAF_LEAST && within;
                let (mut leafed, mut rest) = (Vec::new(), Vec::new());
                for &t in rows {
                    let reach = small * du[t * per..(t + 1) * per].iter().chain(&dv[t * per..(t + 1) * per]).fold(0.0f64, |most, x| most.max(x.abs()));
                    if usable && reach <= LEAF_SHARE * leaf.size { leafed.push(t) } else { rest.push(t) }
                }
                if !leafed.is_empty() {
                    let (gu, gv) = gather(&leafed);
                    let steps = patch::taylor_steps(&leaf.q, n, &[s], &[w], &gu, &gv, leafed.len() * per, q * small).map_err(|error| Stop::Bad(error.0))?;
                    let steps: Vec<f64> = steps.iter().map(|x| q * x).collect();
                    scatter(&mut out, &leafed, &steps);
                }
                if !rest.is_empty() {
                    // (Exactly, with the others from its point of the face, all at once: a tile at a time, each
                    // one's exact point and its leaves' expansions anew, a level's tiles by a corner of three or
                    // five faces deep down took a millisecond each, ten seconds a level, with every build that
                    // wanted the level waiting on it)
                    by_root.entry(key).or_default().extend_from_slice(&rest);
                }
            }
        }
        for ((f, u, v), rows) in by_root {
            let (mut gi, mut gj) = (Vec::with_capacity(rows.len() * per), Vec::with_capacity(rows.len() * per));
            for &t in &rows {
                gi.extend_from_slice(&du[t * per..(t + 1) * per]);
                gj.extend_from_slice(&dv[t * per..(t + 1) * per]);
            }
            let found = self.offsets(f, &of_float(f64::from_bits(u))?, &of_float(f64::from_bits(v))?, &of_float(small)?, &gi, &gj)?;
            for (k, &t) in rows.iter().enumerate() {
                for (q, point) in found[k * per..(k + 1) * per].iter().enumerate() {
                    out[(t * per + q) * 3..(t * per + q) * 3 + 3].copy_from_slice(point);
                }
            }
        }
        Ok(out)
    }
}

// ----- the point of a face nearest a point -----

/// A face's sides in level-N steps from its point (I, J): each as (a point on it, its direction, the range of the
/// parameter along it), in the order walks number them (a quad's v = 0, u = 1, v = 1, u = 0; a triangle's v = 0,
/// u + v = 1, u = 0), and the box: lo_u, hi_u, lo_v, hi_v (a triangle's hi_u, hi_v its long side's room, N - I - J).
type Side = ([f64; 2], [f64; 2], f64, f64);

fn sides_in_steps(kind: Kind, i: &IBig, j: &IBig, n: &IBig) -> (Vec<Side>, [f64; 4]) {
    let (lo_u, lo_v) = (-int_float(i), -int_float(j));
    match kind {
        Kind::Quad => {
            let (hi_u, hi_v) = (int_float(&(n - i)), int_float(&(n - j)));
            (
                vec![([0.0, lo_v], [1.0, 0.0], lo_u, hi_u), ([hi_u, 0.0], [0.0, 1.0], lo_v, hi_v), ([0.0, hi_v], [1.0, 0.0], lo_u, hi_u), ([lo_u, 0.0], [0.0, 1.0], lo_v, hi_v)],
                [lo_u, hi_u, lo_v, hi_v],
            )
        }
        Kind::Triangle => {
            let room = int_float(&(n - i - j));
            (
                vec![([0.0, lo_v], [1.0, 0.0], lo_u, room - lo_v), ([0.0, room], [1.0, -1.0], lo_u, room - lo_v), ([lo_u, 0.0], [0.0, 1.0], lo_v, room - lo_u)],
                [lo_u, room, lo_v, room],
            )
        }
    }
}

/// Offsets d (steps) onto the face.
fn clip_steps(kind: Kind, d: [f64; 2], limits: [f64; 4]) -> [f64; 2] {
    let [lo_u, hi_u, lo_v, hi_v] = limits;
    let mut d = [d[0].max(lo_u).min(hi_u), d[1].max(lo_v).min(hi_v)];
    if kind == Kind::Triangle && d[0] + d[1] > hi_u {
        let over = d[0] + d[1] - hi_u;
        d = [(d[0] - over / 2.0).max(lo_u), (d[1] - over / 2.0).max(lo_v)];
        let over = d[0] + d[1] - hi_u;
        if over > 0.0 {
            d = if d[0] - lo_u > d[1] - lo_v { [d[0] - over, d[1]] } else { [d[0], d[1] - over] };
        }
    }
    d
}

/// Which sides offsets d (steps) is past, the furthest first. With a gradient (the step's derivatives of half the
/// distance squared to the target: the target nearer across a side if they point out), the sides d sits on with the
/// surface still nearer across them; without, by d alone (ju, jv: units a step).
fn past_sides_of(kind: Kind, d: [f64; 2], limits: [f64; 4], gradient: Option<[f64; 2]>, units: [f64; 2], slack: f64) -> Vec<usize> {
    let [lo_u, hi_u, lo_v, hi_v] = limits;
    let mut past: Vec<(usize, f64)> = Vec::new();
    match (kind, gradient) {
        (Kind::Quad, None) => {
            let values = [(lo_v - d[1]) * units[1], (d[0] - hi_u) * units[0], (d[1] - hi_v) * units[1], (lo_u - d[0]) * units[0]];
            past.extend(values.iter().enumerate().filter(|(_, x)| **x > 0.0).map(|(s, x)| (s, *x)));
        }
        (Kind::Triangle, None) => {
            let values = [(lo_v - d[1]) * units[1], (d[0] + d[1] - hi_u) * units[0].min(units[1]), (lo_u - d[0]) * units[0]];
            past.extend(values.iter().enumerate().filter(|(_, x)| **x > 0.0).map(|(s, x)| (s, *x)));
        }
        (Kind::Quad, Some([gu, gv])) => {
            if d[1] <= lo_v && gv > 0.0 {
                past.push((0, gv));
            }
            if d[0] >= hi_u && gu < 0.0 {
                past.push((1, -gu));
            }
            if d[1] >= hi_v && gv < 0.0 {
                past.push((2, -gv));
            }
            if d[0] <= lo_u && gu > 0.0 {
                past.push((3, gu));
            }
        }
        (Kind::Triangle, Some([gu, gv])) => {
            if d[1] <= lo_v && gv > 0.0 {
                past.push((0, gv));
            }
            // (on the long side to within rounding: clipped onto it, d's two parts add up to its room or a last
            // bit less)
            // (slack: what d's own rounding is worth, where it comes of float parameters: steps)
            if d[0] + d[1] >= hi_u - (ON_LONG_SIDE * hi_u.abs().max(1.0)).max(slack) && gu + gv < 0.0 {
                past.push((1, -(gu + gv)));
            }
            if d[0] <= lo_u && gu > 0.0 {
                past.push((2, gu));
            }
        }
    }
    past.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    past.into_iter().map(|(s, _)| s).collect()
}

fn dot3(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl Smooth {
    fn newton_error(error: patch::BadShape) -> Stop {
        Stop::Bad(error.0)
    }

    /// The leaf an irregular face's lattice point (U, V) is in; right at an extraordinary vertex, the one half a
    /// step h in toward the face's middle (its patch stands in for the vertex's expansion, which there isn't).
    fn leaf_near(&self, face: usize, u: &RBig, v: &RBig, h: &RBig) -> Result<Option<ExactLeaf>, Stop> {
        if let (Some(leaf), _) = self.exact_at(face, u, v)? {
            return Ok(Some(leaf));
        }
        let (mu, mv) = self.kinds[face].middle();
        let inward = |x: &RBig, m: f64| -> Result<RBig, Stop> { Ok(if *x < of_float(m)? { x + h / whole(2) } else { x - h / whole(2) }) };
        Ok(self.exact_at(face, &inward(u, mu)?, &inward(v, mv)?)?.0)
    }

    /// An irregular face's expansion in steps of h about its lattice point (U, V) (its exact point s0), from the patch
    /// the point d steps further is in: (E, c) with the point d' steps out c + sum E[a][b] d'^a d'^b. The expansion
    /// depends on the patch alone, not on where in it d is: worked out only for a patch not in known (by its path in
    /// the tree; None, the one by an extraordinary vertex), and added to it. A deep point below on an irregular face
    /// took 130 us, most of it the base's exact point and the same expansion again every Newton round. The lattice
    /// point is also given as whole numbers (I, J, N): U = I / N, V = J / N, h = 1 / N.
    #[allow(clippy::too_many_arguments)]
    fn steps_expansion(
        &self,
        face: usize,
        (u, v, h): (&RBig, &RBig, &RBig),
        (i, j, n): (&IBig, &IBig, &IBig),
        s0: &[RBig; 3],
        d: [f64; 2],
        known: &mut Expansions,
    ) -> Result<(Vec<f64>, V3), Stop> {
        let kind = self.kinds[face];
        // Down the tree toward the point d steps out, while the nodes are bigger than a quarter step: a node's own
        // parameters of it are A + B d, kept as whole numbers over N (A = (a_s, a_t) / N, B = b / N): each level
        // a shift and a subtraction, and the two middles' offsets in steps two divisions to the nearest float, where
        // fractions took a gcd at each of their operations (with vertex_fix a search by an extraordinary vertex
        // walks down here some hundreds of times, through as many levels as the level's bits: 400 levels deep a
        // walk down took some milliseconds). The same floats as the fractions' to the bit: a quotient is the exact
        // one's nearest float however it's written
        let (mut path, mut a_s, mut a_t, mut b) = (Vec::new(), i.clone(), j.clone(), IBig::ONE);
        let four_n = IBig::from(4) * n;
        let leaf = loop {
            if let Some(patch) = self.exact_leaf(face, &path)? {
                break Some(patch);
            }
            let positive = b > IBig::ZERO;
            let size = if positive { b.clone() } else { -b.clone() };
            if size > four_n {
                // (A node under h / 4 with a child that isn't regular: the point is taken as by an extraordinary
                // vertex, whichever child it's in)
                let mut all = true;
                for c in 0..4u8 {
                    let mut down = path.clone();
                    down.push(c);
                    all &= self.exact_leaf(face, &down)?.is_some();
                }
                if !all {
                    break None;
                }
            }
            let sign = if positive { 1.0 } else { -1.0 };
            // (the middle's offset in steps: (1/2 - A) / B = (N - 2 a) / 2b; + 0.0, a zero's sign as a fraction's)
            let twice_b = &b << 1;
            let middle = |a: &IBig| quotient(&(n - (a << 1)), &twice_b) + 0.0;
            let (ds, dt) = (sign * (d[0] - middle(&a_s)), sign * (d[1] - middle(&a_t)));
            let c = match kind {
                Kind::Quad => match (ds >= 0.0, dt >= 0.0) {
                    (true, true) => 2,
                    (true, false) => 1,
                    (false, true) => 3,
                    (false, false) => 0,
                },
                Kind::Triangle => {
                    if ds >= 0.0 {
                        1
                    } else if dt >= 0.0 {
                        2
                    } else if ds + dt < -quotient(n, &(&size << 1)) {
                        0
                    } else {
                        3
                    }
                }
            };
            let ((ou, ov), turn) = kind.children()[c];
            let turn = IBig::from(turn as i64);
            (a_s, a_t, b) = (&turn * ((&a_s << 1) - IBig::from(ou as i64) * n), &turn * ((&a_t << 1) - IBig::from(ov as i64) * n), &turn * (&b << 1));
            path.push(c as u8);
        };
        let key = leaf.as_ref().map(|_| path.clone());
        if let Some((_, found)) = known.iter().find(|(path, _)| *path == key) {
            return Ok(found.clone());
        }
        let leaf = match leaf {
            // (the leaf's place in its face, exactly: only for a patch not worked out yet)
            Some(patch) => {
                let mut place = ExactPlace::root();
                for &c in &path {
                    let ((ou, ov), turn) = kind.children()[c as usize];
                    place = place.child(&whole(ou as i64), &whole(ov as i64), &whole(turn as i64));
                }
                Some(place.leaf(patch))
            }
            None => self.leaf_near(face, u, v, h)?,
        };
        // (No regular piece there at all, by a border: an expansion fitted to exact points, not this module's)
        let Some(leaf) = leaf else { return Err(Stop::NotHere) };
        let found = leaf.expansion(self.order, u, v, h, s0, [0.0, 0.0])?;
        known.push((key, found.clone()));
        Ok(found)
    }

    /// A point's place and Jacobian in its face (not past its sides), as a walk's Newton steps want them.
    fn point_frame(&self, face: usize, u: f64, v: f64, depth: usize) -> Result<(V3, V3, V3), Stop> {
        let mut found = [[0.0; 3]; 3];
        let depth = if self.border { depth } else { FLOAT_DEPTH };
        self.at(face, u, v, &[(0, 0), (1, 0), (0, 1)], depth, &mut found)?;
        Ok((found[0], found[1], found[2]))
    }

    /// Face f's point nearest r (units from its point (I, J) of a level of N cells across): Newton's steps on the
    /// patch's expansion there, then, if that's past the face's sides, the best point along the sides it's past. An
    /// irregular face's patch is piecewise: from the surface itself in the face's parameters where the level's steps
    /// are big enough for floats to tell apart (N < 2^40), else on the leaf the point is in, in steps.
    pub fn nearest(&self, face: usize, i: &IBig, j: &IBig, n: &IBig, r: V3) -> Result<Nearest, Stop> {
        if face >= self.len() || *n <= IBig::ZERO {
            return bad("a face the chart hasn't, or a level of no cells");
        }
        let (kind, order) = (self.kinds[face], self.order);
        let (u, v, h) = (RBig::from(i.clone()) / RBig::from(n.clone()), RBig::from(j.clone()) / RBig::from(n.clone()), RBig::ONE / RBig::from(n.clone()));
        let (sides, limits) = sides_in_steps(kind, i, j, n);
        if self.regular[face] {
            let size = order * order * 3;
            let mut e = shifted(&self.patches[face * size..(face + 1) * size], order, to_float(&u), to_float(&v));
            let inverse = to_float(&h);
            for a in 0..order {
                for b in 0..order {
                    let k = if a + b > 0 { inverse.powf((a + b) as f64 - 1.0) } else { 0.0 };
                    for x in 0..3 {
                        e[(a * order + b) * 3 + x] *= k;
                    }
                }
            }
            let free = patch::newton(&e, order, r, [0.0, 0.0]).map_err(Self::newton_error)?;
            let mut d = free;
            let length = |x: V3| dot3(x, x).sqrt();
            let units = [length([e[order * 3], e[order * 3 + 1], e[order * 3 + 2]]), length([e[3], e[4], e[5]])];
            let past = past_sides_of(kind, d, limits, None, units, 0.0);
            if !past.is_empty() {
                let mut best: Option<([f64; 2], f64)> = None;
                for (origin, direction, low, high) in &sides {
                    if !(origin[0].is_finite() && origin[1].is_finite() && low.is_finite() && high.is_finite()) {
                        continue;
                    }
                    let along = ((free[0] - origin[0]) * direction[0] + (free[1] - origin[1]) * direction[1]) / (direction[0] * direction[0] + direction[1] * direction[1]);
                    let t = patch::side_newton(&e, order, r, *origin, *direction, *low, *high, along.max(*low).min(*high)).map_err(Self::newton_error)?;
                    let candidate = [origin[0] + t * direction[0], origin[1] + t * direction[1]];
                    let at = patch::evaluate(&e, order, candidate, 0, 0).map_err(Self::newton_error)?;
                    let square = (at[0] - r[0]).powi(2) + (at[1] - r[1]).powi(2) + (at[2] - r[2]).powi(2);
                    if square.is_finite() && best.is_none_or(|(_, least)| square < least) {
                        best = Some((candidate, square));
                    }
                }
                if let Some((candidate, _)) = best {
                    d = candidate;
                }
            }
            let place = patch::evaluate(&e, order, d, 0, 0).map_err(Self::newton_error)?;
            return Ok(Nearest { d, free, past, place });
        }
        // By a border, the float walks as deep as the level's steps need: half the level's bits and some
        let depth = BORDER_DEPTH.min(COARSE_DEPTH.max(n.bit_len() / 2 + 12));
        // (vertex_fix: the floats' stand-in for the surface is good to 3e-5 of a height at 2^33 cells across a face, 7e-4
        // at 2^37 and 1e-2 at 2^39, by a corner or 2e-2 of the face from one, where the exact leaves' answer is right:
        // the exact search from CORNER_BITS, wherever the base is in the face. Up to 2^40 the floats' search is still
        // made first, and the exact one starts from its point: the exact search alone goes a leaf at a time, and from
        // a base millions of cells off (a search of every face's start, a host's last foot) it ended far short)
        let floats = n.bit_len() <= 40;
        let shallow = n.bit_len() <= if self.vertex_fix { CORNER_BITS } else { 40 };
        let (uf, vf, count) = (to_float(&u), to_float(&v), int_float(n));
        let mut d = [0.0, 0.0];
        let mut uv = [uf, vf];
        let mut base = [0.0; 3];
        if floats {
            base = self.point_frame(face, uf, vf, depth)?.0;
            let target = [base[0] + r[0] / count, base[1] + r[1] / count, base[2] + r[2] / count];
            let mut best: Option<(f64, [f64; 2])> = None;
            // Where the face's point is by one of its corners (an extraordinary vertex of the chart is at one: the surface
            // there goes as a power of the distance from it, its derivatives at the corner itself a stand-in), a start more:
            // of points a level's cell off it, then three, nine, ... cells, into the face, the one nearest the target.
            // From the corner itself or from the face's middle, Newton's 24 steps didn't reach a target a few cells off it
            // (the smooth Darb torus over a vertex, depth 15 and down: the point below was the vertex, 7 units off, with the
            // drone on the surface a few cells from it: held still above a floor it was in)
            let corners: &[(f64, f64)] = match kind {
                Kind::Quad => &[(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)],
                Kind::Triangle => &[(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)],
            };
            let corner = corners.iter().copied().min_by(|a, b| ((uf - a.0).abs() + (vf - a.1).abs()).total_cmp(&((uf - b.0).abs() + (vf - b.1).abs()))).unwrap();
            let mut starts: Vec<(bool, (f64, f64))> = vec![(true, (uf, vf))];
            if self.vertex_fix && (uf - corner.0).abs() + (vf - corner.1).abs() < 1e-2 {
                let (du, dv) = (if corner.0 < 0.5 { 1.0 } else { -1.0 }, if corner.1 < 0.5 { 1.0 } else { -1.0 });
                let mut nearest_start: Option<(f64, (f64, f64))> = None;
                // (out to a hundredth of the face: the window this start is tried in)
                let mut cells = 1.0;
                while cells <= 1e-2 * count {
                    for (a, b) in [(1.0, 1.0), (1.0, 0.0), (0.0, 1.0)] {
                        let (cs, ct) = kind.clamp(corner.0 + du * a * cells / count, corner.1 + dv * b * cells / count);
                        let x = self.point_frame(face, cs, ct, depth)?.0;
                        let square = (x[0] - target[0]).powi(2) + (x[1] - target[1]).powi(2) + (x[2] - target[2]).powi(2);
                        if square.is_finite() && nearest_start.is_none_or(|(least, _)| square < least) {
                            nearest_start = Some((square, (cs, ct)));
                        }
                    }
                    cells *= 3.0;
                }
                if let Some((_, start)) = nearest_start {
                    starts.push((false, start));
                }
            }
            starts.push((false, kind.middle()));
            for (first, start) in starts {
                let (mut s, mut t) = kind.clamp(start.0, start.1);
                for _ in 0..24 {
                    let (x, ju, jv) = self.point_frame(face, s, t, depth)?;
                    let e = [x[0] - target[0], x[1] - target[1], x[2] - target[2]];
                    let (g11, g12, g22) = (dot3(ju, ju), dot3(ju, jv), dot3(jv, jv));
                    let (c1, c2) = (dot3(ju, e), dot3(jv, e));
                    let det = g11 * g22 - g12 * g12;
                    if !(det > 1e-300) {
                        break;
                    }
                    let (du, dv) = (-(g22 * c1 - g12 * c2) / det, -(g11 * c2 - g12 * c1) / det);
                    // A step is taken only if it brings the surface no further from the target, halved till it does (where
                    // the derivatives are a stand-in, by an extraordinary vertex, a whole step went far off the surface and
                    // was kept: the smooth Darb torus's point below 5e5 units for 3, 9 December 2026; checked only from the
                    // start by the corner, the other starts' runs still ended there). A step too small to move the
                    // parameters ends the search, and a rounding's worth further is no further
                    let mut moved = None;
                    if self.vertex_fix {
                        let here = dot3(e, e);
                        let mut share = 1.0;
                        while (share * du).abs().max((share * dv).abs()) > 1e-15 {
                            let (cs, ct) = kind.clamp(s + share * du, t + share * dv);
                            let y = self.point_frame(face, cs, ct, depth)?.0;
                            let there = (y[0] - target[0]).powi(2) + (y[1] - target[1]).powi(2) + (y[2] - target[2]).powi(2);
                            if there <= here * (1.0 + 1e-12) {
                                moved = Some((cs, ct));
                                break;
                            }
                            share *= 0.5;
                        }
                    } else {
                        moved = Some(kind.clamp(s + du, t + dv));
                    }
                    let Some((nu, nv)) = moved else { break };
                    let done = !((nu - s).abs().max((nv - t).abs()) > 1e-15);
                    (s, t) = (nu, nv);
                    if done {
                        break;
                    }
                }
                let x = self.point_frame(face, s, t, depth)?.0;
                let square = (x[0] - target[0]).powi(2) + (x[1] - target[1]).powi(2) + (x[2] - target[2]).powi(2);
                if best.is_none_or(|(least, _)| square < least) {
                    best = Some((square, [s, t]));
                }
                // From the base it came out on the surface's own point, with the target over it: no need of another
                let inside = match kind {
                    Kind::Quad => 0.0 < s && s < 1.0 && 0.0 < t && t < 1.0,
                    Kind::Triangle => s > 0.0 && t > 0.0 && s + t < 1.0,
                };
                if square <= 1e-24 * (1.0 + dot3(target, target)) || (inside && first) {
                    break;
                }
            }
            uv = best.map(|(_, at)| at).unwrap_or(uv);
            let steps = |x: f64, from: &RBig| -> Result<f64, Stop> { Ok(to_float(&((of_float(x)? - from) * RBig::from(n.clone())))) };
            d = [steps(uv[0], &u)?, steps(uv[1], &v)?];
        }
        // Deep down, polished on the leaf it's in (again if a step crosses into the next leaf); shallower, the
        // surface's own point stands
        let mut free = d;
        // (Deep: the base's exact point and its patches' expansions, each once, and kept for the next search from it)
        let base_key = (face, i.clone(), j.clone(), n.clone());
        let kept = if shallow {
            None
        } else {
            let found = self.trees.read().unwrap().searches.get(&base_key).cloned();
            match found {
                Some(kept) => Some(kept),
                None => Some(Base { s0: self.exact_point(face, &u, &v)?, expansions: Vec::new(), answers: Vec::new() }),
            }
        };
        // (The same question again, the answer it had: a call that stops for what the trees haven't been given is
        // made again whole, and below() asks each face round a vertex in turn, so each node a later face's search
        // asks for made every face's search before it again, to the end; 400 levels down over a vertex of three
        // faces, two thirds of the first point below's time)
        let target = (r.map(f64::to_bits), self.vertex_fix);
        if let Some((_, found)) = kept.as_ref().and_then(|kept| kept.answers.iter().find(|(bits, _)| *bits == target)) {
            return Ok(found.clone());
        }
        let (s0, mut known, mut answers) = match kept {
            Some(Base { s0, expansions, answers }) => (Some(s0), expansions, answers),
            None => (None, Vec::new(), Vec::new()),
        };
        let had = known.len();
        // (Kept also when the search stops for what the trees haven't been given: the call is made again whole once
        // it's given, and each expansion is exact arithmetic deep down; by an extraordinary vertex a search asks for
        // a node at each new leaf it tries, and worked every expansion before it out again each time)
        let keep = |known: Expansions, answers: Vec<(([u64; 3], bool), Nearest)>| {
            if let Some(s0) = &s0 {
                let mut trees = self.trees.write().unwrap();
                if trees.searches.len() >= SEARCHES_KEPT {
                    trees.searches.clear();
                }
                trees.searches.insert(base_key.clone(), Base { s0: s0.clone(), expansions: known, answers });
            }
        };
        if let Some(s0) = &s0 {
            let searched = (|| -> Result<(), Stop> {
                // How far the surface d steps out is from the target (squared), on the leaf it's in
                let far = |d: [f64; 2], known: &mut Expansions| -> Result<f64, Stop> {
                    let (e, c) = self.steps_expansion(face, (&u, &v, &h), (i, j, n), s0, d, known)?;
                    let at = patch::evaluate(&e, order, d, 0, 0).map_err(Self::newton_error)?;
                    Ok((c[0] + at[0] - r[0]).powi(2) + (c[1] + at[1] - r[1]).powi(2) + (c[2] + at[2] - r[2]).powi(2))
                };
                let mut passes = 3;
                // By a corner (vertex_fix), as on the shallow side: a start from the points 3^k cells off it into
                // the face (along its diagonal and its two sides), each on its own leaf (the corner's own expansion
                // is a stand-in where an extraordinary vertex is: Newton from it went millions of units off, the
                // smooth Darb torus's point below over such a vertex from depth 32), with more passes, each step
                // only taken if it brings the surface no further from the target.
                //
                // The rung whose points come nearest the target, found by a golden-section search over k, not by
                // trying every rung from a cell to a hundredth of the face: that was 3 log3(n / 100) points, each a
                // leaf of its own to ask the trees for and expand exactly, for each face round the vertex (the smooth
                // Darb torus 2^50 levels down over a valence-3 vertex: 5.5 s for the first point below, 42 s at
                // 2^100, none within minutes at 2^200; and past 2^1024 cells the ladder's top, n / 100 as a float,
                // was infinite: no end). Which rung is nearest the target can't be told from the cell count alone:
                // by an extraordinary vertex the surface goes as a power of the distance from it in cells, the power
                // the vertex's own (the camera 3 units over that vertex at 2^50: the nearest point 10^7 cells off
                // it). But along the rungs the distance to the target is one valley: about the vertex's point while
                // the rungs are well inside the target's distance, least about where they reach it, then growing as
                // the rungs leave it behind, so a search of the valley finds the rung in some log1.6(top) rungs.
                // Ties go to the farther rung: inside the target's distance the rungs' points are the vertex's to the
                // last bit, and the valley is further out
                if self.vertex_fix {
                    let (uf, vf) = (to_float(&u), to_float(&v));
                    let corners: &[(f64, f64)] = match kind {
                        Kind::Quad => &[(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)],
                        Kind::Triangle => &[(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)],
                    };
                    let corner = corners.iter().copied().min_by(|a, b| ((uf - a.0).abs() + (vf - a.1).abs()).total_cmp(&((uf - b.0).abs() + (vf - b.1).abs()))).unwrap();
                    if (uf - corner.0).abs() + (vf - corner.1).abs() < 1e-2 {
                        // (the corner in steps from the base: exact, a whole number of steps, n - i or -i)
                        let at_corner = [
                            if corner.0 < 0.5 { quotient(&-i, &IBig::ONE) } else { quotient(&(n - i), &IBig::ONE) },
                            if corner.1 < 0.5 { quotient(&-j, &IBig::ONE) } else { quotient(&(n - j), &IBig::ONE) },
                        ];
                        let (du, dv) = (if corner.0 < 0.5 { 1.0 } else { -1.0 }, if corner.1 < 0.5 { 1.0 } else { -1.0 });
                        // (the rungs out to a hundredth of the face, as before; a float's range past 2^1024 cells)
                        let top = (1e-2 * count.min(1e300)).max(1.0).log(3.0).floor() as usize;
                        let mut rungs: Vec<Option<(f64, [f64; 2])>> = vec![None; top + 1];
                        let mut rung = |k: usize, known: &mut Expansions| -> Result<f64, Stop> {
                            if let Some((square, _)) = rungs[k] {
                                return Ok(square);
                            }
                            let cells = 3f64.powi(k as i32);
                            let mut nearest = (f64::INFINITY, at_corner);
                            for (a, b) in [(1.0, 1.0), (1.0, 0.0), (0.0, 1.0)] {
                                let start = clip_steps(kind, [at_corner[0] + du * a * cells, at_corner[1] + dv * b * cells], limits);
                                let square = far(start, known)?;
                                if square.is_finite() && square < nearest.0 {
                                    nearest = (square, start);
                                }
                            }
                            rungs[k] = Some(nearest);
                            Ok(nearest.0)
                        };
                        // Golden section over [low, high] (rounded to rungs), then every rung left between them
                        let (mut low, mut high) = (0.0f64, top as f64);
                        let golden = 0.381_966_011_250_105_1;
                        while high - low > 3.0 {
                            let (x1, x2) = (low + golden * (high - low), high - golden * (high - low));
                            if rung(x1.round() as usize, &mut known)? < rung(x2.round() as usize, &mut known)? {
                                high = x2;
                            } else {
                                low = x1;
                            }
                        }
                        for k in (low.floor() as usize)..=(high.ceil() as usize).min(top) {
                            rung(k, &mut known)?;
                        }
                        // The nearest point of all tried (the base's own first, as every rung did before)
                        let mut best = (far(d, &mut known)?, d);
                        for (square, start) in rungs.iter().flatten() {
                            if *square < best.0 {
                                best = (*square, *start);
                            }
                        }
                        d = best.1;
                        passes = 12;
                    }
                }
                // (with vertex_fix, the distance at d: the last step's, once one's taken)
                let mut here: Option<f64> = None;
                for _ in 0..passes {
                    let (e, c) = self.steps_expansion(face, (&u, &v, &h), (i, j, n), s0, d, &mut known)?;
                    free = patch::newton(&e, order, [r[0] - c[0], r[1] - c[1], r[2] - c[2]], d).map_err(Self::newton_error)?;
                    let mut moved = clip_steps(kind, free, limits);
                    if self.vertex_fix {
                        let now = match here {
                            Some(square) => square,
                            None => far(d, &mut known)?,
                        };
                        let mut share = 1.0;
                        let mut there = far(moved, &mut known)?;
                        while !(there <= now * (1.0 + 1e-12)) {
                            share *= 0.5;
                            if share < 1e-9 {
                                (moved, there) = (d, now);
                                break;
                            }
                            moved = clip_steps(kind, [d[0] + share * (free[0] - d[0]), d[1] + share * (free[1] - d[1])], limits);
                            there = far(moved, &mut known)?;
                        }
                        here = Some(there);
                        // (By a corner, the passes end where a step no longer brings the surface nearer the target
                        // by more than a rounding: one held at a face's side crept along it by halved steps, all 12
                        // passes of some 15 points each, each point a leaf of its own)
                        if passes > 3 && !(now - there > 1e-12 * now) {
                            d = moved;
                            break;
                        }
                    }
                    let room = 1e-12 * (1.0 + d[0].abs().max(d[1].abs()));
                    let same = (moved[0] - d[0]).abs() <= room && (moved[1] - d[1]).abs() <= room;
                    d = moved;
                    if same {
                        break;
                    }
                }
                Ok(())
            })();
            if let Err(stop) = searched {
                if matches!(stop, Stop::Need(_)) && known.len() > had {
                    keep(known, answers);
                }
                return Err(stop);
            }
        }
        let (place, gradient) = if shallow {
            // From the surface's own point (the leaf's expansion about the base, stretched to a far leaf, cancels)
            let (p, ju, jv) = self.point_frame(face, uv[0], uv[1], depth)?;
            let x = [(p[0] - base[0]) * count, (p[1] - base[1]) * count, (p[2] - base[2]) * count];
            let off = [x[0] - r[0], x[1] - r[1], x[2] - r[2]];
            (x, [dot3(ju, off), dot3(jv, off)])
        } else {
            let s0 = s0.as_ref().ok_or_else(|| Stop::Bad("a deep search without its base".into()))?;
            let (e, c) = self.steps_expansion(face, (&u, &v, &h), (i, j, n), s0, d, &mut known)?;
            let at = patch::evaluate(&e, order, d, 0, 0).map_err(Self::newton_error)?;
            let x = [c[0] + at[0], c[1] + at[1], c[2] + at[2]];
            let off = [x[0] - r[0], x[1] - r[1], x[2] - r[2]];
            let (by_u, by_v) = (patch::evaluate(&e, order, d, 1, 0).map_err(Self::newton_error)?, patch::evaluate(&e, order, d, 0, 1).map_err(Self::newton_error)?);
            (x, [dot3(by_u, off), dot3(by_v, off)])
        };
        // (Shallow, d is the float parameters' difference in steps: good to the face's 2^-53, a few of them)
        let past = past_sides_of(kind, d, limits, Some(gradient), [0.0, 0.0], if shallow { count * (0.5f64).powi(50) } else { 0.0 });
        let found = Nearest { d, free, past, place };
        if !shallow {
            if answers.len() >= ANSWERS_KEPT {
                answers.remove(0);
            }
            answers.push((target, found.clone()));
            keep(known, answers);
        }
        Ok(found)
    }
}
