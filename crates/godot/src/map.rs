//! A surface map as the add-on's tools/export_map.py writes it (R7a's first cut), loaded: what the engine's floor
//! needs and never changes in flight. A flat-faced cells map for now (its chart the mesh's own).

use eternal_return_core::Quat;
use eternal_return_core::features::{OrbitAxes, SplitAxes, Wrap};
use eternal_return_core::physics::{quat_from_euler_xyz, quat_multiply};
use eternal_return_core::rates::{FlightMode, RotationAxes, StickAxes, StickSettings};
use eternal_return_engine::bars::Bars;
use eternal_return_engine::below::{Search, World};
use eternal_return_engine::cell_floor::BuildConstants;
use eternal_return_engine::chart::{Bilinear, V3};
use eternal_return_engine::inside::{Bars as Pieces, CellMotif};
use eternal_return_engine::mesh::Mesh;
use eternal_return_engine::settle::Tunables;
use serde_json::Value;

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

/// The HUD's switches (the add-on's DroneHUD): the ring, crosshairs, gimbals with their values and deadzones
#[derive(Clone, Copy, Debug)]
pub struct Hud {
    pub ring: bool,
    pub crosshairs: bool,
    pub gimbals: bool,
    pub gimbal_values: bool,
    pub deadzones: bool,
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
    pub auto_scale_axes: Axes,
    pub bounded: bool,
    pub default_clip_start: f64,
    pub scale_lens_clip: bool,
    pub scale_lens_clip_zoom: bool,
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
        rotation: quaternion(value.and_then(|v| v.get("frame_rotation"))),
        world_offset: value.and_then(|v| v.get("world_offset")).and_then(three).unwrap_or([0.0; 3]),
    }
}

fn three(v: &Value) -> Option<V3> {
    Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?, v.get(2)?.as_f64()?])
}

fn at<'a>(config: &'a Value, path: &[&str]) -> Option<&'a Value> {
    path.iter().try_fold(config, |v, k| v.get(*k))
}

fn set_bool(config: &Value, path: &[&str], into: &mut bool) {
    if let Some(b) = at(config, path).and_then(|v| v.as_bool()) {
        *into = b;
    }
}

fn set_number(config: &Value, path: &[&str], into: &mut f64) {
    if let Some(x) = at(config, path).and_then(|v| v.as_f64()) {
        *into = x;
    }
}

fn set_range(config: &Value, path: &[&str], into: &mut (f64, f64)) {
    if let Some(r) = at(config, path).and_then(|v| Some((v.get(0)?.as_f64()?, v.get(1)?.as_f64()?))) {
        *into = r;
    }
}

/// A config's rotation (degrees, XYZ Euler in the world's axes, as the add-on's UI shows it) into the frame's axes
fn set_rotation(config: &Value, path: &[&str], frame: &Configs, into: &mut Quat) {
    if let Some(d) = at(config, path).and_then(three) {
        let world = quat_from_euler_xyz(d.map(f64::to_radians));
        let r = frame.rotation;
        *into = quat_multiply([r[0], -r[1], -r[2], -r[3]], world);
    }
}

fn set_axes(config: &Value, group: &str, prefix: &str, frame: &Configs, into: &mut Axes) {
    set_bool(config, &[group, &format!("{prefix}_split_axes")], &mut into.split);
    for (k, axis) in ["x", "y", "z"].iter().enumerate() {
        set_bool(config, &[group, &format!("{prefix}_{axis}")], &mut into.on[k]);
    }
    set_rotation(config, &[group, &format!("{prefix}_rotation")], frame, &mut into.rotation);
}

