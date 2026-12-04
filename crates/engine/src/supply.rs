//! What a smooth chart's trees ask for (smooth::Need), answered from the mesh itself: the part of the add-on's
//! subdivision.SubdivisionChart that a host without Python needs to fly a smooth map. The float trees' roots (the
//! faces within two rings of a face, as a shape and its points), the shapes' children and limit masks (subdivide's
//! Shape), and the exact trees: a regular face's patch in whole numbers over D 2^E, what's at a node down an irregular
//! face's path (a regular piece's patch, or a split and its corner that's an extraordinary vertex with the vertex's
//! limit point), a node's corner's limit point.
//!
//! The mesh's float32 coordinates are whole numbers over 2^E, exactly: every answer in whole numbers and fractions
//! is to the last digit what the surface is.
//!
//! All quads (Catmull-Clark), all triangles (Loop with Warren's weights) or both together (Stam and Loop's: along
//! their borders no piece is ever regular, as along open edges), closed or with open edges.

use crate::chart::V3;
use crate::smooth::{Kind, Need, OffCorners, Patch, Sides, Smooth, Stop};
use crate::subdivide::{LocalMesh, SchemePatch, Shape, ShapeKey, catmull_clark_patch, loop_patch};
use dashu::integer::IBig;
use dashu::rational::RBig;
use std::collections::{BTreeSet, HashMap};

/// A node of a face's exact tree: the faces round it as a mesh of their own, and its face there
type Node = (LocalMesh<IBig>, usize);
/// A node's split: the finer mesh, and each face's children there
type Split = (LocalMesh<IBig>, Vec<[Option<usize>; 4]>);

pub struct Supplier {
    /// How many sides the mesh's faces have (4 or 3; 0: some of each), the chart's order (its schemes' most) and the
    /// schemes' patches
    pub sides: usize,
    pub order: usize,
    quad: Option<SchemePatch>,
    triangle: Option<SchemePatch>,
    pub(crate) loops: Vec<Vec<usize>>,
    pub(crate) positions: Vec<V3>,
    valence: Vec<usize>,
    pub(crate) faces_of: Vec<Vec<usize>>,
    boundary: BTreeSet<(usize, usize)>,
    /// The coordinates as whole numbers over 2^e
    pub e: usize,
    ints: Vec<Vec<IBig>>,
    /// Each face's regular patch's control points (None: an irregular face)
    pub controls: Vec<Option<Vec<usize>>>,
    nodes: HashMap<(usize, Vec<u8>), Node>,
    splits: HashMap<(usize, Vec<u8>), Split>,
    /// The shapes given to the chart, as it numbers them, each with its children once worked out
    shapes: Vec<Shape>,
    shape_ids: HashMap<ShapeKey, usize>,
    children: HashMap<usize, Vec<Option<(ShapeKey, Vec<Vec<f64>>)>>>,
}

/// A float's value as a whole number over a power of two: (the number, the power's exponent)
fn ratio(x: f64) -> (IBig, usize) {
    if x == 0.0 || !x.is_finite() {
        return (IBig::ZERO, 0);
    }
    let bits = x.to_bits();
    let exponent = ((bits >> 52) & 0x7ff) as i64;
    let fraction = bits & ((1u64 << 52) - 1);
    let (mut mantissa, mut power) = if exponent == 0 { (fraction, -1074) } else { (fraction | (1u64 << 52), exponent - 1075) };
    let spare = mantissa.trailing_zeros() as i64;
    mantissa >>= spare;
    power += spare;
    let whole = IBig::from(mantissa) * if x < 0.0 { IBig::from(-1) } else { IBig::ONE };
    if power >= 0 { (whole << power as usize, 0) } else { (whole, (-power) as usize) }
}

