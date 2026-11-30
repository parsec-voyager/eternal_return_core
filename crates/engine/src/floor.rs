//! A surface map's plain floor near the camera (the add-on's surface.build_floor(), its walk over the faces): the floor
//! level's cells within a window of the camera, face by face from the one below it, each face's root placed exactly
//! from the camera (the anchor's point plus the camera's offset, both exact, the difference rounded once), the grid of
//! its cells within reach, the cells kept whose middle is within their radius of the window, then on to the faces
//! across the sides its kept cells reach. Cells near the camera that bulge off the triangles they're drawn as are
//! split (a curved chart's into four with their new corners on the surface, refine_smooth(); a flat chart's bent quads
//! into their bilinear blend, refine()). Its arithmetic is numpy's, term for term: the floor comes out to the bit.
//!
//! (A coarse level whose whole lattice is cheaper than a walk, the add-on's is_whole(), stays the host's.)

use std::collections::VecDeque;

use dashu::integer::IBig;
use dashu::rational::RBig;

use crate::below::World;
use crate::chart::{Chart, V3};
use crate::mesh::Mesh;
use crate::numbers::quotient;
use crate::smooth::{Stop, of_float};

/// What's asked of the floor: its level (m cells across a face; scale map units its own unit), the camera (units from
/// the anchor's point: the add-on's camera over rho), how far round it (window, map units), the most steps a face's
/// grid may reach (cap, FLOOR_REACH), where the walk starts (the face below the camera and the level's point nearest it
/// there), the drone's height (map units: the least distance a split is measured against), and the floor's limits:
/// the most cells it keeps (FLOOR_MAX_CELLS), how far a cell may bulge off its triangles against its distance
/// (FLOOR_FLATNESS) and how many times a cell splits at most (FLOOR_SPLITS)
pub struct FloorAsk<'a> {
    pub m: &'a IBig,
    pub scale: f64,
    pub camera: V3,
    pub window: f64,
    pub cap: i64,
    pub start: (usize, IBig, IBig),
    pub height: f64,
    pub most_cells: usize,
    pub flatness: f64,
    pub splits: usize,
}

/// The floor's cells: their corners from the camera (map units, three numbers each, a cell's in a row), how many
/// corners each has, each one's face, and whether any was split
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Floor {
    pub corners: Vec<f64>,
    pub sizes: Vec<i64>,
    pub faces: Vec<i64>,
    pub split: bool,
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: V3, b: V3) -> f64 {
    (a[0] * b[0] + a[1] * b[1]) + a[2] * b[2]
}

fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}

/// numpy's cross product
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// numpy's maximum: NaN if either is
fn most(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }
}

/// The mean of points as numpy's mean over them: summed in order, then divided
fn mean<const D: usize>(points: &[[f64; D]]) -> [f64; D] {
    let mut total = points[0];
    for p in &points[1..] {
        for c in 0..D {
            total[c] += p[c];
        }
    }
    total.map(|x| x / points.len() as f64)
}

/// A cell: its corners (k), and for a curved chart's, their offsets from its face's root (level steps, floats)
#[derive(Clone)]
struct Cell {
    corners: Vec<V3>,
    at: Vec<[f64; 2]>,
}

/// Whether a cell bulging by bulge off its triangles is to split: by more than flatness of its distance from the
/// camera (its middle's less its radius), or of near if that's more (the add-on's bulging())
fn bulging(corners: &[V3], middle: V3, bulge: f64, near: f64, flatness: f64) -> bool {
    let radius = corners.iter().map(|&c| norm(sub(c, middle))).fold(f64::NEG_INFINITY, most);
    bulge > flatness * most(norm(middle) - radius, near)
}

/// A quad cell's unit normal (across its diagonals), and how far its middle is off the two triangles it's drawn as: a
/// quarter of its corners' twist off that plane (the add-on's quad_twist())
fn quad_twist(c: &[V3]) -> (V3, f64) {
    let across = cross(sub(c[2], c[0]), sub(c[3], c[1]));
    let length = most(norm(across), 1e-300);
    let across = across.map(|x| x / length);
    let twist = sub([c[0][0] - c[1][0] + c[2][0], c[0][1] - c[1][1] + c[2][1], c[0][2] - c[1][2] + c[2][2]], c[3]);
    (across, dot(twist, across).abs() / 4.0)
}

