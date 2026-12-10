//! A scene's flight as Blender's add-on keeps it, for any host (Godot's nodes, Blender's thin caller over the core):
//! the scene's settings groups (the add-on's own names, as its exporter writes them and a host edits them live) made
//! into the flight the core flies (flight_of(): the stick settings, which controller axis is each stick and feature
//! control, the physics, the camera on the drone, the flight features' settings and the HUD's switches), the scaling
//! configs a click applies (apply_config(), configs()), and the selection's rules (Live, Selection). Moved here from
//! the Godot host (its map.rs), 10 December 2026, so Blender's add-on flies by the same code (TODO.md section 9).

use crate::V3;
use eternal_return_core::Quat;
use eternal_return_core::features::{OrbitAxes, SplitAxes, Wrap};
use eternal_return_core::physics::{quat_from_euler_xyz, quat_multiply};
use eternal_return_core::rates::{FlightMode, RotationAxes, StickAxes, StickSettings};
use serde_json::Value;

/// The scene's flight as the core flies it: the stick settings, which controller axis is each stick (throttle, yaw,
/// pitch, roll; None: unmapped), the drone's physics (gravity: its pull's strength, toward
/// the surface), and its camera: its rotation in the map's axes at the start, and on the drone
#[derive(Debug)]
pub struct Flight {
    pub settings: StickSettings,
    pub axes: [Option<i64>; 4],
    pub mass: f64,
    pub drag_coefficient: f64,
    pub air_density: f64,
    pub reference_area: f64,
    pub gravity: f64,
    pub camera_rotation: Option<Quat>,
    pub camera: Quat,
    /// The click (select what the view points at): its controller axis, inverted, centered, deadzone
    pub click: Option<i64>,
    pub click_invert: bool,
    pub click_centered: bool,
    pub click_deadzone: f64,
    /// Auto Deselect (letting go of the click lets go of the object), and a selection the scene pins
    pub auto_deselect: bool,
    /// Select Nearest: the selection follows the object nearest the drone (its config and all)
    pub select_nearest: bool,
    /// The HUD's switches
    pub hud: Hud,
    pub pinned: Option<String>,
    /// The drone's scale at the start (world units a drone meter)
    pub drone_scale: f64,
    /// The camera's horizontal field of view (degrees), from its lens and sensor
    pub fov: Option<f64>,
    /// The scaling features' controls (scale, zoom, lens clip, brake, camera: each its axis and conversion) and settings
    pub controls: Vec<(String, Control)>,
    pub features: Features,
    /// The camera's clip planes (drone meters)
    pub clip: [f64; 2],
}

/// The HUD's switches (the add-on's DroneHUD): the ring, crosshairs, gimbals with their values and deadzones, and
/// whether all of it is drawn translucent, and whether orbit's pivot is marked
#[derive(Clone, Copy, Debug)]
pub struct Hud {
    pub ring: bool,
    pub crosshairs: bool,
    pub gimbals: bool,
    pub gimbal_values: bool,
    pub deadzones: bool,
    pub translucent: bool,
    pub orbit_pivot: bool,
}

/// A feature control: its controller axis, and how its raw position converts (features::convert_control())
#[derive(Clone, Debug)]
pub struct Control {
    pub axis: Option<i64>,
    pub invert: bool,
    pub one_way: bool,
    pub centered: bool,
    pub deadzone: f64,
    pub factor: f64,
}

