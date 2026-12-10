//! The drone's flight features (the core's features.rs: the add-on's flight.py FlightFeatures in f64): Features, whose
//! frame() flies a pose by the controls and the scene's settings, measuring the selected object through the host's own
//! surroundings, a Python object. The first piece of Blender's thin caller (TODO.md section 9: the add-on's flight
//! features as a caller over the core, as Godot's are).
//!
//! A pose is (position, orientation, frame, scale): the drone camera's place (3 floats), the drone's turn and its
//! physics' frame's (quaternions, w x y z) and its scale (world units a drone meter). The settings are a dict of the
//! core's features::Settings by name (see settings_of()), the controls a dict of Commands and the feature controls'
//! factors. The surroundings: an object with measure(p) -> None or (origin, nearest or None, surface_only, rotation,
//! selection), and optionally crossing(a, b) -> None or (from, to), the signed distances of a step's ends from the
//! selected object's surface, and floor(p) -> None or (point, nearest allowed). An exception raised in one of them
//! ends the frame's measuring (the core then sees nothing selected) and is raised again by frame().

use super::*;
use eternal_return_core::features::{self, Controls, OrbitAxes, Pose, Settings, SplitAxes, Surroundings, Target, Wrap};

/// A pose from Python: (position, orientation, frame, scale)
fn pose_of(value: &Bound<'_, PyAny>) -> PyResult<Pose> {
    let (position, orientation, frame, scale): (Bound<'_, PyAny>, Bound<'_, PyAny>, Bound<'_, PyAny>, f64) =
        value.extract().map_err(|_| PyTypeError::new_err("a pose is (position, orientation, frame, scale)"))?;
    if !(scale > 0.0 && scale.is_finite()) {
        return Err(PyValueError::new_err("a pose's scale must be a positive number"));
    }
    Ok(Pose {
        position: floats(&position, "position")?,
        orientation: floats(&orientation, "orientation")?,
        frame: floats(&frame, "frame")?,
        scale,
    })
}

pub(crate) type PoseOut = ((f64, f64, f64), (f64, f64, f64, f64), (f64, f64, f64, f64), f64);

pub(crate) fn pose_out(pose: &Pose) -> PoseOut {
    let ([x, y, z], [a, b, c, d], [e, f, g, h]) = (pose.position, pose.orientation, pose.frame);
    ((x, y, z), (a, b, c, d), (e, f, g, h), pose.scale)
}

/// A key of a settings dict, if there
fn entry<'py>(d: &Bound<'py, PyDict>, key: &str) -> PyResult<Option<Bound<'py, PyAny>>> {
    Ok(d.get_item(key)?.filter(|v| !v.is_none()))
}

fn required<'py>(d: &Bound<'py, PyDict>, key: &str) -> PyResult<Bound<'py, PyAny>> {
    entry(d, key)?.ok_or_else(|| PyValueError::new_err(format!("the settings lack {key}")))
}

/// Split Axes: None, or (three axes on or off, the rotation of the world's axes they're along)
fn split_axes(d: &Bound<'_, PyDict>, key: &str) -> PyResult<Option<SplitAxes>> {
    let Some(v) = entry(d, key)? else { return Ok(None) };
    let (axes, rotation): (Bound<'_, PyAny>, Bound<'_, PyAny>) =
        v.extract().map_err(|_| PyTypeError::new_err(format!("{key} is None or (axes, rotation)")))?;
    let (a, b, c): (bool, bool, bool) = axes.extract().map_err(|_| PyTypeError::new_err(format!("{key}'s axes are three bools")))?;
    Ok(Some(SplitAxes { axes: [a, b, c], rotation: floats(&rotation, key)? }))
}