/// A flat chart's quad cells split 2 x 2 while they bulge (the add-on's refine()): the cells, whether any split
fn refine(cells: Vec<Cell>, near: f64, ask: &FloorAsk) -> (Vec<Cell>, bool) {
    let (mut out, mut rounds) = (Vec::new(), 0);
    let mut cells = cells;
    for _ in 0..ask.splits {
        rounds += 1;
        let split: Vec<bool> = cells.iter().map(|cell| bulging(&cell.corners, mean(&cell.corners), quad_twist(&cell.corners).1, near, ask.flatness)).collect();
        out.extend(cells.iter().zip(&split).filter(|(_, s)| !**s).map(|(cell, _)| cell.clone()));
        if !split.iter().any(|&s| s) {
            return (out, rounds > 1);
        }
        let parents: Vec<&Cell> = cells.iter().zip(&split).filter(|(_, s)| **s).map(|(cell, _)| cell).collect();
        let half = |a: V3, b: V3| [0, 1, 2].map(|k| (a[k] + b[k]) / 2.0);
        let mut children: [Vec<Cell>; 4] = Default::default();
        for cell in parents {
            let [c0, c1, c2, c3] = [cell.corners[0], cell.corners[1], cell.corners[2], cell.corners[3]];
            let (m01, m12, m23, m30) = (half(c0, c1), half(c1, c2), half(c2, c3), half(c3, c0));
            let mid = [0, 1, 2].map(|k| (c0[k] + c1[k] + c2[k] + c3[k]) / 4.0);
            for (child, corners) in children.iter_mut().zip([[c0, m01, mid, m30], [m01, c1, m12, mid], [mid, m12, c2, m23], [m30, mid, m23, c3]]) {
                child.push(Cell { corners: corners.to_vec(), at: Vec::new() });
            }
        }
        cells = children.into_iter().flatten().collect();
    }
    // (Every round split: the last cells kept as they are, one more batch of them)
    out.extend(cells);
    (out, rounds + 1 > 1)
}