/// The scene's settings for the flight features (eternal_return_core::features::Settings without the physics), as a
/// scaling config can change them: auto scale with its Mesh setting and Split Axes; the scale's limits and the loop
/// (on, and its factor), and whether the host holds the limits without it; tidal lock; gravity's Mesh setting; orbit's
/// axes and the camera's tilt; wrap; the meters a unit is (log2); and the HUD's readouts shown
#[derive(Clone, Debug)]
pub struct Features {
    pub auto_scale: bool,
    pub auto_scale_mesh: bool,
    /// Past this distance (where the object was selected; 0: none), auto scale holds the drone's scale
    pub auto_scale_max_distance: f64,
    /// Max Distance From the Start (the add-on's default: on, for a map exported before it)
    pub auto_scale_max_at_start: bool,
    pub auto_scale_axes: Axes,
    pub bounded: bool,
    pub default_clip_start: f64,
    pub scale_lens_clip: bool,
    pub scale_lens_clip_zoom: bool,
    /// The clip planes scaled with the Camera control (the add-on's Scale Lens Clip with Camera)
    pub scale_lens_clip_with_camera: bool,
    pub auto_brake: bool,
    pub brake_factor: f64,
    pub min_scale: f64,
    pub max_scale: f64,
    pub loop_on: bool,
    pub loop_factor: f64,
    /// The scale's limits held where the scene doesn't loop at them: not a scene setting but the host's (Live's
    /// set_hold_limits(): a float32 host's), off from flight_of(), and off on a surface map, whose loops are the host's
    pub hold_limits: bool,
    pub tidal_lock: bool,
    pub tidal_lock_mesh: bool,
    pub tidal_lock_axes: Axes,
    pub gravity_mesh: bool,
    /// The HUD's horizon (level with the selected object, its surface with its Mesh setting, else gravity) and
    /// velocity marker shown
    pub horizon: bool,
    pub horizon_mesh: bool,
    pub velocity: bool,
    pub orbit_axes: OrbitAxes,
    pub camera_tilt: f64,
    pub wrap: WrapSettings,
    pub unit_log2: f64,
    pub readouts: Vec<String>,
}

/// Auto scale's or tidal lock's Split Axes as the scene has them: on or off, which of X, Y and Z, their rotation
#[derive(Clone, Copy, Debug)]
pub struct Axes {
    pub split: bool,
    pub on: [bool; 3],
    pub rotation: Quat,
}

impl Axes {
    pub fn get(&self) -> Option<SplitAxes> {
        self.split.then_some(SplitAxes { axes: self.on, rotation: self.rotation })
    }
}

/// Wrap as the scene has it: on or off, Split Axes with each axis's on and range, the one range without it, the
/// ranges' rotation, and the Pivot (on or off, where: the frame's units)
#[derive(Clone, Copy, Debug)]
pub struct WrapSettings {
    pub on: bool,
    pub split: bool,
    pub range: (f64, f64),
    pub split_on: [bool; 3],
    pub ranges: [(f64, f64); 3],
    pub rotation: Quat,
    pub custom_pivot: bool,
    pub pivot: V3,
}

impl WrapSettings {
    pub fn get(&self) -> Option<Wrap> {
        if !self.on {
            return None;
        }
        let ranges =
            std::array::from_fn(
                |k| if self.split { self.split_on[k].then_some(self.ranges[k]) } else { Some(self.range) },
            );
        Some(Wrap { ranges, rotation: self.rotation, pivot: self.custom_pivot.then_some(self.pivot) })
    }
}

/// What applying a scene's scaling configs in flight needs: the default config (applied when the drone lets go), and
/// how a config's places and turns (the scene's world, its first coordinates) go into the frame: its inverse matrix,
/// its rotation, and Keep Drone at Origin's offset
#[derive(Clone, Debug)]
pub struct Configs {
    pub default: Option<Value>,
    pub inverse: [[f64; 4]; 4],
    pub rotation: Quat,
    pub world_offset: V3,
}

/// A scene's configs from its export (none: an identity frame, no default)
pub fn configs(value: Option<&Value>) -> Configs {
    let row = |r: &Value| -> Option<[f64; 4]> {
        Some([r.get(0)?.as_f64()?, r.get(1)?.as_f64()?, r.get(2)?.as_f64()?, r.get(3)?.as_f64()?])
    };
    let identity = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
    let inverse = value
        .and_then(|v| v.get("frame_inverse")?.as_array()?.iter().map(row).collect::<Option<Vec<_>>>())
        .and_then(|rows| rows.try_into().ok())
        .unwrap_or(identity);
    Configs {
        default: value.and_then(|v| v.get("default")).filter(|d| d.is_object()).cloned(),
        inverse,
        rotation: value.and_then(|v| v.get("frame_rotation")).and_then(quaternion_of).unwrap_or([1.0, 0.0, 0.0, 0.0]),
        world_offset: value.and_then(|v| v.get("world_offset")).and_then(three).unwrap_or([0.0; 3]),
    }
}

