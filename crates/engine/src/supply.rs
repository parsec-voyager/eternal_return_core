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
//! All quads (Catmull-Clark) or all triangles (Loop with Warren's weights), closed or with open edges; quads and
//! triangles together (Stam and Loop's) aren't here yet.

use crate::chart::V3;
use crate::smooth::{Need, Smooth, Stop};
use crate::subdivide::{LocalMesh, SchemePatch, Shape, ShapeKey, catmull_clark_patch, loop_patch};
use dashu::integer::IBig;
use dashu::rational::RBig;
use std::collections::{BTreeSet, HashMap};

/// A node of a face's exact tree: the faces round it as a mesh of their own, and its face there
type Node = (LocalMesh<IBig>, usize);
/// A node's split: the finer mesh, and each face's children there
type Split = (LocalMesh<IBig>, Vec<[Option<usize>; 4]>);

pub struct Supplier {
    /// How many sides the mesh's faces have (4 or 3), and its scheme's regular valence and patch
    pub sides: usize,
    pub order: usize,
    patch: SchemePatch,
    loops: Vec<Vec<usize>>,
    positions: Vec<V3>,
    valence: Vec<usize>,
    faces_of: Vec<Vec<usize>>,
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
        let sides = loops.first().map_or(0, |l| l.len());
        if !(sides == 3 || sides == 4) || loops.iter().any(|l| l.len() != sides) {
            return Err("a smooth chart here needs faces all of four sides or all of three".into());
        }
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
                let y = face[(s + 1) % sides];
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
        let patch = if sides == 4 { catmull_clark_patch() } else { loop_patch().ok_or("the Loop patch can't be worked out")? };
        let order = if sides == 4 { 4 } else { 5 };
        let mut supplier = Supplier {
            sides,
            order,
            patch,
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

    /// Whether any edge is open: then no piece along the boundary is ever regular (the chart's border)
    pub fn border(&self) -> bool {
        !self.boundary.is_empty()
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
        let regular = (0..self.sides).map(|corner| unit.kind_regular(corner)).collect();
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
    fn patch_ints(&self, points: &[&Vec<IBig>], scale: &IBig) -> (IBig, Vec<IBig>) {
        let (m, d, controls) = &self.patch;
        let n = self.order;
        let mut out = Vec::with_capacity(n * n * 3);
        for cell in 0..n * n {
            for k in 0..3 {
                let mut sum = IBig::ZERO;
                for i in 0..*controls {
                    let weight = &m[cell * controls + i];
                    if *weight != IBig::ZERO {
                        sum += weight * &points[i][k];
                    }
                }
                out.push(sum);
            }
        }
        (d * scale, out)
    }

    /// Regular face f's patch exactly: whole numbers over D 2^E
    pub fn patch(&self, f: usize) -> Result<(IBig, Vec<IBig>), Stop> {
        let control = self.controls.get(f).and_then(|c| c.as_ref()).ok_or_else(|| Stop::Bad(format!("face {f} isn't regular")))?;
        let points: Vec<&Vec<IBig>> = control.iter().map(|x| &self.ints[*x]).collect();
        Ok(self.patch_ints(&points, &(IBig::ONE << self.e)))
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
        let regular = if self.sides == 4 { 4 } else { 6 };
        let (mesh, t) = self.node(f, path)?.clone();
        if let Some(control) = mesh.control(t) {
            let points: Vec<&Vec<IBig>> = control.iter().map(|x| &mesh.points[x]).collect();
            return Ok((Some(self.patch_ints(&points, &mesh.scale)), None));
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
}

fn three(point: Vec<RBig>) -> [RBig; 3] {
    let mut point = point.into_iter();
    [point.next().unwrap_or(RBig::ZERO), point.next().unwrap_or(RBig::ZERO), point.next().unwrap_or(RBig::ZERO)]
}
