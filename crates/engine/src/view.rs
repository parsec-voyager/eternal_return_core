//! Which of a frames level's pieces are shown, the view's reach (the add-on's `parts.aim()` and `View.sees()`): those
//! within its build of cells round the point below the camera, along the level (so the drone flies on through what's
//! built), and those the camera's view sees out to a window. Worked out again a few times a second for each of a
//! level's ten thousand pieces: its numpy was a twentieth of a smooth map's tick.

use crate::chart::V3;

/// What the view's reach needs of the camera: its place, its right, up and back (unit, as the columns of axes,
/// row-major), how wide it sees (the tangents of its half angles, already widened), and how far (window); and of the
/// level, the point below the camera's place along its up (center_point, center_up) and how far round it pieces are
/// shown whatever the view (near, the build's reach in the level's units)
#[derive(Debug, Clone, Copy)]
pub struct Reach {
    pub camera: V3,
    pub axes: [f64; 9],
    pub tangents: [f64; 2],
    pub window: f64,
    pub center_point: V3,
    pub center_up: V3,
    pub near: f64,
}

/// Each piece (its point its distance is measured from) shown (steps, a full fade) or not (0), as parts.aim() shows
/// them: within near of the point below the camera along the level, or seen by the view within window
pub fn shown(points: &[V3], reach: &Reach, steps: i16) -> Vec<i16> {
    let (c, up, a) = (reach.camera, reach.center_up, reach.axes);
    let dot = |p: V3, q: V3| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
    let height = dot([c[0] - reach.center_point[0], c[1] - reach.center_point[1], c[2] - reach.center_point[2]], up);
    // The point below the camera on the level's plane through its center
    let foot = [c[0] - height * up[0], c[1] - height * up[1], c[2] - height * up[2]];
    let (near2, window2) = (reach.near * reach.near, reach.window * reach.window);
    points
        .iter()
        .map(|&p| {
            let mut along = [p[0] - foot[0], p[1] - foot[1], p[2] - foot[2]];
            let k = dot(along, up);
            along = [along[0] - k * up[0], along[1] - k * up[1], along[2] - k * up[2]];
            if dot(along, along) <= near2 {
                return steps;
            }
            // In the camera's own axes (columns of axes): right, up, back
            let d = [p[0] - c[0], p[1] - c[1], p[2] - c[2]];
            let local = [
                d[0] * a[0] + d[1] * a[3] + d[2] * a[6],
                d[0] * a[1] + d[1] * a[4] + d[2] * a[7],
                d[0] * a[2] + d[1] * a[5] + d[2] * a[8],
            ];
            let depth = -local[2];
            let seen = depth > 0.0
                && local[0].abs() <= depth * reach.tangents[0]
                && local[1].abs() <= depth * reach.tangents[1]
                && dot(local, local) <= window2;
            if seen { steps } else { 0 }
        })
        .collect()
}
