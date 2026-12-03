//! A labeled mesh's faces as a substitution map's levels see them (the add-on's surface_substitution.Faces, as
//! data): the rule's frame on each face ([`crate::keep::Frames`]: its second side, its stretch, and for a rule whose
//! tiles are cut to their faces its polygon and sides), each face's level 0 tiles in that frame, and a ball round
//! each face (the mesh's units) for which faces a window reaches.
//!
//! Nothing here reads a mesh: the labels (a rhomb mesh's kinds, a girih mesh's ideal corners) and the stretch (an
//! SVD of the chart's Jacobian over each face) are worked out where the map is made and written to its file, as a
//! cells map's faces' stretch is. The tick and the builds share one of these, read only.

use crate::chart::V3;
use crate::keep::{Frames, World};
use crate::numbers::{Q5, ldexp};
use crate::rule::Tile;
use dashu::integer::IBig;
use dashu::rational::RBig;

/// A map's faces: their frames, each one's level 0 tiles (in its own ideal frame: its corner 0 at 0, its first
/// side along 1), and each one's corners' middle and how far they are from it (the mesh's units)
#[derive(Debug, Clone)]
pub struct Faces {
    pub frames: Frames,
    pub tiles: Vec<Vec<Tile>>,
    pub middle: Vec<V3>,
    pub radius: Vec<f64>,
}

impl Faces {
    /// How many faces
    pub fn len(&self) -> usize {
        self.tiles.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }

    /// The faces whose corners' ball comes within `window` of `center` (map units from the world's anchor), in
    /// order: the faces a shallow level 0 takes (the add-on's near_faces(): float64 places the mesh's points to far
    /// under a unit there; deep down the faces are those the point below is seen from, [`crate::centers`])
    pub fn near(&self, world: &World, center: V3, window: f64) -> Vec<i64> {
        let unit = world.rho * ldexp(1.0, world.n);
        let anchor = world.anchor.float(&IBig::ONE);
        let at = [0, 1, 2].map(|k| anchor[k] + center[k] / unit);
        let reach = window / unit;
        (0..self.middle.len().min(self.radius.len()))
            .filter(|&f| {
                let off = [0, 1, 2].map(|k| self.middle[f][k] - at[k]);
                (off[0] * off[0] + off[1] * off[1] + off[2] * off[2]).sqrt() - self.radius[f] <= reach
            })
            .map(|f| f as i64)
            .collect()
    }

    /// Face f's (u, v) (fractions) as its ideal point: x, and y over the ring's stretch (None for a face the map
    /// doesn't have)
    pub fn ideal_exact(&self, f: usize, u: &RBig, v: &RBig) -> Option<(Q5, Q5)> {
        let (ev_x, ev_y) = (self.frames.q_ev_x.get(f)?, self.frames.q_ev_y.get(f)?);
        Some((Q5::new(u.clone(), RBig::ZERO).add(&ev_x.scale(v)), ev_y.scale(v)))
    }

    /// Ideal offsets (floats, any units) as offsets of face f's (u, v) in the same units
    pub fn uv_float(&self, f: usize, dx: f64, dy: f64) -> (f64, f64) {
        let dv = dy / self.frames.ev_y[f];
        (dx - dv * self.frames.ev_x[f], dv)
    }
}
