//! A square or triangle map's cells near a point, at one of its levels (the add-on's surface_cells.tiles()): face by
//! face from the one below the point, each face's root (the level's lattice point nearest where the walk came in)
//! placed exactly from the world's anchor, the grid of its cells within reach (the mesh's face grid), then on to the
//! faces across the sides its kept cells reach. A cells floor build's own walk, its last big piece in Python (some
//! three tenths of it).

use std::collections::VecDeque;

use dashu::integer::IBig;

use crate::below::World;
use crate::chart::{Chart, V3};
use crate::mesh::Mesh;
use crate::smooth::Stop;

/// A cell's kind: a quad face's square cell, or a triangle face's cell pointing out (its corner 0 the square cell's)
/// or back (its corner 0 the square cell's (I + 1, J)); the add-on's SQUARE, UP and DOWN.
pub const SQUARE: i8 = 0;
pub const UP: i8 = 1;
pub const DOWN: i8 = 2;

/// A face the walk went through: its root (I, J) of the level, and the root's place (map units from the anchor's
/// point, not from the walk's center)
#[derive(Debug, Clone)]
pub struct Root {
    pub face: usize,
    pub i: IBig,
    pub j: IBig,
    pub place: V3,
}

/// The cells found: each one's face, kind and offsets from its face's root (I, J steps), in the walk's order (face by
/// face as it went, a face's cells as its grid has them), and every face's root in the order the walk went through them
#[derive(Debug, Clone, Default)]
pub struct Cells {
    pub face: Vec<i64>,
    pub kind: Vec<i8>,
    pub coef: Vec<[i64; 2]>,
    pub roots: Vec<Root>,
}

fn norm(x: V3) -> f64 {
    (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]).sqrt()
}

fn whole(x: i64) -> IBig {
    IBig::from(x)
}

/// What the walk is asked: the level (m cells across a face of the mesh; scale map units its own unit), the point it's
/// round (center, map units from the anchor's point) and how far (window, map units), the most steps a face's grid may
/// reach (cap), and where it starts: the face below the center and the point of the level nearest it there
pub struct Ask<'a> {
    pub m: &'a IBig,
    pub scale: f64,
    pub center: V3,
    pub window: f64,
    pub cap: i64,
    pub start: (usize, IBig, IBig),
}