impl Supplier {
    /// A mesh's faces (loops of vertex numbers, all of four sides or all of three) and its vertices' positions (their
    /// float32 coordinates)
    pub fn new(positions: Vec<V3>, loops: Vec<Vec<usize>>) -> Result<Supplier, String> {
        if loops.is_empty() || loops.iter().any(|l| l.len() != 3 && l.len() != 4) {
            return Err("a smooth chart needs faces of three or four sides".into());
        }
        let (quads, triangles) = (loops.iter().any(|l| l.len() == 4), loops.iter().any(|l| l.len() == 3));
        let sides = if quads && triangles { 0 } else if quads { 4 } else { 3 };
        let mut faces_of: Vec<Vec<usize>> = vec![Vec::new(); positions.len()];
        let mut edges: HashMap<(usize, usize), usize> = HashMap::new();
        for (f, face) in loops.iter().enumerate() {
            for (s, &x) in face.iter().enumerate() {
                if x >= positions.len() {
                    return Err("a face names a vertex the mesh hasn't".into());
                }
                if faces_of[x].last() != Some(&f) {
                    faces_of[x].push(f);
                }
                let y = face[(s + 1) % face.len()];
                *edges.entry((x.min(y), x.max(y))).or_insert(0) += 1;
            }
        }
        if edges.values().any(|count| *count > 2) {
            return Err("a smooth chart needs a manifold mesh (no edge of three faces or more)".into());
        }
        let boundary: BTreeSet<(usize, usize)> = edges.iter().filter(|(_, count)| **count == 1).map(|(e, _)| *e).collect();
        let mut rim: HashMap<usize, usize> = HashMap::new();
        for (a, b) in &boundary {
            *rim.entry(*a).or_insert(0) += 1;
            *rim.entry(*b).or_insert(0) += 1;
        }
        if rim.values().any(|count| *count != 2) {
            return Err("a smooth chart needs a boundary of simple loops (a vertex on it on two of its edges)".into());
        }
        let valence: Vec<usize> = faces_of.iter().map(|f| f.len()).collect();
        // The float32 coordinates as whole numbers over 2^E
        let ratios: Vec<(IBig, usize)> = positions.iter().flat_map(|p| p.iter().map(|x| ratio(*x))).collect();
        let e = ratios.iter().map(|r| r.1).max().unwrap_or(0);
        let ints: Vec<Vec<IBig>> = ratios.chunks(3).map(|p| p.iter().map(|(n, d)| n << (e - d)).collect()).collect();
        let quad = quads.then(catmull_clark_patch);
        let triangle = if triangles { Some(loop_patch().ok_or("the Loop patch can't be worked out")?) } else { None };
        let order = if triangles { 5 } else { 4 };
        let mut supplier = Supplier {
            sides,
            order,
            quad,
            triangle,
            loops,
            positions,
            valence,
            faces_of,
            boundary,
            e,
            ints,
            controls: Vec::new(),
            nodes: HashMap::new(),
            splits: HashMap::new(),
            shapes: Vec::new(),
            shape_ids: HashMap::new(),
            children: HashMap::new(),
        };
        // Each face's control points, from the whole mesh as one local mesh (every vertex's ring whole)
        let whole = supplier.local(&(0..supplier.loops.len()).collect::<Vec<_>>(), true);
        supplier.controls = (0..supplier.loops.len()).map(|f| whole.control(f)).collect();
        Ok(supplier)
    }

    /// Whether the surface has pieces no split makes regular: along open edges, and along the borders between quads
    /// and triangles
    pub fn border(&self) -> bool {
        !self.boundary.is_empty() || self.sides == 0
    }

    /// A face's scheme's patch and own order (4: a quad's; 5: a triangle's)
    fn scheme(&self, sides: usize) -> Result<(&SchemePatch, usize), Stop> {
        let found = if sides == 4 { self.quad.as_ref().map(|p| (p, 4)) } else { self.triangle.as_ref().map(|p| (p, 5)) };
        found.ok_or_else(|| Stop::Bad("a face of a kind the mesh hasn't".into()))
    }

    /// Faces of the mesh as a local mesh of whole numbers over 2^E
    fn local(&self, faces: &[usize], _exact: bool) -> LocalMesh<IBig> {
        let loops: Vec<Vec<usize>> = faces.iter().map(|f| self.loops[*f].clone()).collect();
        let used: BTreeSet<usize> = loops.iter().flatten().copied().collect();
        LocalMesh::new(
            self.sides,
            used.iter().map(|x| (*x, self.ints[*x].clone())).collect(),
            used.iter().map(|x| (*x, self.valence[*x])).collect(),
            loops,
            IBig::ONE << self.e,
            self.boundary.iter().copied().filter(|e| used.contains(&e.0) && used.contains(&e.1)).collect(),
        )
    }

    /// The faces within two rings of face f, in order, and f's place among them
    fn rings(&self, f: usize) -> (Vec<usize>, usize) {
        let mut keep: BTreeSet<usize> = BTreeSet::from([f]);
        for _ in 0..2 {
            let more: Vec<usize> =
                keep.iter().flat_map(|h| self.loops[*h].iter()).flat_map(|x| self.faces_of[*x].iter().copied()).collect();
            keep.extend(more);
        }
        let order: Vec<usize> = keep.into_iter().collect();
        let at = order.iter().position(|g| *g == f).unwrap_or(0);
        (order, at)
    }

