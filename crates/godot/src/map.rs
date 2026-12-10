//! A surface map as the add-on's tools/export_map.py writes it, loaded: what the engine's floor and frames need and
//! never change in flight. A cells map (format 1: flat-faced or smooth, its chart made from the mesh), or a
//! substitution rule's (format 2: Penrose, Darb-i Imam; flat-faced), whose rule, faces, motif and the lattice its
//! frames stand on are its [`RuleFloor`].

use dashu::integer::{IBig, UBig};
use dashu::rational::RBig;
use eternal_return_core::Quat;
use eternal_return_core::features::{OrbitAxes, SplitAxes, Wrap};
use eternal_return_core::physics::{quat_from_euler_xyz, quat_multiply};
use eternal_return_core::rates::{FlightMode, RotationAxes, StickAxes, StickSettings};
use eternal_return_engine::bars::Bars;
use eternal_return_engine::below::{Search, World};
use eternal_return_engine::cell_floor::BuildConstants;
use eternal_return_engine::chart::{Bilinear, Chart, V3};
use eternal_return_engine::faces::Faces;
use eternal_return_engine::inside::{Bars as Pieces, CellMotif};
use eternal_return_engine::keep::Frames;
use eternal_return_engine::levels;
use eternal_return_engine::mesh::Mesh;
use eternal_return_engine::motif::rule_motifs;
use eternal_return_engine::near;
use eternal_return_engine::numbers::{Element, Q5};
use eternal_return_engine::rule::{Rule, Tile};
use eternal_return_engine::settle::Tunables;
use eternal_return_engine::smooth::{Smooth, Stop};
use eternal_return_engine::sub_floor::Drawing;
use eternal_return_engine::sub_pieces::{self, Labels};
use eternal_return_engine::supply::Supplier;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Mutex;

/// A build still waiting is handed in again round its new middle only once that has moved this share of its reach,
/// else it's rated again where it waits (the add-on's surface_substitution.FRESH, for a map exported before it was)
pub const FRESH: f64 = 0.25;

/// A kind's bars as the floor's builds take them (bars::Bars), owned
pub struct OwnedBars {
    pub kind: i64,
    pub polygons: Vec<f64>,
    pub counts: Vec<i64>,
    pub codes: Vec<i8>,
    pub width: usize,
    pub span: f64,
    pub probe: Vec<usize>,
}

impl OwnedBars {
    pub fn borrowed(&self) -> Bars<'_> {
        Bars {
            kind: self.kind,
            mirror: false,
            polygons: &self.polygons,
            counts: &self.counts,
            codes: &self.codes,
            width: self.width,
            span: self.span,
            probe: &self.probe,
        }
    }
}

/// The map's colors (linear RGBA): the floor's, the outlines', the share of a bar its outline strips cover, the
/// palette (a level's color, cycling), and each motif paint's own colors if it has them
pub struct Colors {
    pub floor: [f32; 4],
    pub outline: [f32; 4],
    pub share: f32,
    pub palette: Vec<[f32; 4]>,
    pub paints: Option<Vec<Option<Vec<[f32; 4]>>>>,
}

/// The floor's settings: px per unit on screen (focal), a bar's half width, its outline strip (in bars), tiles to a
/// level's window (radius), the finest bars drawn (px), the sight (clip ends) and the fade band (px)
pub struct Settings {
    pub focal: f64,
    pub half_width: f64,
    pub outline: f64,
    pub radius: f64,
    pub min_bar_px: f64,
    pub window: f64,
    pub fade: Vec<f64>,
}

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
/// (on, and its factor); tidal lock; gravity's Mesh setting; orbit's axes and the camera's tilt; wrap; the meters a
/// unit is (log2); and the HUD's readouts shown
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
/// as clicked objects' scaling configs and the panel change them, by the add-on's own names), its rig and frame, and
/// whether it's a surface map (whose loops are its world's: the scene's loop stays off)
pub struct Live {
    pub settings: Value,
    pub flight: Result<Flight, String>,
    /// The settings as the map came with them (its defaults)
    defaults: Value,
    rig: Value,
    frame: Configs,
    surface: bool,
}