/// A curved chart's cells split into four while their true middle (or a quad's corners' twist) bulges (the add-on's
/// refine_smooth()), their new corners the surface's own: place() puts a face's offsets from its root on the surface
fn refine_smooth(
    cells: Vec<Cell>, near: f64, ask: &FloorAsk, place: &dyn Fn(&[[f64; 2]]) -> Result<Vec<V3>, Stop>,
) -> Result<(Vec<Cell>, bool), Stop> {
    let k = cells.first().map_or(4, |cell| cell.corners.len());
    let (mut out, mut rounds) = (Vec::new(), 0);
    let mut cells = cells;
    for _ in 0..ask.splits {
        rounds += 1;
        let centres: Vec<[f64; 2]> = cells.iter().map(|cell| mean(&cell.at)).collect();
        let trues = place(&centres)?;
        let mut split = Vec::with_capacity(cells.len());
        for (cell, &true_point) in cells.iter().zip(&trues) {
            let c = &cell.corners;
            let middle = mean(c);
            let bulge = if k == 4 {
                let (across, twist) = quad_twist(c);
                twist + dot(sub(true_point, middle), across).abs()
            } else {
                let across = cross(sub(c[1], c[0]), sub(c[2], c[0]));
                let length = most(norm(across), 1e-300);
                dot(sub(true_point, middle), across.map(|x| x / length)).abs()
            };
            split.push(bulging(c, middle, bulge, near, ask.flatness));
        }
        out.extend(cells.iter().zip(&split).filter(|(_, s)| !**s).map(|(cell, _)| cell.clone()));
        if !split.iter().any(|&s| s) {
            return Ok((out, rounds > 1));
        }
        let kept: Vec<usize> = (0..cells.len()).filter(|&i| split[i]).collect();
        // Its sides' middles, on the surface (each side's from corner j to j + 1)
        let mut sides: Vec<[f64; 2]> = Vec::with_capacity(kept.len() * k);
        for &i in &kept {
            let a = &cells[i].at;
            for j in 0..k {
                let b = a[(j + 1) % k];
                sides.push([(a[j][0] + b[0]) / 2.0, (a[j][1] + b[1]) / 2.0]);
            }
        }
        let mids = place(&sides)?;
        let mut children: [Vec<Cell>; 4] = Default::default();
        for (n, &i) in kept.iter().enumerate() {
            let (c, a, t) = (&cells[i].corners, &cells[i].at, trues[i]);
            let (m, s) = (&mids[n * k..(n + 1) * k], &sides[n * k..(n + 1) * k]);
            let quads: [(Vec<V3>, Vec<[f64; 2]>); 4] = if k == 4 {
                let centre = centres[i];
                [
                    (vec![c[0], m[0], t, m[3]], vec![a[0], s[0], centre, s[3]]),
                    (vec![m[0], c[1], m[1], t], vec![s[0], a[1], s[1], centre]),
                    (vec![t, m[1], c[2], m[2]], vec![centre, s[1], a[2], s[2]]),
                    (vec![m[3], t, m[2], c[3]], vec![s[3], centre, s[2], a[3]]),
                ]
            } else {
                [
                    (vec![c[0], m[0], m[2]], vec![a[0], s[0], s[2]]),
                    (vec![m[0], c[1], m[1]], vec![s[0], a[1], s[1]]),
                    (vec![m[2], m[1], c[2]], vec![s[2], s[1], a[2]]),
                    (vec![m[1], m[2], m[0]], vec![s[1], s[2], s[0]]),
                ]
            };
            for (child, (corners, at)) in children.iter_mut().zip(quads) {
                child.push(Cell { corners, at });
            }
        }
        cells = children.into_iter().flatten().collect();
    }
    // (Every round split: the last cells kept as they are, one more batch of them)
    out.extend(cells);
    Ok((out, rounds + 1 > 1))
}

