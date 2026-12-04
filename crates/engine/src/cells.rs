//! A square or triangle map's cells near a point, at one of its levels (the add-on's surface_cells.tiles()): face by
//! face from the one below the point, each face's root (the level's lattice point nearest where the walk came in)
//! placed exactly from the world's anchor, the grid of its cells within reach (the mesh's face grid), then on to the
//! faces across the sides its kept cells reach. A cells floor build's own walk, its last big piece in Python (some
//! three tenths of it).

use std::collections::{BTreeSet, VecDeque};

use dashu::integer::IBig;

use crate::below::World;
use crate::chart::{Chart, V3};
use crate::mesh::Mesh;
use crate::bars;
use crate::numbers::quotient;
use crate::smooth::Stop;
use crate::tiling::split_near_flat;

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

/// What a cells floor build is asked beyond its walk ([`Ask`], whose window is the build's reach, a coarse one's times
/// its box's corner): whether it's coarse, and how far from their root a coarse build's cells may be before their face
/// is re-rooted (the add-on's COARSE_COEF); each face's least and most stretch and its bend (the mesh's, a face each:
/// the cells' faces' sigma, sigma_hi and the chart's bend norms); the rule's tables, the level, the motif's bars, the
/// view and measures as [`bars::level_bars`] takes them; and where bars too big for their distance are cut near (the
/// camera, else the point below), the cut's tile (map units) and ratio ([`split_near_flat`]).
pub struct FloorAsk<'a> {
    pub coarse: bool,
    pub coarse_coef: i64,
    pub sigma: &'a [f64],
    pub sigma_hi: &'a [f64],
    pub twist: &'a [f64],
    pub tables: &'a bars::Tables<'a>,
    pub level: &'a bars::Level,
    pub outlined: &'a [bars::Bars<'a>],
    pub cores: Option<&'a [bars::Bars<'a>]>,
    pub view: &'a bars::View,
    pub measures: &'a bars::Measures,
    pub split_middle: V3,
    pub split_tile: f64,
    pub split_ratio: f64,
}

/// A cells floor build: its bars' corners from the view's center (map units, float32), how many each has and their
/// codes; the lift, whether any bar was cut into pieces and the code of a bar holding the view ([`bars::Plain`]'s);
/// whether any of its cells is on a face that bends; and the cells [`bars::level_bars`] left (for the host to build
/// the level its own way: none, as it is).
pub struct Floor {
    pub corners: Vec<f32>,
    pub sizes: Vec<i64>,
    pub codes: Vec<i8>,
    pub lift: f64,
    pub split: bool,
    pub cover: Option<i8>,
    pub bends: bool,
    pub left: Vec<usize>,
}