impl Features {
    /// A scaling config applied as the add-on applies one on a click (FlightFeatures.set_scaling_config(), the keys of
    /// its SCALING_CONFIG_PATHS): only the keys it has, each on its own; a null pivot turns the Pivot off
    pub fn apply_config(&mut self, config: &Value, frame: &Configs) {
        set_bool(config, &["loop"], &mut self.loop_on);
        set_number(config, &["loop_factor"], &mut self.loop_factor);
        set_bool(config, &["wrap"], &mut self.wrap.on);
        set_bool(config, &["wrap_config", "wrap_split_axes"], &mut self.wrap.split);
        set_range(config, &["wrap_config", "wrap_range"], &mut self.wrap.range);
        for (k, axis) in ["x", "y", "z"].iter().enumerate() {
            set_bool(config, &["wrap_config", &format!("wrap_split_axes_{axis}")], &mut self.wrap.split_on[k]);
            set_range(config, &["wrap_config", &format!("wrap_range_{axis}")], &mut self.wrap.ranges[k]);
        }
        set_rotation(config, &["wrap_config", "wrap_rotation"], frame, &mut self.wrap.rotation);
        match at(config, &["wrap_config", "wrap_pivot"]) {
            Some(Value::Null) => self.wrap.custom_pivot = false,
            Some(p) => {
                if let Some(p) = three(p) {
                    let (m, o) = (frame.inverse, frame.world_offset);
                    let q = [p[0] - o[0], p[1] - o[1], p[2] - o[2]];
                    self.wrap.pivot =
                        std::array::from_fn(|i| m[i][0] * q[0] + m[i][1] * q[1] + m[i][2] * q[2] + m[i][3]);
                    self.wrap.custom_pivot = true;
                }
            }
            None => {}
        }
        set_bool(config, &["auto_scale"], &mut self.auto_scale);
        set_bool(config, &["auto_scale_config", "auto_scale_mesh"], &mut self.auto_scale_mesh);
        set_axes(config, "auto_scale_config", "auto_scale", frame, &mut self.auto_scale_axes);
        set_bool(config, &["tidal_lock"], &mut self.tidal_lock);
        set_bool(config, &["tidal_lock_config", "tidal_lock_mesh"], &mut self.tidal_lock_mesh);
        set_axes(config, "tidal_lock_config", "tidal_lock", frame, &mut self.tidal_lock_axes);
        set_bool(config, &["gravity_config", "gravity_mesh"], &mut self.gravity_mesh);
        set_bool(config, &["horizon"], &mut self.horizon);
        set_bool(config, &["horizon_config", "horizon_mesh"], &mut self.horizon_mesh);
        set_number(config, &["min_scale"], &mut self.min_scale);
        set_number(config, &["max_scale"], &mut self.max_scale);
    }
}

/// A quaternion (w, x, y, z) from JSON, the identity if it isn't one
fn quaternion(value: Option<&Value>) -> Quat {
    let q: Vec<f64> =
        value.and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_f64()).collect()).unwrap_or_default();
    q.try_into().unwrap_or([1.0, 0.0, 0.0, 0.0])
}

/// Split Axes from the export (off if missing)
fn split_axes(value: Option<&Value>) -> Axes {
    let flag = |k: &str| value.and_then(|v| v.get(k)).and_then(|b| b.as_bool()).unwrap_or(false);
    let on: Vec<bool> = value
        .and_then(|v| v.get("axes")?.as_array().cloned())
        .map(|a| a.iter().map(|b| b.as_bool().unwrap_or(true)).collect())
        .unwrap_or_else(|| vec![true; 3]);
    Axes {
        split: flag("split"),
        on: on.try_into().unwrap_or([true; 3]),
        rotation: quaternion(value.and_then(|v| v.get("rotation"))),
    }
}