/// The floor's cells near the camera (the add-on's build_floor() walk, see the module's notes)
pub fn floor(mesh: &Mesh, chart: &Chart, world: &World, ask: &FloorAsk) -> Result<Floor, Stop> {
    if chart.len() != mesh.len() {
        return Err(Stop::Bad(format!("a chart of {} faces for a mesh of {}", chart.len(), mesh.len())));
    }
    let m = ask.m;
    if *m <= IBig::ZERO {
        return Err(Stop::Bad("a level of no cells".into()));
    }
    let smooth = matches!(chart, Chart::Smooth(_));
    let anchor = world.anchor_rational(chart)?;
    let n = RBig::from(world.n.clone());
    let mut camera = Vec::with_capacity(3);
    for k in 0..3 {
        camera.push(&anchor[k] + of_float(ask.camera[k])? / &n);
    }
    let mut out = Floor::default();
    let mut done = vec![false; mesh.len()];
    let mut queue: VecDeque<(usize, IBig, IBig)> = VecDeque::from([ask.start.clone()]);
    let mut count = 0usize;
    while count < ask.most_cells {
        let Some((f, ir, jr)) = queue.pop_front() else { break };
        if f >= mesh.len() {
            return Err(Stop::Bad(format!("face {f} of {}", mesh.len())));
        }
        if done[f] {
            continue;
        }
        done[f] = true;
        let k = mesh.sides(f);
        // The face's root from the camera, exactly, rounded once
        let p = World::point_rational(chart, f, &ir, &jr, m)?;
        let reference: V3 = [0, 1, 2].map(|c| {
            let x = (&p[c] - &camera[c]) * &n;
            world.rho * quotient(x.numerator(), &IBig::from(x.denominator().clone()))
        });
        if !reference.iter().all(|x| x.is_finite()) {
            continue;
        }
        let grid = mesh.face_grid(chart, f, &ir, &jr, m, reference, ask.window, ask.cap, ask.scale)?;
        let (rows, width) = (grid.rows(), grid.width());
        if rows < 2 || width < 2 {
            continue;
        }
        let (di0, dj0) = (grid.di.0, grid.dj.0);
        let offset_at = |q: usize| [di0 + (q / width) as i64, dj0 + (q % width) as i64];
        // The face's cells as its grid has them: a quad's row by row; a triangle's pointing out, then back
        let mut found: Vec<Vec<usize>> = Vec::new();
        if k == 4 {
            for x in 0..rows - 1 {
                for y in 0..width - 1 {
                    found.push(vec![x * width + y, (x + 1) * width + y, (x + 1) * width + y + 1, x * width + y + 1]);
                }
            }
        } else {
            let total = |x: usize, y: usize| (di0 + x as i64 + dj0 + y as i64) as f64;
            for (extra, back) in [(1.0, false), (2.0, true)] {
                for x in 0..rows - 1 {
                    for y in 0..width - 1 {
                        if total(x, y) + extra <= grid.rem {
                            found.push(if back {
                                vec![(x + 1) * width + y, (x + 1) * width + y + 1, x * width + y + 1]
                            } else {
                                vec![x * width + y, (x + 1) * width + y, x * width + y + 1]
                            });
                        }
                    }
                }
            }
        }
        // Kept: whose middle is within their radius of the window, and every corner a number
        let mut near_cells = Vec::new();
        let mut kept_offsets: Vec<[i64; 2]> = Vec::new();
        for points in &found {
            let corners: Vec<V3> = points.iter().map(|&q| grid.places[q]).collect();
            let middle = mean(&corners);
            let radius = corners.iter().map(|&c| norm(sub(c, middle))).fold(f64::NEG_INFINITY, most);
            if !(norm(middle) - radius <= ask.window && corners.iter().all(|c| c.iter().all(|x| x.is_finite()))) {
                continue;
            }
            let at: Vec<[f64; 2]> = points.iter().map(|&q| offset_at(q).map(|x| x as f64)).collect();
            kept_offsets.extend(points.iter().map(|&q| offset_at(q)));
            near_cells.push(Cell { corners, at });
        }
        let any = !near_cells.is_empty();
        let (cells, split) = if !any {
            (near_cells, false)
        } else if smooth {
            let place = |offsets: &[[f64; 2]]| -> Result<Vec<V3>, Stop> {
                let (gi, gj): (Vec<f64>, Vec<f64>) = offsets.iter().map(|o| (o[0], o[1])).unzip();
                Ok(Mesh::grid_offsets(chart, f, &ir, &jr, m, &gi, &gj)?
                    .into_iter()
                    .map(|o| [0, 1, 2].map(|c| reference[c] + ask.scale * o[c]))
                    .collect())
            };
            refine_smooth(near_cells, ask.height, ask, &place)?
        } else if k == 4 {
            refine(near_cells, ask.height, ask)
        } else {
            (near_cells, false)
        };
        out.split |= split;
        count += cells.len();
        for cell in cells {
            out.sizes.push(cell.corners.len() as i64);
            out.faces.push(f as i64);
            for c in cell.corners {
                out.corners.extend_from_slice(&c);
            }
        }
        if !any {
            continue;
        }
        // On to the faces across the sides its kept cells reach (their corners on that side)
        let sides: Vec<(Option<usize>, IBig)> = if k == 4 {
            vec![(Some(1), -jr.clone()), (Some(0), m - &ir), (Some(1), m - &jr), (Some(0), -ir.clone())]
        } else {
            vec![(Some(1), -jr.clone()), (None, m - &ir - &jr), (Some(0), -ir.clone())]
        };
        for (s, (axis, at)) in sides.into_iter().enumerate() {
            let beyond = if at < IBig::ZERO { -at.clone() } else { at.clone() };
            if beyond > IBig::from(grid.steps) + IBig::ONE {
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
            let Some(o) = kept_offsets.iter().find(|o| along(o) == at) else { continue };
            let (i, j) = (&ir + IBig::from(o[0]), &jr + IBig::from(o[1]));
            if let Some((ig, jg)) = mesh.param_in(&mesh.key(f, &i, &j, m), m, g) {
                queue.push_back((g, ig, jg));
            }
        }
    }
    Ok(out)
}
