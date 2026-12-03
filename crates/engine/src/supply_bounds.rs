//! A smooth chart's faces' bounds and search patches, from the mesh itself: the last of what a smooth map's file took
//! from the add-on's subdivision.SubdivisionChart. For each face: a ball round it (balls()), how far a step of 1 in
//! u or v moves its point at least and at most (sigma_bounds()), how much it bends at most (bend_norms()), and a
//! polynomial standing in for it in the search for the face below a far point (search_patches()).
//!
//! A regular face's are its own patch's: sampled on a grid, give or take what its derivatives' bounds allow between
//! the grid's points. An irregular face has no polynomial: its points and derivatives are the chart's (its trees
//! walked, given what they ask for by the supplier), sampled a little in from its corners, where its derivatives in
//! its own (u, v) are 0 or unbounded; so its bounds are estimates, half again either way.
//!
//! The grids, insets and margins are the add-on's, number for number: a map flown from its mesh alone walks and
//! searches as one flown from the add-on's export.

use crate::chart::V3;
use crate::patch;
use crate::smooth::{COARSE_DEPTH, Kind, Smooth, Stop};
use crate::supply::Supplier;
use std::collections::BTreeSet;

/// How many points a side of the grid the bounds are sampled on
pub const SIGMA_GRID: usize = 9;
/// How far in from its sides an irregular face is sampled, as a share of the face: by a border between quads and
/// triangles (or an open edge) further in, and on fewer points (BORDER_GRID a side), since its pieces along the
/// border are never regular and every sample nearer it walks its tree deeper
const INSET: f64 = 1.0 / 64.0;
const BORDER_INSET: f64 = 1.0 / 16.0;
const BORDER_GRID: usize = SIGMA_GRID / 2 + 1;
/// An irregular face's bounds are its samples' least and most, this much less and more
const LESS: f64 = 0.5;
const MORE: f64 = 1.5;
/// How many times a tree may ask for something before an evaluation is given up (a face's samples ask for a few
/// dozen shapes; a chart that isn't this supplier's could ask forever)
const MOST_GIVES: usize = 1 << 20;

/// What a map's file held for each face of a smooth chart, made from the mesh
#[derive(Debug, Clone)]
pub struct Bounds {
    /// The search patches (order x order x 3 a face) and their order
    pub order: usize,
    pub search: Vec<f64>,
    pub sigma_lo: Vec<f64>,
    pub sigma_hi: Vec<f64>,
    pub bend: Vec<f64>,
    pub middle: Vec<V3>,
    pub radius: Vec<f64>,
}

/// A grid's point of the unit square onto a face, inset from its sides: a quad's clamped, a triangle's square
/// folded onto it (its side v = 1 to the corner there)
fn sample(kind: Kind, u: f64, v: f64, inset: f64) -> (f64, f64) {
    match kind {
        Kind::Quad => (u.max(inset).min(1.0 - inset), v.max(inset).min(1.0 - inset)),
        Kind::Triangle => (inset + (1.0 - 3.0 * inset) * u * (1.0 - v), inset + (1.0 - 3.0 * inset) * v),
    }
}

/// The grid's points over a regular face: SIGMA_GRID a side, out to its sides
fn grid(kind: Kind) -> (Vec<f64>, Vec<f64>) {
    let last = (SIGMA_GRID - 1) as f64;
    (0..SIGMA_GRID * SIGMA_GRID).map(|g| sample(kind, (g / SIGMA_GRID) as f64 / last, (g % SIGMA_GRID) as f64 / last, 0.0)).unzip()
}