/// Wrap: None, or a dict of ranges (three, each None or (low, high)), rotation and pivot (None: the selected object's)
fn wrap_of(d: &Bound<'_, PyDict>) -> PyResult<Option<Wrap>> {
    let Some(v) = entry(d, "wrap")? else { return Ok(None) };
    let w = v.cast::<PyDict>().map_err(|_| PyTypeError::new_err("wrap is None or a dict"))?;
    let ranges: Vec<Option<(f64, f64)>> =
        required(w, "ranges")?.extract().map_err(|_| PyTypeError::new_err("wrap's ranges are three None or (low, high)"))?;
    if ranges.len() != 3 {
        return Err(PyValueError::new_err("wrap's ranges are three"));
    }
    Ok(Some(Wrap {
        ranges: [ranges[0], ranges[1], ranges[2]],
        rotation: floats(&required(w, "rotation")?, "wrap's rotation")?,
        pivot: entry(w, "pivot")?.map(|p| floats(&p, "wrap's pivot")).transpose()?,
    }))
}

/// The scene's settings by the core's names (features::Settings): every one given but the optional ones
/// (auto_scale_max_distance 0, auto_scale_max_at_start False, the Split Axes None, loop_factor None, loops_go_deeper
/// False, wrap None, unit_log2 0); orbit_axes "drone", "selected" or "world"; physics a DroneParams. min_scale and
/// max_scale are held wherever finite (0 and inf for none), looped at with a loop_factor: a float32 host gives its own,
/// the scene looping or not. An unknown key is an error (a misspelled setting would otherwise fly at its default).
fn settings_of(d: &Bound<'_, PyDict>) -> PyResult<Settings> {
    const KNOWN: &[&str] = &[
        "auto_scale", "auto_scale_mesh", "auto_scale_max_distance", "auto_scale_max_at_start", "auto_scale_axes", "bounded",
        "default_clip_start", "scale_lens_clip", "scale_lens_clip_zoom", "auto_brake", "brake_factor", "min_scale",
        "max_scale", "loop_factor", "loops_go_deeper", "tidal_lock", "tidal_lock_mesh", "tidal_lock_axes", "gravity_mesh",
        "orbit_axes", "camera", "camera_tilt", "wrap", "unit_log2", "physics", "gravity",
    ];
    for key in d.keys() {
        let key: String = key.extract()?;
        if !KNOWN.contains(&key.as_str()) {
            return Err(PyValueError::new_err(format!("no setting {key:?}")));
        }
    }
    let flag = |key: &str| -> PyResult<bool> { boolean(&required(d, key)?, key) };
    let num = |key: &str| -> PyResult<f64> { number(&required(d, key)?, key) };
    let physics = required(d, "physics")?;
    let physics = physics.cast::<PyDroneParams>().map_err(|_| PyTypeError::new_err("physics is a DroneParams"))?.get().0;
    Ok(Settings {
        auto_scale: flag("auto_scale")?,
        auto_scale_mesh: flag("auto_scale_mesh")?,
        auto_scale_max_distance: entry(d, "auto_scale_max_distance")?.map(|v| number(&v, "auto_scale_max_distance")).transpose()?.unwrap_or(0.0),
        auto_scale_max_at_start: entry(d, "auto_scale_max_at_start")?.map(|v| boolean(&v, "auto_scale_max_at_start")).transpose()?.unwrap_or(false),
        auto_scale_axes: split_axes(d, "auto_scale_axes")?,
        bounded: flag("bounded")?,
        default_clip_start: num("default_clip_start")?,
        scale_lens_clip: flag("scale_lens_clip")?,
        scale_lens_clip_zoom: flag("scale_lens_clip_zoom")?,
        auto_brake: flag("auto_brake")?,
        brake_factor: num("brake_factor")?,
        min_scale: num("min_scale")?,
        max_scale: num("max_scale")?,
        loop_factor: entry(d, "loop_factor")?.map(|v| number(&v, "loop_factor")).transpose()?,
        loops_go_deeper: entry(d, "loops_go_deeper")?.map(|v| boolean(&v, "loops_go_deeper")).transpose()?.unwrap_or(false),
        tidal_lock: flag("tidal_lock")?,
        tidal_lock_mesh: flag("tidal_lock_mesh")?,
        tidal_lock_axes: split_axes(d, "tidal_lock_axes")?,
        gravity_mesh: flag("gravity_mesh")?,
        orbit_axes: match required(d, "orbit_axes")?.extract::<String>()?.as_str() {
            "drone" => OrbitAxes::Drone,
            "selected" => OrbitAxes::Selected,
            "world" => OrbitAxes::World,
            other => return Err(PyValueError::new_err(format!("orbit_axes is drone, selected or world, not {other:?}"))),
        },
        camera: floats(&required(d, "camera")?, "camera")?,
        camera_tilt: num("camera_tilt")?,
        wrap: wrap_of(d)?,
        unit_log2: entry(d, "unit_log2")?.map(|v| number(&v, "unit_log2")).transpose()?.unwrap_or(0.0),
        physics,
        gravity: num("gravity")?,
    })
}

