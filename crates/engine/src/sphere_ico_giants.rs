//! The icosahedron sphere map's giant frames levels, those whose cells are past exact_from drone heights: drawn not as
//! instances but each as the faces of its pieces that reach a window round the camera, worked out and cut to it (the
//! add-on's parts_sphere.add_levels() and parts.exact_piece(), for the layout parts_ico.py is the chart of). It is
//! [`crate::sphere_giants`]'s cube with the chart changed: where the drone is in a level's triangles from the anchor's
//! weights ([`sphere_ico_pieces::cell_place`]) against how far each kind of piece reaches and how far the chart is
//! from a similarity there ([`sphere_ico_pieces::distortion`]) says the level has nothing in the window, is deep
//! inside a vertex piece, or has to be looked at: its pieces round the vertex nearest the drone laid out and placed in
//! floats, and those in the window worked out again, in floats where float64's rounding of their place is well under
//! the drone's height, else exactly, from the lattice points placed with as many digits as the depth needs.
//!
//! What the icosahedron changes in the exact work is the placer's frame: the anchor's fold is irrational, so the points
//! are placed in the folded anchor's frame and the piece is cut there; only the camera, near the anchor, is turned into
//! that frame, and the window's faces, a window across, are turned back to the map's axes (a fold that mirrors mirrors
//! the piece's frame too, which is put right): [`crate::sphere_giants::exact_faces`], shared with the cube's, which has
//! no turn.
//!
//! The pieces found and the levels' faces are the cube's types ([`sphere_giants::Piece`], [`mesh_giants::Level`]), so a
//! host takes them the same way.

// (`!(a < b)` is not `a >= b` for a number that isn't one, and the Python this follows says the first)
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use crate::chart::V3;
use crate::mesh_giants::{GiantShape, Level, QUICK_LIMIT};
use crate::numbers::ldexp;
use crate::pieces::Shape;
use crate::smooth::Stop;
use crate::sphere_giants::{EXACT_SHARE, Faces, Piece, exact_faces, float_faces, levels_of, window_rows};
use crate::sphere_ico::IcoWorld;
use crate::sphere_ico_pieces::{self as ip, Below, IcoLazyPlacer, Icosahedron, Pieces, Point};
use crate::sphere_pieces::{DISTORTION_LIMIT, SAG};

/// A giant level's piece (row of its pieces) worked out for the window (map units, a cube round the camera), as the
/// add-on's parts.exact_piece(): in floats from the pieces' own units (`local`: the camera there) without a placer, or
/// with its digits, the piece's lattice points placed exactly from the map's anchor in the placer's folded frame and
/// the camera in its own units worked out in decimals, its faces cut in them and turned back to the map's axes. None if
/// no face reaches the window.
#[allow(clippy::too_many_arguments)]
pub fn exact_piece(
    ico: &Icosahedron,
    world: &IcoWorld,
    pieces: &Pieces,
    row: usize,
    camera: V3,
    local: V3,
    window: f64,
    shape: &Shape,
    placer: Option<&mut IcoLazyPlacer>,
) -> Result<Option<Faces>, Stop> {
    let kind = pieces.built.kinds[row] as usize;
    let rows = pieces.piece_rows(row);
    let scales = (kind == 1).then(|| pieces.edge_scales[row - pieces.laid.posts]);
    match placer {
        None => {
            let points: Vec<V3> = rows.iter().map(|&r| pieces.points[r]).collect();
            let normals: Vec<V3> = rows.iter().map(|&r| pieces.normals[r]).collect();
            float_faces(kind, &points, &normals, scales, local, pieces.scale(), window, shape)
        }
        Some(placer) => {
            let (points, normals) = pieces.exact_placed(ico, world, placer, &rows)?;
            let turn = placer.get(world)?.turn;
            exact_faces(kind, &points, &normals, scales, camera, window, shape, placer.digits, Some(&turn))
        }
    }
}

/// add_levels() measures its reference cell from a level this many finer at a time where the reference itself has no
/// size in floats
const FINER: i64 = 512;