    /// A shape's number, as the chart is given it (the first time: its vertices and control points)
    fn shape_number(&mut self, key: ShapeKey, chart: Option<&Smooth>) -> Result<usize, Stop> {
        if let Some(found) = self.shape_ids.get(&key) {
            return Ok(*found);
        }
        let shape = Shape::new(key.clone());
        let number = self.shapes.len();
        if let Some(chart) = chart {
            let given = chart.add_shape(shape.n, shape.control.clone())?;
            if given != number {
                return Err(Stop::Bad("the chart numbers its shapes another way than its supplier".into()));
            }
        }
        self.shapes.push(shape);
        self.shape_ids.insert(key, number);
        Ok(number)
    }

    /// The shapes given so far, as numbered
    pub fn shapes(&self) -> &[Shape] {
        &self.shapes
    }

    /// Face f's float tree's root: its shape's number, its points in the shape's order, and whether each of the
    /// face's corners is a regular one for its scheme
    pub fn root(&mut self, f: usize, chart: Option<&Smooth>) -> Result<(usize, Vec<V3>, Vec<bool>), Stop> {
        let (order, at) = self.rings(f);
        let loops: Vec<Vec<usize>> = order.iter().map(|g| self.loops[*g].clone()).collect();
        let used: BTreeSet<usize> = loops.iter().flatten().copied().collect();
        let mesh: LocalMesh<f64> = LocalMesh::new(
            self.sides,
            used.iter().map(|x| (*x, self.positions[*x].to_vec())).collect(),
            used.iter().map(|x| (*x, self.valence[*x])).collect(),
            loops,
            IBig::ONE,
            self.boundary.iter().copied().filter(|e| used.contains(&e.0) && used.contains(&e.1)).collect(),
        );
        let (shape, vertices) = Shape::of(&mesh, at).ok_or_else(|| Stop::Bad(format!("face {f}: its faces aren't joined by their edges")))?;
        let unit = shape.unit();
        let sides = self.loops[f].len();
        let regular = (0..sides).map(|corner| unit.corner_regular(corner, sides)).collect();
        let points = vertices.iter().map(|x| self.positions[*x]).collect();
        Ok((self.shape_number(shape.key, chart)?, points, regular))
    }

    /// A shape's child: its shape's number and its matrix (row after row), or None if it can't be worked out
    pub fn child(&mut self, shape: usize, child: usize, chart: Option<&Smooth>) -> Result<Option<(usize, Vec<f64>)>, Stop> {
        if !self.children.contains_key(&shape) {
            let found = self.shapes.get(shape).ok_or_else(|| Stop::Bad("a shape the supplier hasn't".into()))?.children();
            self.children.insert(shape, found);
        }
        let Some((key, matrix)) = self.children[&shape].get(child).cloned().flatten() else { return Ok(None) };
        Ok(Some((self.shape_number(key, chart)?, matrix.into_iter().flatten().collect())))
    }

    /// A shape's corners' limit masks, row after row
    pub fn limits(&self, shape: usize) -> Result<Vec<f64>, Stop> {
        Ok(self.shapes.get(shape).ok_or_else(|| Stop::Bad("a shape the supplier hasn't".into()))?.limits().into_iter().flatten().collect())
    }

    /// A regular patch's coefficients from its control points (whole numbers over scale): the denominator, and the
    /// coefficients times it (of u^a v^b, each its three coordinates)
    fn patch_ints(&self, sides: usize, points: &[&Vec<IBig>], scale: &IBig) -> Result<(IBig, Vec<IBig>), Stop> {
        let ((m, d, controls), own) = self.scheme(sides)?;
        let n = self.order;
        let mut out = Vec::with_capacity(n * n * 3);
        // (the chart's order may be more than the scheme's own: its coefficients past it are 0)
        for a in 0..n {
            for b in 0..n {
                for k in 0..3 {
                    let mut sum = IBig::ZERO;
                    if a < own && b < own {
                        for i in 0..*controls {
                            let weight = &m[(a * own + b) * controls + i];
                            if *weight != IBig::ZERO {
                                sum += weight * &points[i][k];
                            }
                        }
                    }
                    out.push(sum);
                }
            }
        }
        Ok((d * scale, out))
    }

