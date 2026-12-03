//! The drone as the core flies it, for any of the host's nodes (a surface map's, a scene's): its pose (where its
//! camera is, which way it and its physics' frame are turned, how big it is: world or map units, f64) and the core's
//! flight features (eternal_return_core::features: the physics in fixed 0.01 s steps, the brake, auto scale, the scale
//! and zoom controls, lens clip, stop at surface, tidal lock, gravity, orbit, wrap, loop and the readouts), flown by
//! the controller's raw axes as the scene maps and converts them (the flight sticks through its rates, the feature
//! controls through convert_control()). The scale's limits apply only where the scene loops at them: the host draws
//! everything about the camera in f64. The camera sits on the drone as the scene's rig has it; the host shows the pose
//! between the last two steps (shown()).

use crate::map::Flight;
use eternal_return_core::features::{
    Controls, Features, Frame, Pose, Readings, Settings, Surroundings, control_position, convert_control,
};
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
    /// The host's own clip start (drone meters; None: the scene's), in place of the scene's Clip Start (Bounded's lower
    /// bound) and the clip start it starts with: Godot's depth buffer on the screen tells apart a millionth of the
    /// distance with the near plane at 0.1, where Blender's flickered below the scenes' 0.5 (the Quest's can't: there
    /// it stays 0.5, tests/xr_depth.gd)
    host_clip_start: Option<f64>,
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
            pose: Pose { position, orientation, frame: [1.0, 0.0, 0.0, 0.0], scale },
            state: DroneState::default(),
            features: Features::new(clip[0] * scale, clip[1] * scale),
            host_clip_start: None,
        }
    }

    /// The host's clip start (drone meters; None: the scene's) from here on, and the clip start now with it
    pub fn set_host_clip_start(&mut self, drone_meters: Option<f64>) {
        self.host_clip_start = drone_meters;
        if let Some(c) = drone_meters {
            self.features.clip_start = c * self.pose.scale;
        }
    }

    /// A frame of dt flown by the controller's raw axes (as many as it has; NaN for one that hasn't reported yet: at
    /// rest) and the keyboard's overrides (a control's
    /// effect by name, -1 to 1, one-way ones 0 to 1, as if its stick were moved that way: the scene's inverts don't
    /// apply to it), with the scene's settings, through what the host knows of its surroundings (world: the selected
    /// object measured, a surface crossed)
    pub fn frame(
        &mut self,
        flight: &Flight,
        features: &crate::map::Features,
        axes: &[f64],
        overrides: &dyn Fn(&str) -> Option<f64>,
        dt: f64,
        world: &mut dyn Surroundings,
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
            // An axis the controller hasn't reported yet (NaN) or doesn't have is at rest too
            axis.and_then(|a| axes.get(a as usize).copied())
                .filter(|x| x.is_finite())
                .unwrap_or_else(|| flip(if one_way { -1.0 } else { 0.0 }))
        };
        let [ta, ya, pa, ra] = flight.axes;
        let sticks = Sticks {
            throttle: raw("throttle", ta, s.invert.throttle, !three_d && !s.throttle_centered),
            yaw: raw("yaw", ya, s.invert.yaw, false),
            pitch: raw("pitch", pa, s.invert.pitch, false),
            roll: raw("roll", ra, s.invert.roll, false),
        };
        let commands: Commands = sticks_to_commands(&sticks, s);
        let position = |name: &str| -> Option<f64> {
            let (_, c) = flight.controls.iter().find(|(n, _)| n == name)?;
            Some(control_position(raw(name, c.axis, c.invert, c.one_way), c.invert, c.one_way, c.centered, c.deadzone))
        };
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
            orbit: position("orbit").unwrap_or(0.0),
        };
        let (level, limit) = flight_mode_params(s);
        let f = features;
        // The scale's limits only where the scene loops at them: a float64 host needs none of its own. The loop's
        // factor no more than their ratio, as the add-on keeps it, so a loop always lands within them.
        let (min_scale, max_scale) = if f.loop_on { (f.min_scale, f.max_scale) } else { (0.0, f64::INFINITY) };
        let loop_factor = f.loop_on.then(|| f.loop_factor.min(f.max_scale / f.min_scale));
        let settings = Settings {
            auto_scale: f.auto_scale,
            auto_scale_mesh: f.auto_scale_mesh,
            auto_scale_max_distance: f.auto_scale_max_distance,
            auto_scale_max_at_start: f.auto_scale_max_at_start,
            auto_scale_axes: f.auto_scale_axes.get(),
            bounded: f.bounded,
            default_clip_start: self.host_clip_start.unwrap_or(f.default_clip_start),
            scale_lens_clip: f.scale_lens_clip,
            scale_lens_clip_zoom: f.scale_lens_clip_zoom,
            auto_brake: f.auto_brake,
            brake_factor: f.brake_factor,
            min_scale,
            max_scale,
            loop_factor,
            loops_go_deeper: false,
            tidal_lock: f.tidal_lock,
            tidal_lock_mesh: f.tidal_lock_mesh,
            tidal_lock_axes: f.tidal_lock_axes.get(),
            gravity_mesh: f.gravity_mesh,
            orbit_axes: f.orbit_axes,
            camera: flight.camera,
            camera_tilt: f.camera_tilt,
            wrap: f.wrap.get(),
            unit_log2: f.unit_log2,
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
        self.features.frame(&mut self.pose, &mut self.state, &controls, &settings, dt, world)
    }

    /// The HUD's readouts as the add-on writes them (its readouts.py), those the scene shows, a line each
    pub fn readouts(&self, flight: &Flight) -> String {
        let Some(r) = self.features.readings else { return String::new() };
        let Readings { altitude, below, speed, scale, scale_speed } = r;
        flight
            .features
            .readouts
            .iter()
            .filter_map(|name| {
                Some(match name.as_str() {
                    "Altitude" => format!("Altitude: {}", length(altitude, "m", below)),
                    "Speed" => format!("Speed: {}", length(speed, "m/s", false)),
                    "Scale" => format!("Scale: {}", factor(scale, "x")),
                    "Scale Speed" => format!("Scale Speed: {}", factor(scale_speed, "x/s")),
                    _ => return None,
                })
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The readouts with the Altitude a host's own measure, meters (an Earth's: to its tiles' nearest ground, where
    /// auto scale measures the drone's height over the valley), negative under the ground
    pub fn readouts_over(&self, flight: &Flight, altitude: Option<f64>) -> String {
        let all = self.readouts(flight);
        let Some(meters) = altitude.filter(|m| m.is_finite()) else { return all };
        let line = format!("Altitude: {}", length((meters != 0.0).then(|| meters.abs().log10()), "m", meters < 0.0));
        all.lines().map(|l| if l.starts_with("Altitude:") { line.as_str() } else { l }).collect::<Vec<_>>().join("\n")
    }

    /// The drone's velocity (world or map axes, drone meters a second)
    pub fn velocity(&self) -> V3 {
        self.state.velocity
    }

    /// What the HUD's horizon is level with, from the camera shown (the add-on's get_horizon_level()), in the map's or
    /// Blender's axes: toward the selected object (target: its origin and its nearest surface point; with Horizon's
    /// Mesh the point, else the origin, a surface map's center) along auto scale's Split Axes, or with nothing selected
    /// the way the drone's gravity pulls (down the frame's Z at its strength); None while hidden or with no down. From
    /// the camera moved by offset (world units: the headset's eyes, off the camera by however the head leans, so the
    /// dot lies on the pivot as the eyes see it)
    pub fn horizon_down(
        &self,
        flight: &Flight,
        features: &crate::map::Features,
        target: Option<(V3, Option<V3>)>,
        offset: V3,
    ) -> Option<V3> {
        if !features.horizon {
            return None;
        }
        let down = match target {
            Some((origin, nearest)) => {
                let point = if features.horizon_mesh { nearest.unwrap_or(origin) } else { origin };
                let c = self.shown().position;
                let c = [c[0] + offset[0], c[1] + offset[1], c[2] + offset[2]];
                let way = [point[0] - c[0], point[1] - c[1], point[2] - c[2]];
                features.auto_scale_axes.get().map_or(way, |a| a.project(way))
            }
            None if flight.gravity != 0.0 => {
                let r = rotation_matrix(self.shown().frame);
                [r[0][2] * flight.gravity, r[1][2] * flight.gravity, r[2][2] * flight.gravity]
            }
            None => return None,
        };
        (down.iter().any(|x| *x != 0.0)).then_some(down)
    }

    /// The pose to show now (between the last two steps)
    pub fn shown(&self) -> Pose {
        self.features.shown(&self.pose)
    }

    /// The clip planes at the pose shown (world units): the features' are the last step's, and drawn with the shown
    /// pose's scale they went back and forth by the step's scaling every other frame (the clip end 50,000 then 49,714
    /// drone m: things at either plane flickered)
    pub fn shown_clip(&self) -> (f64, f64) {
        let k = if self.pose.scale > 0.0 { self.shown().scale / self.pose.scale } else { 1.0 };
        (self.features.clip_start * k, self.features.clip_end * k)
    }

    /// The camera moved by the host itself (free flight)
    pub fn moved(&mut self, d: V3) {
        for (p, d) in self.pose.position.iter_mut().zip(d) {
            *p += d;
        }
        self.features.hold();
    }

    /// The drone made k times its size where it is, standing still (the host put it somewhere else: a place to look
    /// from), its clip planes with it
    pub fn rescale_about_camera(&mut self, k: f64) {
        if k.is_finite() && k > 0.0 {
            self.pose.scale *= k;
            self.features.clip_start *= k;
            self.features.clip_end *= k;
        }
        self.state = DroneState::default();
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

/// SI prefixes by thousands from yocto to yotta (the add-on's readouts.PREFIXES: ronto, quecto, ronna and quetta left
/// out, as "320 rm" reads as nothing)
const PREFIXES: [&str; 17] = ["y", "z", "a", "f", "p", "n", "µ", "m", "", "k", "M", "G", "T", "P", "E", "Z", "Y"];

/// A positive number given as its log10, to three significant figures: (its digits, the power of ten of the first)
fn figures(log10: f64) -> (f64, i32) {
    let mut power = log10.floor();
    let mut mantissa = 10f64.powf(log10 - power);
    // Rounded up to 10.0 (9.996), it's the next power's 1.00
    if (mantissa * 100.0).round() / 100.0 >= 10.0 {
        (power, mantissa) = (power + 1.0, 1.0);
    }
    (mantissa, power as i32)
}

/// mantissa x 10^power written out to three significant figures
fn plain(mantissa: f64, power: i32) -> String {
    format!("{:.*}", (2 - power).max(0) as usize, mantissa * 10f64.powi(power))
}

/// A length (or a speed, unit "m/s") from its log10 in meters with an SI prefix, to three figures (12.3 km); past the
/// prefixes in powers of ten (1.23e45 m); None is 0
fn length(log10: Option<f64>, unit: &str, negative: bool) -> String {
    let Some(log10) = log10 else { return format!("0 {unit}") };
    let (mantissa, power) = figures(log10);
    let thousands = power.div_euclid(3);
    let minus = if negative { "-" } else { "" };
    if (-8..=8).contains(&thousands) {
        let prefix = PREFIXES[(thousands + 8) as usize];
        return format!("{minus}{} {prefix}{unit}", plain(mantissa, power - 3 * thousands));
    }
    format!("{minus}{mantissa:.2}e{power} {unit}")
}

/// A factor (a scale, a scale's change a second) from its log10, to three figures: 0.0123x, 456x, 1.23e-15x
fn factor(log10: f64, unit: &str) -> String {
    let (mantissa, power) = figures(log10);
    if (-3..=4).contains(&power) {
        return format!("{}{unit}", plain(mantissa, power));
    }
    format!("{mantissa:.2}e{power}{unit}")
}

/// The HUD's settings for main.gd's hud.gd: its switches, the velocity marker's, and each gimbal axis's (0-3)
/// deadzone band (the stick positions the deadzone of the control on that axis takes in, low to high, NaN for none:
/// the add-on's hud.deadzone_band())
pub fn hud_dictionary(flight: &Flight, features: &crate::map::Features) -> godot::prelude::VarDictionary {
    use godot::prelude::{Array, ToGodot, Variant, Vector2};
    let mut out = godot::prelude::VarDictionary::new();
    let h = flight.hud;
    out.set("ring", h.ring);
    out.set("crosshairs", h.crosshairs);
    out.set("gimbals", h.gimbals);
    out.set("gimbal_values", h.gimbal_values);
    out.set("deadzones", h.deadzones);
    out.set("velocity", features.velocity);
    let mut bands: Array<Variant> = Array::new();
    for axis in 0..4 {
        let band = deadzone_band(flight, axis).unwrap_or((f64::NAN, f64::NAN));
        bands.push(&Vector2::new(band.0 as f32, band.1 as f32).to_variant());
    }
    out.set("bands", &bands);
    out
}

/// The deadzone band of the control on controller axis `axis` (the add-on's hud.deadzone_band()): about the center,
/// or for a one-way control on its whole stick (a throttle not centered, outside 3D) at its resting end
fn deadzone_band(flight: &Flight, axis: i64) -> Option<(f64, f64)> {
    let s = &flight.settings;
    let three_d = s.mode == FlightMode::ThreeD;
    let sticks = [
        (flight.axes[0], s.deadzone.throttle, s.invert.throttle, !s.throttle_centered && !three_d),
        (flight.axes[1], s.deadzone.yaw, s.invert.yaw, false),
        (flight.axes[2], s.deadzone.pitch, s.invert.pitch, false),
        (flight.axes[3], s.deadzone.roll, s.invert.roll, false),
    ];
    // The add-on's order of controls: the sticks, then the rest (the click among them)
    let found = sticks
        .iter()
        .find(|(a, ..)| *a == Some(axis))
        .map(|&(_, d, i, w)| (d, i, w))
        .or_else(|| {
            flight
                .controls
                .iter()
                .find(|(_, c)| c.axis == Some(axis))
                .map(|(_, c)| (c.deadzone, c.invert, c.one_way && !c.centered))
        })
        .or_else(|| {
            (flight.click == Some(axis)).then_some((flight.click_deadzone, flight.click_invert, !flight.click_centered))
        });
    let (deadzone, invert, whole_stick) = found?;
    let deadzone = deadzone.min(1.0);
    if deadzone <= 0.0 {
        return None;
    }
    if whole_stick {
        let edge = 2.0 * deadzone - 1.0;
        return Some(if invert { (-edge, 1.0) } else { (-1.0, edge) });
    }
    Some((-deadzone, deadzone))
}