/// The controls: commands (a Commands) and the feature controls' factors (scale, zoom, lens_clip, brake, orbit: each 1
/// at rest, as the add-on's converted controls are)
fn controls_of(d: &Bound<'_, PyDict>) -> PyResult<Controls> {
    for key in d.keys() {
        let key: String = key.extract()?;
        if !["commands", "scale", "zoom", "lens_clip", "brake", "orbit"].contains(&key.as_str()) {
            return Err(PyValueError::new_err(format!("no control {key:?}")));
        }
    }
    let commands = d.get_item("commands")?.ok_or_else(|| PyValueError::new_err("the controls lack commands"))?;
    let commands = commands.cast::<PyCommands>().map_err(|_| PyTypeError::new_err("commands is a Commands"))?.get().to_core();
    let factor = |key: &str| -> PyResult<f64> { entry(d, key)?.map(|v| number(&v, key)).transpose().map(|x| x.unwrap_or(1.0)) };
    Ok(Controls {
        commands,
        scale: factor("scale")?,
        zoom: factor("zoom")?,
        lens_clip: factor("lens_clip")?,
        brake: factor("brake")?,
        orbit: factor("orbit")?,
    })
}

/// The host's surroundings, a Python object (see the module's notes); the first exception raised in it is kept
pub(crate) struct PySurroundings<'py> {
    object: Option<Bound<'py, PyAny>>,
    error: Option<PyErr>,
}

impl<'py> PySurroundings<'py> {
    /// The surroundings a frame measures through (None: nothing selected, ever)
    pub(crate) fn new(object: Option<&Bound<'py, PyAny>>) -> Self {
        Self { object: object.filter(|s| !s.is_none()).cloned(), error: None }
    }

    /// The exception raised in them, if one was
    pub(crate) fn raise(self) -> PyResult<()> {
        self.error.map_or(Ok(()), Err)
    }