impl Live {
    pub fn new(settings: Option<Value>, rig: Value, frame: Configs, surface: bool) -> Live {
        let settings = settings.unwrap_or(Value::Null);
        let mut live = Live { defaults: settings.clone(), settings, flight: Err(String::new()), rig, frame, surface };
        live.derive();
        live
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
                // host's scale limits, would jump the drone again on top of them
                if self.surface {
                    f.features.loop_on = false;
                }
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

/// A scene's sky as the add-on's Solid mode draws it (the exporter's sky()): the fog color everywhere (linear), and the
/// sun's disc and glow over it
#[derive(Clone, Debug)]
pub struct Sky {
    pub color: [f64; 3],
    pub sun: Option<Sun>,
    pub fog: Option<Fog>,
}

/// The scene's fog (the add-on's Rendered fog, tools/fog_look.py): how far you see at scale 1 (world units), and each
/// channel's extinction (a surface's light fades to 1/e) and airlight (the sky's light builds up to 1 - 1/e)
/// distances, in fog distances
#[derive(Clone, Debug)]
pub struct Fog {
    pub distance: f64,
    pub extinction: [f64; 3],
    pub airlight: [f64; 3],
}

/// The sky's sun: toward it (the map's axes), its color, the cosines of the angle where its disc is whole and where it
/// starts, its brightness over the sky, and its glow's (strength, width) terms, each strength exp((cos angle - 1) / width)
#[derive(Clone, Debug)]
pub struct Sun {
    pub direction: V3,
    pub color: [f64; 3],
    pub whole: f64,
    pub starts: f64,
    pub brightness: f64,
    pub glow: Vec<(f64, f64)>,
}

pub fn sky(value: &Value) -> Option<Sky> {
    let three =
        |v: &Value| -> Option<[f64; 3]> { Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?, v.get(2)?.as_f64()?]) };
    let sun = value.get("sun").filter(|s| !s.is_null()).and_then(|s| {
        Some(Sun {
            direction: three(s.get("direction")?)?,
            color: three(s.get("color")?)?,
            whole: s.get("whole")?.as_f64()?,
            starts: s.get("starts")?.as_f64()?,
            brightness: s.get("brightness")?.as_f64()?,
            glow: s
                .get("glow")?
                .as_array()?
                .iter()
                .filter_map(|g| Some((g.get(0)?.as_f64()?, g.get(1)?.as_f64()?)))
                .collect(),
        })
    });
    let fog = value.get("fog").filter(|f| !f.is_null()).and_then(|f| {
        Some(Fog {
            distance: f.get("distance")?.as_f64()?,
            extinction: three(f.get("extinction")?)?,
            airlight: three(f.get("airlight")?)?,
        })
    });
    Some(Sky { color: three(value.get("color")?)?, sun, fog })
}

/// A substitution map's floor as its builds and tick read it, never changed in flight: its rule (one the engine has
/// built in, by name), its faces as the rule sees them (each face's frame, level 0 tiles and ball), how its levels are
/// drawn (the rule's tables and its motif's bars of every kind and mirroring: [`Drawing`]) and the outlined motif's
/// bars a kind, which a giant level's bar under the drone is looked for among. The motifs are made here from the map's
/// settings (style, half width, outline: the engine's motif.rs, held to the add-on's), not read from the file: they're
/// the same on every map of a rule and those settings, and a rule's mirrored tiles have bars of their own.
///
/// A map with 3D frames also has the lattice they stand on (`lattice`: [`sub_pieces::lattice`], the tables
/// `near::lattice_near` needs of the mesh), made once here and read by the frames' threads: a rhomb mesh's sides, or
/// where the rule's tiles are cut to the faces (a girih mesh) the faces joined into frames of the tiling's plane by
/// their `labels` (the file's "turn" and "first").
pub struct RuleFloor {
    pub rule: &'static Rule,
    pub faces: Faces,
    pub drawing: Drawing,
    pub inside: BTreeMap<i64, Pieces>,
    pub labels: Option<Labels>,
    pub lattice: Option<near::Mesh>,
}