/// An irregular face's samples: as many as the grid has (by a border the coarser grid's, gone round again: a point
/// then counts three or four times in a fit, as in the add-on's)
fn inner(kind: Kind, border: bool) -> (Vec<f64>, Vec<f64>) {
    let (side, inset) = if border { (BORDER_GRID, BORDER_INSET) } else { (SIGMA_GRID, INSET) };
    let last = (side - 1) as f64;
    (0..SIGMA_GRID * SIGMA_GRID)
        .map(|g| {
            let g = g % (side * side);
            sample(kind, (g / side) as f64 / last, (g % side) as f64 / last, inset)
        })
        .unzip()
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn length(a: &[f64]) -> f64 {
    dot(a, a).sqrt()
}

/// The Jacobian's singular values at each point (ju, jv: its columns, three numbers a point): the least of the
/// small ones and the most of the big ones
fn stretch(ju: &[f64], jv: &[f64]) -> (f64, f64) {
    let (mut least, mut most) = (f64::INFINITY, 0.0f64);
    for (du, dv) in ju.chunks_exact(3).zip(jv.chunks_exact(3)) {
        let (a, b, c) = (dot(du, du), dot(du, dv), dot(dv, dv));
        let (mean, gap) = ((a + c) / 2.0, (((a - c) / 2.0).powi(2) + b * b).sqrt());
        least = least.min((mean - gap).max(0.0).sqrt());
        most = most.max((mean + gap).sqrt());
    }
    (least, most)
}

/// A patch's bound on |d^(a+b) S / du^a dv^b| over its face: its derivative's coefficients' lengths summed (u^i v^j
/// is at most 1 on the face)
fn bound(patch: &[f64], n: usize, da: usize, db: usize) -> f64 {
    let falling = |k: usize, d: usize| -> f64 { (0..d).map(|i| (k - i) as f64).product() };
    let mut total = 0.0;
    for i in da..n {
        for j in db..n {
            total += falling(i, da) * falling(j, db) * length(&patch[(i * n + j) * 3..(i * n + j) * 3 + 3]);
        }
    }
    total
}

/// A regular face's second derivatives' bounds: (along u, mixed, along v)
fn seconds(patch: &[f64], n: usize) -> (f64, f64, f64) {
    (bound(patch, n, 2, 0), bound(patch, n, 1, 1), bound(patch, n, 0, 2))
}

/// What a regular face's Jacobian can change between the grid's points: its second derivatives' bounds times the
/// way from a point to the nearest of the grid's
fn slack(patch: &[f64], n: usize) -> f64 {
    let (uu, uv, vv) = seconds(patch, n);
    (uu.max(vv) + uv) * 0.5f64.sqrt() / (SIGMA_GRID - 1) as f64
}

/// A regular face's (sigma_lo, sigma_hi): its Jacobian's singular values on the grid, give or take the slack. A
/// rigorous bound, unless its bend between the grid's points outweighs its least stretch: then it would be 0, which
/// says nothing (a level's reach in cells came out infinite), and it takes an irregular face's estimate.
fn regular_sigma(patch: &[f64], n: usize, kind: Kind) -> Result<(f64, f64), Stop> {
    let (u, v) = grid(kind);
    let wrong = |e: patch::BadShape| Stop::Bad(e.0);
    let ju = patch::values(patch, n, &u, &v, 1, 0).map_err(wrong)?;
    let jv = patch::values(patch, n, &u, &v, 0, 1).map_err(wrong)?;
    let (least, most) = stretch(&ju, &jv);
    let slack = slack(patch, n);
    let rigorous = least - slack;
    Ok((if rigorous > 0.0 { rigorous } else { LESS * least }, most + slack))
}

/// The least-squares solution of A x = b, for b's three coordinates at once (a: rows x columns, row after row; one
/// of b for each row): A's columns made upper triangular by Householder reflections, as stable as the add-on's way
/// by A's singular values (the normal equations would square the monomials' condition and lose twice the digits).
/// None where A's columns aren't independent to rounding.
fn least_squares(mut a: Vec<f64>, rows: usize, columns: usize, mut b: Vec<V3>) -> Option<Vec<V3>> {
    if rows < columns || a.len() != rows * columns || b.len() != rows {
        return None;
    }
    let mut w = vec![0.0; rows];
    for k in 0..columns {
        // The reflection that takes column k, from the diagonal down, onto its first entry
        let norm = (k..rows).map(|i| a[i * columns + k] * a[i * columns + k]).sum::<f64>().sqrt();
        let to = if a[k * columns + k] > 0.0 { -norm } else { norm };
        for i in k..rows {
            w[i] = a[i * columns + k];
        }
        w[k] -= to;
        let size: f64 = (k..rows).map(|i| w[i] * w[i]).sum();
        if size == 0.0 || !size.is_finite() {
            return None;
        }
        for j in k..columns {
            let share = 2.0 * (k..rows).map(|i| w[i] * a[i * columns + j]).sum::<f64>() / size;
            for i in k..rows {
                a[i * columns + j] -= share * w[i];
            }
        }
        for c in 0..3 {
            let share = 2.0 * (k..rows).map(|i| w[i] * b[i][c]).sum::<f64>() / size;
            for i in k..rows {
                b[i][c] -= share * w[i];
            }
        }
    }
    let diagonal = |k: usize| a[k * columns + k].abs();
    let most = (0..columns).map(diagonal).fold(0.0, f64::max);
    if (0..columns).any(|k| diagonal(k) <= f64::EPSILON * rows as f64 * most) {
        return None;
    }
    let mut x = vec![[0.0; 3]; columns];
    for k in (0..columns).rev() {
        for c in 0..3 {
            let rest: f64 = (k + 1..columns).map(|j| a[k * columns + j] * x[j][c]).sum();
            x[k][c] = (b[k][c] - rest) / a[k * columns + k];
        }
    }
    Some(x)
}

impl Supplier {
    /// Whether the chart is one of this mesh's, as far as its sizes tell
    fn fits(&self, chart: &Smooth) -> Result<(), Stop> {
        let n = chart.order;
        if chart.len() != self.loops.len() || chart.regular.len() != self.loops.len() || chart.patches.len() != self.loops.len() * n * n * 3 {
            return Err(Stop::Bad("a chart of another mesh than its supplier's".into()));
        }
        Ok(())
    }

    /// Irregular face f's points or derivatives (each of wanted's) at its samples, the chart's trees given what
    /// they ask for. At the depth the add-on's chart samples its bounds at (by a border, where every level is a
    /// split; elsewhere the chart walks as deep as floats go whatever it's told).
    fn sampled(&mut self, chart: &Smooth, f: usize, wanted: &[(usize, usize)]) -> Result<Vec<Vec<f64>>, Stop> {
        let (u, v) = inner(chart.kinds[f], chart.border);
        let faces = vec![f as i64; u.len()];
        for _ in 0..MOST_GIVES {
            match chart.evaluate(&faces, &u, &v, wanted, Some(COARSE_DEPTH)) {
                Err(Stop::Need(need)) => self.give(chart, &need)?,
                other => return other,
            }
        }
        Err(Stop::Bad(format!("face {f}: its tree never has all it asks for")))
    }

    /// Every face's polynomial for the search for the face below a far point (order x order x 3 a face, the
    /// chart's order): a regular face's own, an irregular one's fitted to its points at its samples (least squares
    /// over its kind's monomials: a quad's bicubic ones, a triangle's quartic), good to some 1e-3 of the face. The
    /// search's Newton steps over some 40 faces would walk their trees every tick otherwise.
    pub fn search_patches(&mut self, chart: &Smooth) -> Result<Vec<f64>, Stop> {
        self.fits(chart)?;
        let n = chart.order;
        let mut search = chart.patches.clone();
        for f in 0..self.loops.len() {
            if chart.regular[f] {
                continue;
            }
            let kind = chart.kinds[f];
            let terms: Vec<(usize, usize)> = match kind {
                Kind::Quad => (0..4.min(n)).flat_map(|a| (0..4.min(n)).map(move |b| (a, b))).collect(),
                Kind::Triangle => (0..n).flat_map(|a| (0..n).map(move |b| (a, b))).filter(|(a, b)| a + b <= 4).collect(),
            };
            let (u, v) = inner(kind, chart.border);
            let points = self.sampled(chart, f, &[(0, 0)])?.swap_remove(0);
            let rows: Vec<f64> = u.iter().zip(&v).flat_map(|(u, v)| terms.iter().map(move |(a, b)| u.powi(*a as i32) * v.powi(*b as i32))).collect();
            let targets: Vec<V3> = points.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
            let fit = least_squares(rows, u.len(), terms.len(), targets)
                .ok_or_else(|| Stop::Bad(format!("face {f}: its samples don't settle a polynomial")))?;
            search[f * n * n * 3..(f + 1) * n * n * 3].fill(0.0);
            for ((a, b), row) in terms.iter().zip(&fit) {
                let at = (f * n * n + a * n + b) * 3;
                search[at..at + 3].copy_from_slice(row);
            }
        }
        Ok(search)
    }

    /// How far a step of 1 in u or v moves each face's point, at least and at most (sigma_lo, sigma_hi): the
    /// Jacobian's singular values on a grid over the face. A regular face's give or take what its second
    /// derivatives allow between the grid's points; an irregular one's sampled a little in from its corners, half
    /// again either way.
    pub fn sigma_bounds(&mut self, chart: &Smooth) -> Result<(Vec<f64>, Vec<f64>), Stop> {
        self.fits(chart)?;
        let n = chart.order;
        let (mut low, mut high) = (Vec::with_capacity(self.loops.len()), Vec::with_capacity(self.loops.len()));
        for f in 0..self.loops.len() {
            let (lo, hi) = if chart.regular[f] {
                regular_sigma(&chart.patches[f * n * n * 3..(f + 1) * n * n * 3], n, chart.kinds[f])?
            } else {
                let found = self.sampled(chart, f, &[(1, 0), (0, 1)])?;
                let (least, most) = stretch(&found[0], &found[1]);
                (LESS * least, MORE * most)
            };
            low.push(lo);
            high.push(hi);
        }
        Ok((low, high))
    }

    /// How much each face bends at most: the longest of its second derivatives (along u, along v and mixed). A
    /// regular face's bound, over it; an irregular one's sampled away from its corners, half again.
    pub fn bend_norms(&mut self, chart: &Smooth) -> Result<Vec<f64>, Stop> {
        self.fits(chart)?;
        let n = chart.order;
        let mut bend = Vec::with_capacity(self.loops.len());
        for f in 0..self.loops.len() {
            bend.push(if chart.regular[f] {
                let (uu, uv, vv) = seconds(&chart.patches[f * n * n * 3..(f + 1) * n * n * 3], n);
                uu.max(vv).max(uv)
            } else {
                let found = self.sampled(chart, f, &[(1, 1), (2, 0), (0, 2)])?;
                MORE * found.iter().flat_map(|d| d.chunks_exact(3).map(length)).fold(0.0, f64::max)
            });
        }
        Ok(bend)
    }

    /// A ball round each face (middles, radii). A regular face's from its own points on the grid, and the most a
    /// point between them can be from one (a step's way times sigma_hi): its control points' hull spans the faces
    /// round it too, three times as wide, and a search's Newton steps then went over four times the faces it needs to. An
    /// irregular face's round the vertices of its faces within one ring: its children's control points all lie in
    /// their hull.
    pub fn balls(&self, chart: &Smooth) -> Result<(Vec<V3>, Vec<f64>), Stop> {
        self.fits(chart)?;
        let n = chart.order;
        let (mut middles, mut radii) = (Vec::with_capacity(self.loops.len()), Vec::with_capacity(self.loops.len()));
        let ball = |points: &[V3], more: f64| -> (V3, f64) {
            let mut middle = [0.0; 3];
            for p in points {
                for k in 0..3 {
                    middle[k] += p[k];
                }
            }
            let middle = middle.map(|x| x / points.len().max(1) as f64);
            let reach = points.iter().map(|p| length(&[p[0] - middle[0], p[1] - middle[1], p[2] - middle[2]])).fold(0.0, f64::max);
            (middle, reach + more)
        };
        for (f, face) in self.loops.iter().enumerate() {
            let (middle, radius) = if chart.regular[f] {
                let patch = &chart.patches[f * n * n * 3..(f + 1) * n * n * 3];
                let (u, v) = grid(chart.kinds[f]);
                let points = patch::values(patch, n, &u, &v, 0, 0).map_err(|e| Stop::Bad(e.0))?;
                let points: Vec<V3> = points.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
                let (_, sigma_hi) = regular_sigma(patch, n, chart.kinds[f])?;
                ball(&points, sigma_hi * 2.0f64.sqrt() / (SIGMA_GRID - 1) as f64)
            } else {
                let ring: BTreeSet<usize> =
                    face.iter().flat_map(|c| self.faces_of[*c].iter()).flat_map(|g| self.loops[*g].iter().copied()).collect();
                let points: Vec<V3> = ring.iter().map(|x| self.positions[*x]).collect();
                ball(&points, 0.0)
            };
            middles.push(middle);
            radii.push(radius);
        }
        Ok((middles, radii))
    }

    /// All of the above at once: what a map's file held for a smooth chart's faces
    pub fn bounds(&mut self, chart: &Smooth) -> Result<Bounds, Stop> {
        let search = self.search_patches(chart)?;
        let (sigma_lo, sigma_hi) = self.sigma_bounds(chart)?;
        let bend = self.bend_norms(chart)?;
        let (middle, radius) = self.balls(chart)?;
        Ok(Bounds { order: chart.order, search, sigma_lo, sigma_hi, bend, middle, radius })
    }
}
