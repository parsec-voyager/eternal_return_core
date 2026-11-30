//! The view's reach ([`eternal_return_engine::view`]) where it's known: a camera looking down -z over a flat level,
//! pieces near the point below it shown whatever the view, pieces in its view within the window shown, those behind it,
//! past its sides or past the window not. (On real levels it's held against the add-on's numpy in flight: its
//! tools/probes/view_check.py.)

use eternal_return_engine::view::{Reach, shown};

#[test]
fn what_a_camera_looking_down_shows() {
    // Right +x, up +y, back +z: looking down -z; 45 degrees either way; the level the plane z = 0, its up +z
    let reach = Reach {
        camera: [0.0, 0.0, 10.0],
        axes: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        tangents: [1.0, 1.0],
        window: 20.0,
        center_point: [0.0, 0.0, 0.0],
        center_up: [0.0, 0.0, 1.0],
        near: 2.0,
    };
    let points = [
        [1.0, 1.0, 0.0],    // near the point below: shown
        [8.0, 0.0, 0.0],    // in view (8 across at 10 down)
        [15.0, 0.0, 0.0],   // past the view's side
        [5.0, 0.0, 20.0],   // behind the camera, 5 along the level
        [0.0, 6.0, -20.0],  // in view, but 30 away: past the window
        [0.0, 0.0, 30.0],   // above the camera: its point along the level is the camera's own, near
    ];
    assert_eq!(shown(&points, &reach, 7), vec![7, 7, 0, 0, 0, 7]);
}