    /// Regular face f's patch exactly: whole numbers over D 2^E
    pub fn patch(&self, f: usize) -> Result<(IBig, Vec<IBig>), Stop> {
        let control = self.controls.get(f).and_then(|c| c.as_ref()).ok_or_else(|| Stop::Bad(format!("face {f} isn't regular")))?;
        let points: Vec<&Vec<IBig>> = control.iter().map(|x| &self.ints[*x]).collect();
        self.patch_ints(self.loops[f].len(), &points, &(IBig::ONE << self.e))
    }

    /// The node of irregular face f's exact tree down path: the faces round it as a mesh, and its face there
    fn node(&mut self, f: usize, path: &[u8]) -> Result<&Node, Stop> {
        let key = (f, path.to_vec());
        if !self.nodes.contains_key(&key) {
            let found = match path.split_last() {
                None => {
                    let (order, at) = self.rings(f);
                    (self.local(&order, true), at)
                }
                Some((last, above)) => {
                    let (mesh, t) = self.node(f, above)?.clone();
                    // The parent's split, kept for its other children
                    let above_key = (f, above.to_vec());
                    if !self.splits.contains_key(&above_key) {
                        self.splits.insert(above_key.clone(), mesh.subdivide());
                    }
                    let (finer, children) = &self.splits[&above_key];
                    let child = children[t]
                        .get(*last as usize)
                        .copied()
                        .flatten()
                        .ok_or_else(|| Stop::Bad(format!("face {f}: a child down {path:?} can't be worked out from its rings")))?;
                    finer.around(child, 2)
                }
            };
            self.nodes.insert(key.clone(), found);
        }
        Ok(&self.nodes[&key])
    }

    /// What's at the node down face f's path: a regular piece's patch (its denominator and whole numbers), or a
    /// split, and (without a border) its corner that's an extraordinary vertex with the vertex's limit point
    #[allow(clippy::type_complexity)]
    pub fn at_node(&mut self, f: usize, path: &[u8]) -> Result<(Option<(IBig, Vec<IBig>)>, Option<(usize, [RBig; 3])>), Stop> {
        let border = self.border();
        let sides = self.loops[f].len();
        let regular = if sides == 4 { 4 } else { 6 };
        let (mesh, t) = self.node(f, path)?.clone();
        if let Some(control) = mesh.control(t) {
            let points: Vec<&Vec<IBig>> = control.iter().map(|x| &mesh.points[x]).collect();
            return Ok((Some(self.patch_ints(sides, &points, &mesh.scale)?), None));
        }
        if border {
            return Ok((None, None));
        }
        let corner = mesh.loops[t].iter().enumerate().find(|(_, x)| mesh.valence[x] != regular).map(|(k, x)| (k, three(mesh.limit(*x))));
        Ok((None, corner))
    }

    /// The limit point of corner k of the node down face f's path, exactly
    pub fn corner(&mut self, f: usize, path: &[u8], k: usize) -> Result<[RBig; 3], Stop> {
        let (mesh, t) = self.node(f, path)?;
        let x = *mesh.loops[*t].get(k).ok_or_else(|| Stop::Bad("a corner a face hasn't".into()))?;
        Ok(three(mesh.limit(x)))
    }

    /// What the chart's trees asked for, given
    pub fn give(&mut self, chart: &Smooth, need: &Need) -> Result<(), Stop> {
        match need {
            Need::Root(f) => {
                let (shape, points, regular) = self.root(*f, Some(chart))?;
                chart.set_root(*f, shape, points, regular)
            }
            Need::Child(shape, child) => {
                let found = self.child(*shape, *child, Some(chart))?;
                chart.set_child(*shape, *child, found)
            }
            Need::Limits(shape) => chart.set_limits(*shape, self.limits(*shape)?),
            Need::Patch(f) => {
                let (d, c) = self.patch(*f)?;
                chart.set_patch(*f, d, c)
            }
            Need::Node(f, path) => {
                let (leaf, corner) = self.at_node(*f, path)?;
                chart.set_node(*f, path, leaf, corner)
            }
            Need::Corner(f, path, k) => {
                let point = self.corner(*f, path, *k)?;
                chart.set_corner(*f, path, *k, point)
            }
        }
    }