fn three(v: &Value) -> Option<V3> {
    Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?, v.get(2)?.as_f64()?])
}

fn at<'a>(config: &'a Value, path: &[&str]) -> Option<&'a Value> {
    path.iter().try_fold(config, |v, k| v.get(*k))
}

/// A camera's horizontal field of view (degrees) from its lens (mm), sensor (mm), its fit and the picture's aspect,
/// as Blender works it out: the sensor across the width (horizontal, or automatic on a wide picture), else the height
fn field_of_view(lens: &Value) -> Option<f64> {
    let (focal, sensor) = (lens.get("lens")?.as_f64()?, lens.get("sensor")?.as_f64()?);
    let aspect = lens.get("aspect").and_then(|a| a.as_f64()).unwrap_or(16.0 / 9.0);
    let fit = lens.get("fit").and_then(|f| f.as_str()).unwrap_or("AUTO");
    let across = (sensor / (2.0 * focal)).atan();
    let width_fit = fit == "HORIZONTAL" || (fit == "AUTO" && aspect >= 1.0);
    let horizontal = if width_fit { across } else { (across.tan() * aspect).atan() };
    (focal > 0.0).then_some(2.0 * horizontal.to_degrees())
}

/// Which control_settings property each key of a scaling config sets (the add-on's flight.SCALING_CONFIG_PATHS): the key's
/// path in the config's JSON
const CONFIG_PATHS: [(&str, &[&str]); 34] = [
    ("loop", &["loop"]),
    ("loop_factor", &["loop_factor"]),
    ("wrap", &["wrap"]),
    ("wrap_split_axes", &["wrap_config", "wrap_split_axes"]),
    ("wrap_range", &["wrap_config", "wrap_range"]),
    ("wrap_split_axes_x", &["wrap_config", "wrap_split_axes_x"]),
    ("wrap_range_x", &["wrap_config", "wrap_range_x"]),
    ("wrap_split_axes_y", &["wrap_config", "wrap_split_axes_y"]),
    ("wrap_range_y", &["wrap_config", "wrap_range_y"]),
    ("wrap_split_axes_z", &["wrap_config", "wrap_split_axes_z"]),
    ("wrap_range_z", &["wrap_config", "wrap_range_z"]),
    ("wrap_rotation", &["wrap_config", "wrap_rotation"]),
    ("wrap_pivot", &["wrap_config", "wrap_pivot"]),
    ("auto_scale", &["auto_scale"]),
    ("auto_scale_mesh", &["auto_scale_config", "auto_scale_mesh"]),
    ("auto_scale_max_distance", &["auto_scale_config", "auto_scale_max_distance"]),
    ("auto_scale_max_at_start", &["auto_scale_config", "auto_scale_max_at_start"]),
    ("auto_scale_split_axes", &["auto_scale_config", "auto_scale_split_axes"]),
    ("auto_scale_x", &["auto_scale_config", "auto_scale_x"]),
    ("auto_scale_y", &["auto_scale_config", "auto_scale_y"]),
    ("auto_scale_z", &["auto_scale_config", "auto_scale_z"]),
    ("auto_scale_rotation", &["auto_scale_config", "auto_scale_rotation"]),
    ("tidal_lock", &["tidal_lock"]),
    ("tidal_lock_mesh", &["tidal_lock_config", "tidal_lock_mesh"]),
    ("tidal_lock_split_axes", &["tidal_lock_config", "tidal_lock_split_axes"]),
    ("tidal_lock_x", &["tidal_lock_config", "tidal_lock_x"]),
    ("tidal_lock_y", &["tidal_lock_config", "tidal_lock_y"]),
    ("tidal_lock_z", &["tidal_lock_config", "tidal_lock_z"]),
    ("tidal_lock_rotation", &["tidal_lock_config", "tidal_lock_rotation"]),
    ("horizon", &["horizon"]),
    ("horizon_mesh", &["horizon_config", "horizon_mesh"]),
    ("gravity_mesh", &["gravity_config", "gravity_mesh"]),
    ("min_scale", &["min_scale"]),
    ("max_scale", &["max_scale"]),
];