fn whole(value: &Value) -> Result<IBig, String> {
    value.as_str().and_then(|s| s.parse().ok()).ok_or_else(|| format!("a whole number: {value}"))
}

/// A ring point (four whole numbers)
fn element(value: &Value) -> Result<Element, String> {
    let c = value.as_array().filter(|c| c.len() == 4).ok_or("a ring point: not four numbers")?;
    Ok([whole(&c[0])?, whole(&c[1])?, whole(&c[2])?, whole(&c[3])?])
}

/// A Q(sqrt 5) pair of fractions ([numerator, denominator] each)
fn q5(value: &Value) -> Result<Q5, String> {
    let fraction = |v: &Value| -> Result<RBig, String> {
        let denominator: UBig = v[1].as_str().and_then(|s| s.parse().ok()).ok_or("a fraction's denominator")?;
        if denominator == UBig::ZERO {
            return Err("a fraction over 0".into());
        }
        Ok(RBig::from_parts(whole(&v[0])?, denominator))
    };
    Ok(Q5::new(fraction(&value[0])?, fraction(&value[1])?))
}

/// A substitution map's floor from its file (format 2): its rule by name, its faces (as tools/export_map.py's
/// rule_faces() writes them: each face's frame and tiles as one of the distinct shapes and tile sets, and where the
/// tiles are cut to the faces, each face's frame's turn and first corner's label), and its motif's settings
fn rule_floor(name: &str, faces: &Value, motif: &Value, count: usize) -> Result<RuleFloor, String> {
    let rule = Rule::shared(name).ok_or_else(|| format!("the rule {name}: not one this host has (penrose, darb_imam)"))?;
    let clip = field(faces, "clip")?.as_bool().ok_or("clip: not true or false")?;
    let shapes = field(faces, "shapes")?.as_array().ok_or("shapes: not a list")?;
    let of = ints(faces, "shape_of")?
        .into_iter()
        .map(|s| shapes.get(s as usize).ok_or_else(|| format!("a face's shape {s} of {}", shapes.len())))
        .collect::<Result<Vec<&Value>, String>>()?;
    let pairs = |values: Vec<f64>, name: &str| -> Result<[[f64; 2]; 4], String> {
        let v: [f64; 8] = values.try_into().map_err(|_| format!("{name}: not eight numbers"))?;
        Ok([[v[0], v[1]], [v[2], v[3]], [v[4], v[5]], [v[6], v[7]]])
    };
    let frames = Frames {
        clip,
        ev_x: of.iter().map(|s| number(s, "ev_x")).collect::<Result<_, _>>()?,
        ev_y: of.iter().map(|s| number(s, "ev_y")).collect::<Result<_, _>>()?,
        q_ev_x: of.iter().map(|s| q5(field(s, "q_ev_x")?)).collect::<Result<_, _>>()?,
        q_ev_y: of.iter().map(|s| q5(field(s, "q_ev_y")?)).collect::<Result<_, _>>()?,
        sigma: floats(faces, "sigma")?,
        sigma_hi: floats(faces, "sigma_hi")?,
        polygon: if clip {
            of.iter()
                .map(|s| field(s, "polygon")?.as_array().ok_or("polygon: not a list")?.iter().map(element).collect())
                .collect::<Result<_, String>>()?
        } else {
            Vec::new()
        },
        side_normals: if clip {
            of.iter().map(|s| pairs(floats(s, "side_normals")?, "side_normals")).collect::<Result<_, _>>()?
        } else {
            Vec::new()
        },
        side_lengths: if clip {
            of.iter()
                .map(|s| floats(s, "side_lengths")?.try_into().map_err(|_| "side_lengths: not four numbers".to_string()))
                .collect::<Result<_, _>>()?
        } else {
            Vec::new()
        },
    };
    let sets = field(faces, "tile_sets")?.as_array().ok_or("tile_sets: not a list")?;
    let tile = |t: &Value| -> Result<Tile, String> {
        let kind = t[0].as_u64().filter(|&k| (k as usize) < rule.kinds).ok_or("a tile's kind")? as usize;
        let rot = t[1].as_u64().filter(|&r| r < 256).ok_or("a tile's turn")? as u8;
        Ok(Tile { kind, rot, mirror: t[2].as_bool().ok_or("a tile's mirror")?, tau: element(&t[3])? })
    };
    let tiles = ints(faces, "tiles_of")?
        .into_iter()
        .map(|s| sets.get(s as usize).and_then(|set| set.as_array()).ok_or("a face's tile set")?.iter().map(tile).collect())
        .collect::<Result<Vec<Vec<Tile>>, String>>()?;
    // (a file exported before the labels were has none: its floor flies, but frames can't stand on its girih mesh)
    let labels = match (clip, faces.get("turn"), faces.get("first")) {
        (true, Some(_), Some(first)) => Some(Labels {
            turn: ints(faces, "turn")?,
            first: first.as_array().ok_or("first: not a list")?.iter().map(element).collect::<Result<_, _>>()?,
        }),
        _ => None,
    };
    let faces = Faces { frames, tiles, middle: triples(&floats(faces, "middle")?), radius: floats(faces, "radius")? };
    let f = &faces.frames;
    let mut sizes = vec![f.ev_x.len(), f.ev_y.len(), f.q_ev_x.len(), f.q_ev_y.len(), f.sigma.len(), f.sigma_hi.len()];
    sizes.extend([faces.tiles.len(), faces.middle.len(), faces.radius.len()]);
    if clip {
        sizes.extend([f.polygon.len(), f.side_normals.len(), f.side_lengths.len()]);
    }
    if sizes.iter().any(|&n| n != count) {
        return Err(format!("the rule's faces: not one each of the mesh's {count} faces ({sizes:?})"));
    }
    let style = field(motif, "style")?.as_str().ok_or("the motif's style")?;
    let (half_width, outline) = (number(motif, "half_width")?, number(motif, "outline")?);
    let (outlined, cores) = rule_motifs(rule, style, half_width, outline)
        .ok_or_else(|| format!("no {style} motif on the rule {name} (half width {half_width}, outline {outline})"))?;
    Ok(RuleFloor {
        rule,
        faces,
        drawing: Drawing::of(rule, &outlined, cores.as_ref()),
        inside: outlined.inside(),
        labels,
        lattice: None,
    })
}

