//! The drone as the core flies it, for any of the host's nodes (a surface map's, a scene's): its pose (where its
//! camera is, which way it and its physics' frame are turned, how big it is: world or map units, f64) and the core's
//! flight features (eternal_return_core::features: the physics in fixed 0.01 s steps, the brake, auto scale, the scale
//! and zoom controls, lens clip, stop at surface, tidal lock, gravity, orbit, wrap, loop and the readouts), flown by
//! the controller's raw axes as the scene maps and converts them (the flight sticks through its rates, the feature
//! controls through convert_control()). The scale's limits apply only where the scene loops at them: the host draws
//! everything about the camera in f64. The camera sits on the drone as the scene's rig has it; the host shows the pose
//! between the last two steps (shown()). A follower (the spectator view) sets it to a pilot's as drawn (state(),
//! follow()) and flies nothing.

use crate::map::Flight;
use eternal_return_core::features::{
    Controls, Features, Frame, Pose, Readings, Settings, Surroundings, control_position, convert_control,
};
use eternal_return_core::physics::{quat_multiply, rotation_matrix};
use eternal_return_core::rates::{FlightMode, Sticks, flight_mode_params, sticks_to_commands};
use eternal_return_core::{Commands, DroneParams, DroneState};
use eternal_return_engine::chart::V3;
use godot::prelude::*;

/// A surface map's drone starts this high over the surface in its own meters (auto scale keeps it there)
pub const DRONE_HEIGHT: f64 = 10.0;

