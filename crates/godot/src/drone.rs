//! The drone as the core flies it, for any of the host's nodes (a surface map's, a scene's): its sticks turned into
//! thrust and rates by the scene's settings (the core's rates), its physics stepped in its own meters (the core's
//! step()), gravity toward what it's pulled to, and moved at auto scale's size (world units a drone meter: the host
//! keeps it in step with how far the drone is from what auto scale measures to, so it shrinks as it nears it and a
//! dive goes on; a surface map's: its height over DRONE_HEIGHT). Map or world units in the map's or Blender's axes (z
//! up); the camera sits on the drone as the scene's rig has it.

use crate::map::Flight;
use eternal_return_core::physics::{quat_multiply, rotation_matrix};
use eternal_return_core::rates::{Sticks, flight_mode_params, sticks_to_commands};
use eternal_return_core::{DroneParams, DroneState};
use eternal_return_engine::chart::V3;
use godot::prelude::{Basis, Vector3};

/// A surface map's drone: its height over the surface in its own meters, which auto scale keeps
pub const DRONE_HEIGHT: f64 = 10.0;

/// The drone's velocity (its meters a second) and orientation; its place is the host's camera's
#[derive(Default)]
pub struct Drone {
    state: DroneState,
}

impl Drone {
    /// Turned as the scene's camera looks: the camera's rotation less its own on the drone
    pub fn new(flight: Option<&Flight>) -> Drone {
        let mut drone = Drone::default();
        if let Some(flight) = flight
            && let Some(view) = flight.camera_rotation
        {
            let c = flight.camera;
            drone.state.orientation = quat_multiply(view, [c[0], -c[1], -c[2], -c[3]]);
        }
        drone
    }

    /// Flown by raw sticks (throttle, yaw, pitch, roll: -1 to 1, as the controller reports them) for dt, pulled
    /// against `away` (from what gravity pulls toward), at `scale` world units a drone meter: the camera's move
    pub fn fly(&mut self, flight: &Flight, sticks: [f64; 4], dt: f64, away: V3, scale: f64) -> V3 {
        let [throttle, yaw, pitch, roll] = sticks;
        let commands = sticks_to_commands(&Sticks { throttle, yaw, pitch, roll }, &flight.settings);
        let (level, limit) = flight_mode_params(&flight.settings);
        let length = (away[0] * away[0] + away[1] * away[1] + away[2] * away[2]).sqrt();
        let pull = if length > 0.0 { flight.gravity.abs() / length } else { 0.0 };
        let params = DroneParams {
            mass: flight.mass,
            gravity: [-away[0] * pull, -away[1] * pull, -away[2] * pull],
            drag_coefficient: flight.drag_coefficient,
            air_density: flight.air_density,
            reference_area: flight.reference_area,
            ground_z: None,
            auto_level_strength: level,
            angle_limit: limit,
        };
        let next = eternal_return_core::step(&self.state, &commands, &params, dt);
        self.state = DroneState { position: [0.0; 3], velocity: next.velocity, orientation: next.orientation };
        [next.position[0] * scale, next.position[1] * scale, next.position[2] * scale]
    }

    /// The drone stopped at a surface (the add-on's stop_at_surface()): its velocity into it, against `away` (a unit
    /// vector out of it), taken away
    pub fn stop_into(&mut self, away: V3) {
        let v = self.state.velocity;
        let into = v[0] * away[0] + v[1] * away[1] + v[2] * away[2];
        if into < 0.0 {
            self.state.velocity = [v[0] - into * away[0], v[1] - into * away[1], v[2] - into * away[2]];
        }
    }

    /// Which way the camera looks, in the map's or Blender's axes (a unit vector)
    pub fn view(&self, flight: Option<&Flight>) -> V3 {
        let c = flight.map(|f| f.camera).unwrap_or([1.0, 0.0, 0.0, 0.0]);
        let r = rotation_matrix(quat_multiply(self.state.orientation, c));
        [-r[0][2], -r[1][2], -r[2][2]]
    }

    /// The camera's rotation in Godot's axes: the drone's, then the camera's own on it
    pub fn camera_basis(&self, flight: Option<&Flight>) -> Basis {
        let c = flight.map(|f| f.camera).unwrap_or([1.0, 0.0, 0.0, 0.0]);
        let r = rotation_matrix(quat_multiply(self.state.orientation, c));
        let column = |j: usize| godot_axes([r[0][j], r[1][j], r[2][j]]);
        Basis::from_cols(column(0), column(1), column(2))
    }
}

/// A vector of the map's or Blender's axes (z up) in Godot's (y up): (x, z, -y)
pub fn godot_axes(v: V3) -> Vector3 {
    Vector3::new(v[0] as f32, v[2] as f32, -v[1] as f32)
}

/// A vector of Godot's axes in the map's or Blender's: (x, -z, y)
pub fn map_axes(v: Vector3) -> V3 {
    [v.x as f64, -v.z as f64, v.y as f64]
}