    /// What the chart's trees asked for, given with what they will ask for next ([`Supplier::give`] gives only what
    /// was asked). A call that stops at a need is made again from its start, so each need costs the call's work up to
    /// it once more: a level's build on a cold chart asks for some 7,000 nodes of its float trees one at a time, and
    /// went over the same tiles 7,000 times (half a minute, then more for the next level). Given ahead:
    ///
    /// - a float tree's root: every irregular face's float tree, all at once ([`Supplier::give_floats`]): what the
    ///   add-on's chart has once it has sampled its faces for the search's polynomials, which a host's chart is given
    ///   made;
    /// - a shape's child or limit masks: those of every irregular shape below it;
    /// - a node of an irregular face's exact tree, with no border: the splits under it down to twice its depth (and
    ///   [`AHEAD_LEAST`] levels at least), each split's four children: only a piece by an extraordinary vertex is a
    ///   split, so that is one chain of them a vertex, and a walk down 200 levels toward a point by one asks 7 times,
    ///   not 200 (by a border every piece along it is a split: there only what was asked).
    ///
    /// Each answer is the one [`Supplier::give`] makes when it's asked, to the bit: what a call never walks to costs
    /// the giving only.
    pub fn give_ahead(&mut self, chart: &Smooth, need: &Need) -> Result<(), Stop> {
        match need {
            Need::Root(_) => {
                self.give(chart, need)?;
                self.give_floats(chart)
            }
            Need::Child(shape, _) | Need::Limits(shape) => {
                self.give(chart, need)?;
                self.give_shapes(chart, vec![*shape])
            }
            Need::Node(f, path) => {
                self.give(chart, need)?;
                if !self.border() {
                    self.nodes_ahead(chart, *f, path);
                }
                Ok(())
            }
            _ => self.give(chart, need),
        }
    }

    /// Every irregular face's float tree as deep as a walk goes, given at once: each one's root, and from the roots'
    /// shapes on, every irregular shape's children and limit masks ([`Supplier::give_shapes`]): on the smooth Darb-i
    /// Imam torus 1,976 roots and 5,101 shapes in a second, the smooth Penrose monkey's in 40 ms. A host gives them
    /// where it makes the chart, so that no call of its asks for them one at a time. A face whose root can't be worked
    /// out is left for a walk to ask for, if one ever does (and hear why then).
    pub fn give_floats(&mut self, chart: &Smooth) -> Result<(), Stop> {
        let mut shapes = Vec::new();
        for f in 0..self.loops.len() {
            if self.controls[f].is_some() {
                continue;
            }
            if let Some(shape) = chart.root_shape(f) {
                shapes.push(shape);
                continue;
            }
            let Ok((shape, points, regular)) = self.root(f, Some(chart)) else { continue };
            chart.set_root(f, shape, points, regular)?;
            shapes.push(shape);
        }
        self.give_shapes(chart, shapes)
    }

    /// The shapes below these given: every irregular one's children and its limit masks, down to the shapes that
    /// are regular (a leaf: no walk asks for anything below one). An irregular piece's children by an extraordinary
    /// vertex are that vertex's own pattern a level or two down, so the shapes come to an end; MOST_SHAPE_LEVELS
    /// levels down at most, past the deepest a float walk goes.
    fn give_shapes(&mut self, chart: &Smooth, mut level: Vec<usize>) -> Result<(), Stop> {
        let mut seen: std::collections::HashSet<usize> = level.iter().copied().collect();
        for _ in 0..MOST_SHAPE_LEVELS {
            if level.is_empty() {
                break;
            }
            let mut next = Vec::new();
            for shape in level {
                if self.shapes[shape].control.is_some() {
                    continue;
                }
                if !chart.has_limits(shape) {
                    chart.set_limits(shape, self.limits(shape)?)?;
                }
                for c in 0..4 {
                    let child = match chart.child_given(shape, c) {
                        Some(given) => given,
                        None => {
                            let found = self.child(shape, c, Some(chart))?;
                            let to = found.as_ref().map(|(to, _)| *to);
                            chart.set_child(shape, c, found)?;
                            to
                        }
                    };
                    if let Some(to) = child.filter(|to| seen.insert(*to)) {
                        next.push(to);
                    }
                }
            }
            level = next;
        }
        Ok(())
    }