/// Wrap from the export (off if missing)
fn wrap(value: Option<&Value>) -> WrapSettings {
    let get = |k: &str| value.and_then(|v| v.get(k));
    let flag = |k: &str| get(k).and_then(|b| b.as_bool()).unwrap_or(false);
    let range = |r: &Value| Some((r.get(0)?.as_f64()?, r.get(1)?.as_f64()?));
    let ranges: Vec<(f64, f64)> =
        get("ranges").and_then(|r| r.as_array()).map(|r| r.iter().filter_map(range).collect()).unwrap_or_default();
    let split_on: Vec<bool> = get("split_axes")
        .and_then(|r| r.as_array())
        .map(|r| r.iter().map(|b| b.as_bool().unwrap_or(false)).collect())
        .unwrap_or_default();
    WrapSettings {
        on: flag("on"),
        split: flag("split"),
        range: get("range").and_then(range).unwrap_or((-10.0, 10.0)),
        split_on: split_on.try_into().unwrap_or([false; 3]),
        ranges: ranges.try_into().unwrap_or([(-10.0, 10.0); 3]),
        rotation: quaternion(get("rotation")),
        custom_pivot: flag("custom_pivot"),
        pivot: get("pivot").and_then(three).unwrap_or([0.0; 3]),
    }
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

/// A scene's flight as tools/export_common.py writes it
pub fn flight(value: &Value) -> Result<Flight, String> {
    let per = |name: &str, axis: &str| -> Result<f64, String> { number(field(value, name)?, axis) };
    let flag = |name: &str, axis: &str| -> Result<bool, String> {
        field(field(value, name)?, axis)?.as_bool().ok_or_else(|| format!("{name}.{axis}: not true or false"))
    };
    let quat = |name: &str| -> Result<Option<Quat>, String> {
        match value.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(_) => floats(value, name)?.try_into().map(Some).map_err(|_| format!("{name}: not four numbers")),
        }
    };
    let mode = field(value, "mode")?.as_str().ok_or("the flight mode")?;
    let invert = StickAxes {
        throttle: flag("invert", "throttle")?,
        yaw: flag("invert", "yaw")?,
        pitch: flag("invert", "pitch")?,
        roll: flag("invert", "roll")?,
    };
    let settings = StickSettings {
        mode: FlightMode::from_name(mode).ok_or_else(|| format!("a flight mode {mode}"))?,
        invert,
        deadzone: StickAxes {
            throttle: per("deadzone", "throttle")?,
            yaw: per("deadzone", "yaw")?,
            pitch: per("deadzone", "pitch")?,
            roll: per("deadzone", "roll")?,
        },
        throttle_centered: field(value, "throttle_centered")?.as_bool().unwrap_or(false),
        max_thrust: number(value, "max_thrust")?,
        center_rate: RotationAxes {
            yaw: per("center_rate", "yaw")?,
            pitch: per("center_rate", "pitch")?,
            roll: per("center_rate", "roll")?,
        },
        max_rate: RotationAxes {
            yaw: per("max_rate", "yaw")?,
            pitch: per("max_rate", "pitch")?,
            roll: per("max_rate", "roll")?,
        },
        expo: RotationAxes { yaw: per("expo", "yaw")?, pitch: per("expo", "pitch")?, roll: per("expo", "roll")? },
        auto_level_strength: number(value, "level_strength")?,
        angle_limit: number(value, "angle_limit")?,
    };
    settings.validate().map_err(|e| e.0)?;
    let axes = field(value, "axes")?;
    let axis = |name: &str| axes.get(name).and_then(|a| a.as_i64());
    Ok(Flight {
        settings,
        axes: [axis("throttle"), axis("yaw"), axis("pitch"), axis("roll")],
        mass: number(value, "mass")?,
        drag_coefficient: number(value, "drag_coefficient")?,
        air_density: number(value, "air_density")?,
        reference_area: number(value, "reference_area")?,
        gravity: number(value, "gravity")?,
        camera_rotation: quat("camera_rotation")?,
        camera: quat("camera")?.unwrap_or([1.0, 0.0, 0.0, 0.0]),
        click: value.get("click").and_then(|a| a.as_i64()),
        click_invert: value.get("click_invert").and_then(|b| b.as_bool()).unwrap_or(false),
        click_centered: value.get("click_centered").and_then(|b| b.as_bool()).unwrap_or(false),
        click_deadzone: value.get("click_deadzone").and_then(|d| d.as_f64()).unwrap_or(0.1),
        drone_scale: value.get("drone_scale").and_then(|d| d.as_f64()).filter(|d| *d > 0.0).unwrap_or(1.0),
        fov: value.get("lens").and_then(field_of_view),
        controls: value
            .get("controls")
            .and_then(|c| c.as_object())
            .map(|table| {
                table
                    .iter()
                    .map(|(name, c)| {
                        let flag = |k: &str| c.get(k).and_then(|b| b.as_bool()).unwrap_or(false);
                        let number = |k: &str, default: f64| c.get(k).and_then(|x| x.as_f64()).unwrap_or(default);
                        (
                            name.clone(),
                            Control {
                                axis: c.get("axis").and_then(|a| a.as_i64()),
                                invert: flag("invert"),
                                one_way: flag("one_way"),
                                centered: flag("centered"),
                                deadzone: number("deadzone", 0.1),
                                factor: number("factor", 1.0),
                            },
                        )
                    })
                    .collect()
            })
            .unwrap_or_default(),
        features: {
            let f = value.get("features");
            let get = |k: &str| f.and_then(|f| f.get(k));
            let flag = |k: &str, default: bool| get(k).and_then(|b| b.as_bool()).unwrap_or(default);
            let number = |k: &str, default: f64| get(k).and_then(|x| x.as_f64()).unwrap_or(default);
            let unit = number("unit_scale", 1.0);
            Features {
                auto_scale: flag("auto_scale", true),
                auto_scale_mesh: value.get("auto_scale_mesh").and_then(|b| b.as_bool()).unwrap_or(true),
                auto_scale_axes: split_axes(get("auto_scale_axes")),
                bounded: flag("bounded", false),
                default_clip_start: number("default_clip_start", 0.5),
                scale_lens_clip: flag("scale_lens_clip", true),
                scale_lens_clip_zoom: flag("scale_lens_clip_zoom", true),
                auto_brake: flag("auto_brake", false),
                brake_factor: number("brake_factor", 10.0),
                min_scale: number("min_scale", 0.0),
                max_scale: number("max_scale", f64::INFINITY),
                loop_on: flag("loop", false),
                loop_factor: number("loop_factor", 1.0),
                tidal_lock: flag("tidal_lock", false),
                tidal_lock_mesh: flag("tidal_lock_mesh", false),
                tidal_lock_axes: split_axes(get("tidal_lock_axes")),
                gravity_mesh: flag("gravity_mesh", false),
                horizon: flag("horizon", false),
                horizon_mesh: flag("horizon_mesh", false),
                velocity: flag("velocity", true),
                orbit_axes: match get("orbit_axes").and_then(|a| a.as_str()) {
                    Some("selected_obj_axes") => OrbitAxes::Selected,
                    Some("world_axes") => OrbitAxes::World,
                    _ => OrbitAxes::Drone,
                },
                camera_tilt: number("camera_tilt", std::f64::consts::FRAC_PI_2),
                wrap: wrap(get("wrap")),
                unit_log2: if unit > 0.0 { unit.log2() } else { 0.0 },
                readouts: get("readouts")
                    .and_then(|r| r.as_array())
                    .map(|r| r.iter().filter_map(|n| n.as_str().map(String::from)).collect())
                    .unwrap_or_else(|| ["Altitude", "Speed", "Scale", "Scale Speed"].map(String::from).to_vec()),
            }
        },
        auto_deselect: value.get("auto_deselect").and_then(|b| b.as_bool()).unwrap_or(false),
        hud: {
            let flag = |k: &str, default: bool| {
                value.get("hud").and_then(|h| h.get(k)).and_then(|b| b.as_bool()).unwrap_or(default)
            };
            Hud {
                ring: flag("ring", true),
                crosshairs: flag("crosshairs", false),
                gimbals: flag("gimbals", true),
                gimbal_values: flag("gimbal_values", true),
                deadzones: flag("deadzones", false),
            }
        },
        pinned: value.get("pinned").and_then(|n| n.as_str()).map(String::from),
        clip: value
            .get("clip")
            .and_then(|c| c.as_array())
            .and_then(|c| Some([c.first()?.as_f64()?, c.get(1)?.as_f64()?]))
            .unwrap_or([0.1, 10000.0]),
    })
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

pub struct Map {
    pub name: String,
    pub corners: Vec<Vec<usize>>,
    pub mesh: Mesh,
    pub chart: Bilinear,
    pub search: Search,
    /// The world the map was saved in (its text), its rho and k
    pub text: String,
    pub rho: f64,
    pub k: i64,
    pub corner_edges: Vec<f64>,
    pub sigma: Vec<f64>,
    pub sigma_hi: Vec<f64>,
    pub twist: Vec<f64>,
    pub kinds: Vec<i64>,
    pub orient: Vec<f64>,
    pub middles: Vec<f64>,
    pub radii: Vec<f64>,
    pub outlined: Vec<OwnedBars>,
    pub cores: Option<Vec<OwnedBars>>,
    pub motif: CellMotif,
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
    /// The scene's flight, or why there's none to fly (the map is drawn either way)
    pub flight: Result<Flight, String>,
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

impl Map {
    pub fn load(path: &str) -> Result<Map, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        let data: Value = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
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
        let search =
            Search { middle: triples(&floats(m, "middle")?), radius: floats(m, "radius")?, order: 0, patches: None };
        let w = field(&data, "world")?;
        let world_text = field(w, "text")?.as_str().ok_or("the world's text")?.to_string();
        let (rho, k) = (number(w, "rho")?, number(w, "k")? as i64);
        World::from_text(&world_text, rho, k, &mesh).ok_or("a world the mesh can't make")?;
        let faces = field(&data, "faces")?;
        let rule = field(&data, "rule")?;
        let b = field(&data, "bars")?;
        let cores = field(b, "cores")?;
        let mut motif = CellMotif::default();
        for item in field(&data, "pieces")?.as_array().ok_or("pieces: not a list")? {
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
        let t = floats(k_, "tunables")?;
        if t.len() != 12 {
            return Err("tunables: not twelve".into());
        }
        let tunables = Tunables {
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
        };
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
        Ok(Map {
            name: field(&data, "name")?.as_str().unwrap_or("map").to_string(),
            corners,
            mesh,
            chart,
            search,
            text: world_text,
            rho,
            k,
            corner_edges: floats(&data, "corner_edges")?,
            sigma: floats(faces, "sigma")?,
            sigma_hi: floats(faces, "sigma_hi")?,
            twist: floats(m, "bend")?,
            kinds: ints(rule, "kinds")?,
            orient: floats(rule, "orient")?,
            middles: floats(rule, "middles")?,
            radii: floats(rule, "radii")?,
            outlined: bars(field(b, "outlined")?)?,
            cores: if cores.is_null() { None } else { Some(bars(cores)?) },
            motif,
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
            frames: crate::frames::load(&data)?,
            // A surface map's loops are its world's (the host's keep_world()): the scene's loop, set for a float32
            // host's scale limits, would jump the drone again on top of them
            flight: match data.get("flight") {
                None | Some(Value::Null) => Err("none exported".to_string()),
                Some(f) => flight(f).map(|mut f| {
                    f.features.loop_on = false;
                    f
                }),
            },
        })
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