pub struct Drone {
    pub pose: Pose,
    state: DroneState,
    pub features: Features,
    /// The host's own clip start (drone meters; None: the scene's), in place of the scene's Clip Start (Bounded's lower
    /// bound) and the clip start it starts with: Godot's depth buffer on the screen tells apart a millionth of the
    /// distance with the near plane at 0.1, where Blender's flickered below the scenes' 0.5 (the Quest's can't: there
    /// it is 1, tests/xr_depth.gd)
    host_clip_start: Option<f64>,
    /// The scene's Clip Start (drone meters) as last flown, or as the drone was made: lens clip's rest without the
    /// host's own (clip_rest())
    scene_clip_start: f64,
    /// The scene's clip end (drone meters): where the view ends with lens clip untouched (lens_clip())
    scene_clip_end: f64,
    /// The drone camera's own size on the drone (the add-on's Drone_Camera scale, the Camera control's): the view is
    /// drawn as from a camera this many times the drone's size (view_scale()), the drone's own size, speed and
    /// flight as they are. In the headset that is the viewer's size: the world looks this many times smaller
    pub camera_scale: f64,
    /// What orbit turns the drone about, while its switch is on with something selected (the selected object's
    /// origin as the host measures it; world units): the HUD's Orbit Pivot marker
    pivot: Option<V3>,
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
            scene_clip_start: flight.map_or(clip[0], |f| f.features.default_clip_start),
            scene_clip_end: clip[1],
            camera_scale: 1.0,
            pivot: None,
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
        let mut commands: Commands = sticks_to_commands(&sticks, s);
        // A thrust given outright (newtons: a gamepad's, thirds of the most a map can set by its bumper and triggers,
        // whatever the map's Maximum Thrust): in place of the throttle stick's. Backward only in 3D mode, as the
        // stick's.
        if let Some(thrust) = overrides("thrust") {
            commands.thrust = if three_d { thrust } else { thrust.max(0.0) };
        }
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
        // The Camera control (the add-on's scale_camera()): the camera's own size, not the drone's, about the camera
        // itself (the eyes: the view is drawn about it), its clip planes with it with Scale Lens Clip with Camera.
        // The user's, 8 December 2026: "i want it to change the percieved scale of the user in vr, without changing
        // the drone scale or speed"
        let camera = control("camera");
        if camera != 1.0 && camera.is_finite() && camera > 0.0 && dt > 0.0 {
            let k = camera.powf(dt);
            self.camera_scale *= k;
            if features.scale_lens_clip_with_camera {
                self.features.clip_start *= k;
                self.features.clip_end *= k;
            }
        }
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
        self.scene_clip_start = f.default_clip_start;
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
            default_clip_start: self.clip_rest() * self.camera_scale,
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
        // The host's own move of the drone this frame ("shift_x", "shift_y", "shift_z" among the overrides: world
        // units, Godot's axes; the headset's Head Moves Drone, the head's own steps). Before the frame's steps, so
        // the first of them takes it as it takes the flight's: stop at surface holds a lean through the selected
        // object's surface as it holds a flight through it, and auto scale shrinks the drone as it nears
        if let (Some(x), Some(y), Some(z)) = (overrides("shift_x"), overrides("shift_y"), overrides("shift_z"))
            && [x, y, z].iter().all(|v| v.is_finite())
        {
            for (p, d) in self.pose.position.iter_mut().zip([x, -z, y]) {
                *p += d;
            }
        }
        let frame = self.features.frame(&mut self.pose, &mut self.state, &controls, &settings, dt, world);
        self.pivot = if controls.orbit > 0.0 { world.measure(self.pose.position).map(|t| t.origin) } else { None };
        frame
    }

    /// Where orbit's pivot is from the camera shown (world units, the map's axes; None with orbit off or nothing
    /// selected): what the HUD marks
    pub fn pivot_from_camera(&self) -> Option<V3> {
        let (pivot, c) = (self.pivot?, self.shown().position);
        Some([pivot[0] - c[0], pivot[1] - c[1], pivot[2] - c[2]])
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
                    // (the camera's size, as the add-on's readout reads the drone camera's world scale)
                    "Scale" => format!("Scale: {}", factor(scale + self.camera_scale.log10(), "x")),
                    "Scale Speed" => format!("Scale Speed: {}", factor(scale_speed, "x/s")),
                    // (this machine's clock, local time, as ISO 8601 with a space: YYYY-MM-DD HH:MM:SS)
                    "Date and Time" => clock(),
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
                // (a way alone, with nothing it points at: as far as FAR, which is as good as no distance)
                let r = rotation_matrix(self.shown().frame);
                [r[0][2] * flight.gravity * FAR, r[1][2] * flight.gravity * FAR, r[2][2] * flight.gravity * FAR]
            }
            None => return None,
        };
        // Its length is how far the point is (world units): the headset stands the horizon's down dot there, where
        // both eyes see it in one place. Held to FAR: a float32's squares overflow past 10^19, and Godot's Vector3
        // of a map's center 10^30 units off normalized to nothing ("Vector3 cannot be normalized")
        let length = (down[0] * down[0] + down[1] * down[1] + down[2] * down[2]).sqrt();
        if !(length > 0.0) {
            return None;
        }
        let k = if length > FAR { FAR / length } else { 1.0 };
        Some([k * down[0], k * down[1], k * down[2]])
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

    /// Lens clip now: how many times as far the view ends as the scene has it at the drone's size (1 untouched; the
    /// Lens Clip control without Bounded, or the drone scaled without Scale Lens Clip, move it)
    pub fn lens_clip(&self) -> f64 {
        let rest = self.scene_clip_end * self.pose.scale;
        if rest > 0.0 && rest.is_finite() { self.features.clip_end / rest } else { 1.0 }
    }

    /// The view's size: world units a meter of the viewer's (the drone's shown scale times the camera's own,
    /// camera_scale): what the host draws the map at one over
    pub fn view_scale(&self) -> f64 {
        self.shown().scale * self.camera_scale
    }

    /// The fog's distance now (world units) for a scene's (drone meters): the same share of the way to where the
    /// view ends as in the scene at rest, so the fog always hides that edge. With lens clip untouched that is the
    /// scene's at the drone's scale, growing and shrinking with the drone; the clip end pulled in or pushed out
    /// (lens_clip()) takes the fog with it. (At the drone's scale alone, a lens clip pulled in to see things up
    /// close ended the view short of the fog: the far side of a map cut off sharp. The user's, 7 December 2026:
    /// "have the fog follow the lens clip"; the add-on's fog the same, its solid_sky.fog_distance().)
    pub fn fog_distance(&self, scene: f64) -> f64 {
        if self.scene_clip_end > 0.0 { scene * self.shown_clip().1 / self.scene_clip_end } else { scene * self.shown().scale }
    }

    /// The clip start's rest (drone meters): the host's own, else the scene's Clip Start. Lens clip pushes the clip
    /// start out from it, and Bounded holds it there at the least.
    pub fn clip_rest(&self) -> f64 {
        self.host_clip_start.unwrap_or(self.scene_clip_start)
    }

    /// The drone as drawn now, for a follower (the spectator view): its pose as shown (where the camera is, the
    /// drone's and its frame's turns, its scale), the clip planes as shown (world units) and the clip start's rest
    /// (drone meters: the follower keeps the pilot's lens clip by it, its own clip start being another), and for the
    /// HUD its velocity and readouts. Every float exact (exact()).
    pub fn state(&self) -> serde_json::Value {
        use serde_json::json;
        let p = self.shown();
        let (start, end) = self.shown_clip();
        let r = self.features.readings;
        let readings = r.map_or(serde_json::Value::Null, |r| {
            json!({"altitude": r.altitude.map(exact), "below": r.below, "speed": r.speed.map(exact),
                   "scale": exact(r.scale), "scale_speed": exact(r.scale_speed)})
        });
        json!({
            "position": p.position.map(exact), "orientation": p.orientation.map(exact), "frame": p.frame.map(exact),
            "scale": exact(p.scale), "clip": [exact(start), exact(end)], "clip_rest": exact(self.clip_rest()),
            "camera_scale": exact(self.camera_scale),
            "velocity": self.state.velocity.map(exact), "readings": readings,
        })
    }

    /// The drone set to a pilot's (state()) and held there: shown() is then exactly the pilot's pose, nothing between
    /// steps, and no step is flown. The clip end the pilot's; the clip start the pilot's lens clip (its clip start over
    /// its rest) times this host's own rest, so a follower whose clip start differs (the Mac's 0.1 drone m, the
    /// headset's 1) draws as near as its own depth buffer is made for, pushed out by the pilot's lens clip alike.
    pub fn follow(&mut self, state: &serde_json::Value) -> Result<(), String> {
        let pose = Pose {
            position: floats(state, "position")?,
            orientation: floats(state, "orientation")?,
            frame: floats(state, "frame")?,
            scale: float(state, "scale")?,
        };
        let [start, end] = floats(state, "clip")?;
        let rest = float(state, "clip_rest")?;
        self.camera_scale = float(state, "camera_scale").unwrap_or(1.0);
        if !(pose.scale > 0.0 && pose.scale.is_finite() && pose.position.iter().all(|x| x.is_finite())) {
            return Err(format!("a drone of scale {} at {:?}", pose.scale, pose.position));
        }
        self.pose = pose;
        self.features.hold();
        self.features.clip_end = end;
        // (by the rests' ratio, 1 exactly where they're the same: the pilot's clip start to the last bit)
        self.features.clip_start = if rest > 0.0 { start * (self.clip_rest() / rest) } else { start };
        // (the HUD's: its velocity marker, its readouts)
        self.state.velocity = floats(state, "velocity").unwrap_or([0.0; 3]);
        self.features.readings = state.get("readings").filter(|r| r.is_object()).and_then(|r| {
            let maybe = |k: &str| r.get(k).filter(|v| !v.is_null()).map(|_| float(r, k)).transpose();
            Some(Readings {
                altitude: maybe("altitude").ok()?,
                below: r.get("below")?.as_bool()?,
                speed: maybe("speed").ok()?,
                scale: float(r, "scale").ok()?,
                scale_speed: float(r, "scale_speed").ok()?,
            })
        });
        Ok(())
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

/// The furthest a point the HUD marks is told to be (world units): what's further is given this far the same way
/// (Godot's float32 Vector3 squares its numbers to measure it: past 10^19 they overflow)
pub const FAR: f64 = 1e15;

/// A vector of the map's or Blender's axes (z up) in Godot's (y up): (x, z, -y)
pub fn godot_axes(v: V3) -> Vector3 {
    Vector3::new(v[0] as f32, v[2] as f32, -v[1] as f32)
}

/// A vector of Godot's axes in the map's or Blender's: (x, -z, y)
pub fn map_axes(v: Vector3) -> V3 {
    [v.x as f64, -v.z as f64, v.y as f64]
}

/// The flight states' version: a follower takes only its own
pub const STATE_VERSION: i64 = 1;

/// A map node's flight state (each node's flight_state(), the spectator view's): one line of JSON, the same frame on
/// every node kind: the version, the node's kind ("surface", "scene", ...), the map's name, the drone as drawn
/// (Drone::state()), the world the drone's pose is in, as the node's own exact text or value (null: one that never
/// changes), and the selected object's name (null: nothing selected)
pub fn flight_state(kind: &str, map: &str, drone: &Drone, world: serde_json::Value, selected: Option<&str>) -> String {
    state_frame(kind, map, drone, world, selected).to_string()
}

/// flight_state()'s frame as a value, for a node kind whose frames are drawn by more than the frame holds: its own keys
/// put beside the frame's (a Mandelbrot floor's look)
pub fn state_frame(
    kind: &str,
    map: &str,
    drone: &Drone,
    world: serde_json::Value,
    selected: Option<&str>,
) -> serde_json::Value {
    serde_json::json!({
        "v": STATE_VERSION, "kind": kind, "map": map, "drone": drone.state(), "world": world, "selected": selected,
    })
}

/// A flight state read for a follower, a node of that kind flying that map: the state, or what's wrong with it for
/// this node
pub fn read_state(text: &str, kind: &str, map: &str) -> Result<serde_json::Value, String> {
    let state: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("a flight state unread: {e}"))?;
    let version = state.get("v").and_then(|v| v.as_i64());
    if version != Some(STATE_VERSION) {
        return Err(format!("a flight state of version {version:?}, not {STATE_VERSION}"));
    }
    let theirs = state.get("kind").and_then(|k| k.as_str()).unwrap_or("");
    if theirs != kind {
        return Err(format!("a {theirs} map's flight state, for a {kind} map"));
    }
    let flown = state.get("map").and_then(|m| m.as_str()).unwrap_or("");
    if flown != map {
        return Err(format!("the flight state of {flown}, not {map}"));
    }
    Ok(state)
}