pub struct Map {
    pub name: String,
    pub corners: Vec<Vec<usize>>,
    pub mesh: Mesh,
    pub chart: Bilinear,
    /// A smooth map's chart (its mesh's subdivision surface), made from the mesh itself, with what answers its trees'
    /// asks (None: a flat-faced map, flown on `chart`)
    pub smooth: Option<SmoothChart>,
    pub search: Search,
    /// The world the map was saved in (its text), its rho and k
    pub text: String,
    pub rho: f64,
    pub k: i64,
    pub corner_edges: Vec<f64>,
    pub sigma: Vec<f64>,
    pub sigma_hi: Vec<f64>,
    pub twist: Vec<f64>,
    /// A cells map's rule tables, motif's bars and pieces (empty on a substitution map: its rule_floor has its own)
    pub kinds: Vec<i64>,
    pub orient: Vec<f64>,
    pub middles: Vec<f64>,
    pub radii: Vec<f64>,
    pub outlined: Vec<OwnedBars>,
    pub cores: Option<Vec<OwnedBars>>,
    pub motif: CellMotif,
    /// A substitution rule's map: its floor's rule, faces and motif (None: a cells map)
    pub rule_floor: Option<RuleFloor>,
    /// A substitution map's builds still waiting are rated again, not handed in again, while their middle is within this
    /// share of their reach of the new one ([`FRESH`])
    pub fresh: f64,
    pub colors: Colors,
    pub settings: Settings,
    pub tunables: Tunables,
    pub fade_grain: f64,
    pub fade_steps: f64,
    pub push_step: f64,
    /// A recenter when the drone is further from the anchor than so many units, or heights (the add-on's surface.py's)
    pub recenter_units: f64,
    pub recenter_heights: f64,
    pub constants: BuildConstants,
    pub camera: Option<V3>,
    /// The scene's settings groups (None: no drone to fly; the map is drawn either way) and its drone rig
    pub scene: Option<Value>,
    pub rig: Value,
    /// The scene's sky (None: the host's own)
    pub sky: Option<Sky>,
    /// The map's scaling config (applied again when a click selects it) and the scene's configs
    pub config: Option<Value>,
    pub configs: Configs,
    /// The map's 3D frames (None: it has none)
    pub frames: Option<crate::frames::FramesMap>,
}