/// Config keys written in degrees (the add-on's UI shows them so) but kept in radians
const CONFIG_DEGREES: [&str; 3] = ["wrap_rotation", "auto_scale_rotation", "tidal_lock_rotation"];

/// A scaling config applied to the scene's settings as the add-on applies one on a click (set_scaling_config()): each
/// key it has sets its control_settings property (degrees into radians); a null pivot turns the Pivot off, a pivot
/// turns it on; a missing key leaves its setting alone
pub fn apply_config(scene: &mut Value, config: &Value) {
    let Some(settings) = scene.get_mut("control_settings").and_then(|s| s.as_object_mut()) else { return };
    for (prop, path) in CONFIG_PATHS {
        let Some(value) = at(config, path) else { continue };
        if value.is_null() {
            if prop == "wrap_pivot" {
                settings.insert("wrap_custom_pivot".into(), Value::Bool(false));
            }
            continue;
        }
        let value = if CONFIG_DEGREES.contains(&prop) {
            match value.as_array() {
                Some(angles) => {
                    Value::Array(angles.iter().filter_map(|a| a.as_f64()).map(|a| a.to_radians().into()).collect())
                }
                None => continue,
            }
        } else {
            value.clone()
        };
        settings.insert(prop.into(), value);
        if prop == "wrap_pivot" {
            settings.insert("wrap_custom_pivot".into(), Value::Bool(true));
        }
    }
}

/// The flight's settings as they are now and the flight derived from them: the scene's settings groups (the export's,
/// as clicked objects' scaling configs and the panel change them, by the add-on's own names), its rig and frame,
/// whether it's a surface map (whose loops are its world's: the scene's loop stays off), and whether the host holds
/// the scale's limits where the scene doesn't loop (set_hold_limits())
pub struct Live {
    pub settings: Value,
    pub flight: Result<Flight, String>,
    /// The settings as the map came with them (its defaults)
    defaults: Value,
    rig: Value,
    frame: Configs,
    surface: bool,
    hold_limits: bool,
}

impl Live {
    pub fn new(settings: Option<Value>, rig: Value, frame: Configs, surface: bool) -> Live {
        let settings = settings.unwrap_or(Value::Null);
        let mut live = Live {
            defaults: settings.clone(),
            settings,
            flight: Err(String::new()),
            rig,
            frame,
            surface,
            hold_limits: false,
        };
        live.derive();
        live
    }

    /// Whether the scene's scale limits are held where it doesn't loop at them (off at first): a host that draws in
    /// float32 (Blender's) needs them, or a minute of scaling down takes its drone's matrix to a scale of 0 while the
    /// core's float64 drone goes on shrinking; a float64 host (Godot's draws about the camera) needs none. Held as the
    /// add-on's own flight holds them (its scale() and fit_scale_range(): the core's features hold any finite limits,
    /// auto scale's owed share and zoom included). Not on a surface map, whose loops at the limits are the host's: held
    /// at them, the drone would never pass them for the host to loop it.
    pub fn set_hold_limits(&mut self, on: bool) {
        self.hold_limits = on;
        self.derive();
    }

    /// Whether the host holds the scale's limits (set_hold_limits())
    pub fn holds_limits(&self) -> bool {
        self.hold_limits
    }

    /// The map's own settings, as it came with them (None: it has none)
    pub fn defaults(&self) -> Option<&Value> {
        (!self.defaults.is_null()).then_some(&self.defaults)
    }

    /// Settings the map was exported without, at defaults (group -> property -> value: the settings schema's, the
    /// add-on's own defaults): a map exported before a setting existed flies with its default, as an old .blend opened
    /// with a newer add-on does, and the panel can change it. Never changes a setting the map has; the map's defaults
    /// (reset) gain them too.
    pub fn fill(&mut self, defaults: &Value) {
        let Some(groups) = defaults.as_object() else { return };
        for settings in [&mut self.settings, &mut self.defaults] {
            for (group, values) in groups {
                let (Some(table), Some(values)) =
                    (settings.get_mut(group).and_then(|g| g.as_object_mut()), values.as_object())
                else {
                    continue;
                };
                for (prop, value) in values {
                    table.entry(prop.clone()).or_insert_with(|| value.clone());
                }
            }
        }
        self.derive();
    }