    /// A method's answer to points (each 3 floats), None if it hasn't the method, it answered None, or an exception was
    /// raised (kept)
    fn ask<T>(&mut self, method: &str, points: &[[f64; 3]], read: impl FnOnce(&Bound<'py, PyAny>) -> PyResult<T>) -> Option<T> {
        let object = self.object.as_ref()?;
        if self.error.is_some() || !object.hasattr(method).unwrap_or(false) {
            return None;
        }
        let args = PyTuple::new(object.py(), points.iter().map(|p| (p[0], p[1], p[2])));
        let answer = args
            .and_then(|args| object.call_method1(method, args))
            .and_then(|a| if a.is_none() { Ok(None) } else { read(&a).map(Some) });
        answer.unwrap_or_else(|e| {
            self.error = Some(e);
            None
        })
    }
}

impl Surroundings for PySurroundings<'_> {
    fn measure(&mut self, p: [f64; 3]) -> Option<Target> {
        self.ask("measure", &[p], |a| {
            let (origin, nearest, surface_only, rotation, selection): (Bound<'_, PyAny>, Bound<'_, PyAny>, bool, Bound<'_, PyAny>, u64) = a
                .extract()
                .map_err(|_| PyTypeError::new_err("measure() answers None or (origin, nearest, surface_only, rotation, selection)"))?;
            Ok(Target {
                origin: floats(&origin, "origin")?,
                nearest: if nearest.is_none() { None } else { Some(floats(&nearest, "nearest")?) },
                surface_only,
                rotation: floats(&rotation, "rotation")?,
                selection,
            })
        })
    }

    fn crossing(&mut self, a: [f64; 3], b: [f64; 3]) -> Option<(f64, f64)> {
        self.ask("crossing", &[a, b], |x| {
            x.extract::<(f64, f64)>().map_err(|_| PyTypeError::new_err("crossing() answers None or (from, to)"))
        })
    }

    fn floor(&mut self, p: [f64; 3]) -> Option<([f64; 3], f64)> {
        self.ask("floor", &[p], |x| {
            let (point, nearest): (Bound<'_, PyAny>, f64) =
                x.extract().map_err(|_| PyTypeError::new_err("floor() answers None or (point, nearest)"))?;
            Ok((floats(&point, "floor's point")?, nearest))
        })
    }
}

/// The flight features' state across frames (auto scale's reference and what it owes, the brake, the readouts' window,
/// the step left over) and the clip planes they keep
#[pyclass(name = "Features", module = "eternal_return_core._native")]
pub(crate) struct PyFeatures(features::Features);

#[pymethods]
impl PyFeatures {
    #[new]
    pub(crate) fn new(clip_start: f64, clip_end: f64) -> PyResult<Self> {
        if !(clip_start > 0.0 && clip_end > clip_start) {
            return Err(PyValueError::new_err("the clip planes must be 0 < start < end"));
        }
        Ok(Self(features::Features::new(clip_start, clip_end)))
    }

    #[getter]
    pub(crate) fn clip_start(&self) -> f64 {
        self.0.clip_start
    }

    #[setter]
    pub(crate) fn set_clip_start(&mut self, value: f64) {
        self.0.clip_start = value;
    }

    #[getter]
    pub(crate) fn clip_end(&self) -> f64 {
        self.0.clip_end
    }

    #[setter]
    pub(crate) fn set_clip_end(&mut self, value: f64) {
        self.0.clip_end = value;
    }

    /// The HUD's readouts as log10s, None before the first window: (altitude or None, below, speed or None, scale,
    /// scale_speed)
    #[getter]
    pub(crate) fn readings(&self) -> Option<(Option<f64>, bool, Option<f64>, f64, f64)> {
        self.0.readings.map(|r| (r.altitude, r.below, r.speed, r.scale, r.scale_speed))
    }

    /// The pose flown dt seconds by the controls (fixed steps of the add-on's 0.01 s; the rest carried to the next
    /// frame): (pose, drone state, the steps flown, the last step's distance to what auto scale measures to or None)
    #[pyo3(signature = (pose, drone, controls, settings, dt, surroundings=None))]
    pub(crate) fn frame(
        &mut self,
        pose: &Bound<'_, PyAny>,
        drone: &PyDroneState,
        controls: &Bound<'_, PyDict>,
        settings: &Bound<'_, PyDict>,
        dt: f64,
        surroundings: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<(PoseOut, PyDroneState, u32, Option<f64>)> {
        let mut pose = pose_of(pose)?;
        let mut state = drone.0;
        let (controls, settings) = (controls_of(controls)?, settings_of(settings)?);
        if !dt.is_finite() || dt < 0.0 {
            return Err(PyValueError::new_err("dt must be a number of seconds, 0 or more"));
        }
        let mut around = PySurroundings::new(surroundings);
        let flown = self.0.frame(&mut pose, &mut state, &controls, &settings, dt, &mut around);
        around.raise()?;
        Ok((pose_out(&pose), PyDroneState(state), flown.steps, flown.distance))
    }

    /// The pose to draw: between the last two steps, by how far into the next the frame is
    pub(crate) fn shown(&self, pose: &Bound<'_, PyAny>) -> PyResult<PoseOut> {
        Ok(pose_out(&self.0.shown(&pose_of(pose)?)))
    }

    /// The host's world relabeled: its units made s times bigger and its origin moved to offset (a map's loop: a unit is
    /// s times fewer meters; its recenter, s = 1). The pose is the host's to move; what the features keep in its units
    /// (the clip planes, auto scale's reference, the readouts' path) moves with it
    pub(crate) fn rescale(&mut self, s: f64, offset: &Bound<'_, PyAny>) -> PyResult<()> {
        self.0.rescale(s, floats(offset, "offset")?);
        Ok(())
    }

    /// The pose moved by the host itself (not stepped: free flight, a jump): nothing to show between
    pub(crate) fn hold(&mut self) {
        self.0.hold();
    }
}