pub fn field<'a>(value: &'a Value, name: &str) -> Result<&'a Value, String> {
    value.get(name).ok_or_else(|| format!("the map has no {name}"))
}

pub fn floats(value: &Value, name: &str) -> Result<Vec<f64>, String> {
    field(value, name)?
        .as_array()
        .ok_or_else(|| format!("{name}: not a list"))?
        .iter()
        .map(|x| x.as_f64().ok_or_else(|| format!("{name}: not a number")))
        .collect()
}

pub fn ints(value: &Value, name: &str) -> Result<Vec<i64>, String> {
    field(value, name)?
        .as_array()
        .ok_or_else(|| format!("{name}: not a list"))?
        .iter()
        .map(|x| x.as_i64().ok_or_else(|| format!("{name}: not a whole number")))
        .collect()
}

/// The builds' tunables a map's constants hold (the engine's settle::Tunables, in its order: the add-on's schedule.py's
/// and parts.py's), which a sphere map's frames read too
pub fn tunables(constants: &Value) -> Result<Tunables, String> {
    let t = floats(constants, "tunables")?;
    if t.len() != 12 {
        return Err("tunables: not twelve".into());
    }
    Ok(Tunables {
        fade_steps: t[0],
        fade_grain: t[1],
        fade_hold: t[2],
        ink: t[3],
        urgent_share: t[4],
        refresh: t[5],
        view_reach: t[6],
        urgency_time: t[7],
        build_slack: t[8],
        overbuilt: t[9],
        split_follow: t[10],
        write_faces: t[11] as i64,
    })
}

pub fn number(value: &Value, name: &str) -> Result<f64, String> {
    field(value, name)?.as_f64().ok_or_else(|| format!("{name}: not a number"))
}

pub fn triples(flat: &[f64]) -> Vec<V3> {
    flat.as_chunks::<3>().0.to_vec()
}

pub fn color(value: &Value) -> Result<[f32; 4], String> {
    let c: Vec<f64> = value.as_array().ok_or("a color: not a list")?.iter().filter_map(|x| x.as_f64()).collect();
    if c.len() != 4 {
        return Err("a color: not four numbers".into());
    }
    Ok([c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32])
}

fn colors(value: &Value) -> Result<Vec<[f32; 4]>, String> {
    value.as_array().ok_or("colors: not a list")?.iter().map(color).collect()
}

fn bars(value: &Value) -> Result<Vec<OwnedBars>, String> {
    let mut out = Vec::new();
    for item in value.as_array().ok_or("bars: not a list")? {
        out.push(OwnedBars {
            kind: number(item, "kind")? as i64,
            polygons: floats(item, "polygons")?,
            counts: ints(item, "counts")?,
            codes: ints(item, "codes")?.into_iter().map(|c| c as i8).collect(),
            width: number(item, "width")? as usize,
            span: number(item, "span")?,
            probe: ints(item, "outermost")?.into_iter().map(|c| c as usize).collect(),
        });
    }
    Ok(out)
}

/// What a thread's questions of a smooth chart cost it since it last looked (Map::asked()): the questions asked
/// again for want of a tree's node, and the time spent waiting for the supplier's lock and in its gives (s). Each
/// thread its own, so the frame's thread sees what it paid itself, not the builds' threads.
#[derive(Clone, Copy, Default)]
pub struct AskedTally {
    pub retries: u64,
    pub waited: f64,
    pub given: f64,
}

thread_local! {
    static ASKED: std::cell::Cell<AskedTally> = const { std::cell::Cell::new(AskedTally { retries: 0, waited: 0.0, given: 0.0 }) };
}

