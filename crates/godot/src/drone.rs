//! The drone as the core flies it, for any of the host's nodes (a surface map's, a scene's): its pose (where its
//! camera is, which way it's turned, how big it is: world or map units, f64) and the core's scaling features
//! (eternal_return_core::features: the physics in fixed 0.01 s steps, the brake, auto scale, the scale and zoom
//! controls, lens clip, stop at surface), flown by the controller's raw axes as the scene maps and converts them (the
//! flight sticks through its rates, the feature controls through convert_control()), with no scale limit of its own:
//! the host draws everything about the camera in f64. The camera sits on the drone as the scene's rig has it; the host
//! shows the pose between the last two steps (shown()).

use crate::map::Flight;
use eternal_return_core::features::{Controls, Features, Frame, Pose, Settings, Target, convert_control};
use eternal_return_core::physics::{quat_multiply, rotation_matrix};
use eternal_return_core::rates::{FlightMode, Sticks, flight_mode_params, sticks_to_commands};
use eternal_return_core::{Commands, DroneParams, DroneState};
use eternal_return_engine::chart::V3;
use godot::prelude::{Basis, Vector3};

/// A surface map's drone starts this high over the surface in its own meters (auto scale keeps it there)
pub const DRONE_HEIGHT: f64 = 10.0;

pub struct Drone {
    pub pose: Pose,
    state: DroneState,
    pub features: Features,
}

impl Default for Drone {
    fn default() -> Self {
        Drone::new(None, [0.0; 3], 1.0)
    }
}

impl Drone {
    /// At position, scale world units a drone meter, turned as the scene's camera looks (its rotation less its own on
    /// the drone), its clip planes the scene's at that size
    pub fn new(flight: Option<&Flight>, position: V3, scale: f64) -> Drone {
        let mut orientation = [1.0, 0.0, 0.0, 0.0];
        if let Some(f) = flight
            && let Some(view) = f.camera_rotation
        {
            let c = f.camera;
            orientation = quat_multiply(view, [c[0], -c[1], -c[2], -c[3]]);
        }
        let clip = flight.map(|f| f.clip).unwrap_or([0.1, 1e4]);
        Drone {
            pose: Pose { position, orientation, scale },
            state: DroneState::default(),
            features: Features::new(clip[0] * scale, clip[1] * scale),
        }
    }

    /// A frame of dt flown by the controller's raw axes (as many as it has) and the keyboard's overrides (a control's
    /// effect by name, -1 to 1, one-way ones 0 to 1, as if its stick were moved that way: the scene's inverts don't
    /// apply to it), with the scene's settings; measure(the camera's position) is the host's measure of the selected
    /// object
    pub fn frame(
        &mut self,
        flight: &Flight,
        axes: &[f64],
        overrides: &dyn Fn(&str) -> Option<f64>,
        dt: f64,
        measure: &mut dyn FnMut(V3) -> Option<Target>,
    ) -> Frame {
        let s = &flight.settings;
        let three_d = s.mode == FlightMode::ThreeD;
        // A control's raw position: the keyboard's (made to read as the stick would, inverts and all), its axis's, or
        // its rest (one-way controls at the bottom of their stick, the 3D throttle at its middle)
        let raw = |name: &str, axis: Option<i64>, invert: bool, one_way: bool| -> f64 {
            let flip = |x: f64| if invert { -x } else { x };
            if let Some(effect) = overrides(name) {
                return flip(if one_way { 2.0 * effect - 1.0 } else { effect });
            }
            axis.and_then(|a| axes.get(a as usize).copied()).unwrap_or_else(|| flip(if one_way { -1.0 } else { 0.0 }))
        };
        let [ta, ya, pa, ra] = flight.axes;
        let sticks = Sticks {
            throttle: raw("throttle", ta, s.invert.throttle, !three_d && !s.throttle_centered),
            yaw: raw("yaw", ya, s.invert.yaw, false),
            pitch: raw("pitch", pa, s.invert.pitch, false),
            roll: raw("roll", ra, s.invert.roll, false),
        };
        let commands: Commands = sticks_to_commands(&sticks, s);
        let control = |name: &str| -> f64 {
            let Some((_, c)) = flight.controls.iter().find(|(n, _)| n == name) else { return 1.0 };
            convert_control(
                raw(name, c.axis, c.invert, c.one_way),
                c.invert,
                c.one_way,
                c.centered,
                c.deadzone,
                c.factor,
            )
        };
        let controls = Controls {
            commands,
            scale: control("scale"),
            zoom: control("zoom"),
            lens_clip: control("lens_clip"),
            brake: control("brake"),
        };
        let (level, limit) = flight_mode_params(s);
        let f = &flight.features;
        let settings = Settings {
            auto_scale: f.auto_scale,
            bounded: f.bounded,
            default_clip_start: f.default_clip_start,
            scale_lens_clip: f.scale_lens_clip,
            scale_lens_clip_zoom: f.scale_lens_clip_zoom,
            auto_brake: f.auto_brake,
            brake_factor: f.brake_factor,
            min_scale: 0.0,
            max_scale: f64::INFINITY,
            physics: DroneParams {
                mass: flight.mass,
                gravity: [0.0; 3],
                drag_coefficient: flight.drag_coefficient,
                air_density: flight.air_density,
                reference_area: flight.reference_area,
                ground_z: None,
                auto_level_strength: level,
                angle_limit: limit,
            },
            gravity: flight.gravity,
        };
        self.features.frame(&mut self.pose, &mut self.state, &controls, &settings, dt, measure)
    }

    /// The pose to show now (between the last two steps)
    pub fn shown(&self) -> Pose {
        self.features.shown(&self.pose)
    }

    /// The camera moved by the host itself (free flight)
    pub fn moved(&mut self, d: V3) {
        for (p, d) in self.pose.position.iter_mut().zip(d) {
            *p += d;
        }
        self.features.hold();
    }

    /// The host's units made s times bigger, its origin moved to offset (a surface map's loop or recenter): the pose
    /// and the features with them
    pub fn rescale(&mut self, s: f64, offset: V3) {
        let p = self.pose.position;
        self.pose.position = [offset[0] + s * p[0], offset[1] + s * p[1], offset[2] + s * p[2]];
        self.pose.scale *= s;
        self.features.rescale(s, offset);
    }

    fn camera_rotation(&self, flight: Option<&Flight>) -> [[f64; 3]; 3] {
        let c = flight.map(|f| f.camera).unwrap_or([1.0, 0.0, 0.0, 0.0]);
        rotation_matrix(quat_multiply(self.shown().orientation, c))
    }

    /// Which way the camera looks (shown), in the map's or Blender's axes (a unit vector)
    pub fn view(&self, flight: Option<&Flight>) -> V3 {
        let r = self.camera_rotation(flight);
        [-r[0][2], -r[1][2], -r[2][2]]
    }

    /// The camera's rotation (shown) in Godot's axes: the drone's, then the camera's own on it
    pub fn camera_basis(&self, flight: Option<&Flight>) -> Basis {
        let r = self.camera_rotation(flight);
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

/// The keyboard's overrides as the fly script hands them (a control's name to its effect)
pub fn overrides(keys: &godot::prelude::VarDictionary) -> std::collections::BTreeMap<String, f64> {
    use godot::prelude::GString;
    keys.iter_shared()
        .filter_map(|(k, v)| Some((k.try_to::<GString>().ok()?.to_string(), v.try_to::<f64>().ok()?)))
        .collect()
}