    /// The splits of face f's exact tree under the node down path, given ahead: each split's four children, down to
    /// twice the path's depth (AHEAD_LEAST levels at least). What can't be worked out is left for the walk to ask
    /// for, if it ever does (and hear why then).
    fn nodes_ahead(&mut self, chart: &Smooth, f: usize, path: &[u8]) {
        let deepest = (2 * path.len()).max(path.len() + AHEAD_LEAST);
        let mut splits = vec![path.to_vec()];
        while let Some(at) = splits.pop() {
            if at.len() >= deepest || chart.exact_split(f, &at) != Some(true) {
                continue;
            }
            for c in 0..4u8 {
                let mut down = at.clone();
                down.push(c);
                if chart.exact_split(f, &down).is_none() {
                    let Ok((leaf, corner)) = self.at_node(f, &down) else { continue };
                    if chart.set_node(f, &down, leaf, corner).is_err() {
                        continue;
                    }
                }
                splits.push(down);
            }
        }
    }
}

/// How many levels of a face's exact tree are given ahead of the node a walk asked for, at least
const AHEAD_LEAST: usize = 4;
/// How many levels of shapes below the roots' are given ahead at most: past the deepest a float walk goes (60)
const MOST_SHAPE_LEVELS: usize = 64;

/// How far off an extraordinary corner a normal is taken, as a share of the face: at a corner of fewer faces than
/// regular (or on a rim), where the derivatives go to 0; and at one of more, where they grow and the faces' normals
/// close in slowly
const CORNER_NUDGE: f64 = 1.0 / 1024.0;
const CROWDED_NUDGE: f64 = 1.0 / 16_777_216.0;

/// The affine map from a face's parameters to those of the face beyond its side k (corners p, in its loop's order),
/// whose side j that is (its corners g): (L, a 2 x 2; t), q = L p + t. The two joined as the regular lattice joins
/// them: a quad's neighbor the square beside it, a triangle's the triangle completing a parallelogram.
pub fn side_map(p: &[(f64, f64)], k: usize, g: &[(f64, f64)], j: usize) -> ([[f64; 2]; 2], [f64; 2]) {
    let (m, n) = (p.len(), g.len());
    let (a, b) = (p[k], p[(k + 1) % m]);
    let out = if m == 4 {
        let before = p[(k + m - 1) % m];
        (a.0 - before.0, a.1 - before.1)
    } else {
        let across = p[(k + 2) % m];
        ((a.0 + b.0) * 0.5 - across.0, (a.1 + b.1) * 0.5 - across.1)
    };
    let far = if n == 4 { (a.0 + out.0, a.1 + out.1) } else { ((a.0 + b.0) * 0.5 + out.0, (a.1 + b.1) * 0.5 + out.1) };
    // Columns: the side back (a - b) and out to the far corner (far - b), here; their images there
    let (f00, f10, f01, f11) = (a.0 - b.0, a.1 - b.1, far.0 - b.0, far.1 - b.1);
    let (g0, g1, g2) = (g[j], g[(j + 1) % n], g[(j + 2) % n]);
    let (h00, h10, h01, h11) = (g1.0 - g0.0, g1.1 - g0.1, g2.0 - g0.0, g2.1 - g0.1);
    let det = f00 * f11 - f01 * f10;
    let (i00, i01, i10, i11) = (f11 / det, -f01 / det, -f10 / det, f00 / det);
    let l = [[h00 * i00 + h01 * i10, h00 * i01 + h01 * i11], [h10 * i00 + h11 * i10, h10 * i01 + h11 * i11]];
    let t = [g0.0 - l[0][0] * b.0 - l[0][1] * b.1, g0.1 - l[1][0] * b.0 - l[1][1] * b.1];
    (l, t)
}