/// This thread's tally since it last looked, started again
pub fn asked_tally() -> AskedTally {
    ASKED.with(|a| a.replace(AskedTally::default()))
}

/// A smooth map's chart and its supplier (eternal_return_engine::supply): the chart's trees ask for their nodes as
/// points are asked of them, and the supplier works them out from the mesh, one giver at a time
pub struct SmoothChart {
    pub chart: Smooth,
    supplier: Mutex<Supplier>,
}

impl Map {
    /// The chart the map is flown on: its smooth one, else its faces' flat patches
    pub fn chart(&self) -> Chart<'_> {
        match &self.smooth {
            Some(smooth) => Chart::Smooth(&smooth.chart),
            None => Chart::Flat(&self.chart),
        }
    }

    /// What a substitution map's kept levels, builds and frames read of the map, with the chart it's flown on (None: a
    /// cells map)
    pub fn levels_map<'a>(&'a self, chart: &'a Chart<'a>) -> Option<levels::Map<'a>> {
        self.rule_floor.as_ref().map(|floor| levels::Map {
            rule: floor.rule,
            mesh: &self.mesh,
            chart,
            search: &self.search,
            faces: &floor.faces,
            corner_edges: &self.corner_edges,
            overbuilt: self.tunables.overbuilt,
        })
    }

    /// A question of the chart asked until it's answered: what a smooth chart's trees lack (Stop::Need) given by the
    /// supplier with what they'll ask for next (Supplier::give_ahead(): the question starts over at each need, and
    /// given one need at a time, a build started over thousands of times), and the question asked again (a flat map's
    /// chart never asks)
    pub fn asked<T>(&self, mut ask: impl FnMut() -> Result<T, Stop>) -> Result<T, Stop> {
        loop {
            match ask() {
                Err(Stop::Need(need)) => {
                    let smooth = self.smooth.as_ref().ok_or_else(|| Stop::Bad("a flat chart asked for a tree".into()))?;
                    let began = std::time::Instant::now();
                    let mut supplier = smooth.supplier.lock().unwrap_or_else(|e| e.into_inner());
                    let locked = began.elapsed().as_secs_f64();
                    supplier.give_ahead(&smooth.chart, &need)?;
                    ASKED.with(|a| {
                        let mut tally = a.get();
                        tally.retries += 1;
                        tally.waited += locked;
                        tally.given += began.elapsed().as_secs_f64() - locked;
                        a.set(tally);
                    });
                }
                other => return other,
            }
        }
    }

    /// A map from its file (the add-on's tools/export_map.py), read through Godot's files (read_file(): inside the
    /// APK on the Quest, where res:// isn't a folder)
    pub fn load(path: &str) -> Result<Map, String> {
        let text = String::from_utf8(crate::read_file(path)?).map_err(|e| format!("{path}: {e}"))?;
        let data: Value = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
        let format = data.get("format").and_then(|f| f.as_i64()).unwrap_or(1);
        if !(1..=2).contains(&format) {
            return Err(format!("{path}: a map of format {format} (this host reads 1 and 2)"));
        }
        let m = field(&data, "mesh")?;
        let corners: Vec<Vec<usize>> = field(m, "corners")?
            .as_array()
            .ok_or("corners: not a list")?
            .iter()
            .map(|f| {
                f.as_array()
                    .map(|c| c.iter().filter_map(|v| v.as_u64().map(|v| v as usize)).collect())
                    .ok_or("a face: not a list")
            })
            .collect::<Result<_, _>>()?;
        let positions = triples(&floats(m, "positions")?);
        let mesh = Mesh::new(corners.clone(), floats(m, "sigma_lo")?, floats(m, "sigma_hi")?, floats(m, "bend")?)
            .map_err(|e| e.0)?;
        let chart = Bilinear::new(&positions, &corners).map_err(|e| format!("{e:?}"))?;
        // A smooth map: its chart made from the mesh itself
        let smooth = match m.get("chart").and_then(|c| c.as_str()).unwrap_or("bilinear") {
            "bilinear" => None,
            _ => {
                let mut supplier = Supplier::new(positions.clone(), corners.clone())?;
                let mut chart = supplier.chart().map_err(|e| format!("the smooth chart: {e:?}"))?;
                // (this host isn't held to the add-on's Python question by question: its nearest points near an extraordinary
                // vertex are searched the robust way)
                chart.vertex_fix = true;
                // Its float trees given whole here, with the map, as the add-on's chart has them once made (it samples
                // its faces): asked for as the tick and the builds walk them, the first tick's point below took a
                // second giving them (the smooth Darb-i Imam torus's 1,976 roots and their shapes) and each build
                // started over at every one (a level's build on a cold chart: 7,000 times, half a minute)
                supplier.give_floats(&chart).map_err(|e| format!("the smooth chart's trees: {e:?}"))?;
                Some(SmoothChart { chart, supplier: Mutex::new(supplier) })
            }
        };
        // (a smooth chart's search goes by its faces' polynomials, the export's)
        let fitted = data.get("search").filter(|s| s.is_object());
        let search = Search {
            middle: triples(&floats(m, "middle")?),
            radius: floats(m, "radius")?,
            order: fitted.and_then(|s| s.get("order")).and_then(|o| o.as_u64()).unwrap_or(0) as usize,
            patches: fitted.map(|s| floats(s, "patches")).transpose()?,
        };
        let w = field(&data, "world")?;
        let world_text = field(w, "text")?.as_str().ok_or("the world's text")?.to_string();
        let (rho, k) = (number(w, "rho")?, number(w, "k")? as i64);
        World::from_text(&world_text, rho, k, &mesh).ok_or("a world the mesh can't make")?;
        let faces = field(&data, "faces")?;
        let rule = field(&data, "rule")?;
        // A substitution rule's map (its rule by name): its own faces and motif; no cells' tables, bars or pieces
        let mut rule_floor = match rule.get("name").and_then(|n| n.as_str()) {
            Some(name) => Some(rule_floor(name, faces, field(&data, "motif")?, corners.len())?),
            None => None,
        };
        // (a rule drawn on faces it can't be: a rhomb rule's data on a triangle is refused, not drawn wrong)
        if let Some(floor) = &rule_floor {
            floor.faces.fits(&mesh)?;
        }
        let cells = rule_floor.is_none();
        let none = Value::Null;
        let b = if cells { field(&data, "bars")? } else { &none };
        let cores = if cells { field(b, "cores")? } else { &none };
        let mut motif = CellMotif::default();
        for item in if cells { field(&data, "pieces")?.as_array().ok_or("pieces: not a list")?.as_slice() } else { &[] } {
            let kind = number(item, "kind")? as i64;
            motif.bars.insert(
                kind,
                Pieces {
                    polygons: floats(item, "polygons")?,
                    reversed: Vec::new(),
                    width: number(item, "width")? as usize,
                    counts: ints(item, "counts")?,
                    edges: ints(item, "edges")?.into_iter().map(|e| e != 0).collect(),
                },
            );
            motif.paints.insert(kind, ints(item, "paints")?);
        }
        let c = field(&data, "colors")?;
        let paints = field(c, "paints")?;
        let colors = Colors {
            floor: color(field(c, "floor")?)?,
            outline: color(field(c, "outline")?)?,
            share: number(c, "share")? as f32,
            palette: colors(field(c, "palette")?)?,
            paints: if paints.is_null() {
                None
            } else {
                Some(
                    paints
                        .as_array()
                        .ok_or("paints: not a list")?
                        .iter()
                        .map(|p| if p.is_null() { Ok(None) } else { colors(p).map(Some) })
                        .collect::<Result<_, String>>()?,
                )
            },
        };
        let s = field(&data, "settings")?;
        let settings = Settings {
            focal: number(s, "focal")?,
            half_width: number(s, "half_width")?,
            outline: number(s, "outline")?,
            radius: number(s, "radius")?,
            min_bar_px: number(s, "min_bar_px")?,
            window: number(s, "window")?,
            fade: floats(s, "fade")?,
        };
        let k_ = field(&data, "constants")?;
        let tunables = tunables(k_)?;
        let measures = floats(k_, "measures")?;
        let constants = BuildConstants {
            cell_reach: number(k_, "cell_reach")? as i64,
            coarse_coef: number(k_, "coarse_coef")? as i64,
            box_corner: number(k_, "box_corner")?,
            cover_share: number(k_, "cover_share")?,
            measures: measures.try_into().map_err(|_| "measures: not six")?,
            split_ahead: number(k_, "split_ahead")?,
            split_tile: number(k_, "split_tile")?,
            split_ratio: number(k_, "split_ratio")?,
            stale_height: number(k_, "stale_height")?,
        };
        let camera = field(&data, "camera")?;
        let mut frames = crate::frames::load(&data)?;
        // A rule's map with frames: the lattice they stand on, made once, and the levels that have them
        if let (Some(floor), Some(frames)) = (rule_floor.as_mut(), frames.as_mut()) {
            let made = sub_pieces::lattice(floor.rule, &mesh, &floor.faces, floor.labels.as_ref())
                .map_err(|e| format!("the frames' lattice: {}", e.0))?;
            floor.lattice = Some(made);
            frames.step = sub_pieces::level_step(floor.rule);
        }
        Ok(Map {
            name: field(&data, "name")?.as_str().unwrap_or("map").to_string(),
            corners,
            mesh,
            chart,
            smooth,
            search,
            text: world_text,
            rho,
            k,
            corner_edges: floats(&data, "corner_edges")?,
            sigma: floats(faces, "sigma")?,
            sigma_hi: floats(faces, "sigma_hi")?,
            twist: floats(m, "bend")?,
            kinds: if cells { ints(rule, "kinds")? } else { Vec::new() },
            orient: if cells { floats(rule, "orient")? } else { Vec::new() },
            middles: if cells { floats(rule, "middles")? } else { Vec::new() },
            radii: if cells { floats(rule, "radii")? } else { Vec::new() },
            outlined: if cells { bars(field(b, "outlined")?)? } else { Vec::new() },
            cores: if cores.is_null() { None } else { Some(bars(cores)?) },
            motif,
            fresh: k_.get("fresh").and_then(|f| f.as_f64()).unwrap_or(FRESH),
            colors,
            settings,
            tunables,
            fade_grain: number(k_, "fade_grain")?,
            fade_steps: number(k_, "fade_steps")?,
            push_step: number(k_, "push_step")?,
            recenter_units: number(k_, "recenter_units")?,
            recenter_heights: number(k_, "recenter_heights")?,
            constants,
            camera: if camera.is_null() { None } else { triples(&floats(&data, "camera")?).first().copied() },
            sky: data.get("sky").and_then(sky),
            config: data.get("config").filter(|c| c.is_object()).cloned(),
            configs: configs(data.get("configs")),
            frames,
            rule_floor,
            scene: data.get("scene").filter(|s| s.is_object()).cloned(),
            rig: data.get("rig").cloned().unwrap_or(Value::Null),
        })
    }

    /// The map's flight as it starts: its scene's settings (a surface map's)
    pub fn live(&self) -> Live {
        Live::new(self.scene.clone(), self.rig.clone(), self.configs.clone(), true)
    }

    /// Level d's colors by bar code (the add-on's face_colors() fully shown): each paint's color (the palette's for the
    /// level, or the paint's own), the outline, and their mix as a bar with outline strips shows it
    pub fn level_colors(&self, d: i64) -> Vec<[f32; 4]> {
        let c = &self.colors;
        let cycle = |colors: &[[f32; 4]]| colors[d.rem_euclid(colors.len() as i64) as usize];
        let paints: Vec<[f32; 4]> = match &c.paints {
            None => vec![cycle(&c.palette)],
            Some(paints) => paints.iter().map(|p| cycle(p.as_deref().unwrap_or(&c.palette))).collect(),
        };
        let mut table = Vec::with_capacity(paints.len() * 3);
        for color in paints {
            let mix: [f32; 4] = std::array::from_fn(|i| color[i] + (c.outline[i] - color[i]) * c.share);
            table.extend([color, c.outline, mix]);
        }
        table
    }
}