/// A cells floor level built, all in one (the add-on's built_from_cells(): surface_cells.tiles(), then built_level()):
/// its cells walked ([`cells`]), a coarse build's faces whose cells are coarse_coef steps or more from their root
/// re-rooted at their cell nearest their cells' mean (Level.reroot(): placed exactly again), each cell's face's root's
/// place and (u, v) gathered, its bars ([`bars::level_bars`]), and those too big for their distance cut near the
/// camera ([`split_near_flat`]).
pub fn floor(mesh: &Mesh, chart: &Chart, world: &World, ask: &Ask, floor: &FloorAsk) -> Result<Floor, Stop> {
    let faces = mesh.len();
    if floor.sigma.len() != faces || floor.sigma_hi.len() != faces || floor.twist.len() != faces {
        return Err(Stop::Bad(format!("a face's stretch and bend for each of the mesh's {faces} faces")));
    }
    let found = cells(mesh, chart, world, ask)?;
    let n = found.face.len();
    let mut coef = found.coef;
    // Each face's root as the walk placed it, those of faces with cells, in the walk's order
    let with_cells: BTreeSet<i64> = found.face.iter().copied().collect();
    let mut roots: Vec<Root> = found.roots.into_iter().filter(|root| with_cells.contains(&(root.face as i64))).collect();
    let far = |c: &[i64; 2]| c[0].abs().max(c[1].abs());
    if floor.coarse && coef.iter().map(far).max().is_some_and(|most| most > floor.coarse_coef) {
        for root in roots.iter_mut() {
            let rows: Vec<usize> = (0..n).filter(|&t| found.face[t] == root.face as i64).collect();
            if rows.iter().map(|&t| far(&coef[t])).max().is_none_or(|most| most < floor.coarse_coef) {
                continue;
            }
            // The cell nearest its cells' mean, the first of the nearest (their places are whole numbers: summed in
            // any order, the same)
            let (mut x, mut y) = (0.0f64, 0.0f64);
            for &t in &rows {
                (x, y) = (x + coef[t][0] as f64, y + coef[t][1] as f64);
            }
            let (mx, my) = (x / rows.len() as f64, y / rows.len() as f64);
            let (mut middle, mut nearest) = (rows[0], f64::INFINITY);
            for &t in &rows {
                let (dx, dy) = (coef[t][0] as f64 - mx, coef[t][1] as f64 - my);
                let distance = (dx * dx + dy * dy).sqrt();
                if distance < nearest {
                    (middle, nearest) = (t, distance);
                }
            }
            let shift = coef[middle];
            root.i += IBig::from(shift[0]);
            root.j += IBig::from(shift[1]);
            for &t in &rows {
                coef[t] = [coef[t][0] - shift[0], coef[t][1] - shift[1]];
            }
            let units = world.offset_at(chart, root.face, &root.i, &root.j, ask.m)?;
            root.place = [world.rho * units[0], world.rho * units[1], world.rho * units[2]];
        }
    }
    // Each cell's face's root: its place and (u, v), exactly I / m and J / m rounded once
    let mut placed = vec![None; faces];
    for root in &roots {
        placed[root.face] = Some((root.place, quotient(&root.i, ask.m), quotient(&root.j, ask.m)));
    }
    let (mut place, mut ur, mut vr) = (Vec::with_capacity(3 * n), Vec::with_capacity(n), Vec::with_capacity(n));
    let (mut sigma, mut sigma_hi, mut twist) = (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n));
    for &f in &found.face {
        let f = f as usize;
        let (p, u, v) = placed[f].ok_or_else(|| Stop::Bad(format!("cells on face {f}, which the walk gave no root")))?;
        place.extend_from_slice(&p);
        ur.push(u);
        vr.push(v);
        sigma.push(floor.sigma[f]);
        sigma_hi.push(floor.sigma_hi[f]);
        twist.push(floor.twist[f]);
    }
    let kind: Vec<i64> = found.kind.iter().map(|&k| k as i64).collect();
    let rel: Vec<f64> = coef.iter().flat_map(|c| [c[0] as f64, c[1] as f64]).collect();
    let (rot, mirror, ev_x, ev_y) = (vec![0i64; n], vec![0u8; n], vec![0.0; n], vec![1.0; n]);
    let tiles = bars::Tiles {
        face: &found.face, kind: &kind, rot: &rot, mirror: &mirror, rel: &rel, place: &place, ur: &ur, vr: &vr, ev_x: &ev_x,
        ev_y: &ev_y, sigma: &sigma, sigma_hi: &sigma_hi, twist: &twist, sides: None,
    };
    let ask = BarsAsk {
        tables: floor.tables,
        level: floor.level,
        outlined: floor.outlined,
        cores: floor.cores,
        view: floor.view,
        measures: floor.measures,
        split_middle: floor.split_middle,
        split_tile: floor.split_tile,
        split_ratio: floor.split_ratio,
    };
    bars_floor(chart, &tiles, &ask)
}

/// What a floor build's bars are made with once its tiles are found: [`bars::level_bars`]'s tables, level, motif bars,
/// view and measures, and where bars too big for their distance are cut near (the middle, map units, the cut's tile
/// and ratio: [`split_near_flat`]). The one tail of a cells map's floor build and of a substitution map's
/// ([`crate::sub_floor`]).
pub struct BarsAsk<'a> {
    pub tables: &'a bars::Tables<'a>,
    pub level: &'a bars::Level,
    pub outlined: &'a [bars::Bars<'a>],
    pub cores: Option<&'a [bars::Bars<'a>]>,
    pub view: &'a bars::View,
    pub measures: &'a bars::Measures,
    pub split_middle: V3,
    pub split_tile: f64,
    pub split_ratio: f64,
}

/// A floor build's tiles drawn (the add-on's built_level() from level_bars() on): their bars ([`bars::level_bars`]),
/// those too big for their distance cut near the camera ([`split_near_flat`]), and the corners as float32 from the
/// view's center, which is the precision a host draws at.
pub fn bars_floor(chart: &Chart, tiles: &bars::Tiles, ask: &BarsAsk) -> Result<Floor, Stop> {
    let plain = bars::level_bars(chart, tiles, ask.tables, ask.level, ask.outlined, ask.cores, ask.view, ask.measures)?;
    let bends = tiles.twist.iter().any(|&b| b != 0.0);
    let (corners, sizes, codes) = if plain.sizes.is_empty() {
        (plain.corners, plain.sizes, plain.codes)
    } else {
        let (corners, sizes, rows) = split_near_flat(&plain.corners, &plain.sizes, 3, ask.split_middle, ask.split_tile, ask.split_ratio)
            .map_err(|error| Stop::Bad(error.0))?;
        let codes = rows.iter().map(|&r| plain.codes[r as usize]).collect();
        (corners, sizes, codes)
    };
    let c = ask.view.center;
    let corners = corners.chunks_exact(3).flat_map(|p| [(p[0] - c[0]) as f32, (p[1] - c[1]) as f32, (p[2] - c[2]) as f32]).collect();
    Ok(Floor { corners, sizes, codes, lift: plain.lift, split: plain.split, cover: plain.cover, bends, left: plain.left })
}