/// A float as a flight state writes it: as text, the shortest that reads back as the same f64 (plain within
/// 1e-5..1e16, in powers of ten past them). Read back by Rust's own parse (float()), which is exact: serde_json's
/// rounds a number's 17 digits twice and lands an ulp off now and then, and its exact parser (float_roundtrip) is a
/// feature of the whole build, which would change how every map's numbers are read too.
pub fn exact(x: f64) -> serde_json::Value {
    let plain = x == 0.0 || (1e-5..1e16).contains(&x.abs());
    serde_json::Value::String(if plain { format!("{x}") } else { format!("{x:e}") })
}

/// The float written as exact() writes it under key
pub fn float(value: &serde_json::Value, key: &str) -> Result<f64, String> {
    let text = value.get(key).and_then(|v| v.as_str()).ok_or_else(|| format!("{key}: missing"))?;
    text.parse().map_err(|_| format!("{key}: {text} isn't a number"))
}

/// N floats written as exact() writes them, a list under key
pub fn floats<const N: usize>(value: &serde_json::Value, key: &str) -> Result<[f64; N], String> {
    let list = value.get(key).and_then(|v| v.as_array()).filter(|l| l.len() == N);
    let list = list.ok_or_else(|| format!("{key}: not {N} numbers"))?;
    let mut out = [0.0; N];
    for (x, v) in out.iter_mut().zip(list) {
        let text = v.as_str().ok_or_else(|| format!("{key}: not text"))?;
        *x = text.parse().map_err(|_| format!("{key}: {text} isn't a number"))?;
    }
    Ok(out)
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

/// This machine's date and time, local, as YYYY-MM-DD Www HH:MM:SS, the day of the week (Wed) between the date and the
/// time (Godot's Time: the system's clock and zone; its weekday counts from Sunday = 0)
fn clock() -> String {
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let now = godot::classes::Time::singleton().get_datetime_dict_from_system_ex().utc(false).done();
    let part = |key: &str| now.get(key).and_then(|v| v.try_to::<i64>().ok()).unwrap_or(0);
    format!(
        "{:04}-{:02}-{:02} {} {:02}:{:02}:{:02}",
        part("year"),
        part("month"),
        part("day"),
        DAYS[part("weekday").rem_euclid(7) as usize],
        part("hour"),
        part("minute"),
        part("second")
    )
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
pub fn hud_dictionary(flight: &Flight, features: &crate::map::Features, drone: &Drone) -> godot::prelude::VarDictionary {
    use godot::prelude::{Array, ToGodot, Variant, Vector2};
    let mut out = godot::prelude::VarDictionary::new();
    let h = flight.hud;
    out.set("ring", h.ring);
    out.set("crosshairs", h.crosshairs);
    out.set("gimbals", h.gimbals);
    out.set("gimbal_values", h.gimbal_values);
    out.set("deadzones", h.deadzones);
    out.set("translucent", h.translucent);
    out.set("orbit_pivot", h.orbit_pivot);
    out.set("velocity", features.velocity);
    let mut bands: Array<Variant> = Array::new();
    for axis in 0..4 {
        let band = deadzone_band(flight, axis).unwrap_or((f64::NAN, f64::NAN));
        bands.push(&Vector2::new(band.0 as f32, band.1 as f32).to_variant());
    }
    out.set("bands", &bands);
    // Orbit's pivot from the camera (Godot's axes, world units; zero with orbit off or nothing selected): held within
    // FAR, the way to it kept
    let pivot = drone.pivot_from_camera().map_or(godot::prelude::Vector3::ZERO, |v| {
        let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let k = if length > FAR { FAR / length } else { 1.0 };
        godot_axes([k * v[0], k * v[1], k * v[2]])
    });
    out.set("pivot", pivot);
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

/// A flight state a share t of the way from one (a) to the next (b), for a spectator's picture between two that came
/// (the pilot's frames and the spectator's don't fall together: shown as they come, a 72-a-second flight on a
/// 60-a-second screen stutters): the drone's pose and clip planes between the two (Pose::between(), the planes by
/// the same share of their ratios), all else b's. Two states of different worlds (a loop or a recenter between them:
/// their numbers aren't of one space), maps or kinds give b as it is, as does anything unread.
pub fn blend_states(a: &str, b: &str, t: f64) -> String {
    let blended = || -> Option<String> {
        let from: serde_json::Value = serde_json::from_str(a).ok()?;
        let mut to: serde_json::Value = serde_json::from_str(b).ok()?;
        if ["v", "kind", "map", "world"].iter().any(|key| from.get(key) != to.get(key)) {
            return None;
        }
        let pose = |state: &serde_json::Value| -> Option<(Pose, [f64; 2])> {
            let drone = state.get("drone")?;
            let pose = Pose {
                position: floats(drone, "position").ok()?,
                orientation: floats(drone, "orientation").ok()?,
                frame: floats(drone, "frame").ok()?,
                scale: float(drone, "scale").ok()?,
            };
            Some((pose, floats(drone, "clip").ok()?))
        };
        let ((before, clip_before), (after, clip_after)) = (pose(&from)?, pose(&to)?);
        let shown = before.between(&after, t);
        let clip = [0, 1].map(|k| {
            let (x, y) = (clip_before[k], clip_after[k]);
            if x > 0.0 && y > 0.0 { x * (y / x).powf(t) } else { y }
        });
        let drone = to.get_mut("drone")?.as_object_mut()?;
        drone.insert("position".into(), shown.position.map(exact).to_vec().into());
        drone.insert("orientation".into(), shown.orientation.map(exact).to_vec().into());
        drone.insert("frame".into(), shown.frame.map(exact).to_vec().into());
        drone.insert("scale".into(), exact(shown.scale));
        drone.insert("clip".into(), clip.map(exact).to_vec().into());
        Some(to.to_string())
    };
    if !(t < 1.0) {
        return b.to_string();
    }
    blended().unwrap_or_else(|| b.to_string())
}

/// For link.gd: `ErFlight.blend(a, b, t)`
#[derive(GodotClass)]
#[class(base = Object, no_init)]
pub struct ErFlight {}

#[godot_api]
impl ErFlight {
    /// blend_states(): the flight state a share t of the way from a to b
    #[func]
    fn blend(a: GString, b: GString, t: f64) -> GString {
        GString::from(blend_states(&a.to_string(), &b.to_string(), t.max(0.0)).as_str())
    }
}