    /// No flight (before a map's loaded)
    pub fn none() -> Live {
        Live::new(None, Value::Null, configs(None), false)
    }

    /// A scaling config applied (the add-on's click: apply_config())
    pub fn apply_config(&mut self, config: &Value) {
        apply_config(&mut self.settings, config);
        self.derive();
    }

    /// One setting changed (the settings panel's): group's property prop to value, by the add-on's names; a value the
    /// flight can't take (a property it hasn't, or settings it can't fly by) leaves everything as it was: Err(why)
    pub fn set(&mut self, group: &str, prop: &str, value: Value) -> Result<(), String> {
        let Some(table) = self.settings.get_mut(group).and_then(|g| g.as_object_mut()) else {
            return Err(format!("no settings group {group}"));
        };
        let Some(old) = table.get(prop).cloned() else { return Err(format!("{group} has no {prop}")) };
        if std::mem::discriminant(&old) != std::mem::discriminant(&value) {
            return Err(format!("{group}.{prop}: {value} isn't a {}", kind_of(&old)));
        }
        table.insert(prop.to_string(), value);
        self.derive();
        if let Err(why) = &self.flight {
            let why = why.clone();
            if let Some(table) = self.settings.get_mut(group).and_then(|g| g.as_object_mut()) {
                table.insert(prop.to_string(), old);
            }
            self.derive();
            return Err(why);
        }
        Ok(())
    }

    fn derive(&mut self) {
        self.flight = if self.settings.is_null() {
            Err("none exported".to_string())
        } else {
            flight_of(&self.settings, &self.rig, &self.frame).map(|mut f| {
                // A surface map's loops are its world's (the host's keep_world()): the scene's loop, set for a float32
                // host's scale limits, would jump the drone again on top of them, and holding the limits would keep it
                // from ever passing them for the host to loop
                if self.surface {
                    f.features.loop_on = false;
                }
                f.features.hold_limits = self.hold_limits && !self.surface;
                f
            })
        };
    }
}

/// A map whose whole world is the one object there is to select (the Earth, a sphere, a fractal, a Mandelbrot floor,
/// as a surface map's floor is), and whether it's selected: while it is, auto scale, tidal lock, gravity, orbit, zoom
/// and the HUD's horizon measure to it; while it isn't, nothing is measured and the drone flies free at its size. As
/// the add-on's clicks select an object (ErSurfaceMap's select_center() and click_released()): selected at the start,
/// as the map's flight was exported (its scaling config applied); a click whose ray meets it selects it again, its
/// config applied again, and a click at empty sky lets go of it; letting go of the click with Auto Deselect lets go of
/// it too, the scene's default config applied; with Select Nearest it's selected again whenever it's let go. A
/// follower's is its pilot's (follow()).
pub struct Selection {
    pub on: bool,
    /// The map's scaling config (a click on it applies it) and the scene's default config (letting go applies it)
    config: Option<Value>,
    default: Option<Value>,
}

impl Selection {
    /// Selected, with the map's config and its scene's default config as its export has them ("config", "configs")
    pub fn new(data: &Value) -> Selection {
        Selection {
            on: true,
            config: data.get("config").filter(|c| c.is_object()).cloned(),
            default: configs(data.get("configs")).default,
        }
    }

    /// The click pressed, its ray having met the map or not (hit): selected and the map's config applied again, else
    /// let go (no config applied: the click's own, at empty sky)
    pub fn click(&mut self, live: &mut Live, hit: bool) {
        self.on = hit;
        if let (true, Some(config)) = (hit, self.config.as_ref()) {
            live.apply_config(config);
        }
    }

    /// The click let go: with Auto Deselect, let go and the scene's default config applied
    pub fn release(&mut self, live: &mut Live) {
        if live.flight.as_ref().is_ok_and(|f| f.auto_deselect) {
            self.on = false;
            if let Some(config) = self.default.as_ref() {
                live.apply_config(config);
            }
        }
    }