/// The level's cells within the window of the center (the add-on's surface_cells.tiles()): their middles no further
/// than their radius past it.
pub fn cells(mesh: &Mesh, chart: &Chart, world: &World, ask: &Ask) -> Result<Cells, Stop> {
    if chart.len() != mesh.len() {
        return Err(Stop::Bad(format!("a chart of {} faces for a mesh of {}", chart.len(), mesh.len())));
    }
    let m = ask.m;
    if *m <= IBig::ZERO {
        return Err(Stop::Bad("a level of no cells".into()));
    }
    let mut out = Cells::default();
    let mut done = vec![false; mesh.len()];
    let mut queue: VecDeque<(usize, IBig, IBig)> = VecDeque::from([ask.start.clone()]);
    while let Some((f, ir, jr)) = queue.pop_front() {
        if f >= mesh.len() {
            return Err(Stop::Bad(format!("face {f} of {}", mesh.len())));
        }
        if done[f] {
            continue;
        }
        done[f] = true;
        let k = mesh.sides(f);
        let units = world.offset_at(chart, f, &ir, &jr, m)?;
        let place = [world.rho * units[0], world.rho * units[1], world.rho * units[2]];
        out.roots.push(Root { face: f, i: ir.clone(), j: jr.clone(), place });
        let reference = [place[0] - ask.center[0], place[1] - ask.center[1], place[2] - ask.center[2]];
        if !reference.iter().all(|x| x.is_finite()) {
            continue;
        }
        let grid = mesh.face_grid(chart, f, &ir, &jr, m, reference, ask.window, ask.cap, ask.scale)?;
        let (rows, width) = (grid.rows(), grid.width());
        if rows < 2 || width < 2 {
            continue;
        }
        let (di0, dj0) = (grid.di.0, grid.dj.0);
        let place_at = |x: usize, y: usize| grid.places[x * width + y];
        let offset_at = |x: usize, y: usize| [di0 + x as i64, dj0 + y as i64];
        // The face's cells as its grid has them: a quad's row by row; a triangle's pointing out, then pointing back
        // (each corner's grid point, in the cell's order)
        let mut found: Vec<(i8, [usize; 4], usize)> = Vec::new();
        if k == 4 {
            for x in 0..rows - 1 {
                for y in 0..width - 1 {
                    found.push((SQUARE, [x * width + y, (x + 1) * width + y, (x + 1) * width + y + 1, x * width + y + 1], 4));
                }
            }
        } else {
            let total = |x: usize, y: usize| (di0 + x as i64 + dj0 + y as i64) as f64;
            for x in 0..rows - 1 {
                for y in 0..width - 1 {
                    if total(x, y) + 1.0 <= grid.rem {
                        found.push((UP, [x * width + y, (x + 1) * width + y, x * width + y + 1, 0], 3));
                    }
                }
            }
            for x in 0..rows - 1 {
                for y in 0..width - 1 {
                    if total(x, y) + 2.0 <= grid.rem {
                        found.push((DOWN, [(x + 1) * width + y, (x + 1) * width + y + 1, x * width + y + 1, 0], 3));
                    }
                }
            }
        }
        // Kept: those whose middle is no further than their radius past the window (a NaN place keeps nothing)
        let mut kept: Vec<[i64; 2]> = Vec::new();
        for &(kind, corners, count) in &found {
            let points: Vec<V3> = corners[..count].iter().map(|&q| place_at(q / width, q % width)).collect();
            let mut middle = [0.0; 3];
            for p in &points {
                for c in 0..3 {
                    middle[c] += p[c];
                }
            }
            let middle = middle.map(|x| x / count as f64);
            let radius = points
                .iter()
                .map(|p| norm([p[0] - middle[0], p[1] - middle[1], p[2] - middle[2]]))
                .fold(f64::NEG_INFINITY, |a, b| if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) });
            // (Not "> window": a NaN distance keeps nothing, as numpy's comparison does)
            #[allow(clippy::neg_cmp_op_on_partial_ord)]
            if !(norm(middle) - radius <= ask.window) {
                continue;
            }
            // The cell's own place: its square cell's corner (a back-pointing one's corner 0 is (I + 1, J))
            let first = offset_at(corners[0] / width, corners[0] % width);
            let cell = if kind == DOWN { [first[0] - 1, first[1]] } else { first };
            out.face.push(f as i64);
            out.kind.push(kind);
            out.coef.push(cell);
            for &q in &corners[..count] {
                kept.push(offset_at(q / width, q % width));
            }
        }
        if kept.is_empty() {
            continue;
        }
        // The faces across the sides its kept cells reach (their corners on that side): a side as which offset (None:
        // I + J, a triangle's long side) and where it is along that
        let sides: Vec<(Option<usize>, IBig)> = if k == 4 {
            vec![(Some(1), -jr.clone()), (Some(0), m - &ir), (Some(1), m - &jr), (Some(0), -ir.clone())]
        } else {
            vec![(Some(1), -jr.clone()), (None, m - &ir - &jr), (Some(0), -ir.clone())]
        };
        for (s, (axis, at)) in sides.into_iter().enumerate() {
            let reach = whole(grid.steps) + IBig::ONE;
            let beyond = if at < IBig::ZERO { -at.clone() } else { at.clone() };
            if beyond > reach {
                continue;
            }
            let Some(g) = mesh.across(f, s) else { continue };
            if done[g] {
                continue;
            }
            let at = i64::try_from(&at).map_err(|_| Stop::Bad("a side past int64 within reach".into()))?;
            let along = |o: &[i64; 2]| match axis {
                None => o[0] + o[1],
                Some(a) => o[a],
            };
            let Some(o) = kept.iter().find(|o| along(o) == at) else { continue };
            let (i, j) = (&ir + whole(o[0]), &jr + whole(o[1]));
            if let Some((ig, jg)) = mesh.param_in(&mesh.key(f, &i, &j, m), m, g) {
                queue.push_back((g, ig, jg));
            }
        }
    }
    Ok(out)
}