impl Supplier {
    /// The mesh's smooth chart, for points in floats and exactly: every face's kind, the regular ones' patches, the
    /// sides' table, the scheme's patch and where normals are taken by extraordinary corners; its trees empty, what
    /// they ask for given as they ask (give())
    pub fn chart(&self) -> Result<Smooth, Stop> {
        let faces = self.loops.len();
        let n = self.order;
        let kinds: Vec<Kind> = self.loops.iter().map(|l| if l.len() == 4 { Kind::Quad } else { Kind::Triangle }).collect();
        // Each scheme's patch in floats, grown to the chart's order with zeros
        let floats = |patch: &SchemePatch, own: usize| -> Patch {
            let (m, d, controls) = patch;
            let mut grown = vec![0.0; n * n * controls];
            for a in 0..own {
                for b in 0..own {
                    for i in 0..*controls {
                        grown[(a * n + b) * controls + i] = m[(a * own + b) * controls + i].to_f64().value();
                    }
                }
            }
            Patch { m: grown, d: d.to_f64().value(), controls: *controls }
        };
        let quad = self.quad.as_ref().map(|p| floats(p, 4));
        let triangle = self.triangle.as_ref().map(|p| floats(p, 5));
        // A regular face's coefficients of u^a v^b
        let mut patches = vec![0.0; faces * n * n * 3];
        for (f, control) in self.controls.iter().enumerate() {
            let Some(control) = control else { continue };
            let Some(scheme) = (if kinds[f] == Kind::Quad { quad.as_ref() } else { triangle.as_ref() }) else { continue };
            for cell in 0..n * n {
                for k in 0..3 {
                    patches[(f * n * n + cell) * 3 + k] = (0..scheme.controls)
                        .map(|i| scheme.m[cell * scheme.controls + i] / scheme.d * self.positions[control[i]][k])
                        .sum();
                }
            }
        }
        // Each face's sides as half-planes of its parameters, the face beyond each, which side of its that is, and
        // the map to its parameters
        let mut place: HashMap<(usize, usize), (usize, usize)> = HashMap::new();
        for (f, face) in self.loops.iter().enumerate() {
            for k in 0..face.len() {
                place.insert((face[k], face[(k + 1) % face.len()]), (f, k));
            }
        }
        let mut sides = Sides {
            normal: vec![[[0.0; 2]; 4]; faces],
            point: vec![[[0.0; 2]; 4]; faces],
            beyond: vec![[-1; 4]; faces],
            map: vec![[[[0.0; 3]; 2]; 4]; faces],
            beyond_side: vec![[-1; 4]; faces],
        };
        for (f, face) in self.loops.iter().enumerate() {
            let (corners, m) = (kinds[f].corners(), face.len());
            for k in 0..m {
                let (a, b) = (corners[k], corners[(k + 1) % m]);
                sides.normal[f][k] = [b.1 - a.1, a.0 - b.0];
                sides.point[f][k] = [a.0, a.1];
                let Some(&(g, j)) = place.get(&(face[(k + 1) % m], face[k])) else { continue };
                let (l, t) = side_map(corners, k, kinds[g].corners(), j);
                (sides.beyond[f][k], sides.beyond_side[f][k]) = (g as i64, j as i64);
                sides.map[f][k] = [[l[0][0], l[0][1], t[0]], [l[1][0], l[1][1], t[1]]];
            }
        }
        let regular = self.controls.iter().map(|c| c.is_some()).collect();
        let mut chart = Smooth::new(n, self.border(), kinds.clone(), regular, patches, sides, quad, triangle)?;
        // Where normals are taken by extraordinary corners: each face's corners' places (a triangle's last twice),
        // its middle, and how far off each corner (0: a regular one for its kind, among faces of its kind only)
        let rim: BTreeSet<usize> = self.boundary.iter().flat_map(|e| [e.0, e.1]).collect();
        let mut off = OffCorners { corner: Vec::new(), middle: Vec::new(), nudge: Vec::new() };
        for (f, face) in self.loops.iter().enumerate() {
            let (corners, m) = (kinds[f].corners(), face.len());
            let regular_valence = if m == 4 { 4 } else { 6 };
            let middle = kinds[f].middle();
            let (mut corner, mut nudge) = ([[0.0; 2]; 4], [0.0; 4]);
            for k in 0..4 {
                let at = corners[k.min(m - 1)];
                corner[k] = [at.0, at.1];
            }
            for (k, x) in face.iter().enumerate() {
                let on_rim = rim.contains(x);
                let same_kind = self.faces_of[*x].iter().all(|g| self.loops[*g].len() == m);
                nudge[k] = if self.valence[*x] == regular_valence && !on_rim && same_kind {
                    0.0
                } else if self.valence[*x] > regular_valence && !on_rim {
                    CROWDED_NUDGE
                } else {
                    CORNER_NUDGE
                };
            }
            off.corner.push(corner);
            off.middle.push([middle.0, middle.1]);
            off.nudge.push(nudge);
        }
        chart.off_corners = Some(off);
        Ok(chart)
    }
}

fn three(point: Vec<RBig>) -> [RBig; 3] {
    let mut point = point.into_iter();
    [point.next().unwrap_or(RBig::ZERO), point.next().unwrap_or(RBig::ZERO), point.next().unwrap_or(RBig::ZERO)]
}