    /// Before a frame's flight, Select Nearest: the map is the one object there is, selected again (its config
    /// applied) whenever it's let go
    pub fn nearest(&mut self, live: &mut Live) {
        if !self.on && live.flight.as_ref().is_ok_and(|f| f.select_nearest) {
            self.click(live, true);
        }
    }

    /// A follower's: selected as its pilot's flight state says (its "selected": the map's name, or null), the map's
    /// config applied as a click applies it
    pub fn follow(&mut self, live: &mut Live, state: &Value) {
        let selected = state.get("selected").is_some_and(|s| s.is_string());
        if selected != self.on {
            self.click(live, selected);
        }
    }

    /// The selected object's name (a flight state's "selected", selected_name()): the map's while it's selected
    pub fn name<'a>(&self, map: &'a str) -> Option<&'a str> {
        self.on.then_some(map)
    }
}

/// Whether the ray from `from` along `way` (a unit vector) meets a surface within reach, sphere traced by its distance
/// from each point (distance(p): no more than how far the surface is from p, negative inside it; None: no surface to
/// meet), as ErSurfaceMap's select_center() traces its surface by the point below's height: stepped on by it until it's
/// within a millionth of how far the ray has come (met), or the ray is past reach, in at most RAY_STEPS steps (a ray
/// that grazes the surface converges slowly, and just over its edge it counts as missing it)
pub fn ray_meets(from: V3, way: V3, reach: f64, mut distance: impl FnMut(V3) -> Option<f64>) -> bool {
    let mut along = 0.0;
    for _ in 0..RAY_STEPS {
        let p = [from[0] + way[0] * along, from[1] + way[1] * along, from[2] + way[2] * along];
        let Some(d) = distance(p) else { return false };
        if d <= 1e-6 * (along + d.max(0.0)) {
            return true;
        }
        along += d;
        if along > reach {
            return false;
        }
    }
    false
}

/// ray_meets()'s most steps (ErSurfaceMap's select_center()'s)
const RAY_STEPS: usize = 256;