/// The giant levels' pieces each within its window of the camera (levels: each level with its window, map units, in
/// order of level: coarsest first), the pieces found finest level first, as the add-on's add_levels(): see the module.
/// `camera` is the map point, `q` the same lifted for the point below (the camera itself without tiles), `h` the
/// drone's height over the sphere in map units.
#[allow(clippy::too_many_arguments)]
pub fn add_levels(
    ico: &Icosahedron,
    world: &mut IcoWorld,
    camera: V3,
    q: V3,
    h: f64,
    levels: &[(i64, f64)],
    giant: &GiantShape,
    placer: &mut IcoLazyPlacer,
) -> Result<Vec<Piece>, Stop> {
    let mut found = Vec::new();
    let Some(&(finest, _)) = levels.last() else { return Ok(found) };
    let below = Below::new(world, q).ok_or_else(|| Stop::Bad("no point below the drone".into()))?;
    let to_corner = ip::to_corner(&below);
    // Cells next to the drone, from the finest instanced level's: twice as big every level up
    let reference = finest + 1;
    // (a reference a float's range coarser than the map's units has no size in floats: asked alone, the coarsest levels
    // of a dive past 2^1024 have theirs. Measured then from a level a float holds, FINER levels finer at a time, the
    // doublings counted)
    let deepest = world.n + FINER;
    let (c_reference, finer) = (0..)
        .map(|step| step * FINER)
        .take_while(|finer| reference + finer <= deepest)
        .find_map(|finer| Some((ip::cell_sizes(world, &[reference + finer])?[0], finer)))
        .ok_or_else(|| {
            Stop::Bad(format!("a cell that can't be measured: level {reference}'s, in the world {}", world.text()))
        })?;
    let (has_vertex, has_edge) = (giant.posts, giant.beams);
    let (reach_v, reach_e) = (giant.plan[0], giant.plan[1]);
    let core = giant.core;
    // The vertex (a world point) the drone is deep inside the piece of
    let mut nested: Option<Point> = None;
    for &(level, window) in levels.iter().rev() {
        let cell = world.cell(level as usize);
        let k = reference + finer - level;
        let rho = ldexp(window / c_reference, -k);
        let hc = ldexp(h / c_reference, -k);
        let eps = ip::distortion(world.n, level, to_corner);
        let mut on_nested = nested.as_ref().is_some_and(|p| ip::on_level(p, &cell));
        let uncertain = eps > DISTORTION_LIMIT;
        let (corners, side) = ip::cell_place(world, &below, &cell, level)
            .ok_or_else(|| Stop::Bad("the point below isn't finite".into()))?;
        let mut corners = corners;
        let mut check = false;
        if has_vertex && !on_nested {
            if uncertain || rho + reach_v > QUICK_LIMIT {
                check = true;
            } else {
                let deep = core.is_some_and(|(radius, bottom, top)| {
                    corners[0] < radius * (1.0 - eps) - rho - eps
                        && bottom + rho + eps + SAG < 0.0
                        && hc * (1.0 + eps) + rho + eps < top
                });
                if deep {
                    nested = below.lattice_point(&cell);
                    on_nested = true;
                    corners.remove(0);
                }
                check = corners.iter().any(|&d| d < (reach_v + rho) * (1.0 + eps) + eps);
            }
        }
        if has_edge && !check {
            if giant.floor[1] * (1.0 - eps) - eps > hc * (1.0 + eps) + rho {
                // (an edge piece starts above the floor: the drone is lower than that by the window)
            } else if uncertain || rho + reach_e > QUICK_LIMIT {
                check = true;
            } else {
                check = side < (reach_e + rho) * (1.0 + eps) + eps;
            }
        }
        if !check {
            continue;
        }
        let point = below.lattice_point(&cell).ok_or_else(|| Stop::Bad("no lattice point below".into()))?;
        let center =
            ico.key_of(&point, &cell, level).ok_or_else(|| Stop::Bad("a lattice point off the icosahedron".into()))?;
        // The drone is within half a cell of the center in each lattice direction; a vertex piece in reach is within its
        // plan reach and the window of it, an edge piece's edge within that, past the edge's ends, of a cell next to it
        let radius = (1.5 + 1.25 * rho + reach_v.max(reach_e).max(giant.past)).ceil();
        let pieces = ip::build(ico, world, level, &center, radius, &giant.solids, giant.posts, giant.beams, placer)?;
        // In the pieces' own units (their level's world), which stay floats however deep
        let (local, rounding) = pieces.camera(world, camera, placer)?;
        let scale = pieces.scale();
        let (rows, distances, tolerance) = window_rows(giant, &pieces.built, scale, local, rounding, window);
        for &row in &rows {
            // float64 is enough while its rounding is well under the drone's height
            let exact = !(tolerance[row] * scale < EXACT_SHARE * h);
            let faces = exact_piece(
                ico,
                world,
                &pieces,
                row,
                camera,
                local,
                window,
                &giant.shape,
                exact.then_some(&mut *placer),
            )?;
            found.push(Piece {
                level,
                kind: pieces.built.kinds[row],
                keys: pieces.piece_rows(row).into_iter().map(|r| pieces.key(r)).collect(),
                exact,
                faces,
            });
        }
        if let Some(here) = pieces.middle_piece {
            if !on_nested && core.is_some() && distances[here] < -(window / scale + tolerance[here]) {
                nested = Some(point);
            }
        }
    }
    Ok(found)
}

/// Giant levels built for the camera, each in its window (`levels`: (level, window, the level's cells' size where the
/// drone is) in map units, coarsest first: the add-on's parts.level_windows()), as its add_levels() and exact_build()
/// build them ([`levels_of`] the pieces [`add_levels`] finds)
#[allow(clippy::too_many_arguments)]
pub fn build(
    ico: &Icosahedron,
    world: &mut IcoWorld,
    camera: V3,
    q: V3,
    h: f64,
    view: f64,
    levels: &[(i64, f64, f64)],
    giant: &GiantShape,
    placer: &mut IcoLazyPlacer,
) -> Result<Vec<Level>, Stop> {
    let windows: Vec<(i64, f64)> = levels.iter().map(|&(level, window, _)| (level, window)).collect();
    levels_of(&add_levels(ico, world, camera, q, h, &windows, giant, placer)?, levels, view)
}
