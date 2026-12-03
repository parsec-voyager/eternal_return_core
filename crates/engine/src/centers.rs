//! The point below as each face near it sees it (the add-on's surface_substitution.Centers): what a deep level's
//! tiles are kept round ([`crate::keep::keep_near`]), and the faces a deep level 0 takes.
//!
//! In its own face the point is the one below, exactly (its lattice base and its offset from it, a float's own
//! fraction). In a face across a side from one already placed it's the side's point nearest the foot, exactly, moved
//! to the foot along that face's patch carried past its side: a least-squares step on its Jacobian there, in floats
//! (the step is small). What that step leaves over is kept too (map units: the foot's height off the carried patch,
//! about nothing unless the surface folds there). Faces whose side's point is further than the window aren't placed.
//!
//! The first face's (u, v) are exact; the others hold a float step, so they're the add-on's to its rounding (its
//! least-squares is a library's SVD, this one the normal equations).

use crate::chart::{Chart, V3, least_squares};
use crate::faces::Faces;
use crate::keep::{Center, World, offset_of};
use crate::mesh::Mesh;
use crate::numbers::{Q5, float_rational, quotient};
use crate::smooth::Stop;
use crate::tick::Under;
use dashu::integer::IBig;
use dashu::rational::RBig;
use std::collections::{BTreeMap, VecDeque};

/// The point below as the faces near it see it: each one's (u, v), exactly, and what [`crate::keep::keep_near`]
/// takes of it (its ideal point and what the step onto the face left over); `order` is the faces as they were
/// placed, the point's own first (the order a deep level 0 takes its faces' tiles in)
#[derive(Debug, Clone)]
pub struct Centers {
    pub order: Vec<i64>,
    pub uv: BTreeMap<i64, (RBig, RBig)>,
    pub seen: BTreeMap<i64, Center>,
}

/// The point `t` along a face's side `s` (from its corner s), as (u, v)
pub fn side_uv(s: usize, t: &RBig, sides: usize) -> (RBig, RBig) {
    let (zero, one, back) = (RBig::ZERO, RBig::ONE, RBig::ONE - t);
    match (sides, s) {
        (_, 0) => (t.clone(), zero),
        (3, 1) => (back, t.clone()),
        (3, _) => (zero, back),
        (_, 1) => (one, t.clone()),
        (_, 2) => (back, one),
        _ => (zero, back),
    }
}

/// How far along a face's side `s` (from its corner s) the point (u, v) is, as [`side_uv`] counts
pub fn side_t(u: &RBig, v: &RBig, s: usize, sides: usize) -> RBig {
    match (sides, s) {
        (_, 0) => u.clone(),
        (3, 1) => (RBig::ONE + v - u) / RBig::from(2),
        (3, _) => RBig::ONE - v,
        (_, 1) => v.clone(),
        (_, 2) => RBig::ONE - u,
        _ => RBig::ONE - v,
    }
}

fn float_of(x: &RBig) -> f64 {
    quotient(x.numerator(), &IBig::from(x.denominator().clone()))
}

fn exact(x: f64, what: &str) -> Result<RBig, Stop> {
    float_rational(x).ok_or_else(|| Stop::Bad(format!("{what} isn't a number: {x}")))
}

/// The point below (`under`: its face, its base of the world's level and its offset from it in level steps; `foot`:
/// its place, map units from the world's anchor) as each face within `window` of it sees it. A smooth chart may
/// stop at what it needs given: the call is made again then, from the start (nothing is kept between).
pub fn centers(mesh: &Mesh, chart: &Chart, faces: &Faces, world: &World, under: &Under, foot: V3, window: f64) -> Result<Centers, Stop> {
    let count = mesh.len().min(chart.len()).min(faces.frames.q_ev_y.len());
    if under.face >= count {
        return Err(Stop::Bad(format!("face {} of {count}", under.face)));
    }
    if world.n < 0 {
        return Err(Stop::Bad(format!("a world of {} levels", world.n)));
    }
    let two_n = RBig::from(IBig::ONE << world.n as usize);
    let u0 = (RBig::from(under.base.0.clone()) + exact(under.d[0], "the point below's offset")?) / &two_n;
    let v0 = (RBig::from(under.base.1.clone()) + exact(under.d[1], "the point below's offset")?) / &two_n;
    let mut found = Centers { order: vec![under.face as i64], uv: BTreeMap::new(), seen: BTreeMap::new() };
    let mut extra: BTreeMap<i64, f64> = BTreeMap::new();
    found.uv.insert(under.face as i64, (u0, v0));
    extra.insert(under.face as i64, 0.0);
    // The step is solved in the mesh's units (map units over rho 2^n, as many as there are: 2^n alone is past a
    // float's range 1024 levels down), then scaled exactly
    let unit = exact(world.rho, "the world's unit")? * &two_n;
    let anchor = world.anchor_rational();
    let clamp = |x: RBig| if x < RBig::ZERO { RBig::ZERO } else if x > RBig::ONE { RBig::ONE } else { x };
    let mut queue = VecDeque::from([under.face]);
    while let Some(f) = queue.pop_front() {
        let (u, v) = found.uv[&(f as i64)].clone();
        let sides = mesh.sides(f);
        for s in 0..sides {
            let Some((g, side, same)) = mesh.side_across(f, s) else { continue };
            if g >= count || found.uv.contains_key(&(g as i64)) {
                continue;
            }
            let t = clamp(side_t(&u, &v, s, sides));
            let (ue, ve) = side_uv(side, &if same { t } else { RBig::ONE - t }, mesh.sides(g));
            let point = chart.point_q5(g, &Q5::new(ue.clone(), RBig::ZERO), &Q5::new(ve.clone(), RBig::ZERO))?;
            let place = offset_of(&point, &anchor, world.n, world.rho);
            let gap = [0, 1, 2].map(|k| foot[k] - place[k]);
            // (hypot: a far face's gap squared overflows; a gap that isn't a number isn't near)
            if !(gap[0].hypot(gap[1]).hypot(gap[2]) <= window) {
                continue;
            }
            let derivatives = chart.derivatives(&[g as i64], &[float_of(&ue)], &[float_of(&ve)])?;
            let (ju, jv): (V3, V3) = (std::array::from_fn(|k| derivatives[0][k]), std::array::from_fn(|k| derivatives[1][k]));
            let step = least_squares(ju, jv, gap);
            if unit == RBig::ZERO {
                return Err(Stop::Bad("a world of no size".into()));
            }
            let at = (ue + exact(step[0], "the step onto a face")? / &unit, ve + exact(step[1], "the step onto a face")? / &unit);
            let left = [0, 1, 2].map(|k| ju[k] * step[0] + jv[k] * step[1] - gap[k]);
            found.uv.insert(g as i64, at);
            extra.insert(g as i64, (left[0] * left[0] + left[1] * left[1] + left[2] * left[2]).sqrt());
            found.order.push(g as i64);
            queue.push_back(g);
        }
    }
    // Each one's ideal point (x, and y over the ring's stretch)
    for (&f, (u, v)) in &found.uv {
        let (x, y) = faces.ideal_exact(f as usize, u, v).ok_or_else(|| Stop::Bad(format!("face {f} has no frame")))?;
        found.seen.insert(f, Center { x, y, extra: extra[&f] });
    }
    Ok(found)
}