/// A scene's flight derived from its settings groups (the exporter's scene_settings(): the add-on's PropertyGroups by
/// their own names) and its rig (rig(): the drone's scale, the camera's clip planes, lens and rotations), with the
/// frame configs' places and turns go into (configs): the add-on's stick settings (physics.stick_settings()), its
/// controls' conversions and FlightFeatures' settings, worked out from the same properties
pub fn flight_of(scene: &Value, rig: &Value, frame: &Configs) -> Result<Flight, String> {
    let group = |name: &str| scene.get(name).ok_or_else(|| format!("the scene has no {name}"));
    let (cs, axes, rates, physics, hud) = (
        group("control_settings")?,
        group("control_axes")?,
        group("stick_rates")?,
        group("drone_physics")?,
        group("drone_hud")?,
    );
    let number = |g: &Value, k: &str| g.get(k).and_then(|x| x.as_f64()).ok_or_else(|| format!("{k}: not a number"));
    let flag = |g: &Value, k: &str| g.get(k).and_then(|x| x.as_bool()).unwrap_or(false);
    let axis = |k: &str| axes.get(k).and_then(|a| a.as_str()).and_then(|a| a.parse::<i64>().ok());
    let percent = |k: &str| number(cs, k).map(|x| x / 100.0);
    let stick_deadzone = |a: &str| percent(&format!("{a}_deadzone")).map(|d| d.min(0.999));
    let rate = |a: &str, k: &str| number(rates, &format!("{a}_{k}"));
    let mode = cs.get("flight_mode").and_then(|m| m.as_str()).ok_or("the flight mode")?;
    let settings = StickSettings {
        mode: FlightMode::from_name(mode).ok_or_else(|| format!("a flight mode {mode}"))?,
        invert: StickAxes {
            throttle: flag(cs, "throttle_invert"),
            yaw: flag(cs, "yaw_invert"),
            pitch: flag(cs, "pitch_invert"),
            roll: flag(cs, "roll_invert"),
        },
        deadzone: StickAxes {
            throttle: stick_deadzone("throttle")?,
            yaw: stick_deadzone("yaw")?,
            pitch: stick_deadzone("pitch")?,
            roll: stick_deadzone("roll")?,
        },
        throttle_centered: flag(cs, "throttle_centered"),
        max_thrust: number(cs, "max_thrust")?,
        center_rate: RotationAxes {
            yaw: rate("yaw", "center_sensitivity")?,
            pitch: rate("pitch", "center_sensitivity")?,
            roll: rate("roll", "center_sensitivity")?,
        },
        max_rate: RotationAxes {
            yaw: rate("yaw", "max_rate")?,
            pitch: rate("pitch", "max_rate")?,
            roll: rate("roll", "max_rate")?,
        },
        expo: RotationAxes { yaw: rate("yaw", "expo")?, pitch: rate("pitch", "expo")?, roll: rate("roll", "expo")? },
        auto_level_strength: percent("level_strength")?,
        angle_limit: number(cs, "angle_limit")?,
    };
    settings.validate().map_err(|e| e.0)?;
    // A control's own settings: its axis, invert, deadzone, whether it rests centered, its factor (brake and orbit
    // are one-way)
    let controls = ["brake", "camera", "lens_clip", "orbit", "scale", "zoom"]
        .iter()
        .map(|&c| {
            let control = Control {
                axis: axis(c),
                invert: flag(cs, &format!("{c}_invert")),
                one_way: c == "brake" || c == "orbit",
                centered: flag(cs, &format!("{c}_centered")),
                deadzone: percent(&format!("{c}_deadzone")).unwrap_or(0.1),
                factor: cs.get(format!("{c}_factor")).and_then(|x| x.as_f64()).unwrap_or(1.0),
            };
            (c.to_string(), control)
        })
        .collect();
    // Split Axes and wrap's turns into the frame's axes (their Euler angles are the world's)
    let turn = |k: &str| -> Quat {
        let euler = cs.get(k).and_then(three).unwrap_or([0.0; 3]);
        let r = frame.rotation;
        quat_multiply([r[0], -r[1], -r[2], -r[3]], quat_from_euler_xyz(euler))
    };
    let split = |prefix: &str| Axes {
        split: flag(cs, &format!("{prefix}_split_axes")),
        on: ["x", "y", "z"].map(|a| flag(cs, &format!("{prefix}_{a}"))),
        rotation: turn(&format!("{prefix}_rotation")),
    };
    let range =
        |k: &str| cs.get(k).and_then(|r| Some((r.get(0)?.as_f64()?, r.get(1)?.as_f64()?))).unwrap_or((-10.0, 10.0));
    let pivot = {
        let p = cs.get("wrap_pivot").and_then(three).unwrap_or([0.0; 3]);
        let (m, o) = (frame.inverse, frame.world_offset);
        let q = [p[0] - o[0], p[1] - o[1], p[2] - o[2]];
        std::array::from_fn(|i| m[i][0] * q[0] + m[i][1] * q[1] + m[i][2] * q[2] + m[i][3])
    };
    let unit = scene.get("unit_scale").and_then(|u| u.as_f64()).unwrap_or(1.0);
    let features = Features {
        auto_scale: flag(cs, "auto_scale"),
        auto_scale_mesh: flag(cs, "auto_scale_mesh"),
        auto_scale_max_distance: cs.get("auto_scale_max_distance").and_then(|x| x.as_f64()).unwrap_or(0.0),
        auto_scale_max_at_start: cs.get("auto_scale_max_at_start").and_then(|x| x.as_bool()).unwrap_or(true),
        auto_scale_axes: split("auto_scale"),
        bounded: flag(cs, "bounded"),
        default_clip_start: number(cs, "default_clip_start")?,
        scale_lens_clip: flag(cs, "scale_lens_clip"),
        scale_lens_clip_zoom: flag(cs, "scale_lens_clip_zoom"),
        scale_lens_clip_with_camera: cs.get("scale_lens_clip_with_camera").and_then(|x| x.as_bool()).unwrap_or(true),
        auto_brake: flag(cs, "auto_brake"),
        brake_factor: number(cs, "brake_factor")?,
        min_scale: number(cs, "min_scale")?,
        max_scale: number(cs, "max_scale")?,
        loop_on: flag(cs, "loop"),
        loop_factor: number(cs, "loop_factor")?,
        hold_limits: false,
        tidal_lock: flag(cs, "tidal_lock"),
        tidal_lock_mesh: flag(cs, "tidal_lock_mesh"),
        tidal_lock_axes: split("tidal_lock"),
        gravity_mesh: flag(cs, "gravity_mesh"),
        horizon: flag(cs, "horizon"),
        horizon_mesh: flag(cs, "horizon_mesh"),
        velocity: flag(cs, "velocity"),
        orbit_axes: match cs.get("orbit_axes").and_then(|a| a.as_str()) {
            Some("selected_obj_axes") => OrbitAxes::Selected,
            Some("world_axes") => OrbitAxes::World,
            _ => OrbitAxes::Drone,
        },
        camera_tilt: number(physics, "camera_tilt")?,
        wrap: WrapSettings {
            on: flag(cs, "wrap"),
            split: flag(cs, "wrap_split_axes"),
            range: range("wrap_range"),
            split_on: ["x", "y", "z"].map(|a| flag(cs, &format!("wrap_split_axes_{a}"))),
            ranges: ["x", "y", "z"].map(|a| range(&format!("wrap_range_{a}"))),
            rotation: turn("wrap_rotation"),
            custom_pivot: flag(cs, "wrap_custom_pivot"),
            pivot,
        },
        unit_log2: if unit > 0.0 { unit.log2() } else { 0.0 },
        readouts: [("Altitude", "altitude"), ("Speed", "speed"), ("Scale", "scale"), ("Scale Speed", "scale_speed"), ("Date and Time", "date_time")]
            .iter()
            .filter(|(_, k)| flag(hud, k))
            .map(|(name, _)| name.to_string())
            .collect(),
    };
    let quat = |k: &str| -> Option<Quat> { rig.get(k).and_then(quaternion_of) };
    Ok(Flight {
        settings,
        axes: [axis("throttle"), axis("yaw"), axis("pitch"), axis("roll")],
        mass: number(physics, "mass")?,
        drag_coefficient: number(physics, "drag_coefficient")?,
        air_density: number(physics, "air_density")?,
        reference_area: number(physics, "reference_area")?,
        gravity: number(physics, "gravity")?,
        camera_rotation: quat("camera_rotation"),
        camera: quat("camera").unwrap_or([1.0, 0.0, 0.0, 0.0]),
        click: axis("click"),
        click_invert: flag(cs, "click_invert"),
        click_centered: flag(cs, "click_centered"),
        click_deadzone: percent("click_deadzone").unwrap_or(0.1),
        auto_deselect: flag(cs, "auto_deselect"),
        select_nearest: flag(cs, "select_nearest"),
        hud: Hud {
            ring: flag(hud, "ring"),
            crosshairs: flag(hud, "crosshairs"),
            gimbals: flag(hud, "gimbals"),
            gimbal_values: flag(hud, "gimbal_values"),
            deadzones: flag(hud, "deadzones"),
            translucent: flag(hud, "translucent"),
            orbit_pivot: flag(hud, "orbit_pivot"),
        },
        pinned: cs.get("selected_obj").and_then(|n| n.as_str()).filter(|n| !n.is_empty()).map(String::from),
        drone_scale: rig.get("drone_scale").and_then(|d| d.as_f64()).filter(|d| *d > 0.0).unwrap_or(1.0),
        fov: rig.get("lens").and_then(field_of_view),
        controls,
        features,
        clip: rig.get("clip").and_then(|c| Some([c.get(0)?.as_f64()?, c.get(1)?.as_f64()?])).unwrap_or([0.1, 10000.0]),
    })
}

/// A JSON value's kind, for a message
fn kind_of(value: &Value) -> &'static str {
    match value {
        Value::Bool(_) => "true or false",
        Value::Number(_) => "number",
        Value::String(_) => "text",
        Value::Array(_) => "list",
        Value::Object(_) => "table",
        Value::Null => "null",
    }
}

/// Four numbers (w, x, y, z) as a quaternion
fn quaternion_of(value: &Value) -> Option<Quat> {
    let q: Vec<f64> = value.as_array()?.iter().filter_map(|x| x.as_f64()).collect();
    q.try_into().ok()
}

