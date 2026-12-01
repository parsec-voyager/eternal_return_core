//! The Python binding of the Eternal Return Core, imported as `eternal_return_core._native`.
//!
//! The pure-Python package `eternal_return_core` re-exports these names, so they mirror its API exactly: the same
//! classes, constructor arguments and attribute names, with vectors as tuples of floats and quaternions as
//! (w, x, y, z).
//!
//! This module runs inside Blender, where a Rust panic would take the whole application down. So every input is
//! checked here and bad ones raise `TypeError` (wrong kind of value) or `ValueError` (right kind, out of range);
//! the core's math itself never panics. All objects are immutable: a validated `DroneParams` can't be broken
//! afterwards by assigning a bad field.

#![forbid(unsafe_code)]

use pyo3::buffer::PyBuffer;
use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyByteArray, PyBytes, PyDict, PyString, PyTuple};
use eternal_return_core::{InvalidInput, physics, rates};
use dashu::integer::{IBig, UBig};
use dashu::rational::RBig;
use eternal_return_engine::numbers::{ExactPoint, Q5};
use eternal_return_engine::{bars, below, cell_floor, cells, chart, floor, frames, giant, giants, inside, keep, layout, level, mesh, motion, near, patch, pieces, records, rule, settle, smooth, tick, tiling, view};
use std::collections::BTreeMap;
use pyo3::IntoPyObjectExt;
use std::sync::Mutex;

const AXIS_NAMES: [&str; 4] = ["throttle", "yaw", "pitch", "roll"];
const ROTATION_AXIS_NAMES: [&str; 3] = ["yaw", "pitch", "roll"];

fn value_error(error: InvalidInput) -> PyErr {
    PyValueError::new_err(error.0)
}

fn type_name(value: &Bound<'_, PyAny>) -> String {
    value.get_type().name().map(|name| name.to_string()).unwrap_or_else(|_| "?".to_owned())
}

/// Reads exactly `N` floats from any sequence or iterable (tuple, list, Blender's `mathutils.Vector` and
/// `mathutils.Quaternion`, which is also (w, x, y, z)). Stops after `N + 1` items, so an endless iterator gives
/// a clean error instead of a hang.
fn floats<const N: usize>(value: &Bound<'_, PyAny>, name: &str) -> PyResult<[f64; N]> {
    let wrong_type =
        || PyTypeError::new_err(format!("{name} must be a sequence of {N} numbers, got {}", type_name(value)));
    // Strings are iterable but never vectors.
    if value.is_instance_of::<PyString>() || value.is_instance_of::<PyBytes>() {
        return Err(wrong_type());
    }
    let items = value.try_iter().map_err(|_| wrong_type())?;
    let mut out = [0.0; N];
    let mut count = 0;
    for item in items {
        let item = item?;
        if count == N {
            return Err(PyValueError::new_err(format!("{name} must have exactly {N} numbers, got more")));
        }
        out[count] = item
            .extract::<f64>()
            .map_err(|_| PyTypeError::new_err(format!("{name}[{count}] must be a number, got {}", type_name(&item))))?;
        count += 1;
    }
    if count != N {
        return Err(PyValueError::new_err(format!("{name} must have exactly {N} numbers, got {count}")));
    }
    Ok(out)
}

/// Python's own repr of a tuple of floats, so reprs read the way Python prints numbers (`1e-05`, `nan`).
fn tuple_repr(py: Python<'_>, values: &[f64]) -> PyResult<String> {
    Ok(PyTuple::new(py, values)?.repr()?.to_string())
}

/// Calls `apply(axis, value)` for every entry of a per-axis mapping (a dict or any object with `.items()`),
/// rejecting axis names outside `allowed` so a typo like `"rol"` doesn't silently fall back to the default.
fn per_axis(
    mapping: Option<&Bound<'_, PyAny>>,
    name: &str,
    allowed: &[&str],
    mut apply: impl FnMut(&str, &Bound<'_, PyAny>) -> PyResult<()>,
) -> PyResult<()> {
    let Some(mapping) = mapping else { return Ok(()) };
    if mapping.is_none() {
        return Ok(());
    }
    let items = mapping.call_method0("items").map_err(|_| {
        PyTypeError::new_err(format!("{name} must be a dict keyed by axis name, got {}", type_name(mapping)))
    })?;
    for item in items.try_iter()? {
        let (axis, value): (String, Bound<'_, PyAny>) = item?
            .extract()
            .map_err(|_| PyTypeError::new_err(format!("{name} must be a dict with axis-name (str) keys")))?;
        if !allowed.contains(&axis.as_str()) {
            return Err(PyValueError::new_err(format!(
                "unknown axis {axis:?} in {name}; expected one of {}",
                allowed.join(", ")
            )));
        }
        apply(&axis, &value)?;
    }
    Ok(())
}

fn number(value: &Bound<'_, PyAny>, name: &str) -> PyResult<f64> {
    value
        .extract::<f64>()
        .map_err(|_| PyTypeError::new_err(format!("{name} must be a number, got {}", type_name(value))))
}

fn boolean(value: &Bound<'_, PyAny>, name: &str) -> PyResult<bool> {
    value
        .extract::<bool>()
        .map_err(|_| PyTypeError::new_err(format!("{name} must be a bool, got {}", type_name(value))))
}

/// The drone's position, velocity and orientation in the simulation frame.
#[pyclass(name = "DroneState", module = "eternal_return_core._native", frozen, eq)]
#[derive(Clone, PartialEq)]
struct PyDroneState(physics::DroneState);

#[pymethods]
impl PyDroneState {
    /// `position` and `velocity` are 3 numbers, `orientation` a unit quaternion (w, x, y, z).
    #[new]
    fn new(position: &Bound<'_, PyAny>, velocity: &Bound<'_, PyAny>, orientation: &Bound<'_, PyAny>) -> PyResult<Self> {
        let orientation: physics::Quat = floats(orientation, "orientation")?;
        // `step` renormalizes the orientation, which a zero quaternion can't survive (it isn't a rotation).
        if orientation.iter().all(|&c| c == 0.0) {
            return Err(PyValueError::new_err("orientation must be a nonzero quaternion (w, x, y, z)"));
        }
        Ok(Self(physics::DroneState {
            position: floats(position, "position")?,
            velocity: floats(velocity, "velocity")?,
            orientation,
        }))
    }

    #[getter]
    fn position(&self) -> (f64, f64, f64) {
        let [x, y, z] = self.0.position;
        (x, y, z)
    }

    #[getter]
    fn velocity(&self) -> (f64, f64, f64) {
        let [x, y, z] = self.0.velocity;
        (x, y, z)
    }

    #[getter]
    fn orientation(&self) -> (f64, f64, f64, f64) {
        let [w, x, y, z] = self.0.orientation;
        (w, x, y, z)
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        Ok(format!(
            "DroneState(position={}, velocity={}, orientation={})",
            tuple_repr(py, &self.0.position)?,
            tuple_repr(py, &self.0.velocity)?,
            tuple_repr(py, &self.0.orientation)?,
        ))
    }
}

/// Thrust in newtons along the drone's local +Z, and rotation rates in rad/s about local X, Y and Z.
#[pyclass(name = "Commands", module = "eternal_return_core._native", frozen, eq, get_all)]
#[derive(Clone, PartialEq)]
struct PyCommands {
    thrust: f64,
    pitch_rate: f64,
    roll_rate: f64,
    yaw_rate: f64,
}

impl PyCommands {
    fn to_core(&self) -> physics::Commands {
        physics::Commands {
            thrust: self.thrust,
            pitch_rate: self.pitch_rate,
            roll_rate: self.roll_rate,
            yaw_rate: self.yaw_rate,
        }
    }

    fn from_core(c: physics::Commands) -> Self {
        Self { thrust: c.thrust, pitch_rate: c.pitch_rate, roll_rate: c.roll_rate, yaw_rate: c.yaw_rate }
    }
}

#[pymethods]
impl PyCommands {
    #[new]
    #[pyo3(signature = (thrust=0.0, pitch_rate=0.0, roll_rate=0.0, yaw_rate=0.0))]
    fn new(thrust: f64, pitch_rate: f64, roll_rate: f64, yaw_rate: f64) -> Self {
        Self { thrust, pitch_rate, roll_rate, yaw_rate }
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        let [thrust, pitch_rate, roll_rate, yaw_rate] =
            [self.thrust, self.pitch_rate, self.roll_rate, self.yaw_rate].map(|x| float_repr(py, x));
        Ok(format!(
            "Commands(thrust={}, pitch_rate={}, roll_rate={}, yaw_rate={})",
            thrust?, pitch_rate?, roll_rate?, yaw_rate?
        ))
    }
}

fn float_repr(py: Python<'_>, x: f64) -> PyResult<String> {
    Ok(pyo3::types::PyFloat::new(py, x).repr()?.to_string())
}

fn optional_float_repr(py: Python<'_>, x: Option<f64>) -> PyResult<String> {
    match x {
        Some(x) => float_repr(py, x),
        None => Ok("None".to_owned()),
    }
}

/// The drone's physical constants and the flight mode's self-leveling. Validated once here, so `step` never
/// has to re-check them.
#[pyclass(name = "DroneParams", module = "eternal_return_core._native", frozen, eq)]
#[derive(Clone, PartialEq)]
struct PyDroneParams(physics::DroneParams);

#[pymethods]
impl PyDroneParams {
    /// Defaults as in the spec (`physics::DroneParams::default()`); `gravity=None` also means the default.
    #[new]
    #[pyo3(
        signature = (mass=0.5, gravity=None, drag_coefficient=0.8, air_density=1.225, reference_area=0.04,
                     ground_z=None, auto_level_strength=0.0, angle_limit=None),
        text_signature = "(mass=0.5, gravity=(0.0, 0.0, -9.81), drag_coefficient=0.8, air_density=1.225, \
                          reference_area=0.04, ground_z=None, auto_level_strength=0.0, angle_limit=None)"
    )]
    #[allow(clippy::too_many_arguments)] // Mirrors the Python constructor, one argument per field.
    fn new(
        mass: f64,
        gravity: Option<&Bound<'_, PyAny>>,
        drag_coefficient: f64,
        air_density: f64,
        reference_area: f64,
        ground_z: Option<f64>,
        auto_level_strength: f64,
        angle_limit: Option<f64>,
    ) -> PyResult<Self> {
        let gravity = match gravity {
            Some(g) if !g.is_none() => floats(g, "gravity")?,
            _ => physics::DroneParams::default().gravity,
        };
        let params = physics::DroneParams {
            mass,
            gravity,
            drag_coefficient,
            air_density,
            reference_area,
            ground_z,
            auto_level_strength,
            angle_limit,
        };
        params.validate().map_err(value_error)?;
        Ok(Self(params))
    }

    #[getter]
    fn mass(&self) -> f64 {
        self.0.mass
    }

    #[getter]
    fn gravity(&self) -> (f64, f64, f64) {
        let [x, y, z] = self.0.gravity;
        (x, y, z)
    }

    #[getter]
    fn drag_coefficient(&self) -> f64 {
        self.0.drag_coefficient
    }

    #[getter]
    fn air_density(&self) -> f64 {
        self.0.air_density
    }

    #[getter]
    fn reference_area(&self) -> f64 {
        self.0.reference_area
    }

    #[getter]
    fn ground_z(&self) -> Option<f64> {
        self.0.ground_z
    }

    #[getter]
    fn auto_level_strength(&self) -> f64 {
        self.0.auto_level_strength
    }

    #[getter]
    fn angle_limit(&self) -> Option<f64> {
        self.0.angle_limit
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        let p = &self.0;
        Ok(format!(
            "DroneParams(mass={}, gravity={}, drag_coefficient={}, air_density={}, reference_area={}, \
             ground_z={}, auto_level_strength={}, angle_limit={})",
            float_repr(py, p.mass)?,
            tuple_repr(py, &p.gravity)?,
            float_repr(py, p.drag_coefficient)?,
            float_repr(py, p.air_density)?,
            float_repr(py, p.reference_area)?,
            optional_float_repr(py, p.ground_z)?,
            float_repr(py, p.auto_level_strength)?,
            optional_float_repr(py, p.angle_limit)?,
        ))
    }
}

/// Advances the drone by `dt` seconds (>= 0). Pure: returns a new state, the input is unchanged.
#[pyfunction]
fn step(state: &PyDroneState, commands: &PyCommands, params: &PyDroneParams, dt: f64) -> PyResult<PyDroneState> {
    if !(dt.is_finite() && dt >= 0.0) {
        return Err(PyValueError::new_err(format!("dt must be a finite number >= 0, got {dt}")));
    }
    Ok(PyDroneState(physics::step(&state.0, &commands.to_core(), &params.0, dt)))
}

/// XYZ Euler angles (x, y, z) of a quaternion (w, x, y, z), read exactly as the physics reads them.
#[pyfunction]
fn euler_xyz(q: &Bound<'_, PyAny>) -> PyResult<(f64, f64, f64)> {
    let q: physics::Quat = floats(q, "q")?;
    if q.iter().all(|&c| c == 0.0) {
        return Err(PyValueError::new_err("q must be a nonzero quaternion (w, x, y, z)"));
    }
    let [x, y, z] = physics::euler_xyz(q);
    Ok((x, y, z))
}

/// The quaternion (w, x, y, z) of XYZ Euler angles (x, y, z): qz ⊗ qy ⊗ qx.
#[pyfunction]
fn quat_from_euler_xyz(e: &Bound<'_, PyAny>) -> PyResult<(f64, f64, f64, f64)> {
    let [w, x, y, z] = physics::quat_from_euler_xyz(floats(e, "e")?);
    Ok((w, x, y, z))
}

/// Raw normalized stick positions in [-1, 1].
#[pyclass(name = "Sticks", module = "eternal_return_core._native", frozen, eq, get_all)]
#[derive(Clone, PartialEq)]
struct PySticks {
    throttle: f64,
    yaw: f64,
    pitch: f64,
    roll: f64,
}

#[pymethods]
impl PySticks {
    #[new]
    #[pyo3(signature = (throttle=0.0, yaw=0.0, pitch=0.0, roll=0.0))]
    fn new(throttle: f64, yaw: f64, pitch: f64, roll: f64) -> Self {
        Self { throttle, yaw, pitch, roll }
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        Ok(format!(
            "Sticks(throttle={}, yaw={}, pitch={}, roll={})",
            float_repr(py, self.throttle)?,
            float_repr(py, self.yaw)?,
            float_repr(py, self.pitch)?,
            float_repr(py, self.roll)?,
        ))
    }
}

/// The pilot's stick and rate settings. Per-axis settings are dicts keyed by axis name; axes left out keep the
/// spec's defaults.
#[pyclass(name = "StickSettings", module = "eternal_return_core._native", frozen, eq)]
#[derive(Clone, PartialEq)]
struct PyStickSettings(rates::StickSettings);

/// A per-axis field of [`rates::StickAxes`] by name (the name was checked against `AXIS_NAMES` already).
fn stick_axis<'a, T>(axes: &'a mut rates::StickAxes<T>, axis: &str) -> &'a mut T {
    match axis {
        "throttle" => &mut axes.throttle,
        "yaw" => &mut axes.yaw,
        "pitch" => &mut axes.pitch,
        _ => &mut axes.roll,
    }
}

/// A per-axis field of [`rates::RotationAxes`] by name (checked against `ROTATION_AXIS_NAMES` already).
fn rotation_axis<'a, T>(axes: &'a mut rates::RotationAxes<T>, axis: &str) -> &'a mut T {
    match axis {
        "yaw" => &mut axes.yaw,
        "pitch" => &mut axes.pitch,
        _ => &mut axes.roll,
    }
}

fn stick_axes_dict<'py, T: Copy + IntoPyObject<'py>>(
    py: Python<'py>,
    axes: &rates::StickAxes<T>,
) -> PyResult<Bound<'py, PyDict>> {
    let dict = PyDict::new(py);
    for (name, value) in AXIS_NAMES.into_iter().zip([axes.throttle, axes.yaw, axes.pitch, axes.roll]) {
        dict.set_item(name, value)?;
    }
    Ok(dict)
}

fn rotation_axes_dict<'py>(py: Python<'py>, axes: &rates::RotationAxes<f64>) -> PyResult<Bound<'py, PyDict>> {
    let dict = PyDict::new(py);
    for (name, value) in ROTATION_AXIS_NAMES.into_iter().zip([axes.yaw, axes.pitch, axes.roll]) {
        dict.set_item(name, value)?;
    }
    Ok(dict)
}

#[pymethods]
impl PyStickSettings {
    /// `mode` is "ACRO", "3D", "HORIZON" or "ANGLE". `invert` and `deadzone` take the axes throttle, yaw,
    /// pitch and roll; `center_rate`, `max_rate` (rad/s) and `expo` take yaw, pitch and roll.
    #[new]
    #[pyo3(
        signature = (mode="ACRO", invert=None, deadzone=None, throttle_centered=true, max_thrust=30.0,
                     center_rate=None, max_rate=None, expo=None, auto_level_strength=0.2,
                     angle_limit=rates::StickSettings::DEFAULT_ANGLE_LIMIT),
        text_signature = "(mode='ACRO', invert=None, deadzone=None, throttle_centered=True, max_thrust=30.0, \
                          center_rate=None, max_rate=None, expo=None, auto_level_strength=0.2, \
                          angle_limit=1.0471975511965976)"
    )]
    #[allow(clippy::too_many_arguments)] // Mirrors the Python constructor, one argument per field.
    fn new(
        mode: &str,
        invert: Option<&Bound<'_, PyAny>>,
        deadzone: Option<&Bound<'_, PyAny>>,
        throttle_centered: bool,
        max_thrust: f64,
        center_rate: Option<&Bound<'_, PyAny>>,
        max_rate: Option<&Bound<'_, PyAny>>,
        expo: Option<&Bound<'_, PyAny>>,
        auto_level_strength: f64,
        angle_limit: f64,
    ) -> PyResult<Self> {
        let mut s = rates::StickSettings {
            mode: rates::FlightMode::from_name(mode).ok_or_else(|| {
                PyValueError::new_err(format!("unknown mode {mode:?}; expected ACRO, 3D, HORIZON or ANGLE"))
            })?,
            throttle_centered,
            max_thrust,
            auto_level_strength,
            angle_limit,
            ..rates::StickSettings::default()
        };
        per_axis(invert, "invert", &AXIS_NAMES, |axis, v| {
            *stick_axis(&mut s.invert, axis) = boolean(v, &format!("invert[{axis:?}]"))?;
            Ok(())
        })?;
        per_axis(deadzone, "deadzone", &AXIS_NAMES, |axis, v| {
            *stick_axis(&mut s.deadzone, axis) = number(v, &format!("deadzone[{axis:?}]"))?;
            Ok(())
        })?;
        per_axis(center_rate, "center_rate", &ROTATION_AXIS_NAMES, |axis, v| {
            *rotation_axis(&mut s.center_rate, axis) = number(v, &format!("center_rate[{axis:?}]"))?;
            Ok(())
        })?;
        per_axis(max_rate, "max_rate", &ROTATION_AXIS_NAMES, |axis, v| {
            *rotation_axis(&mut s.max_rate, axis) = number(v, &format!("max_rate[{axis:?}]"))?;
            Ok(())
        })?;
        per_axis(expo, "expo", &ROTATION_AXIS_NAMES, |axis, v| {
            *rotation_axis(&mut s.expo, axis) = number(v, &format!("expo[{axis:?}]"))?;
            Ok(())
        })?;
        s.validate().map_err(value_error)?;
        Ok(Self(s))
    }

    #[getter]
    fn mode(&self) -> &'static str {
        self.0.mode.name()
    }

    #[getter]
    fn invert<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        stick_axes_dict(py, &self.0.invert)
    }

    #[getter]
    fn deadzone<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        stick_axes_dict(py, &self.0.deadzone)
    }

    #[getter]
    fn throttle_centered(&self) -> bool {
        self.0.throttle_centered
    }

    #[getter]
    fn max_thrust(&self) -> f64 {
        self.0.max_thrust
    }

    #[getter]
    fn center_rate<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        rotation_axes_dict(py, &self.0.center_rate)
    }

    #[getter]
    fn max_rate<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        rotation_axes_dict(py, &self.0.max_rate)
    }

    #[getter]
    fn expo<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        rotation_axes_dict(py, &self.0.expo)
    }

    #[getter]
    fn auto_level_strength(&self) -> f64 {
        self.0.auto_level_strength
    }

    #[getter]
    fn angle_limit(&self) -> f64 {
        self.0.angle_limit
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        Ok(format!(
            "StickSettings(mode={}, invert={}, deadzone={}, throttle_centered={}, max_thrust={}, \
             center_rate={}, max_rate={}, expo={}, auto_level_strength={}, angle_limit={})",
            PyString::new(py, self.0.mode.name()).repr()?,
            self.invert(py)?.repr()?,
            self.deadzone(py)?.repr()?,
            if self.0.throttle_centered { "True" } else { "False" },
            float_repr(py, self.0.max_thrust)?,
            self.center_rate(py)?.repr()?,
            self.max_rate(py)?.repr()?,
            self.expo(py)?.repr()?,
            float_repr(py, self.0.auto_level_strength)?,
            float_repr(py, self.0.angle_limit)?,
        ))
    }
}

/// Stick positions to physics commands under these settings.
#[pyfunction]
fn sticks_to_commands(sticks: &PySticks, settings: &PyStickSettings) -> PyCommands {
    let sticks = rates::Sticks { throttle: sticks.throttle, yaw: sticks.yaw, pitch: sticks.pitch, roll: sticks.roll };
    PyCommands::from_core(rates::sticks_to_commands(&sticks, &settings.0))
}

/// The rate curve: stick position `x` in [-1, 1] to rad/s.
#[pyfunction]
fn actual_rate(x: f64, center_rate: f64, max_rate: f64, expo: f64) -> f64 {
    rates::actual_rate(x, center_rate, max_rate, expo)
}

/// `(auto_level_strength, angle_limit or None)` for the physics params, from the settings' flight mode.
#[pyfunction]
fn flight_mode_params(settings: &PyStickSettings) -> (f64, Option<f64>) {
    rates::flight_mode_params(&settings.0)
}

/// The Eternal Return Core's compiled engine: drone physics and stick rates in f64.
// ----- The endless-map engine -----
//
// Its builds take and give flat arrays. They come in through Python's buffer protocol (a numpy array, read without
// numpy's own C interface, which the stable ABI this wheel is built for has no part in) and go back as bytearrays
// for `numpy.frombuffer` to wrap, writable and uncopied. While a build runs, Python's lock is let go: builds are
// called from worker threads, and the flight's own thread must not wait for them.

/// A flat array of numbers from anything with a buffer of them (a C-contiguous numpy array of the right dtype).
fn numbers<T: pyo3::buffer::Element + Copy>(value: &Bound<'_, PyAny>, name: &str, kind: &str) -> PyResult<Vec<T>> {
    let buffer = PyBuffer::<T>::get(value)
        .map_err(|_| PyTypeError::new_err(format!("{name} must be an array of {kind}, got {}", type_name(value))))?;
    buffer.to_vec(value.py())
}

fn bytearray_of<'py, const N: usize, T: Copy>(
    py: Python<'py>,
    values: &[T],
    bytes: impl Fn(T) -> [u8; N],
) -> PyResult<Bound<'py, PyByteArray>> {
    // Written straight into the bytearray's own memory: a level's points are megabytes
    PyByteArray::new_with(py, values.len() * N, |raw| {
        for (chunk, &value) in raw.chunks_exact_mut(N).zip(values) {
            chunk.copy_from_slice(&bytes(value));
        }
        Ok(())
    })
}

fn floats_out<'py>(py: Python<'py>, values: &[f64]) -> PyResult<Bound<'py, PyByteArray>> {
    bytearray_of(py, values, f64::to_ne_bytes)
}

fn bad_shape(error: patch::BadShape) -> PyErr {
    PyValueError::new_err(error.0)
}

/// `tiling::split_near` on `count` polygons of `width` corners of `d` coordinates: `points` (float64, count * width
/// * d of them) and `counts` (int64). Returns (points, width, counts, rows) of the pieces: bytearrays of float64
/// and int64, the pieces' own width, and for each piece the polygon it's a piece of.
#[pyfunction]
fn split_near<'py>(
    py: Python<'py>,
    points: &Bound<'py, PyAny>,
    counts: &Bound<'py, PyAny>,
    width: usize,
    d: usize,
    middle: &Bound<'py, PyAny>,
    tile: f64,
    ratio: f64,
) -> PyResult<(Bound<'py, PyByteArray>, usize, Bound<'py, PyByteArray>, Bound<'py, PyByteArray>)> {
    let polygons = tiling::Polygons {
        points: numbers::<f64>(points, "points", "float64")?,
        counts: numbers::<i64>(counts, "counts", "int64")?,
        width,
        d,
    };
    let middle = floats::<3>(middle, "middle")?;
    let (pieces, rows) = py
        .detach(|| tiling::split_near(&polygons, middle, tile, ratio))
        .map_err(|error| PyValueError::new_err(error.0))?;
    Ok((
        bytearray_of(py, &pieces.points, f64::to_ne_bytes)?,
        pieces.width,
        bytearray_of(py, &pieces.counts, i64::to_ne_bytes)?,
        bytearray_of(py, &rows, i64::to_ne_bytes)?,
    ))
}

/// tiling::split_near_flat(): polygons given flat (corners in a row, float64; sizes, int64), the pieces answered
/// so: (corners, sizes, rows), each a bytearray.
#[pyfunction]
#[allow(clippy::type_complexity)]
fn split_near_flat<'py>(
    py: Python<'py>,
    corners: &Bound<'py, PyAny>,
    sizes: &Bound<'py, PyAny>,
    d: usize,
    middle: &Bound<'py, PyAny>,
    tile: f64,
    ratio: f64,
) -> PyResult<(Bound<'py, PyByteArray>, Bound<'py, PyByteArray>, Bound<'py, PyByteArray>)> {
    let corners = numbers::<f64>(corners, "corners", "float64")?;
    let sizes = numbers::<i64>(sizes, "sizes", "int64")?;
    let middle = floats::<3>(middle, "middle")?;
    let (pieces, piece_sizes, rows) = py
        .detach(|| tiling::split_near_flat(&corners, &sizes, d, middle, tile, ratio))
        .map_err(|error| PyValueError::new_err(error.0))?;
    Ok((
        bytearray_of(py, &pieces, f64::to_ne_bytes)?,
        bytearray_of(py, &piece_sizes, i64::to_ne_bytes)?,
        bytearray_of(py, &rows, i64::to_ne_bytes)?,
    ))
}

/// tiling::face_topology(): a mesh's faces as Blender takes them, from each polygon's corner count (sizes, int64),
/// fanned or not: (corner_vert, face_starts, edges (two corners each), corner_edge), each a bytearray of int32.
#[pyfunction]
#[allow(clippy::type_complexity)]
fn face_topology<'py>(
    py: Python<'py>,
    sizes: &Bound<'py, PyAny>,
    fan: bool,
) -> PyResult<(Bound<'py, PyByteArray>, Bound<'py, PyByteArray>, Bound<'py, PyByteArray>, Bound<'py, PyByteArray>)> {
    let sizes = numbers::<i64>(sizes, "sizes", "int64")?;
    let found = py.detach(|| tiling::face_topology(&sizes, fan)).map_err(|error| PyValueError::new_err(error.0))?;
    Ok((
        bytearray_of(py, &found.corner_vert, i32::to_ne_bytes)?,
        bytearray_of(py, &found.face_starts, i32::to_ne_bytes)?,
        bytearray_of(py, &found.edges, i32::to_ne_bytes)?,
        bytearray_of(py, &found.corner_edge, i32::to_ne_bytes)?,
    ))
}

/// `tiling::clip_half_planes` on `count` polygons of `width` corners of `d` coordinates: `points` (float64),
/// `counts` (int64), each polygon's `normals` (float64, d numbers) and `offsets` (float64). Returns (points, width,
/// counts) of what's left of each: bytearrays of float64 and int64, and their own width.
#[pyfunction]
fn clip_half_planes<'py>(
    py: Python<'py>,
    points: &Bound<'py, PyAny>,
    counts: &Bound<'py, PyAny>,
    width: usize,
    d: usize,
    normals: &Bound<'py, PyAny>,
    offsets: &Bound<'py, PyAny>,
) -> PyResult<(Bound<'py, PyByteArray>, usize, Bound<'py, PyByteArray>)> {
    let polygons = tiling::Polygons {
        points: numbers::<f64>(points, "points", "float64")?,
        counts: numbers::<i64>(counts, "counts", "int64")?,
        width,
        d,
    };
    let normals = numbers::<f64>(normals, "normals", "float64")?;
    let offsets = numbers::<f64>(offsets, "offsets", "float64")?;
    let pieces = py
        .detach(|| tiling::clip_half_planes(&polygons, &normals, &offsets))
        .map_err(|error| PyValueError::new_err(error.0))?;
    Ok((bytearray_of(py, &pieces.points, f64::to_ne_bytes)?, pieces.width, bytearray_of(py, &pieces.counts, i64::to_ne_bytes)?))
}

// Polynomial patches (a smooth chart's pieces): arrays of float64 in, a bytearray of float64 out, three numbers a
// point. A patch is n * n * 3 numbers, its coefficient of u^a v^b at [a][b].

/// `patch::values`: `(d/du)^a (d/dv)^b` of patches at the points `(u, v)`; `c` one patch for all of them or each
/// point's own.
#[pyfunction]
fn patch_values<'py>(
    py: Python<'py>,
    c: &Bound<'py, PyAny>,
    n: usize,
    u: &Bound<'py, PyAny>,
    v: &Bound<'py, PyAny>,
    a: usize,
    b: usize,
) -> PyResult<Bound<'py, PyByteArray>> {
    let (c, u, v) = (numbers::<f64>(c, "c", "float64")?, numbers::<f64>(u, "u", "float64")?, numbers::<f64>(v, "v", "float64")?);
    let out = py.detach(|| patch::values(&c, n, &u, &v, a, b)).map_err(bad_shape)?;
    floats_out(py, &out)
}

/// `patch::taylor_steps`: each patch's points at `(ur + small du, vr + small dv)` from its point at `(ur, vr)`, over
/// `small`; `du` and `dv` hold `per` offsets for each patch.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
fn patch_taylor_steps<'py>(
    py: Python<'py>,
    c: &Bound<'py, PyAny>,
    n: usize,
    ur: &Bound<'py, PyAny>,
    vr: &Bound<'py, PyAny>,
    du: &Bound<'py, PyAny>,
    dv: &Bound<'py, PyAny>,
    per: usize,
    small: f64,
) -> PyResult<Bound<'py, PyByteArray>> {
    let c = numbers::<f64>(c, "c", "float64")?;
    let (ur, vr) = (numbers::<f64>(ur, "ur", "float64")?, numbers::<f64>(vr, "vr", "float64")?);
    let (du, dv) = (numbers::<f64>(du, "du", "float64")?, numbers::<f64>(dv, "dv", "float64")?);
    let out = py.detach(|| patch::taylor_steps(&c, n, &ur, &vr, &du, &dv, per, small)).map_err(bad_shape)?;
    floats_out(py, &out)
}

/// `patch::derivatives`: an expansion's value (less its constant term) and derivatives up to the second at the
/// offset `(d0, d1)`, as 27 numbers: `[i][j][k]` for `d^(i + j) / du^i dv^j`'s coordinate k.
#[pyfunction]
fn patch_derivatives<'py>(py: Python<'py>, e: &Bound<'py, PyAny>, n: usize, d0: f64, d1: f64) -> PyResult<Bound<'py, PyByteArray>> {
    let e = numbers::<f64>(e, "e", "float64")?;
    let at = patch::derivatives(&e, n, [d0, d1]).map_err(bad_shape)?;
    let flat: Vec<f64> = at.iter().flatten().flatten().copied().collect();
    floats_out(py, &flat)
}

/// `patch::evaluate`: an expansion at the offset `(d0, d1)` (less its constant term), or its derivative.
#[pyfunction]
fn patch_evaluate(e: &Bound<'_, PyAny>, n: usize, d0: f64, d1: f64, du: usize, dv: usize) -> PyResult<(f64, f64, f64)> {
    let e = numbers::<f64>(e, "e", "float64")?;
    let at = patch::evaluate(&e, n, [d0, d1], du, dv).map_err(bad_shape)?;
    Ok((at[0], at[1], at[2]))
}

/// `patch::newton`: the offset nearest `r` on an expansion's whole patch, from `(d0, d1)`.
#[pyfunction]
fn patch_newton(e: &Bound<'_, PyAny>, n: usize, r: &Bound<'_, PyAny>, d0: f64, d1: f64) -> PyResult<(f64, f64)> {
    let e = numbers::<f64>(e, "e", "float64")?;
    let d = patch::newton(&e, n, floats::<3>(r, "r")?, [d0, d1]).map_err(bad_shape)?;
    Ok((d[0], d[1]))
}

/// `patch::side_newton`: the `t` of the point nearest `r` along the offsets `origin + t direction`, `t` within
/// `[low, high]`, from `t`.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
fn patch_side_newton(
    e: &Bound<'_, PyAny>,
    n: usize,
    r: &Bound<'_, PyAny>,
    origin: &Bound<'_, PyAny>,
    direction: &Bound<'_, PyAny>,
    low: f64,
    high: f64,
    t: f64,
) -> PyResult<f64> {
    let e = numbers::<f64>(e, "e", "float64")?;
    patch::side_newton(&e, n, floats::<3>(r, "r")?, floats::<2>(origin, "origin")?, floats::<2>(direction, "direction")?, low, high, t)
        .map_err(bad_shape)
}

// A level's tiles (surface_substitution.Level's arrays): face int64, kind and rot int8, mirror as bytes (0 or 1),
// coef int64 (four a tile); the same five back, as bytearrays.

/// `level::children`: the next level's tiles from a level's, by the rule of that name.
#[pyfunction]
#[allow(clippy::type_complexity)]
fn level_children<'py>(
    py: Python<'py>,
    rule_name: &str,
    face: &Bound<'py, PyAny>,
    kind: &Bound<'py, PyAny>,
    rot: &Bound<'py, PyAny>,
    mirror: &Bound<'py, PyAny>,
    coef: &Bound<'py, PyAny>,
) -> PyResult<(Bound<'py, PyByteArray>, Bound<'py, PyByteArray>, Bound<'py, PyByteArray>, Bound<'py, PyByteArray>, Bound<'py, PyByteArray>)>
{
    let parent = level::Tiles {
        face: numbers::<i64>(face, "face", "int64")?,
        kind: numbers::<i8>(kind, "kind", "int8")?,
        rot: numbers::<i8>(rot, "rot", "int8")?,
        mirror: numbers::<u8>(mirror, "mirror", "bytes")?.into_iter().map(|m| m != 0).collect(),
        coef: numbers::<i64>(coef, "coef", "int64")?,
    };
    let made = py
        .detach(|| match rule::Rule::shared(rule_name) {
            Some(rule) => level::children(rule, &parent).map_err(|error| error.0),
            None => Err(format!("no rule named {rule_name}")),
        })
        .map_err(PyValueError::new_err)?;
    Ok((
        bytearray_of(py, &made.face, i64::to_ne_bytes)?,
        bytearray_of(py, &made.kind, i8::to_ne_bytes)?,
        bytearray_of(py, &made.rot, i8::to_ne_bytes)?,
        bytearray_of(py, &made.mirror, |m: bool| [m as u8])?,
        bytearray_of(py, &made.coef, i64::to_ne_bytes)?,
    ))
}

// ----- a map's surface, made once, and what's asked of it -----

/// A Python int of any size.
fn big(value: &Bound<'_, PyAny>) -> PyResult<IBig> {
    let text: String = value.call_method1("__format__", ("x",))?.extract()?;
    IBig::from_str_radix(&text, 16).map_err(|_| PyTypeError::new_err(format!("a whole number was wanted, got {}", type_name(value))))
}

/// A Python int or Fraction.
fn rational(value: &Bound<'_, PyAny>) -> PyResult<RBig> {
    let denominator: UBig = big(&value.getattr("denominator")?)?
        .try_into()
        .map_err(|_| PyValueError::new_err("a fraction's denominator must be positive"))?;
    Ok(RBig::from_parts(big(&value.getattr("numerator")?)?, denominator))
}

/// A pair (a, b) meaning a + b sqrt 5.
fn q5(value: &Bound<'_, PyAny>) -> PyResult<Q5> {
    Ok(Q5::new(rational(&value.get_item(0)?)?, rational(&value.get_item(1)?)?))
}

fn element(value: &Bound<'_, PyAny>) -> PyResult<[IBig; 4]> {
    Ok([big(&value.get_item(0)?)?, big(&value.get_item(1)?)?, big(&value.get_item(2)?)?, big(&value.get_item(3)?)?])
}

/// A map's surface as the engine holds it: its chart (flat or twisted faces), its substitution rule, and the rule's
/// frame on each face. Made once from the map's arrays, then handed to the calls that work on its levels.
#[pyclass(frozen)]
struct Surface {
    /// (None: a map whose chart isn't flat, for the calls that need none)
    chart: Option<chart::Bilinear>,
    frames: keep::Frames,
    rule: &'static rule::Rule,
}

#[pymethods]
impl Surface {
    /// positions: float64, three a vertex. sides: each face's corner count (int64); corners: every face's vertices
    /// in a row (int64). ev_x, ev_y, sigma, sigma_hi: float64, one a face. q_ev_x, q_ev_y: a pair of fractions a
    /// face (a + b sqrt 5). For a rule whose tiles are cut to their faces: polygon (each face's corners, four whole
    /// numbers each), side_normals (float64, 8 a face) and side_lengths (float64, 4 a face); else None.
    #[new]
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (rule_name, positions, sides, corners, ev_x, ev_y, sigma, sigma_hi, q_ev_x, q_ev_y, polygon=None, side_normals=None, side_lengths=None, flat=true))]
    fn new(
        rule_name: &str,
        positions: &Bound<'_, PyAny>,
        sides: &Bound<'_, PyAny>,
        corners: &Bound<'_, PyAny>,
        ev_x: &Bound<'_, PyAny>,
        ev_y: &Bound<'_, PyAny>,
        sigma: &Bound<'_, PyAny>,
        sigma_hi: &Bound<'_, PyAny>,
        q_ev_x: &Bound<'_, PyAny>,
        q_ev_y: &Bound<'_, PyAny>,
        polygon: Option<&Bound<'_, PyAny>>,
        side_normals: Option<&Bound<'_, PyAny>>,
        side_lengths: Option<&Bound<'_, PyAny>>,
        flat: bool,
    ) -> PyResult<Self> {
        let rule = rule::Rule::shared(rule_name).ok_or_else(|| PyValueError::new_err(format!("no rule named {rule_name}")))?;
        let points: Vec<[f64; 3]> = numbers::<f64>(positions, "positions", "float64")?.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
        let (sides, loops) = (numbers::<i64>(sides, "sides", "int64")?, numbers::<i64>(corners, "corners", "int64")?);
        let mut faces = Vec::with_capacity(sides.len());
        let mut at = 0usize;
        for &count in &sides {
            let end = at + count.max(0) as usize;
            let face = loops.get(at..end).ok_or_else(|| PyValueError::new_err("corners is shorter than sides says"))?;
            faces.push(face.iter().map(|&v| v.max(0) as usize).collect::<Vec<usize>>());
            at = end;
        }
        // (the faces as flat patches, unless the map's chart is another kind: then only the calls that need no chart)
        let chart = if flat { Some(chart::Bilinear::new(&points, &faces).map_err(|error| PyValueError::new_err(error.0))?) } else { None };
        let count = faces.len();
        let per_face = |value: &Bound<'_, PyAny>, name: &str| -> PyResult<Vec<f64>> {
            let found = numbers::<f64>(value, name, "float64")?;
            if found.len() == count { Ok(found) } else { Err(PyValueError::new_err(format!("{name}: {} numbers for {count} faces", found.len()))) }
        };
        let pairs = |value: &Bound<'_, PyAny>| -> PyResult<Vec<Q5>> { value.try_iter()?.map(|item| q5(&item?)).collect() };
        let mut frames = keep::Frames {
            clip: polygon.is_some(),
            ev_x: per_face(ev_x, "ev_x")?,
            ev_y: per_face(ev_y, "ev_y")?,
            q_ev_x: pairs(q_ev_x)?,
            q_ev_y: pairs(q_ev_y)?,
            sigma: per_face(sigma, "sigma")?,
            sigma_hi: per_face(sigma_hi, "sigma_hi")?,
            polygon: Vec::new(),
            side_normals: Vec::new(),
            side_lengths: Vec::new(),
        };
        if frames.q_ev_x.len() != count || frames.q_ev_y.len() != count {
            return Err(PyValueError::new_err("q_ev_x and q_ev_y must have a pair a face"));
        }
        if let (Some(polygon), Some(normals), Some(lengths)) = (polygon, side_normals, side_lengths) {
            for face in polygon.try_iter()? {
                frames.polygon.push(face?.try_iter()?.map(|corner| element(&corner?)).collect::<PyResult<Vec<_>>>()?);
            }
            let (normals, lengths) = (numbers::<f64>(normals, "side_normals", "float64")?, numbers::<f64>(lengths, "side_lengths", "float64")?);
            if frames.polygon.len() != count || normals.len() != 8 * count || lengths.len() != 4 * count {
                return Err(PyValueError::new_err("polygon, side_normals and side_lengths must cover every face"));
            }
            frames.side_normals = normals.chunks_exact(8).map(|n| [[n[0], n[1]], [n[2], n[3]], [n[4], n[5]], [n[6], n[7]]]).collect();
            frames.side_lengths = lengths.chunks_exact(4).map(|l| [l[0], l[1], l[2], l[3]]).collect();
        } else if polygon.is_some() {
            return Err(PyValueError::new_err("a polygon needs side_normals and side_lengths"));
        }
        Ok(Surface { chart, frames, rule })
    }

    /// How many faces.
    fn __len__(&self) -> usize {
        self.frames.ev_y.len()
    }

    /// Whether the faces are flat patches worked out here (else only the calls that need no chart can be asked).
    #[getter]
    fn flat(&self) -> bool {
        self.chart.is_some()
    }
}

/// `keep::keep_near`: the rows of a level's tiles that come within `window` of the point below.
///
/// The level: d, scale, its tiles' arrays (as `level_children` takes them) and rel (float64, two a tile); roots: a
/// list of (face, (four whole numbers), None or (x, y, z, u_r, v_r)). The world: n, rho, and its anchor's exact
/// point ((three whole numbers), denominator). centers: deep down, a list of (face, (xa, xb), (ya, yb), extra).
/// chart: the map's SmoothChart if its chart is smooth (the surface's own, flat one, without). Returns (rows as a
/// bytearray of int64, the window covered, the roots placed on the way as (face, x, y, z, u_r, v_r), whether no
/// tile was the level's own to begin with); or, on a smooth chart, what it needs first (a tuple that starts with its
/// name: given it, ask again).
#[pyfunction]
#[pyo3(signature = (surface, d, scale, face, kind, rot, mirror, coef, rel, roots, n, rho, anchor, centers, window, center, chart=None))]
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn level_keep_near<'py>(
    py: Python<'py>,
    surface: &Bound<'py, Surface>,
    d: i64,
    scale: f64,
    face: &Bound<'py, PyAny>,
    kind: &Bound<'py, PyAny>,
    rot: &Bound<'py, PyAny>,
    mirror: &Bound<'py, PyAny>,
    coef: &Bound<'py, PyAny>,
    rel: &Bound<'py, PyAny>,
    roots: &Bound<'py, PyAny>,
    n: i64,
    rho: f64,
    anchor: &Bound<'py, PyAny>,
    centers: &Bound<'py, PyAny>,
    window: f64,
    center: &Bound<'py, PyAny>,
    chart: Option<&Bound<'py, SmoothChart>>,
) -> PyResult<Bound<'py, PyAny>> {
    let tiles = tiles_of(face, kind, rot, mirror, coef)?;
    let rel: Vec<[f64; 2]> = numbers::<f64>(rel, "rel", "float64")?.chunks_exact(2).map(|p| [p[0], p[1]]).collect();
    let level_roots = level_roots_of(roots)?;
    let world = world_of(n, rho, anchor)?;
    let mut seen = BTreeMap::new();
    for item in centers.try_iter()? {
        let item = item?;
        seen.insert(
            item.get_item(0)?.extract::<i64>()?,
            keep::Center { x: q5(&item.get_item(1)?)?, y: q5(&item.get_item(2)?)?, extra: item.get_item(3)?.extract()? },
        );
    }
    let center = floats::<3>(center, "center")?;
    let surface = surface.get();
    let handle = match chart {
        Some(chart) => chart::Chart::Smooth(&chart.get().chart),
        None => chart::Chart::Flat(flat_chart(surface)?),
    };
    let found = py.detach(|| {
        let mut level = keep::Level { d, scale, tiles: &tiles, rel: &rel, roots: level_roots };
        keep::keep_near(surface.rule, &handle, &surface.frames, &world, &mut level, &seen, window, center).map(|kept| (kept, level.roots))
    });
    match found {
        Ok((kept, level_roots)) => {
            let placed = placed_of(&kept.placed, &level_roots);
            let rows: Vec<i64> = kept.rows.iter().map(|&row| row as i64).collect();
            Ok((bytearray_of(py, &rows, i64::to_ne_bytes)?, kept.window, placed, kept.none_its_own).into_pyobject(py)?.into_any())
        }
        Err(smooth::Stop::Need(need)) => needed(py, need),
        Err(error) => Err(stop(error)),
    }
}

/// A level's tiles from its arrays (as `level_children` takes them).
fn tiles_of(face: &Bound<'_, PyAny>, kind: &Bound<'_, PyAny>, rot: &Bound<'_, PyAny>, mirror: &Bound<'_, PyAny>, coef: &Bound<'_, PyAny>) -> PyResult<level::Tiles> {
    Ok(level::Tiles {
        face: numbers::<i64>(face, "face", "int64")?,
        kind: numbers::<i8>(kind, "kind", "int8")?,
        rot: numbers::<i8>(rot, "rot", "int8")?,
        mirror: numbers::<u8>(mirror, "mirror", "bytes")?.into_iter().map(|m| m != 0).collect(),
        coef: numbers::<i64>(coef, "coef", "int64")?,
    })
}

/// A level's roots: a list of (face, (four whole numbers), None or (x, y, z, u_r, v_r)).
fn level_roots_of(roots: &Bound<'_, PyAny>) -> PyResult<BTreeMap<i64, keep::Root>> {
    let mut found = BTreeMap::new();
    for item in roots.try_iter()? {
        let item = item?;
        let placed = item.get_item(2)?;
        let placed = if placed.is_none() {
            None
        } else {
            let p = floats::<5>(&placed, "a root's place")?;
            Some(([p[0], p[1], p[2]], p[3], p[4]))
        };
        found.insert(item.get_item(0)?.extract::<i64>()?, keep::Root { tau: element(&item.get_item(1)?)?, placed });
    }
    Ok(found)
}

/// The roots placed on the way, as they go back: (face, x, y, z, u_r, v_r).
fn placed_of(faces: &[i64], roots: &BTreeMap<i64, keep::Root>) -> Vec<(i64, f64, f64, f64, f64, f64)> {
    faces.iter().filter_map(|f| roots.get(f).and_then(|root| root.placed).map(|(p, ur, vr)| (*f, p[0], p[1], p[2], ur, vr))).collect()
}

/// Whole numbers in rows of a fixed width.
fn rows_of<const N: usize>(value: &Bound<'_, PyAny>, name: &str) -> PyResult<Vec<[i64; N]>> {
    let flat = numbers::<i64>(value, name, "int64")?;
    if flat.len() % N != 0 {
        return Err(PyValueError::new_err(format!("{name}: {} numbers, not rows of {N}", flat.len())));
    }
    Ok(flat.chunks_exact(N).map(|row| std::array::from_fn(|i| row[i])).collect())
}

/// A map's mesh as a level's corners and edges need it (`near::Mesh`): made once from the map's arrays.
#[pyclass(frozen)]
struct Lattice {
    mesh: near::Mesh,
}

#[pymethods]
impl Lattice {
    /// A rhomb mesh's. corners: each pose's corners A, B, C (int64, 12 a pose, poses in (kind, rot, mirror) order);
    /// legs: each pose's two legs' directions; side_edge (4 a face), side_forward (bytes, 4 a face), edges (2 an
    /// edge), edge_home, vertex_home, and k2 (each face's A' direction, 4 or 2): int64. quick (true unless given):
    /// see `near::Rhombs::quick`.
    #[staticmethod]
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (corners, legs, side_edge, side_forward, edges, edge_home, vertex_home, k2, quick=true))]
    fn rhombs(
        corners: &Bound<'_, PyAny>,
        legs: &Bound<'_, PyAny>,
        side_edge: &Bound<'_, PyAny>,
        side_forward: &Bound<'_, PyAny>,
        edges: &Bound<'_, PyAny>,
        edge_home: &Bound<'_, PyAny>,
        vertex_home: &Bound<'_, PyAny>,
        k2: &Bound<'_, PyAny>,
        quick: bool,
    ) -> PyResult<Self> {
        let corners = rows_of::<12>(corners, "corners")?;
        let mesh = near::Rhombs {
            corners: corners.iter().map(|c| [[c[0], c[1], c[2], c[3]], [c[4], c[5], c[6], c[7]], [c[8], c[9], c[10], c[11]]]).collect(),
            legs: rows_of::<2>(legs, "legs")?,
            side_edge: rows_of::<4>(side_edge, "side_edge")?,
            side_forward: numbers::<u8>(side_forward, "side_forward", "bytes")?.chunks_exact(4).map(|f| [f[0] != 0, f[1] != 0, f[2] != 0, f[3] != 0]).collect(),
            edges: rows_of::<2>(edges, "edges")?,
            edge_home: numbers::<i64>(edge_home, "edge_home", "int64")?,
            vertex_home: numbers::<i64>(vertex_home, "vertex_home", "int64")?,
            k2: numbers::<i64>(k2, "k2", "int64")?,
            quick,
        };
        if mesh.side_edge.len() != mesh.k2.len() || mesh.side_forward.len() != mesh.k2.len() || mesh.corners.len() != mesh.legs.len() {
            return Err(PyValueError::new_err("a rhomb mesh's arrays don't fit each other"));
        }
        if mesh.k2.iter().any(|k| *k != 2 && *k != 4) || mesh.side_edge.iter().flatten().any(|&e| e < 0 || e as usize >= mesh.edges.len()) {
            return Err(PyValueError::new_err("a rhomb mesh's sides name edges or turns it hasn't"));
        }
        Ok(Lattice { mesh: near::Mesh::Rhombs(mesh) })
    }

    /// A girih mesh's. width: the most corners a tile has; corners: each pose's (int64, 4 width a pose);
    /// directions: each pose's sides' (int64, width a pose); count: each kind's corners; group, turn, sides: int64,
    /// one a face; labels: each face's first corner's (four whole numbers); crossing: a list of (face, side, the
    /// face across, turn, (four whole numbers)); glued: bytes, one a face.
    #[staticmethod]
    #[allow(clippy::too_many_arguments)]
    fn girih(
        width: usize,
        corners: &Bound<'_, PyAny>,
        directions: &Bound<'_, PyAny>,
        count: &Bound<'_, PyAny>,
        group: &Bound<'_, PyAny>,
        turn: &Bound<'_, PyAny>,
        labels: &Bound<'_, PyAny>,
        crossing: &Bound<'_, PyAny>,
        glued: &Bound<'_, PyAny>,
        sides: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        if width == 0 {
            return Err(PyValueError::new_err("a girih mesh's tiles have corners"));
        }
        let flat = rows_of::<4>(corners, "corners")?;
        let mut found = std::collections::HashMap::new();
        for item in crossing.try_iter()? {
            let item = item?;
            found.insert(
                (item.get_item(0)?.extract::<i64>()?, item.get_item(1)?.extract::<usize>()?),
                (item.get_item(2)?.extract::<i64>()?, item.get_item(3)?.extract::<i64>()?, element(&item.get_item(4)?)?),
            );
        }
        let mesh = near::Girih {
            width,
            corners: flat.chunks(width).map(|pose| pose.to_vec()).collect(),
            directions: numbers::<i64>(directions, "directions", "int64")?.chunks(width).map(|pose| pose.to_vec()).collect(),
            count: numbers::<i64>(count, "count", "int64")?.into_iter().map(|c| c.max(0) as usize).collect(),
            group: numbers::<i64>(group, "group", "int64")?,
            turn: numbers::<i64>(turn, "turn", "int64")?,
            label: labels.try_iter()?.map(|label| element(&label?)).collect::<PyResult<Vec<_>>>()?,
            crossing: found,
            glued: numbers::<u8>(glued, "glued", "bytes")?.into_iter().map(|g| g != 0).collect(),
            sides: numbers::<i64>(sides, "sides", "int64")?.into_iter().map(|s| s.clamp(0, 4) as usize).collect(),
        };
        let faces = mesh.group.len();
        if mesh.turn.len() != faces || mesh.label.len() != faces || mesh.glued.len() != faces || mesh.sides.len() != faces {
            return Err(PyValueError::new_err("a girih mesh's arrays don't fit each other"));
        }
        if mesh.corners.len() != mesh.directions.len() || mesh.count.iter().any(|&c| c > width) || mesh.directions.iter().any(|d| d.len() != width) {
            return Err(PyValueError::new_err("a girih mesh's tiles' tables don't fit each other"));
        }
        if mesh.crossing.values().any(|(g, _k, _c)| *g < 0 || *g as usize >= faces) {
            return Err(PyValueError::new_err("a girih mesh's gluings name faces it hasn't"));
        }
        Ok(Lattice { mesh: near::Mesh::Girih(mesh) })
    }
}

/// `near::lattice_near`: a level's corners and edges whose tiles come within reach of center.
///
/// The level and the world as `level_keep_near` takes them. Returns bytearrays: places and normals (float64, three
/// a corner), slopes (float64), copy_face, copy_rel (four a corner) and home (int64), edges (int64, two an edge),
/// neighbors (int64, width a corner); then width, and the roots placed on the way as (face, x, y, z, u_r, v_r).
/// chart: the map's SmoothChart if its chart is smooth (the surface's own, flat one, without); on it, the answer may
/// be what it needs first (a tuple that starts with its name: given it, ask again).
#[pyfunction]
#[pyo3(signature = (surface, lattice, d, scale, face, kind, rot, mirror, coef, rel, roots, n, rho, anchor, center, reach, chart=None))]
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn level_lattice_near<'py>(
    py: Python<'py>,
    surface: &Bound<'py, Surface>,
    lattice: &Bound<'py, Lattice>,
    d: i64,
    scale: f64,
    face: &Bound<'py, PyAny>,
    kind: &Bound<'py, PyAny>,
    rot: &Bound<'py, PyAny>,
    mirror: &Bound<'py, PyAny>,
    coef: &Bound<'py, PyAny>,
    rel: &Bound<'py, PyAny>,
    roots: &Bound<'py, PyAny>,
    n: i64,
    rho: f64,
    anchor: &Bound<'py, PyAny>,
    center: &Bound<'py, PyAny>,
    reach: f64,
    chart: Option<&Bound<'py, SmoothChart>>,
) -> PyResult<Bound<'py, PyAny>> {
    let tiles = tiles_of(face, kind, rot, mirror, coef)?;
    let rel: Vec<[f64; 2]> = numbers::<f64>(rel, "rel", "float64")?.chunks_exact(2).map(|p| [p[0], p[1]]).collect();
    let (level_roots, world) = (level_roots_of(roots)?, world_of(n, rho, anchor)?);
    let center = floats::<3>(center, "center")?;
    let (surface, lattice) = (surface.get(), lattice.get());
    let handle = match chart {
        Some(chart) => chart::Chart::Smooth(&chart.get().chart),
        None => chart::Chart::Flat(flat_chart(surface)?),
    };
    let found = py.detach(|| {
        let mut level = keep::Level { d, scale, tiles: &tiles, rel: &rel, roots: level_roots };
        near::lattice_near(surface.rule, &handle, &surface.frames, &lattice.mesh, &world, &mut level, center, reach).map(|found| (found, level.roots))
    });
    match found {
        Ok((found, level_roots)) => {
            Ok((near_arrays(py, &found)?, found.width, placed_of(&found.placed, &level_roots)).into_pyobject(py)?.into_any())
        }
        Err(smooth::Stop::Need(need)) => needed(py, need),
        Err(error) => Err(stop(error)),
    }
}

// ----- a smooth chart -----

/// A smooth chart for points in floats (`smooth::Smooth`): made once from the chart's arrays, then given the trees'
/// shapes and roots as its evaluations ask for them.
#[pyclass(frozen)]
struct SmoothChart {
    chart: smooth::Smooth,
}

/// A motif's bars as `bars::Bars` borrows them: (kind, mirror, polygons, counts, codes, width, span, probe).
struct OwnedBars {
    kind: i64,
    mirror: bool,
    polygons: Vec<f64>,
    counts: Vec<i64>,
    codes: Vec<i8>,
    width: usize,
    span: f64,
    probe: Vec<usize>,
}

fn bars_of(motif: &Bound<'_, PyAny>) -> PyResult<Vec<OwnedBars>> {
    let mut out = Vec::new();
    for item in motif.try_iter()? {
        let item = item?;
        let probe = numbers::<i64>(&item.get_item(7)?, "probe", "int64")?;
        if probe.iter().any(|&q| q < 0) {
            return Err(PyValueError::new_err("a probe corner before the first"));
        }
        out.push(OwnedBars {
            kind: item.get_item(0)?.extract()?,
            mirror: item.get_item(1)?.extract()?,
            polygons: numbers::<f64>(&item.get_item(2)?, "polygons", "float64")?,
            counts: numbers::<i64>(&item.get_item(3)?, "counts", "int64")?,
            codes: numbers::<i8>(&item.get_item(4)?, "codes", "int8")?,
            width: item.get_item(5)?.extract()?,
            span: item.get_item(6)?.extract()?,
            probe: probe.iter().map(|&q| q as usize).collect(),
        });
    }
    Ok(out)
}

/// `bars::level_bars`: a floor level's bars. chart: the map's `Surface` (a flat
/// chart) or `SmoothChart`. The tiles' arrays, one row a tile: face, kind, rot (int64), mirror (uint8), rel
/// (float64, 2), their faces' roots' place (3), ur, vr, and their faces' ev_x, ev_y, sigma, sigma_hi, twist (float64);
/// sides: None, or (normals, 8 a tile; offsets, 4). The rule's kinds, orient (8 a turn), middles (2 a kind), radii.
/// outlined, cores (None: outlined for all): [(kind, mirror, polygons, counts, codes, width, span, probe)].
/// measures: (bar flatness, push share, push step, push least height, push least angle's sine, split ahead).
/// boxed: a coarse level's, every bar cut to the box of half side window round the center; with cover_reach, a bar
/// that holds the disk of that radius round the center is looked for.
/// Returns (corners, sizes, codes, lift, split, cover, left): bytearrays of float64, int64, int8; a float; whether
/// any bar was cut into pieces; the code of a bar that holds the view, or None; and the tiles left undrawn (int64
/// rows). A smooth chart that lacks something for it returns what, by name, as its
/// other calls do.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
#[pyo3(signature = (chart, face, kind, rot, mirror, rel, place, ur, vr, ev_x, ev_y, sigma, sigma_hi, twist, sides, kinds, orient, middles, radii, scale, small, unit, outlined, cores, center, window, camera, outline_within, height, measures, boxed=false, cover_reach=None))]
fn level_bars<'py>(
    py: Python<'py>,
    chart: &Bound<'py, PyAny>,
    face: &Bound<'py, PyAny>,
    kind: &Bound<'py, PyAny>,
    rot: &Bound<'py, PyAny>,
    mirror: &Bound<'py, PyAny>,
    rel: &Bound<'py, PyAny>,
    place: &Bound<'py, PyAny>,
    ur: &Bound<'py, PyAny>,
    vr: &Bound<'py, PyAny>,
    ev_x: &Bound<'py, PyAny>,
    ev_y: &Bound<'py, PyAny>,
    sigma: &Bound<'py, PyAny>,
    sigma_hi: &Bound<'py, PyAny>,
    twist: &Bound<'py, PyAny>,
    sides: Option<(Bound<'py, PyAny>, Bound<'py, PyAny>)>,
    kinds: Vec<i64>,
    orient: &Bound<'py, PyAny>,
    middles: &Bound<'py, PyAny>,
    radii: &Bound<'py, PyAny>,
    scale: f64,
    small: f64,
    unit: Option<f64>,
    outlined: &Bound<'py, PyAny>,
    cores: Option<Bound<'py, PyAny>>,
    center: &Bound<'py, PyAny>,
    window: f64,
    camera: Option<Bound<'py, PyAny>>,
    outline_within: f64,
    height: f64,
    measures: (f64, f64, f64, f64, f64, f64),
    boxed: bool,
    cover_reach: Option<f64>,
) -> PyResult<Bound<'py, PyAny>> {
    let floats_of = |value: &Bound<'py, PyAny>, name: &str| numbers::<f64>(value, name, "float64");
    let whole_of = |value: &Bound<'py, PyAny>, name: &str| numbers::<i64>(value, name, "int64");
    let (face, kind, rot) = (whole_of(face, "face")?, whole_of(kind, "kind")?, whole_of(rot, "rot")?);
    let mirror = numbers::<u8>(mirror, "mirror", "uint8")?;
    let (rel, place, ur, vr) = (floats_of(rel, "rel")?, floats_of(place, "place")?, floats_of(ur, "ur")?, floats_of(vr, "vr")?);
    let (ev_x, ev_y, sigma_hi, twist) = (floats_of(ev_x, "ev_x")?, floats_of(ev_y, "ev_y")?, floats_of(sigma_hi, "sigma_hi")?, floats_of(twist, "twist")?);
    let sigma = floats_of(sigma, "sigma")?;
    let sides = match &sides {
        Some((normals, offsets)) => Some((floats_of(normals, "side normals")?, floats_of(offsets, "side offsets")?)),
        None => None,
    };
    let (orient, middles, radii) = (floats_of(orient, "orient")?, floats_of(middles, "middles")?, floats_of(radii, "radii")?);
    let outlined = bars_of(outlined)?;
    let cores = match &cores {
        Some(cores) => Some(bars_of(cores)?),
        None => None,
    };
    let view = bars::View {
        center: floats::<3>(center, "center")?,
        window,
        boxed,
        cover_reach,
        camera: match &camera {
            Some(camera) => Some(floats::<3>(camera, "camera")?),
            None => None,
        },
        outline_within,
        height,
    };
    let measures = bars::Measures {
        bar_flatness: measures.0,
        push_share: measures.1,
        push_step: measures.2,
        push_least_height: measures.3,
        push_least_sin: measures.4,
        split_ahead: measures.5,
    };
    if face.iter().any(|&f| f < 0) {
        return Err(PyValueError::new_err("a face before the first"));
    }
    let (flat, smooth) = (chart.cast::<Surface>().ok(), chart.cast::<SmoothChart>().ok());
    let handle = match (&flat, &smooth) {
        (Some(surface), _) => bars::Chart::Flat(flat_chart(surface.get())?),
        (None, Some(chart)) => bars::Chart::Smooth(&chart.get().chart),
        (None, None) => return Err(PyTypeError::new_err("chart must be a Surface or a SmoothChart")),
    };
    if let bars::Chart::Flat(chart) = &handle {
        if face.iter().any(|&f| f as usize >= chart.len()) {
            return Err(PyValueError::new_err("a face the chart hasn't"));
        }
    }
    let (outlined, cores) = (borrowed(&outlined), cores.as_deref().map(borrowed));
    let tiles = bars::Tiles {
        face: &face, kind: &kind, rot: &rot, mirror: &mirror, rel: &rel, place: &place, ur: &ur, vr: &vr, ev_x: &ev_x, ev_y: &ev_y,
        sigma: &sigma, sigma_hi: &sigma_hi, twist: &twist, sides: sides.as_ref().map(|(normals, offsets)| (normals.as_slice(), offsets.as_slice())),
    };
    let tables = bars::Tables { kinds: &kinds, rots: orient.len() / 8, orient: &orient, middles: &middles, radii: &radii };
    let level = bars::Level { scale, small, unit };
    match py.detach(|| bars::level_bars(&handle, &tiles, &tables, &level, &outlined, cores.as_deref(), &view, &measures)) {
        Ok(found) => {
            let left: Vec<i64> = found.left.iter().map(|&t| t as i64).collect();
            Ok((
                bytearray_of(py, &found.corners, f64::to_ne_bytes)?,
                bytearray_of(py, &found.sizes, i64::to_ne_bytes)?,
                bytearray_of(py, &found.codes, i8::to_ne_bytes)?,
                found.lift,
                found.split,
                found.cover,
                bytearray_of(py, &left, i64::to_ne_bytes)?,
            )
                .into_pyobject(py)?
                .into_any())
        }
        Err(smooth::Stop::Need(need)) => needed(py, need),
        Err(error) => Err(stop(error)),
    }
}

fn stop(error: smooth::Stop) -> PyErr {
    match error {
        smooth::Stop::Bad(text) => PyValueError::new_err(text),
        smooth::Stop::NotHere => PyValueError::new_err("a smooth chart's case that isn't worked out here"),
        smooth::Stop::Need(need) => PyValueError::new_err(format!("a smooth chart needs {need:?}")),
    }
}

#[pymethods]
impl SmoothChart {
    /// order: the patches' order; border: whether no split makes some pieces regular; sides: each face's (3 or 4,
    /// int64); regular: bytes, one a face; patches: float64, order x order x 3 a face; side_normal and side_point:
    /// float64, 8 a face; beyond and beyond_side: int64, 4 a face; beyond_map: float64, 24 a face; quad and triangle: each kind's
    /// regular patch as (M: float64, order x order x controls, D), or None. off_corners: where normals are taken
    /// near extraordinary corners (`smooth::OffCorners`), as (corners' (u, v): float64, 8 a face; middles: 2 a face;
    /// nudges: 4 a face), or None.
    #[new]
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (order, border, sides, regular, patches, side_normal, side_point, beyond, beyond_map, beyond_side, quad=None, triangle=None, off_corners=None))]
    fn new(
        order: usize,
        border: bool,
        sides: &Bound<'_, PyAny>,
        regular: &Bound<'_, PyAny>,
        patches: &Bound<'_, PyAny>,
        side_normal: &Bound<'_, PyAny>,
        side_point: &Bound<'_, PyAny>,
        beyond: &Bound<'_, PyAny>,
        beyond_map: &Bound<'_, PyAny>,
        beyond_side: &Bound<'_, PyAny>,
        quad: Option<(Bound<'_, PyAny>, f64)>,
        triangle: Option<(Bound<'_, PyAny>, f64)>,
        off_corners: Option<(Bound<'_, PyAny>, Bound<'_, PyAny>, Bound<'_, PyAny>)>,
    ) -> PyResult<Self> {
        let kinds = numbers::<i64>(sides, "sides", "int64")?
            .into_iter()
            .map(|count| match count {
                4 => Ok(smooth::Kind::Quad),
                3 => Ok(smooth::Kind::Triangle),
                other => Err(PyValueError::new_err(format!("a face of {other} sides"))),
            })
            .collect::<PyResult<Vec<_>>>()?;
        let pairs = |value: &Bound<'_, PyAny>, name: &str| -> PyResult<Vec<[[f64; 2]; 4]>> {
            let flat = numbers::<f64>(value, name, "float64")?;
            if flat.len() != 8 * kinds.len() {
                return Err(PyValueError::new_err(format!("{name}: {} numbers for {} faces", flat.len(), kinds.len())));
            }
            Ok(flat.chunks_exact(8).map(|s| [[s[0], s[1]], [s[2], s[3]], [s[4], s[5]], [s[6], s[7]]]).collect())
        };
        let maps = numbers::<f64>(beyond_map, "beyond_map", "float64")?;
        if maps.len() != 24 * kinds.len() {
            return Err(PyValueError::new_err("beyond_map: 24 numbers a face"));
        }
        let sides = smooth::Sides {
            normal: pairs(side_normal, "side_normal")?,
            point: pairs(side_point, "side_point")?,
            beyond: rows_of::<4>(beyond, "beyond")?,
            beyond_side: rows_of::<4>(beyond_side, "beyond_side")?,
            map: maps.chunks_exact(24).map(|m| std::array::from_fn(|k| [[m[6 * k], m[6 * k + 1], m[6 * k + 2]], [m[6 * k + 3], m[6 * k + 4], m[6 * k + 5]]])).collect(),
        };
        let scheme = |found: Option<(Bound<'_, PyAny>, f64)>| -> PyResult<Option<smooth::Patch>> {
            let Some((m, d)) = found else { return Ok(None) };
            let m = numbers::<f64>(&m, "a scheme's patch", "float64")?;
            let controls = m.len() / (order * order).max(1);
            Ok(Some(smooth::Patch { m, d, controls }))
        };
        let regular = numbers::<u8>(regular, "regular", "bytes")?.into_iter().map(|r| r != 0).collect();
        let patches = numbers::<f64>(patches, "patches", "float64")?;
        let off = match off_corners {
            None => None,
            Some((corner, middle, nudge)) => {
                let corner = pairs(&corner, "off_corners' corners")?;
                let middle = numbers::<f64>(&middle, "off_corners' middles", "float64")?;
                let nudge = numbers::<f64>(&nudge, "off_corners' nudges", "float64")?;
                if middle.len() != 2 * kinds.len() || nudge.len() != 4 * kinds.len() {
                    return Err(PyValueError::new_err("off_corners: 2 middles' and 4 nudges' numbers a face"));
                }
                Some(smooth::OffCorners {
                    corner,
                    middle: middle.chunks_exact(2).map(|m| [m[0], m[1]]).collect(),
                    nudge: nudge.chunks_exact(4).map(|n| [n[0], n[1], n[2], n[3]]).collect(),
                })
            }
        };
        let mut chart = smooth::Smooth::new(order, border, kinds, regular, patches, sides, scheme(quad)?, scheme(triangle)?).map_err(stop)?;
        chart.off_corners = off;
        Ok(SmoothChart { chart })
    }

    /// A new shape (how many points its nodes have, its regular patch's control points or None): its number.
    #[pyo3(signature = (n, control=None))]
    fn add_shape(&self, n: usize, control: Option<Vec<usize>>) -> PyResult<usize> {
        self.chart.add_shape(n, control).map_err(stop)
    }

    /// A shape's child: None (it can't be worked out), or its shape's number and its matrix (float64, the child's
    /// points by the shape's, row by row).
    #[pyo3(signature = (shape, child, to=None, matrix=None))]
    fn set_child(&self, shape: usize, child: usize, to: Option<usize>, matrix: Option<&Bound<'_, PyAny>>) -> PyResult<()> {
        let found = match (to, matrix) {
            (Some(to), Some(matrix)) => Some((to, numbers::<f64>(matrix, "matrix", "float64")?)),
            (None, None) => None,
            _ => return Err(PyValueError::new_err("a child's shape and matrix come together")),
        };
        self.chart.set_child(shape, child, found).map_err(stop)
    }

    /// A shape's corners' limit masks (float64, its corners by its points).
    fn set_limits(&self, shape: usize, limits: &Bound<'_, PyAny>) -> PyResult<()> {
        self.chart.set_limits(shape, numbers::<f64>(limits, "limits", "float64")?).map_err(stop)
    }

    /// An irregular face's root: its shape's number, its points (float64, three each) and which corners are regular.
    fn set_root(&self, face: usize, shape: usize, points: &Bound<'_, PyAny>, corner_regular: Vec<bool>) -> PyResult<()> {
        let points = numbers::<f64>(points, "points", "float64")?.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
        self.chart.set_root(face, shape, points, corner_regular).map_err(stop)
    }

    /// `smooth::Smooth::evaluate`: faces' points at (u, v) or their derivatives, one bytearray of float64 (three a
    /// point) for each (du, dv) of wanted. Or, when a tree's part hasn't been given yet, what's needed: ("root",
    /// face), ("child", shape, child) or ("limits", shape): give it and ask again.
    #[pyo3(signature = (faces, u, v, wanted, depth=None))]
    fn evaluate<'py>(
        &self,
        py: Python<'py>,
        faces: &Bound<'py, PyAny>,
        u: &Bound<'py, PyAny>,
        v: &Bound<'py, PyAny>,
        wanted: Vec<(usize, usize)>,
        depth: Option<usize>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let (faces, u, v) = (numbers::<i64>(faces, "faces", "int64")?, numbers::<f64>(u, "u", "float64")?, numbers::<f64>(v, "v", "float64")?);
        match py.detach(|| self.chart.evaluate(&faces, &u, &v, &wanted, depth)) {
            Ok(outs) => {
                let arrays = outs.iter().map(|out| bytearray_of(py, out, f64::to_ne_bytes)).collect::<PyResult<Vec<_>>>()?;
                Ok(pyo3::types::PyList::new(py, arrays)?.into_any())
            }
            Err(smooth::Stop::Need(need)) => needed(py, need),
            Err(error) => Err(stop(error)),
        }
    }

    /// A regular face's patch exactly: its coefficients (order x order x 3 whole numbers) times d.
    fn set_patch(&self, face: usize, d: &Bound<'_, PyAny>, c: &Bound<'_, PyAny>) -> PyResult<()> {
        self.chart.set_patch(face, big(d)?, bigs(c)?).map_err(stop)
    }

    /// What's at a node of an irregular face's exact tree (path: bytes, the children's numbers from the root): its
    /// patch (d and c, as `set_patch` takes them) if it's a regular piece; else None, and where there are no borders
    /// its corner that's an extraordinary vertex with the vertex's limit point (three ints or Fractions), if any.
    #[pyo3(signature = (face, path, d=None, c=None, corner=None, point=None))]
    fn set_node(
        &self,
        face: usize,
        path: Vec<u8>,
        d: Option<&Bound<'_, PyAny>>,
        c: Option<&Bound<'_, PyAny>>,
        corner: Option<usize>,
        point: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        let leaf = match (d, c) {
            (Some(d), Some(c)) => Some((big(d)?, bigs(c)?)),
            (None, None) => None,
            _ => return Err(PyValueError::new_err("a leaf's d and c come together")),
        };
        let corner = match (corner, point) {
            (Some(corner), Some(point)) => Some((corner, rationals3(point)?)),
            (None, None) => None,
            _ => return Err(PyValueError::new_err("a corner and its point come together")),
        };
        self.chart.set_node(face, &path, leaf, corner).map_err(stop)
    }

    /// By a border: the limit point (three ints or Fractions) of a corner of a node of a face's exact tree.
    fn set_corner(&self, face: usize, path: Vec<u8>, corner: usize, point: &Bound<'_, PyAny>) -> PyResult<()> {
        self.chart.set_corner(face, &path, corner, rationals3(point)?).map_err(stop)
    }

    /// `smooth::Smooth::exact_point` in fractions: face's point at exact (u, v) (ints or Fractions), as three
    /// (numerator, denominator); or what's needed first (as `evaluate` says it: also ("patch", face), ("node", face,
    /// path) and ("corner", face, path, corner)).
    fn exact_point<'py>(&self, py: Python<'py>, face: usize, u: &Bound<'py, PyAny>, v: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
        let (u, v) = (rational(u)?, rational(v)?);
        match py.detach(|| self.chart.exact_point(face, &u, &v)) {
            Ok(point) => Ok((fraction_out(py, &point[0])?, fraction_out(py, &point[1])?, fraction_out(py, &point[2])?).into_pyobject(py)?.into_any()),
            Err(smooth::Stop::Need(need)) => needed(py, need),
            Err(error) => Err(stop(error)),
        }
    }

    /// `smooth::Smooth::exact_point` in Q(sqrt 5): face's point at exact (u, v), each a pair (a, b) meaning a + b sqrt
    /// 5, as three pairs of (numerator, denominator); or what's needed first.
    fn point_q5<'py>(&self, py: Python<'py>, face: usize, u: &Bound<'py, PyAny>, v: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
        let (u, v) = (q5(u)?, q5(v)?);
        match py.detach(|| self.chart.exact_point(face, &u, &v)) {
            Ok(point) => {
                let pair = |x: &Q5| -> PyResult<_> { Ok((fraction_out(py, &x.a)?, fraction_out(py, &x.b)?)) };
                Ok((pair(&point[0])?, pair(&point[1])?, pair(&point[2])?).into_pyobject(py)?.into_any())
            }
            Err(smooth::Stop::Need(need)) => needed(py, need),
            Err(error) => Err(stop(error)),
        }
    }

    /// `smooth::Smooth::offsets`: an irregular face's points (u, v) + h (gi, gj) (u, v, h: ints or Fractions; gi, gj:
    /// float64, offsets in steps) from its point at (u, v), over h: a bytearray of float64, three a point; or what's
    /// needed first.
    #[allow(clippy::too_many_arguments)]
    fn offsets<'py>(
        &self,
        py: Python<'py>,
        face: usize,
        u: &Bound<'py, PyAny>,
        v: &Bound<'py, PyAny>,
        h: &Bound<'py, PyAny>,
        gi: &Bound<'py, PyAny>,
        gj: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let (u, v, h) = (rational(u)?, rational(v)?, rational(h)?);
        let (gi, gj) = (numbers::<f64>(gi, "gi", "float64")?, numbers::<f64>(gj, "gj", "float64")?);
        match py.detach(|| self.chart.offsets(face, &u, &v, &h, &gi, &gj)) {
            Ok(found) => Ok(bytearray_of(py, &found.concat(), f64::to_ne_bytes)?.into_any()),
            Err(smooth::Stop::Need(need)) => needed(py, need),
            Err(error) => Err(stop(error)),
        }
    }

    /// `smooth::Smooth::step`: faces' points at (ur + small du, vr + small dv) from their points at (ur, vr), over
    /// small: faces int64, ur and vr float64 (one a face), du and dv float64 (per a face, in a row); a bytearray of
    /// float64, three an offset; or what's needed first.
    #[allow(clippy::too_many_arguments)]
    fn step<'py>(
        &self,
        py: Python<'py>,
        faces: &Bound<'py, PyAny>,
        ur: &Bound<'py, PyAny>,
        vr: &Bound<'py, PyAny>,
        du: &Bound<'py, PyAny>,
        dv: &Bound<'py, PyAny>,
        per: usize,
        small: f64,
    ) -> PyResult<Bound<'py, PyAny>> {
        let faces = numbers::<i64>(faces, "faces", "int64")?;
        let (ur, vr) = (numbers::<f64>(ur, "ur", "float64")?, numbers::<f64>(vr, "vr", "float64")?);
        let (du, dv) = (numbers::<f64>(du, "du", "float64")?, numbers::<f64>(dv, "dv", "float64")?);
        match py.detach(|| self.chart.step(&faces, &ur, &vr, &du, &dv, per, small, None)) {
            Ok(found) => Ok(bytearray_of(py, &found, f64::to_ne_bytes)?.into_any()),
            Err(smooth::Stop::Need(need)) => needed(py, need),
            Err(error) => Err(stop(error)),
        }
    }

    /// `smooth::Smooth::nearest`: face's point nearest r (three floats: units from its point (I, J) of a level of N
    /// cells across; I, J, N whole numbers of any size), as (d, free, the sides past, the place): two floats, two
    /// floats, a list, three floats. None for a case that isn't worked out here (by a border, where no piece is
    /// regular); or what's needed first.
    fn nearest<'py>(&self, py: Python<'py>, face: usize, i: &Bound<'py, PyAny>, j: &Bound<'py, PyAny>, n: &Bound<'py, PyAny>, r: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
        let (i, j, n) = (big(i)?, big(j)?, big(n)?);
        let r = floats::<3>(r, "r")?;
        match py.detach(|| self.chart.nearest(face, &i, &j, &n, r)) {
            Ok(found) => Ok(((found.d[0], found.d[1]), (found.free[0], found.free[1]), found.past, (found.place[0], found.place[1], found.place[2])).into_pyobject(py)?.into_any()),
            Err(smooth::Stop::Need(need)) => needed(py, need),
            Err(smooth::Stop::NotHere) => Ok(py.None().into_bound(py)),
            Err(error) => Err(stop(error)),
        }
    }

    /// Face's point at exact (u, v) in Q(sqrt 5) from an anchor's (its exact point: (three whole numbers),
    /// denominator), times rho 2^n, as three floats (each difference rounded once); or what's needed first.
    #[allow(clippy::too_many_arguments)]
    fn exact_offset<'py>(
        &self,
        py: Python<'py>,
        face: usize,
        u: &Bound<'py, PyAny>,
        v: &Bound<'py, PyAny>,
        anchor: &Bound<'py, PyAny>,
        n: i64,
        rho: f64,
    ) -> PyResult<Bound<'py, PyAny>> {
        let (u, v) = (q5(u)?, q5(v)?);
        let world = world_of(n, rho, anchor)?;
        let found = py.detach(|| {
            self.chart.exact_point(face, &u, &v).map(|point| {
                let two_n = RBig::from(IBig::ONE << n.max(0) as usize);
                [0, 1, 2].map(|k| {
                    let at = RBig::from(world.anchor.x[k].clone()) / RBig::from(world.anchor.d.clone());
                    rho * eternal_return_engine::numbers::float_sqrt(&((&point[k].a - at) * &two_n), &(&point[k].b * &two_n), 5, 64)
                })
            })
        });
        match found {
            Ok(place) => Ok((place[0], place[1], place[2]).into_pyobject(py)?.into_any()),
            Err(smooth::Stop::Need(need)) => needed(py, need),
            Err(error) => Err(stop(error)),
        }
    }
}

/// What a smooth chart needs before it can answer, as it's told: a tuple that starts with its name.
fn needed<'py>(py: Python<'py>, need: smooth::Need) -> PyResult<Bound<'py, PyAny>> {
    Ok(match need {
        smooth::Need::Root(face) => ("root", face).into_pyobject(py)?.into_any(),
        smooth::Need::Child(shape, child) => ("child", shape, child).into_pyobject(py)?.into_any(),
        smooth::Need::Limits(shape) => ("limits", shape).into_pyobject(py)?.into_any(),
        smooth::Need::Patch(face) => ("patch", face).into_pyobject(py)?.into_any(),
        smooth::Need::Node(face, path) => ("node", face, pyo3::types::PyBytes::new(py, &path)).into_pyobject(py)?.into_any(),
        smooth::Need::Corner(face, path, corner) => ("corner", face, pyo3::types::PyBytes::new(py, &path), corner).into_pyobject(py)?.into_any(),
    })
}

/// A list of Python ints of any size.
fn bigs(values: &Bound<'_, PyAny>) -> PyResult<Vec<IBig>> {
    values.try_iter()?.map(|value| big(&value?)).collect()
}

/// Three Python ints or Fractions.
fn rationals3(values: &Bound<'_, PyAny>) -> PyResult<[RBig; 3]> {
    Ok([rational(&values.get_item(0)?)?, rational(&values.get_item(1)?)?, rational(&values.get_item(2)?)?])
}

/// A whole number of any size as a Python int.
fn int_out<'py>(py: Python<'py>, value: &IBig) -> PyResult<Bound<'py, PyAny>> {
    let (sign, size) = value.clone().into_parts();
    let text = format!("{}{:x}", if sign == dashu::base::Sign::Negative { "-" } else { "" }, size);
    py.import("builtins")?.getattr("int")?.call1((text, 16))
}

/// A fraction as (numerator, denominator), Python ints.
fn fraction_out<'py>(py: Python<'py>, value: &RBig) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>)> {
    Ok((int_out(py, value.numerator())?, int_out(py, &IBig::from(value.denominator().clone()))?))
}

/// `near::lattice_given`: [`level_lattice_near`]'s corners and edges of the tiles rows (int64) of a level, their
/// copies' places and normals given (float64, three a copy: every corner of every one of those tiles in order, a
/// girih mesh's padding too): for a map whose chart isn't flat. The level as `level_keep_near` takes it, less its
/// rel; roots: a list of (face, (four whole numbers)). Returns the same bytearrays and the width.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
fn level_lattice_given<'py>(
    py: Python<'py>,
    surface: &Bound<'py, Surface>,
    lattice: &Bound<'py, Lattice>,
    d: i64,
    face: &Bound<'py, PyAny>,
    kind: &Bound<'py, PyAny>,
    rot: &Bound<'py, PyAny>,
    mirror: &Bound<'py, PyAny>,
    coef: &Bound<'py, PyAny>,
    roots: &Bound<'py, PyAny>,
    rows: &Bound<'py, PyAny>,
    places: &Bound<'py, PyAny>,
    normals: &Bound<'py, PyAny>,
) -> PyResult<(Vec<Bound<'py, PyByteArray>>, usize)> {
    let tiles = tiles_of(face, kind, rot, mirror, coef)?;
    let level_roots: BTreeMap<i64, keep::Root> = roots_of(roots)?.into_iter().map(|(f, tau)| (f, keep::Root { tau, placed: None })).collect();
    let rows = numbers::<i64>(rows, "rows", "int64")?.into_iter().map(|row| usize::try_from(row).map_err(|_| PyValueError::new_err("a tile's row below 0"))).collect::<PyResult<Vec<_>>>()?;
    let points = |value: &Bound<'py, PyAny>, name: &str| -> PyResult<Vec<[f64; 3]>> { Ok(numbers::<f64>(value, name, "float64")?.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect()) };
    let (places, normals) = (points(places, "places")?, points(normals, "normals")?);
    let (surface, lattice) = (surface.get(), lattice.get());
    let found = py
        .detach(|| {
            let level = keep::Level { d, scale: 1.0, tiles: &tiles, rel: &[], roots: level_roots };
            near::lattice_given(surface.rule, &surface.frames, &lattice.mesh, &level, &rows, &places, &normals)
        })
        .map_err(|error| PyValueError::new_err(error.0))?;
    Ok((near_arrays(py, &found)?, found.width))
}

/// A Near's arrays as they go back: places and normals (float64, three a corner), slopes (float64), copy_face,
/// copy_rel (four a corner) and home (int64), edges (int64, two an edge), neighbors (int64, width a corner).
fn near_arrays<'py>(py: Python<'py>, found: &near::Near) -> PyResult<Vec<Bound<'py, PyByteArray>>> {
    Ok(vec![
        bytearray_of(py, &found.places.concat(), f64::to_ne_bytes)?,
        bytearray_of(py, &found.normals.concat(), f64::to_ne_bytes)?,
        bytearray_of(py, &found.slopes, f64::to_ne_bytes)?,
        bytearray_of(py, &found.copy_face, i64::to_ne_bytes)?,
        bytearray_of(py, &found.copy_rel.concat(), i64::to_ne_bytes)?,
        bytearray_of(py, &found.home, i64::to_ne_bytes)?,
        bytearray_of(py, &found.edges.concat(), i64::to_ne_bytes)?,
        bytearray_of(py, &found.neighbors, i64::to_ne_bytes)?,
    ])
}

/// A surface's flat chart, for the calls that work its faces' points out themselves.
fn flat_chart(surface: &Surface) -> PyResult<&chart::Bilinear> {
    surface.chart.as_ref().ok_or_else(|| PyValueError::new_err("this surface's chart isn't flat: its points aren't worked out here"))
}

/// Roots as the engine takes them: a list of (face, (four whole numbers)).
fn roots_of(roots: &Bound<'_, PyAny>) -> PyResult<Vec<(i64, [IBig; 4])>> {
    roots
        .try_iter()?
        .map(|item| {
            let item = item?;
            Ok((item.get_item(0)?.extract::<i64>()?, element(&item.get_item(1)?)?))
        })
        .collect()
}

/// A world as the engine takes it: n, rho and the anchor's exact point ((three whole numbers), denominator).
fn world_of(n: i64, rho: f64, anchor: &Bound<'_, PyAny>) -> PyResult<keep::World> {
    let point = anchor.get_item(0)?;
    Ok(keep::World {
        n,
        rho,
        anchor: ExactPoint { x: vec![big(&point.get_item(0)?)?, big(&point.get_item(1)?)?, big(&point.get_item(2)?)?], d: big(&anchor.get_item(1)?)? },
    })
}

/// `keep::place_roots`: roots of level d (a list of (face, (four whole numbers))) placed in the world (n, rho, its
/// anchor's exact point): a bytearray of float64, five a root (x, y, z, u_r, v_r).
#[pyfunction]
fn level_place_roots<'py>(
    py: Python<'py>,
    surface: &Bound<'py, Surface>,
    d: i64,
    roots: &Bound<'py, PyAny>,
    n: i64,
    rho: f64,
    anchor: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyByteArray>> {
    let (roots, world) = (roots_of(roots)?, world_of(n, rho, anchor)?);
    let surface = surface.get();
    let chart = flat_chart(surface)?;
    let placed = py
        .detach(|| keep::place_roots(surface.rule, chart, &surface.frames, &world, d, &roots))
        .map_err(|error| PyValueError::new_err(error.0))?;
    let flat: Vec<f64> = placed.iter().flat_map(|(p, ur, vr)| [p[0], p[1], p[2], *ur, *vr]).collect();
    bytearray_of(py, &flat, f64::to_ne_bytes)
}

/// `keep::side_offsets`: for roots of level d (a list of (face, (four whole numbers))) of a rule whose tiles are cut
/// to their faces, each one's face's sides' distances from it: a bytearray of float64, four a root.
#[pyfunction]
fn level_side_offsets<'py>(py: Python<'py>, surface: &Bound<'py, Surface>, d: i64, roots: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyByteArray>> {
    let roots = roots_of(roots)?;
    let surface = surface.get();
    let offsets = py.detach(|| keep::side_offsets(surface.rule, &surface.frames, d, &roots)).map_err(|error| PyValueError::new_err(error.0))?;
    bytearray_of(py, &offsets.concat(), f64::to_ne_bytes)
}

/// `keep::from_point`: a point of the mesh's units (three ints or Fractions: the camera) from a ring point of level
/// d on face f (four whole numbers: its root and its place from it, added), in the level's units, as three floats.
#[pyfunction]
fn level_from_point<'py>(
    py: Python<'py>,
    surface: &Bound<'py, Surface>,
    d: i64,
    face: i64,
    z: &Bound<'py, PyAny>,
    point: &Bound<'py, PyAny>,
) -> PyResult<(f64, f64, f64)> {
    let z = element(z)?;
    let point = [rational(&point.get_item(0)?)?, rational(&point.get_item(1)?)?, rational(&point.get_item(2)?)?];
    let surface = surface.get();
    let chart = flat_chart(surface)?;
    let found = py
        .detach(|| keep::from_point(surface.rule, chart, &surface.frames, d, face, &z, &point))
        .map_err(|error| PyValueError::new_err(error.0))?;
    Ok((found[0], found[1], found[2]))
}

/// The 3D parts' solids by kind, for [`giant_pieces`]: `faces`, each (its kind: 0 a vertex piece's, 1 an edge
/// piece's; the piece it's of; its corners, float64, three numbers each), `prisms`, each (its kind, the two axes its
/// polygon is in, the polygon, float64, two numbers a corner, low, high), the height edge pieces meet the vertex
/// pieces at (`meet`) and the vertex pieces' height (`top`).
#[pyclass(frozen)]
struct PiecesShape {
    shape: pieces::Shape,
}

#[pymethods]
impl PiecesShape {
    #[new]
    fn new(faces: &Bound<'_, PyAny>, prisms: &Bound<'_, PyAny>, meet: f64, top: f64) -> PyResult<PiecesShape> {
        let kind_of = |item: &Bound<'_, PyAny>| -> PyResult<usize> {
            let kind: usize = item.get_item(0)?.extract()?;
            if kind > 1 { Err(PyValueError::new_err("a piece of a kind there isn't")) } else { Ok(kind) }
        };
        let mut shape = pieces::Shape { meet, top, ..Default::default() };
        for item in faces.try_iter()? {
            let item = item?;
            let kind = &mut shape.kinds[kind_of(&item)?];
            kind.index.push(item.get_item(1)?.extract()?);
            kind.faces.push(numbers::<f64>(&item.get_item(2)?, "a face's corners", "float64")?.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect());
        }
        for item in prisms.try_iter()? {
            let item = item?;
            let (a, b): (usize, usize) = (item.get_item(1)?.extract()?, item.get_item(2)?.extract()?);
            if a > 2 || b > 2 || a == b {
                return Err(PyValueError::new_err("a prism's polygon in axes there aren't"));
            }
            let polygon = numbers::<f64>(&item.get_item(3)?, "a prism's polygon", "float64")?.chunks_exact(2).map(|p| [p[0], p[1]]).collect();
            shape.kinds[kind_of(&item)?].prisms.push(pieces::Prism { a, b, k: 3 - a - b, polygon, low: item.get_item(4)?.extract()?, high: item.get_item(5)?.extract()? });
        }
        Ok(PiecesShape { shape })
    }
}

/// `pieces::giant_pieces`: a level's giant pieces worked out for the camera and cut to the window (a cube of
/// `window` map units' half side round it). Each piece's `kind`
/// (int64), how many lattice points it stands on (`counts`, int64), those `points` and `normals` in a row (float64,
/// three numbers each: the points from each piece's first, in the level's own units), a vertex piece's `stretch`
/// (float64, NaN for none) and an edge piece's ends' `scales` (float64, two a piece). The camera from each piece's
/// first point: `relative` (float64, three a piece, the level's units) with `scale` (a level unit in map units); or
/// `exact` (three Fractions a piece, the mesh's units) with the level's `unit` in the mesh's (a Fraction), `rho` and
/// `n` (a map unit is rho n of the mesh's). Returns the faces' corners (float64, from the camera, map units), how many
/// each has (int64), the piece of the shape each is of (int64) and the piece among those given (int64): bytearrays.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
#[pyo3(signature = (shape, kind, counts, points, normals, stretch, scales, window, relative=None, scale=None, exact=None, unit=None, rho=None, n=None))]
fn giant_pieces<'py>(
    py: Python<'py>,
    shape: &Bound<'py, PiecesShape>,
    kind: &Bound<'py, PyAny>,
    counts: &Bound<'py, PyAny>,
    points: &Bound<'py, PyAny>,
    normals: &Bound<'py, PyAny>,
    stretch: &Bound<'py, PyAny>,
    scales: &Bound<'py, PyAny>,
    window: f64,
    relative: Option<Bound<'py, PyAny>>,
    scale: Option<f64>,
    exact: Option<Bound<'py, PyAny>>,
    unit: Option<Bound<'py, PyAny>>,
    rho: Option<f64>,
    n: Option<Bound<'py, PyAny>>,
) -> PyResult<(Bound<'py, PyByteArray>, Bound<'py, PyByteArray>, Bound<'py, PyByteArray>, Bound<'py, PyByteArray>)> {
    let (kind, counts) = (numbers::<i64>(kind, "kind", "int64")?, numbers::<i64>(counts, "counts", "int64")?);
    let (points, normals) = (numbers::<f64>(points, "points", "float64")?, numbers::<f64>(normals, "normals", "float64")?);
    let (stretch, scales) = (numbers::<f64>(stretch, "stretch", "float64")?, numbers::<f64>(scales, "scales", "float64")?);
    let given = pieces::Given { kind: &kind, counts: &counts, points: &points, normals: &normals, stretch: &stretch, scales: &scales };
    let shape = &shape.get().shape;
    let found = match (&relative, scale, &exact, &unit, rho, &n) {
        (Some(relative), Some(scale), None, None, None, None) => {
            let relative = numbers::<f64>(relative, "relative", "float64")?;
            py.detach(|| pieces::giant_pieces(shape, &given, &pieces::Cameras::Float { relative: &relative, scale }, window))
        }
        (None, None, Some(exact), Some(unit), Some(rho), Some(n)) => {
            let mut places = Vec::new();
            for item in exact.try_iter()? {
                places.push(rationals3(&item?)?);
            }
            let (unit, n) = (rational(unit)?, big(n)?);
            py.detach(|| pieces::giant_pieces(shape, &given, &pieces::Cameras::Exact { relative: &places, unit: &unit, rho, n: &n }, window))
        }
        _ => return Err(PyTypeError::new_err("the camera as relative and scale, or as exact, unit, rho and n")),
    }
    .map_err(|error| PyValueError::new_err(error.0))?;
    Ok((
        bytearray_of(py, &found.corners, f64::to_ne_bytes)?,
        bytearray_of(py, &found.sizes, i64::to_ne_bytes)?,
        bytearray_of(py, &found.index, i64::to_ne_bytes)?,
        bytearray_of(py, &found.row, i64::to_ne_bytes)?,
    ))
}

/// `pieces::split_shells`: faces (`corners`, float64, three numbers each, from the camera; `sizes`, int64) split at
/// the cubes of half side `fine`, 4 `fine`, 16 `fine`... under `window` round the camera. Returns the parts' corners
/// (float64), sizes (int64) and the face each is of (int64): bytearrays.
#[pyfunction]
fn split_shells<'py>(
    py: Python<'py>,
    corners: &Bound<'py, PyAny>,
    sizes: &Bound<'py, PyAny>,
    fine: f64,
    window: f64,
) -> PyResult<(Bound<'py, PyByteArray>, Bound<'py, PyByteArray>, Bound<'py, PyByteArray>)> {
    let (corners, sizes) = (numbers::<f64>(corners, "corners", "float64")?, numbers::<i64>(sizes, "sizes", "int64")?);
    let (out, out_sizes, of) = py.detach(|| pieces::split_shells(&corners, &sizes, fine, window)).map_err(|error| PyValueError::new_err(error.0))?;
    Ok((bytearray_of(py, &out, f64::to_ne_bytes)?, bytearray_of(py, &out_sizes, i64::to_ne_bytes)?, bytearray_of(py, &of, i64::to_ne_bytes)?))
}

// ----- a mesh's lattice -----

/// A mesh of quads and triangles as its lattice sees it (`mesh::Mesh`): made once from each face's corners (a list of
/// vertex number tuples) and its chart's bounds, sigma_lo, sigma_hi and bend (float64, one a face). For the point
/// below (surface_below), also each face's ball (middle, three a face, and radius, float64) and its search polynomial
/// (search_order and search_patches: order x order x 3 float64 a face) for a smooth chart, or the vertices' positions
/// (float64, three a vertex) for a flat one, whose own patches it searches.
#[pyclass(frozen)]
struct MeshTopology {
    mesh: mesh::Mesh,
    flat: Option<chart::Bilinear>,
    search: Option<below::Search>,
}

#[pymethods]
impl MeshTopology {
    #[new]
    #[pyo3(signature = (faces, sigma_lo, sigma_hi, bend, positions=None, middle=None, radius=None, search_order=0, search_patches=None))]
    #[allow(clippy::too_many_arguments)]
    fn new(
        faces: Vec<Vec<usize>>,
        sigma_lo: &Bound<'_, PyAny>,
        sigma_hi: &Bound<'_, PyAny>,
        bend: &Bound<'_, PyAny>,
        positions: Option<&Bound<'_, PyAny>>,
        middle: Option<&Bound<'_, PyAny>>,
        radius: Option<&Bound<'_, PyAny>>,
        search_order: usize,
        search_patches: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let (lo, hi, bend) = (numbers::<f64>(sigma_lo, "sigma_lo", "float64")?, numbers::<f64>(sigma_hi, "sigma_hi", "float64")?,
                              numbers::<f64>(bend, "bend", "float64")?);
        let triples = |value: &Bound<'_, PyAny>, name: &str| -> PyResult<Vec<[f64; 3]>> {
            Ok(numbers::<f64>(value, name, "float64")?.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect())
        };
        let flat = match positions {
            Some(positions) => Some(chart::Bilinear::new(&triples(positions, "positions")?, &faces).map_err(|error| PyValueError::new_err(format!("{error:?}")))?),
            None => None,
        };
        let search = match (middle, radius) {
            (Some(middle), Some(radius)) => {
                let patches = search_patches.map(|p| numbers::<f64>(p, "search_patches", "float64")).transpose()?;
                let (middle, radius) = (triples(middle, "middle")?, numbers::<f64>(radius, "radius", "float64")?);
                if middle.len() != faces.len() || radius.len() != faces.len()
                    || patches.as_ref().is_some_and(|p| p.len() != faces.len() * search_order * search_order * 3) {
                    return Err(PyValueError::new_err("a search that doesn't fit the mesh's faces"));
                }
                Some(below::Search { middle, radius, order: search_order, patches })
            }
            _ => None,
        };
        let mesh = mesh::Mesh::new(faces, lo, hi, bend).map_err(|error| PyValueError::new_err(error.0))?;
        Ok(MeshTopology { mesh, flat, search })
    }

    fn __len__(&self) -> usize {
        self.mesh.len()
    }
}

/// A world (`below::World`): n cells across a face at its level (a whole number of any size), rho map units a unit,
/// its anchor (face, U, V); its anchor's exact point and the bases' offsets from it kept as the walks find them.
#[pyclass(frozen)]
struct SurfaceWorld {
    world: below::World,
}

#[pymethods]
impl SurfaceWorld {
    #[new]
    fn new(n: &Bound<'_, PyAny>, rho: f64, face: usize, u: &Bound<'_, PyAny>, v: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(SurfaceWorld { world: below::World::new(big(n)?, rho, face, big(u)?, big(v)?) })
    }

    /// `below::World::place_of`: where another world's map is in this one's (the add-on's surface.transform()):
    /// ((x, y, z), scale), on a mesh (MeshTopology) and its chart (a SmoothChart, or None for the mesh's flat one),
    /// k and each world's levels (n); or what the chart needs first
    #[pyo3(signature = (other, topology, chart, k, levels, other_levels))]
    #[allow(clippy::too_many_arguments)]
    fn place_of<'py>(
        &self,
        py: Python<'py>,
        other: &Bound<'py, SurfaceWorld>,
        topology: &Bound<'py, MeshTopology>,
        chart: Option<&Bound<'py, SmoothChart>>,
        k: i64,
        levels: i64,
        other_levels: i64,
    ) -> PyResult<Bound<'py, PyAny>> {
        let topology = topology.get();
        let handle = match chart {
            Some(chart) => chart::Chart::Smooth(&chart.get().chart),
            None => chart::Chart::Flat(topology.flat.as_ref().ok_or_else(|| PyValueError::new_err("a mesh made without its positions"))?),
        };
        let other = other.borrow();
        match self.world.place_of(&handle, &other.world, k, levels, other_levels) {
            Ok((offset, scale)) => Ok(((offset[0], offset[1], offset[2]), scale).into_pyobject(py)?.into_any()),
            Err(smooth::Stop::Need(need)) => needed(py, need),
            Err(error) => Err(stop(error)),
        }
    }
}

/// `below::below`: the point of the surface nearest map point p (three floats, map units from the anchor's point), on
/// a mesh (MeshTopology made with its search) in a world (SurfaceWorld), its chart a SmoothChart or (None) the mesh's
/// own flat one, walked from the anchor or from start (face, I, J). Returns (face, I, J, d (two floats), the base's
/// offset, the foot (three floats each), the normal (three floats, or None by a border between quads and triangles,
/// where the host takes it), height); None where the chart leaves the search to the host; or what the chart needs
/// first.
#[pyfunction]
#[pyo3(signature = (topology, world, chart, p, start=None))]
fn surface_below<'py>(
    py: Python<'py>,
    topology: &Bound<'py, MeshTopology>,
    world: &Bound<'py, SurfaceWorld>,
    chart: Option<&Bound<'py, SmoothChart>>,
    p: &Bound<'py, PyAny>,
    start: Option<&Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let p = floats::<3>(p, "p")?;
    let start = match start {
        Some(start) => Some((start.get_item(0)?.extract::<usize>()?, big(&start.get_item(1)?)?, big(&start.get_item(2)?)?)),
        None => None,
    };
    let (topology, world) = (topology.get(), world.get());
    let search = topology.search.as_ref().ok_or_else(|| PyValueError::new_err("a mesh made without its search"))?;
    let handle = match chart {
        Some(chart) => chart::Chart::Smooth(&chart.get().chart),
        None => chart::Chart::Flat(topology.flat.as_ref().ok_or_else(|| PyValueError::new_err("a mesh made without its positions"))?),
    };
    // (Python's lock kept: a dozen of these a tick, short, and the tick's thread let go of it waits for a worker thread to give it back,
    // often longer than the call took)
    match below::below(&topology.mesh, &handle, search, &world.world, p, start) {
        Ok(found) => {
            let triple = |x: [f64; 3]| (x[0], x[1], x[2]);
            Ok((found.face, int_out(py, &found.base.0)?, int_out(py, &found.base.1)?, (found.d[0], found.d[1]),
                triple(found.base_offset), triple(found.foot), found.normal.map(triple), found.height)
                .into_pyobject(py)?
                .into_any())
        }
        Err(smooth::Stop::Need(need)) => needed(py, need),
        Err(smooth::Stop::NotHere) => Ok(py.None().into_bound(py)),
        Err(error) => Err(stop(error)),
    }
}

/// `cells::cells`: a square or triangle map's cells of a level (m cells across a face, a whole number of any size;
/// scale map units its own unit) near center (map units from the anchor) out to window, each face's grid no more than
/// cap steps either way, the walk starting at start (face, I, J), on a mesh (MeshTopology), its world (SurfaceWorld)
/// and its chart (a SmoothChart, or None for the mesh's flat one). Returns (faces, kinds, coefs: bytearrays of int64,
/// int8 and int64 (two a cell), roots: [(face, I, J, (x, y, z))] in the walk's order, I and J Python ints), or a need
/// (the chart's: answered, and asked again).
#[pyfunction]
#[pyo3(signature = (topology, world, chart, m, scale, center, window, cap, start))]
#[allow(clippy::too_many_arguments)]
fn surface_cells<'py>(
    py: Python<'py>,
    topology: &Bound<'py, MeshTopology>,
    world: &Bound<'py, SurfaceWorld>,
    chart: Option<&Bound<'py, SmoothChart>>,
    m: &Bound<'py, PyAny>,
    scale: f64,
    center: &Bound<'py, PyAny>,
    window: f64,
    cap: i64,
    start: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let m = big(m)?;
    let center = floats::<3>(center, "center")?;
    let start = (start.get_item(0)?.extract::<usize>()?, big(&start.get_item(1)?)?, big(&start.get_item(2)?)?);
    let (topology, world) = (topology.get(), world.get());
    let handle = match chart {
        Some(chart) => chart::Chart::Smooth(&chart.get().chart),
        None => chart::Chart::Flat(topology.flat.as_ref().ok_or_else(|| PyValueError::new_err("a mesh made without its positions"))?),
    };
    let ask = cells::Ask { m: &m, scale, center, window, cap, start };
    match py.detach(|| cells::cells(&topology.mesh, &handle, &world.world, &ask)) {
        Ok(found) => {
            let coefs: Vec<i64> = found.coef.iter().flatten().copied().collect();
            let roots = found
                .roots
                .iter()
                .map(|root| -> PyResult<_> {
                    Ok((root.face, int_out(py, &root.i)?, int_out(py, &root.j)?, (root.place[0], root.place[1], root.place[2])))
                })
                .collect::<PyResult<Vec<_>>>()?;
            Ok((
                bytearray_of(py, &found.face, i64::to_ne_bytes)?,
                bytearray_of(py, &found.kind, i8::to_ne_bytes)?,
                bytearray_of(py, &coefs, i64::to_ne_bytes)?,
                roots,
            )
                .into_pyobject(py)?
                .into_any())
        }
        Err(smooth::Stop::Need(need)) => needed(py, need),
        Err(error) => Err(stop(error)),
    }
}

/// A motif's bars as the engine takes them, borrowed from their owned copies
fn borrowed(motif: &[OwnedBars]) -> Vec<bars::Bars<'_>> {
    motif
        .iter()
        .map(|b| bars::Bars { kind: b.kind, mirror: b.mirror, polygons: &b.polygons, counts: &b.counts, codes: &b.codes, width: b.width, span: b.span, probe: &b.probe })
        .collect()
}

/// `cells::floor`: a cells floor level built all in one (the add-on's built_from_cells()): its cells walked as
/// surface_cells() walks them (m, scale, center, window: the build's reach, times the box's corner for a coarse one;
/// cap and start), a coarse one's faces with cells coarse_coef steps or more from their root re-rooted, its bars as
/// level_bars() builds them (each face's sigma, sigma_hi and twist, a face each of the mesh; the rule's kinds, orient,
/// middles and radii; small and unit; the motif's outlined and cores bars; the view: reach, cover_reach, camera,
/// outline_within and height; measures), and those too big for their distance cut near split_middle (split_tile,
/// split_ratio), on a mesh (MeshTopology), its world (SurfaceWorld) and its chart (a SmoothChart, or None for the
/// mesh's flat one). Returns (corners: float32 from center, sizes: int64, codes: int8, lift, split, cover, bends:
/// whether a cell's face bends, left: the cells level_bars left, int64), or a need (the chart's).
#[pyfunction]
#[pyo3(signature = (topology, world, chart, m, scale, center, window, cap, start, coarse, coarse_coef, sigma, sigma_hi, twist, kinds, orient, middles, radii, small, unit, outlined, cores, reach, cover_reach, camera, outline_within, height, measures, split_middle, split_tile, split_ratio))]
#[allow(clippy::too_many_arguments)]
fn cells_floor<'py>(
    py: Python<'py>,
    topology: &Bound<'py, MeshTopology>,
    world: &Bound<'py, SurfaceWorld>,
    chart: Option<&Bound<'py, SmoothChart>>,
    m: &Bound<'py, PyAny>,
    scale: f64,
    center: &Bound<'py, PyAny>,
    window: f64,
    cap: i64,
    start: &Bound<'py, PyAny>,
    coarse: bool,
    coarse_coef: i64,
    sigma: &Bound<'py, PyAny>,
    sigma_hi: &Bound<'py, PyAny>,
    twist: &Bound<'py, PyAny>,
    kinds: Vec<i64>,
    orient: &Bound<'py, PyAny>,
    middles: &Bound<'py, PyAny>,
    radii: &Bound<'py, PyAny>,
    small: f64,
    unit: Option<f64>,
    outlined: &Bound<'py, PyAny>,
    cores: Option<Bound<'py, PyAny>>,
    reach: f64,
    cover_reach: Option<f64>,
    camera: Option<Bound<'py, PyAny>>,
    outline_within: f64,
    height: f64,
    measures: (f64, f64, f64, f64, f64, f64),
    split_middle: &Bound<'py, PyAny>,
    split_tile: f64,
    split_ratio: f64,
) -> PyResult<Bound<'py, PyAny>> {
    let m = big(m)?;
    let center = floats::<3>(center, "center")?;
    let start = (start.get_item(0)?.extract::<usize>()?, big(&start.get_item(1)?)?, big(&start.get_item(2)?)?);
    let floats_of = |value: &Bound<'py, PyAny>, name: &str| numbers::<f64>(value, name, "float64");
    let (sigma, sigma_hi, twist) = (floats_of(sigma, "sigma")?, floats_of(sigma_hi, "sigma_hi")?, floats_of(twist, "twist")?);
    let (orient, middles, radii) = (floats_of(orient, "orient")?, floats_of(middles, "middles")?, floats_of(radii, "radii")?);
    let outlined = bars_of(outlined)?;
    let cores = match &cores {
        Some(cores) => Some(bars_of(cores)?),
        None => None,
    };
    let (outlined, cores) = (borrowed(&outlined), cores.as_deref().map(borrowed));
    let view = bars::View {
        center,
        window: reach,
        boxed: coarse,
        cover_reach,
        camera: match &camera {
            Some(camera) => Some(floats::<3>(camera, "camera")?),
            None => None,
        },
        outline_within,
        height,
    };
    let measures = bars::Measures {
        bar_flatness: measures.0,
        push_share: measures.1,
        push_step: measures.2,
        push_least_height: measures.3,
        push_least_sin: measures.4,
        split_ahead: measures.5,
    };
    let (topology, world) = (topology.get(), world.get());
    let handle = match chart {
        Some(chart) => chart::Chart::Smooth(&chart.get().chart),
        None => chart::Chart::Flat(topology.flat.as_ref().ok_or_else(|| PyValueError::new_err("a mesh made without its positions"))?),
    };
    let tables = bars::Tables { kinds: &kinds, rots: orient.len() / 8, orient: &orient, middles: &middles, radii: &radii };
    let level = bars::Level { scale, small, unit };
    let ask = cells::Ask { m: &m, scale, center, window, cap, start };
    let floor = cells::FloorAsk {
        coarse,
        coarse_coef,
        sigma: &sigma,
        sigma_hi: &sigma_hi,
        twist: &twist,
        tables: &tables,
        level: &level,
        outlined: &outlined,
        cores: cores.as_deref(),
        view: &view,
        measures: &measures,
        split_middle: floats::<3>(split_middle, "split_middle")?,
        split_tile,
        split_ratio,
    };
    match py.detach(|| cells::floor(&topology.mesh, &handle, &world.world, &ask, &floor)) {
        Ok(found) => {
            let left: Vec<i64> = found.left.iter().map(|&t| t as i64).collect();
            Ok((
                bytearray_of(py, &found.corners, f32::to_ne_bytes)?,
                bytearray_of(py, &found.sizes, i64::to_ne_bytes)?,
                bytearray_of(py, &found.codes, i8::to_ne_bytes)?,
                found.lift,
                found.split,
                found.cover,
                found.bends,
                bytearray_of(py, &left, i64::to_ne_bytes)?,
            )
                .into_pyobject(py)?
                .into_any())
        }
        Err(smooth::Stop::Need(need)) => needed(py, need),
        Err(error) => Err(stop(error)),
    }
}

/// `giant::giant_level`: a giant level's pieces on a mesh's lattice (m cells across a face), worked out for the camera
/// exactly and cut to the window: each piece's kind (int64: 0 a vertex piece, 1 an edge piece), its keys (the add-on's
/// tuples, every piece's in a row) and how many (counts, int64), the camera (three floats, units from the anchor's
/// point), a vertex piece's foot (vertex top, low and plan reach: its stretch) and the window (map units), on a mesh
/// (MeshTopology), its world (SurfaceWorld), its chart (a SmoothChart, or None for the mesh's flat one) and the pieces'
/// shape (PiecesShape); float_within (map units): a piece is worked out in floats where they'd put it no further off
/// than that (0, the default: every piece exactly). Returns what giant_pieces does: (corners, sizes, index, row), or a
/// need (the chart's).
#[pyfunction]
#[pyo3(signature = (topology, world, chart, shape, m, kinds, keys, counts, camera, foot, window, float_within=0.0))]
#[allow(clippy::too_many_arguments)]
fn giant_level<'py>(
    py: Python<'py>,
    topology: &Bound<'py, MeshTopology>,
    world: &Bound<'py, SurfaceWorld>,
    chart: Option<&Bound<'py, SmoothChart>>,
    shape: &Bound<'py, PiecesShape>,
    m: &Bound<'py, PyAny>,
    kinds: &Bound<'py, PyAny>,
    keys: &Bound<'py, PyAny>,
    counts: &Bound<'py, PyAny>,
    camera: &Bound<'py, PyAny>,
    foot: &Bound<'py, PyAny>,
    window: f64,
    float_within: f64,
) -> PyResult<Bound<'py, PyAny>> {
    let m = big(m)?;
    let (kinds, counts) = (numbers::<i64>(kinds, "kinds", "int64")?, numbers::<i64>(counts, "counts", "int64")?);
    if kinds.len() != counts.len() || counts.iter().any(|&c| c < 1) {
        return Err(PyValueError::new_err("a count for each piece, of a key or more"));
    }
    let mut all = Vec::new();
    for key in keys.try_iter()? {
        all.push(key_of(&key?)?);
    }
    if counts.iter().sum::<i64>() as usize != all.len() {
        return Err(PyValueError::new_err(format!("{} keys for counts adding up to {}", all.len(), counts.iter().sum::<i64>())));
    }
    let mut pieces = Vec::with_capacity(kinds.len());
    let mut rest = all.into_iter();
    for (&kind, &count) in kinds.iter().zip(&counts) {
        pieces.push((kind, rest.by_ref().take(count as usize).collect::<Vec<_>>()));
    }
    let camera = floats::<3>(camera, "camera")?;
    let foot = floats::<3>(foot, "foot")?;
    let solids = layout::Solids { vertex_top: foot[0], vertex_low: foot[1], vertex_plan: foot[2], edge_top: 0.0, meet: 0.0 };
    let (topology, world) = (topology.get(), world.get());
    let handle = match chart {
        Some(chart) => chart::Chart::Smooth(&chart.get().chart),
        None => chart::Chart::Flat(topology.flat.as_ref().ok_or_else(|| PyValueError::new_err("a mesh made without its positions"))?),
    };
    let shape = &shape.get().shape;
    let asked = giant::Asked { m: &m, pieces: &pieces, camera, foot: &solids, window, float_within };
    match py.detach(|| giant::giant_level(&topology.mesh, &handle, &world.world, shape, &asked)) {
        Ok(found) => Ok((
            bytearray_of(py, &found.corners, f64::to_ne_bytes)?,
            bytearray_of(py, &found.sizes, i64::to_ne_bytes)?,
            bytearray_of(py, &found.index, i64::to_ne_bytes)?,
            bytearray_of(py, &found.row, i64::to_ne_bytes)?,
        )
            .into_pyobject(py)?
            .into_any()),
        Err(smooth::Stop::Need(need)) => needed(py, need),
        Err(error) => Err(stop(error)),
    }
}

/// `floor::floor`: a surface map's plain floor near the camera, its level m cells across a face (a whole number of any
/// size; scale map units its own unit), the camera (three floats, units from the anchor's point), the window (map
/// units), each face's grid no more than cap steps either way, the walk starting at start (face, I, J), the drone's
/// height (map units) and the floor's limits (the most cells, the flatness, the most splits), on a mesh
/// (MeshTopology), its world (SurfaceWorld) and its chart (a SmoothChart, or None for the mesh's flat one). Returns
/// (corners, sizes, faces: bytearrays of float64, int64 and int64, whether any cell split), or a need (the chart's).
#[pyfunction]
#[pyo3(signature = (topology, world, chart, m, scale, camera, window, cap, start, height, most_cells, flatness, splits))]
#[allow(clippy::too_many_arguments)]
fn surface_floor<'py>(
    py: Python<'py>,
    topology: &Bound<'py, MeshTopology>,
    world: &Bound<'py, SurfaceWorld>,
    chart: Option<&Bound<'py, SmoothChart>>,
    m: &Bound<'py, PyAny>,
    scale: f64,
    camera: &Bound<'py, PyAny>,
    window: f64,
    cap: i64,
    start: &Bound<'py, PyAny>,
    height: f64,
    most_cells: usize,
    flatness: f64,
    splits: usize,
) -> PyResult<Bound<'py, PyAny>> {
    let m = big(m)?;
    let camera = floats::<3>(camera, "camera")?;
    let start = (start.get_item(0)?.extract::<usize>()?, big(&start.get_item(1)?)?, big(&start.get_item(2)?)?);
    let (topology, world) = (topology.get(), world.get());
    let handle = match chart {
        Some(chart) => chart::Chart::Smooth(&chart.get().chart),
        None => chart::Chart::Flat(topology.flat.as_ref().ok_or_else(|| PyValueError::new_err("a mesh made without its positions"))?),
    };
    let ask = floor::FloorAsk { m: &m, scale, camera, window, cap, start, height, most_cells, flatness, splits };
    match py.detach(|| floor::floor(&topology.mesh, &handle, &world.world, &ask)) {
        Ok(found) => Ok((
            bytearray_of(py, &found.corners, f64::to_ne_bytes)?,
            bytearray_of(py, &found.sizes, i64::to_ne_bytes)?,
            bytearray_of(py, &found.faces, i64::to_ne_bytes)?,
            found.split,
        )
            .into_pyobject(py)?
            .into_any()),
        Err(smooth::Stop::Need(need)) => needed(py, need),
        Err(error) => Err(stop(error)),
    }
}

/// `giant::ring_level`: a substitution map's giant level d's pieces worked out for the camera exactly and cut to the
/// window: each face's root ([(face, tau)]), each piece's kind and count (int64), its corners in a row (their faces,
/// int64, and ring offsets from their faces' roots, int64, four each), their normals (float64, three each), a vertex
/// piece's stretch and an edge piece's scales (float64), the camera (three Fractions, the mesh's units), sqrt 5's bits,
/// the window, rho and N, on a surface (Surface) and its chart (a SmoothChart, or None for the surface's flat one).
/// Returns what giant_pieces does, or a need (the chart's).
#[pyfunction]
#[pyo3(signature = (surface, chart, shape, d, roots, kind, counts, faces, rels, normals, stretch, scales, camera, bits, window, rho, n))]
#[allow(clippy::too_many_arguments)]
fn ring_giant_level<'py>(
    py: Python<'py>,
    surface: &Bound<'py, Surface>,
    chart: Option<&Bound<'py, SmoothChart>>,
    shape: &Bound<'py, PiecesShape>,
    d: i64,
    roots: &Bound<'py, PyAny>,
    kind: &Bound<'py, PyAny>,
    counts: &Bound<'py, PyAny>,
    faces: &Bound<'py, PyAny>,
    rels: &Bound<'py, PyAny>,
    normals: &Bound<'py, PyAny>,
    stretch: &Bound<'py, PyAny>,
    scales: &Bound<'py, PyAny>,
    camera: &Bound<'py, PyAny>,
    bits: usize,
    window: f64,
    rho: f64,
    n: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let mut face_roots = BTreeMap::new();
    for item in roots.try_iter()? {
        let item = item?;
        face_roots.insert(item.get_item(0)?.extract::<i64>()?, element(&item.get_item(1)?)?);
    }
    let (kind, counts) = (numbers::<i64>(kind, "kind", "int64")?, numbers::<i64>(counts, "counts", "int64")?);
    let (faces, rels) = (numbers::<i64>(faces, "faces", "int64")?, numbers::<i64>(rels, "rels", "int64")?);
    if rels.len() != 4 * faces.len() {
        return Err(PyValueError::new_err(format!("{} corners' faces, {} ring numbers", faces.len(), rels.len())));
    }
    let corners: Vec<(i64, [i64; 4])> = faces.iter().zip(rels.chunks_exact(4)).map(|(&f, r)| (f, [r[0], r[1], r[2], r[3]])).collect();
    let (normals, stretch, scales) = (
        numbers::<f64>(normals, "normals", "float64")?,
        numbers::<f64>(stretch, "stretch", "float64")?,
        numbers::<f64>(scales, "scales", "float64")?,
    );
    let camera = rationals3(camera)?;
    let n = big(n)?;
    let surface = surface.get();
    let handle = match chart {
        Some(chart) => chart::Chart::Smooth(&chart.get().chart),
        None => chart::Chart::Flat(flat_chart(surface)?),
    };
    let shape = &shape.get().shape;
    let asked = giant::RingAsked {
        d, roots: &face_roots, kind: &kind, counts: &counts, corners: &corners, normals: &normals, stretch: &stretch,
        scales: &scales, camera: &camera, bits, window, rho, n: &n,
    };
    match py.detach(|| giant::ring_level(surface.rule, &surface.frames, &handle, shape, &asked)) {
        Ok(found) => Ok((
            bytearray_of(py, &found.corners, f64::to_ne_bytes)?,
            bytearray_of(py, &found.sizes, i64::to_ne_bytes)?,
            bytearray_of(py, &found.index, i64::to_ne_bytes)?,
            bytearray_of(py, &found.row, i64::to_ne_bytes)?,
        )
            .into_pyobject(py)?
            .into_any()),
        Err(smooth::Stop::Need(need)) => needed(py, need),
        Err(error) => Err(stop(error)),
    }
}

/// `inside::bar`: the bar of a level's tiles on face f that a point is in. Tiles as arrays (face, kind, rot, mirror:
/// int64; rel: float64, two a tile), the point (two floats), per and clearance; the rule's orient (float64, rot x
/// mirror x 2 x 2), middles (float64, two a kind), radii (float64), kinds and reach; the motif's bars, [(kind,
/// polygons, reversed (float64, width x 2 a polygon), width, counts (int64), edges (int64: 1 for an outline strip))].
/// Returns (True for an outline strip, False for a bar's core, None for no bar; the clearance).
#[pyfunction]
#[allow(clippy::too_many_arguments)]
fn bar_at<'py>(
    face: &Bound<'py, PyAny>,
    rel: &Bound<'py, PyAny>,
    rot: &Bound<'py, PyAny>,
    mirror: &Bound<'py, PyAny>,
    kind: &Bound<'py, PyAny>,
    f: i64,
    here: &Bound<'py, PyAny>,
    per: f64,
    clearance: f64,
    orient: &Bound<'py, PyAny>,
    middles: &Bound<'py, PyAny>,
    radii: &Bound<'py, PyAny>,
    kinds: Vec<i64>,
    reach: f64,
    bars: &Bound<'py, PyAny>,
) -> PyResult<(Option<bool>, f64)> {
    let (face, rel, rot, mirror, kind) = (
        numbers::<i64>(face, "face", "int64")?,
        numbers::<f64>(rel, "rel", "float64")?,
        numbers::<i64>(rot, "rot", "int64")?,
        numbers::<i64>(mirror, "mirror", "int64")?,
        numbers::<i64>(kind, "kind", "int64")?,
    );
    let n = face.len();
    if rel.len() != 2 * n || rot.len() != n || mirror.len() != n || kind.len() != n {
        return Err(PyValueError::new_err("the tiles' arrays must be as long as face (rel twice)"));
    }
    let here = floats::<2>(here, "here")?;
    let (orient, middles, radii) = (
        numbers::<f64>(orient, "orient", "float64")?,
        numbers::<f64>(middles, "middles", "float64")?,
        numbers::<f64>(radii, "radii", "float64")?,
    );
    let rots = orient.len() / 8;
    if orient.len() != 8 * rots || rot.iter().any(|&r| r < 0 || r as usize >= rots) || mirror.iter().any(|&m| m != 0 && m != 1)
        || kind.iter().any(|&k| k < 0 || 2 * k as usize + 1 >= middles.len() || k as usize >= radii.len())
    {
        return Err(PyValueError::new_err("a tile's turn, mirror or kind isn't the rule's"));
    }
    let kind_bars = motif_bars(bars)?;
    let tiles = inside::Tiles { face: &face, rel: &rel, rot: &rot, mirror: &mirror, kind: &kind };
    let rule = inside::Rule { orient: &orient, middles: &middles, radii: &radii, kinds: &kinds, reach };
    // (Python's lock kept: asked in the tick, short, and the tick's thread let go of it waits for a worker thread to give it back,
    // often longer than the call took)
    Ok(inside::bar(&tiles, f, here, per, clearance, &rule, &kind_bars))
}

/// A motif's bars per kind as bar_at() takes them: [(kind, polygons, reversed, width, counts, edges)]
fn motif_bars(bars: &Bound<'_, PyAny>) -> PyResult<std::collections::BTreeMap<i64, inside::Bars>> {
    let mut kind_bars = std::collections::BTreeMap::new();
    for item in bars.try_iter()? {
        let item = item?;
        let width: usize = item.get_item(3)?.extract()?;
        let found = inside::Bars {
            polygons: numbers::<f64>(&item.get_item(1)?, "polygons", "float64")?,
            reversed: numbers::<f64>(&item.get_item(2)?, "reversed", "float64")?,
            width,
            counts: numbers::<i64>(&item.get_item(4)?, "counts", "int64")?,
            edges: numbers::<i64>(&item.get_item(5)?, "edges", "int64")?.into_iter().map(|e| e != 0).collect(),
        };
        let polygons = found.counts.len();
        if found.polygons.len() != polygons * width * 2 || found.reversed.len() != found.polygons.len() || found.edges.len() != polygons
            || found.counts.iter().any(|&c| c < 3 || c as usize > width)
        {
            return Err(PyValueError::new_err("a kind's bars don't fit their width and counts"));
        }
        kind_bars.insert(item.get_item(0)?.extract::<i64>()?, found);
    }
    Ok(kind_bars)
}

/// A level's tiles kept in the core with the rule's turns, middles and reaches, and their middles put in a grid by
/// face (inside::Index): made once a level, for bar_at_tiles(). The tiles as bar_at() takes them. (Frozen: never
/// changed once made, read without a borrow while Python's lock is let go.)
#[pyclass(frozen, module = "eternal_return_core._native")]
struct LevelTiles {
    face: Vec<i64>,
    rel: Vec<f64>,
    rot: Vec<i64>,
    mirror: Vec<i64>,
    kind: Vec<i64>,
    orient: Vec<f64>,
    middles: Vec<f64>,
    radii: Vec<f64>,
    reach: f64,
    index: inside::Index,
}

#[pymethods]
impl LevelTiles {
    #[new]
    #[allow(clippy::too_many_arguments)]
    fn new(
        face: &Bound<'_, PyAny>,
        rel: &Bound<'_, PyAny>,
        rot: &Bound<'_, PyAny>,
        mirror: &Bound<'_, PyAny>,
        kind: &Bound<'_, PyAny>,
        orient: &Bound<'_, PyAny>,
        middles: &Bound<'_, PyAny>,
        radii: &Bound<'_, PyAny>,
        reach: f64,
    ) -> PyResult<Self> {
        let (face, rel, rot, mirror, kind) = (
            numbers::<i64>(face, "face", "int64")?,
            numbers::<f64>(rel, "rel", "float64")?,
            numbers::<i64>(rot, "rot", "int64")?,
            numbers::<i64>(mirror, "mirror", "int64")?,
            numbers::<i64>(kind, "kind", "int64")?,
        );
        let (orient, middles, radii) = (
            numbers::<f64>(orient, "orient", "float64")?,
            numbers::<f64>(middles, "middles", "float64")?,
            numbers::<f64>(radii, "radii", "float64")?,
        );
        let n = face.len();
        let rots = orient.len() / 8;
        if rel.len() != 2 * n || rot.len() != n || mirror.len() != n || kind.len() != n {
            return Err(PyValueError::new_err("the tiles' arrays must be as long as face (rel twice)"));
        }
        if orient.len() != 8 * rots || rot.iter().any(|&r| r < 0 || r as usize >= rots) || mirror.iter().any(|&m| m != 0 && m != 1)
            || kind.iter().any(|&k| k < 0 || 2 * k as usize + 1 >= middles.len() || k as usize >= radii.len())
        {
            return Err(PyValueError::new_err("a tile's turn, mirror or kind isn't the rule's"));
        }
        let index = inside::Index::new(&inside::Rule { orient: &orient, middles: &middles, radii: &radii, kinds: &[], reach });
        Ok(LevelTiles { face, rel, rot, mirror, kind, orient, middles, radii, reach, index })
    }
}

/// `inside::bar_indexed`: bar_at() on a level's tiles kept in the core (LevelTiles): the face f, the point, per and
/// clearance, the rule's kinds and the motif's bars as bar_at() takes them. The same answer as bar_at()'s.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
fn bar_at_tiles<'py>(
    tiles: &Bound<'py, LevelTiles>,
    f: i64,
    here: &Bound<'py, PyAny>,
    per: f64,
    clearance: f64,
    kinds: Vec<i64>,
    bars: &Bound<'py, PyAny>,
) -> PyResult<(Option<bool>, f64)> {
    let here = floats::<2>(here, "here")?;
    let kind_bars = motif_bars(bars)?;
    let kept = tiles.get();
    let level = inside::Tiles { face: &kept.face, rel: &kept.rel, rot: &kept.rot, mirror: &kept.mirror, kind: &kept.kind };
    let rule = inside::Rule { orient: &kept.orient, middles: &kept.middles, radii: &kept.radii, kinds: &kinds, reach: kept.reach };
    // (Python's lock kept: asked in the tick, short, and the tick's thread let go of it waits for a worker thread to give it back,
    // often longer than the call took)
    Ok(inside::bar_indexed(&kept.index, &level, f, here, per, clearance, &rule, &kind_bars))
}

/// `frames::due`: the 3D frames' builds due in a tick. tick: (h, q, soon, velocity, speed, facing, descent, n, margin,
/// build, ahead, first, in_view, wait, cost_cells, cost_whole); tunables: (ink, refresh, view_reach, urgency_time,
/// lead_most, loops_stale); levels: [(level, size, early or None, first_radius, built or None)], built: (level, n,
/// radius, center, up, cell, offset, scale). Returns [(priority, level, radius, led, at or None)], the most worth first.
#[pyfunction]
fn frames_due<'py>(
    py: Python<'py>,
    tick: &Bound<'py, PyAny>,
    tunables: &Bound<'py, PyAny>,
    levels: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let t = |k: usize| tick.get_item(k);
    let f = |k: usize| -> PyResult<f64> { t(k)?.extract::<f64>() };
    let tick = frames::Tick {
        h: f(0)?,
        q: floats::<3>(&t(1)?, "q")?,
        soon: floats::<3>(&t(2)?, "soon")?,
        velocity: floats::<3>(&t(3)?, "velocity")?,
        speed: f(4)?,
        facing: f(5)?,
        descent: f(6)?,
        n: t(7)?.extract()?,
        margin: f(8)?,
        build: f(9)?,
        ahead: f(10)?,
        first: t(11)?.extract()?,
        in_view: t(12)?.extract()?,
        wait: f(13)?,
        cost_cells: f(14)?,
        cost_whole: f(15)?,
    };
    let u = |k: usize| -> PyResult<f64> { tunables.get_item(k)?.extract::<f64>() };
    let tunables = frames::Tunables {
        ink: u(0)?,
        refresh: u(1)?,
        view_reach: u(2)?,
        urgency_time: u(3)?,
        lead_most: u(4)?,
        loops_stale: tunables.get_item(5)?.extract()?,
    };
    let mut found = Vec::new();
    for item in levels.try_iter()? {
        let item = item?;
        let early = item.get_item(2)?;
        let built = item.get_item(4)?;
        let built = if built.is_none() {
            None
        } else {
            let b = |k: usize| built.get_item(k);
            Some(frames::Built {
                level: b(0)?.extract()?,
                n: b(1)?.extract()?,
                radius: b(2)?.extract()?,
                center: floats::<3>(&b(3)?, "a build's center")?,
                up: floats::<3>(&b(4)?, "a build's up")?,
                cell: b(5)?.extract()?,
                offset: floats::<3>(&b(6)?, "a build's offset")?,
                scale: b(7)?.extract()?,
            })
        };
        found.push(frames::Level {
            level: item.get_item(0)?.extract()?,
            size: item.get_item(1)?.extract()?,
            early: if early.is_none() { None } else { Some(early.extract()?) },
            first_radius: item.get_item(3)?.extract()?,
            built,
        });
    }
    // (Python's lock kept: once a tick, short, and the tick's thread let go of it waits for a worker thread to give it back,
    // often longer than the call took)
    let due = frames::due(&tick, &tunables, &found);
    let answer = pyo3::types::PyList::empty(py);
    for d in due {
        let at = d.at.map(|a| (a[0], a[1], a[2]));
        answer.append((d.priority, d.level, d.radius, d.led, at))?;
    }
    Ok(answer.into_any())
}

/// A floor level's record as a tuple: (center (3), camera (3) or None, scale, window, shown, coarse, cover, empty,
/// split_height or None, holds or None, urgent or None, faces)
fn settle_record(value: &Bound<'_, PyAny>) -> PyResult<settle::Record> {
    let item = |k: usize| value.get_item(k);
    let optional = |k: usize| -> PyResult<Option<f64>> {
        let x = item(k)?;
        if x.is_none() { Ok(None) } else { Ok(Some(x.extract::<f64>()?)) }
    };
    let camera = item(1)?;
    Ok(settle::Record {
        center: floats::<3>(&item(0)?, "a record's center")?,
        camera: if camera.is_none() { None } else { Some(floats::<3>(&camera, "a record's camera")?) },
        scale: item(2)?.extract()?,
        window: item(3)?.extract()?,
        shown: item(4)?.extract()?,
        coarse: item(5)?.extract()?,
        cover: item(6)?.extract()?,
        empty: item(7)?.extract()?,
        split_height: optional(8)?,
        holds: optional(9)?,
        urgent: optional(10)?,
        faces: item(11)?.extract()?,
    })
}

/// `settle::decide`: a floor's tick in flight, its decisions. tick: (height, foot, foot_soon, camera_soon, velocity,
/// speed, flown, descent, floor_wait, sight, sight_ahead, radius, tile0, px0, finest, plain, drawable, shrink and
/// outline_within (lists, a level each from drawable to finest), fade (a list), min_bar_px, cost_coarse, cost_plain);
/// tunables: (fade_steps, fade_grain, fade_hold, ink, urgent_share, refresh, view_reach, urgency_time, build_slack,
/// overbuilt, split_follow, write_faces); drawn: [(d, has_object, record)]; ready: [(d, record)]; jobs: the levels with builds
/// under way. Returns (actions: ("write", d, shown), ("drop", d), ("recolor", d, shown), ("ask", d, shown, coarse,
/// priority, urgent, center, reach), ("free", d), ("cancel", d); wanted: [(d, shown, coarse)] finest first; covered).
/// The tick as floor_decide() takes it (its docstring has the order)
fn settle_tick(tick: &Bound<'_, PyAny>) -> PyResult<settle::Tick> {
    let t = |k: usize| tick.get_item(k);
    let f = |k: usize| -> PyResult<f64> { t(k)?.extract::<f64>() };
    let (drawable, finest) = (t(16)?.extract::<i64>()?, t(14)?.extract::<i64>()?);
    let tick = settle::Tick {
        height: f(0)?,
        foot: floats::<3>(&t(1)?, "foot")?,
        foot_soon: floats::<3>(&t(2)?, "foot_soon")?,
        camera_soon: floats::<3>(&t(3)?, "camera_soon")?,
        velocity: floats::<3>(&t(4)?, "velocity")?,
        speed: f(5)?,
        flown: f(6)?,
        descent: f(7)?,
        floor_wait: f(8)?,
        sight: f(9)?,
        sight_ahead: f(10)?,
        radius: f(11)?,
        tile0: f(12)?,
        px0: f(13)?,
        finest,
        plain: t(15)?.extract()?,
        drawable,
        first_level: drawable,
        shrink: t(17)?.extract()?,
        outline_within: t(18)?.extract()?,
        fade: t(19)?.extract()?,
        min_bar_px: f(20)?,
        cost_coarse: f(21)?,
        cost_plain: f(22)?,
    };
    if finest >= drawable && (tick.shrink.len() as i64) < finest - drawable + 1 || tick.outline_within.len() != tick.shrink.len() {
        return Err(PyValueError::new_err("shrink and outline_within: a level each from drawable to finest"));
    }
    Ok(tick)
}

/// The tunables as floor_decide() takes them (its docstring has the order)
fn settle_tunables(tunables: &Bound<'_, PyAny>) -> PyResult<settle::Tunables> {
    let u = |k: usize| -> PyResult<f64> { tunables.get_item(k)?.extract::<f64>() };
    Ok(settle::Tunables {
        fade_steps: u(0)?,
        fade_grain: u(1)?,
        fade_hold: u(2)?,
        ink: u(3)?,
        urgent_share: u(4)?,
        refresh: u(5)?,
        view_reach: u(6)?,
        urgency_time: u(7)?,
        build_slack: u(8)?,
        overbuilt: u(9)?,
        split_follow: u(10)?,
        write_faces: tunables.get_item(11)?.extract()?,
    })
}

/// floor_decide()'s answer: (actions, wanted, covered) as its docstring has them
fn settle_answer(py: Python<'_>, decided: settle::Decided) -> PyResult<Bound<'_, PyAny>> {
    let triple = |x: [f64; 3]| (x[0], x[1], x[2]);
    let actions = pyo3::types::PyList::empty(py);
    for action in decided.actions {
        let item = match action {
            settle::Action::Write { d, shown } => ("write", d, shown).into_pyobject(py)?.into_any(),
            settle::Action::Drop { d } => ("drop", d).into_pyobject(py)?.into_any(),
            settle::Action::Recolor { d, shown } => ("recolor", d, shown).into_pyobject(py)?.into_any(),
            settle::Action::Ask { d, shown, coarse, priority, urgent, center, reach } => {
                ("ask", d, shown, coarse, priority, urgent, triple(center), reach).into_pyobject(py)?.into_any()
            }
            settle::Action::Free { d } => ("free", d).into_pyobject(py)?.into_any(),
            settle::Action::Cancel { d } => ("cancel", d).into_pyobject(py)?.into_any(),
        };
        actions.append(item)?;
    }
    Ok((actions, decided.wanted, decided.covered).into_pyobject(py)?.into_any())
}

#[pyfunction]
fn floor_decide<'py>(
    py: Python<'py>,
    tick: &Bound<'py, PyAny>,
    tunables: &Bound<'py, PyAny>,
    drawn: &Bound<'py, PyAny>,
    ready: &Bound<'py, PyAny>,
    jobs: Vec<i64>,
) -> PyResult<Bound<'py, PyAny>> {
    let (tick, tunables) = (settle_tick(tick)?, settle_tunables(tunables)?);
    let mut drawn_levels = Vec::new();
    for item in drawn.try_iter()? {
        let item = item?;
        drawn_levels.push((item.get_item(0)?.extract::<i64>()?, item.get_item(1)?.extract::<bool>()?, settle_record(&item.get_item(2)?)?));
    }
    let mut ready_levels = Vec::new();
    for item in ready.try_iter()? {
        let item = item?;
        ready_levels.push((item.get_item(0)?.extract::<i64>()?, settle_record(&item.get_item(1)?)?));
    }
    // (Python's lock kept: once a tick, short, and the tick's thread let go of it waits for a worker thread to give it back,
    // often longer than the call took)
    let decided = settle::decide(&tick, &tunables, drawn_levels, ready_levels, &jobs);
    settle_answer(py, decided)
}

/// A record as built (records::Built): given_record()'s tuple without the scale, its center and camera in its own
/// world's map units: (center, camera or None, window, shown, coarse, cover, empty, split_height, holds, urgent, faces)
fn built_of(value: &Bound<'_, PyAny>) -> PyResult<records::Built> {
    let item = |k: usize| value.get_item(k);
    let optional = |k: usize| -> PyResult<Option<f64>> {
        let x = item(k)?;
        if x.is_none() { Ok(None) } else { Ok(Some(x.extract::<f64>()?)) }
    };
    let camera = item(1)?;
    Ok(records::Built {
        center: floats::<3>(&item(0)?, "a record's center")?,
        camera: if camera.is_none() { None } else { Some(floats::<3>(&camera, "a record's camera")?) },
        window: item(2)?.extract()?,
        shown: item(3)?.extract()?,
        coarse: item(4)?.extract()?,
        cover: item(5)?.extract()?,
        empty: item(6)?.extract()?,
        split_height: optional(7)?,
        holds: optional(8)?,
        urgent: optional(9)?,
        faces: item(10)?.extract()?,
    })
}

/// A floor's records kept by the core (records::Records): each level drawn and each finished build still to write, in
/// its own world's units with the world's text, placed in today's map when asked (placed(): as given_record() places
/// them) and decided from (decide(): as floor_decide() decides).
#[pyclass(name = "FloorRecords", module = "eternal_return_core._native")]
struct FloorRecords {
    records: Mutex<records::Records>,
    places: Mutex<below::Places>,
}

impl FloorRecords {
    /// Runs f on the records with today's world (here, its text) on a mesh (MeshTopology) and its chart (a
    /// SmoothChart, or None for the mesh's own flat one); the chart's needs come back as needed() has them
    #[allow(clippy::type_complexity)]
    fn with<'py>(
        &self,
        py: Python<'py>,
        here: &Bound<'py, SurfaceWorld>,
        topology: &Bound<'py, MeshTopology>,
        chart: Option<&Bound<'py, SmoothChart>>,
        f: impl FnOnce(&mut records::Records, &mut below::Places, &mesh::Mesh, &chart::Chart, &below::World) -> Result<Bound<'py, PyAny>, smooth::Stop>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let topology = topology.get();
        let handle = match chart {
            Some(chart) => chart::Chart::Smooth(&chart.get().chart),
            None => chart::Chart::Flat(topology.flat.as_ref().ok_or_else(|| PyValueError::new_err("a mesh made without its positions"))?),
        };
        let here = here.borrow();
        let mut records = self.records.lock().map_err(|_| PyValueError::new_err("the records' lock was poisoned"))?;
        let mut places = self.places.lock().map_err(|_| PyValueError::new_err("the places' lock was poisoned"))?;
        match f(&mut records, &mut places, &topology.mesh, &handle, &here.world) {
            Ok(answer) => Ok(answer),
            Err(smooth::Stop::Need(need)) => needed(py, need),
            Err(error) => Err(stop(error)),
        }
    }
}

#[pymethods]
impl FloorRecords {
    #[new]
    fn new() -> Self {
        FloorRecords { records: Mutex::new(records::Records::default()), places: Mutex::new(below::Places::default()) }
    }

    /// Level d drawn (with an object or not), built in the world of that text: built_of()'s tuple
    fn set_drawn(&self, d: i64, has_object: bool, world: &str, built: &Bound<'_, PyAny>) -> PyResult<()> {
        let built = built_of(built)?;
        self.records.lock().map_err(|_| PyValueError::new_err("the records' lock was poisoned"))?.set_drawn(d, has_object, world, built);
        Ok(())
    }

    /// Level d drawn no more
    fn forget_drawn(&self, d: i64) -> PyResult<()> {
        self.records.lock().map_err(|_| PyValueError::new_err("the records' lock was poisoned"))?.forget_drawn(d);
        Ok(())
    }

    /// Level d's build finished, still to write, built in the world of that text: built_of()'s tuple
    fn set_ready(&self, d: i64, world: &str, built: &Bound<'_, PyAny>) -> PyResult<()> {
        let built = built_of(built)?;
        self.records.lock().map_err(|_| PyValueError::new_err("the records' lock was poisoned"))?.set_ready(d, world, built);
        Ok(())
    }

    /// Level d's finished build written or let go
    fn forget_ready(&self, d: i64) -> PyResult<()> {
        self.records.lock().map_err(|_| PyValueError::new_err("the records' lock was poisoned"))?.forget_ready(d);
        Ok(())
    }

    /// (levels drawn, builds waiting to be written)
    fn counts(&self) -> PyResult<(usize, usize)> {
        Ok(self.records.lock().map_err(|_| PyValueError::new_err("the records' lock was poisoned"))?.counts())
    }

    /// Every record placed in today's map (records::Records::placed(): here_text and here, today's world as text and
    /// SurfaceWorld; a mesh whose faces split k x k): ([(d, has_object, record)], [(d, record)]), each record as
    /// given_record() has it; or what the chart needs first
    #[pyo3(signature = (here_text, here, topology, chart, k))]
    fn placed<'py>(
        &self,
        py: Python<'py>,
        here_text: &str,
        here: &Bound<'py, SurfaceWorld>,
        topology: &Bound<'py, MeshTopology>,
        chart: Option<&Bound<'py, SmoothChart>>,
        k: i64,
    ) -> PyResult<Bound<'py, PyAny>> {
        self.with(py, here, topology, chart, |records, places, mesh, chart, world| {
            let (drawn, ready) = records.placed(places, mesh, chart, k, here_text, world)?;
            let tuple = |r: settle::Record| {
                let triple = |x: [f64; 3]| (x[0], x[1], x[2]);
                ((triple(r.center), r.camera.map(triple), r.scale, r.window, r.shown, r.coarse), (r.cover, r.empty, r.split_height, r.holds, r.urgent, r.faces))
            };
            let drawn: Vec<_> = drawn.into_iter().map(|(d, has_object, r)| (d, has_object, tuple(r))).collect();
            let ready: Vec<_> = ready.into_iter().map(|(d, r)| (d, tuple(r))).collect();
            (drawn, ready).into_pyobject(py).map(|x| x.into_any()).map_err(|e| smooth::Stop::Bad(e.to_string()))
        })
    }

    /// The floor's tick decided from the records kept (records::Records::decide()): floor_decide()'s tick, tunables
    /// and jobs, today's world as placed() takes it; floor_decide()'s answer, or what the chart needs first
    #[pyo3(signature = (here_text, here, topology, chart, k, tick, tunables, jobs))]
    #[allow(clippy::too_many_arguments)]
    fn decide<'py>(
        &self,
        py: Python<'py>,
        here_text: &str,
        here: &Bound<'py, SurfaceWorld>,
        topology: &Bound<'py, MeshTopology>,
        chart: Option<&Bound<'py, SmoothChart>>,
        k: i64,
        tick: &Bound<'py, PyAny>,
        tunables: &Bound<'py, PyAny>,
        jobs: Vec<i64>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let (tick, tunables) = (settle_tick(tick)?, settle_tunables(tunables)?);
        self.with(py, here, topology, chart, |records, places, mesh, chart, world| {
            let decided = records.decide(places, mesh, chart, k, here_text, world, &tick, &tunables, &jobs)?;
            settle_answer(py, decided).map_err(|e| smooth::Stop::Bad(e.to_string()))
        })
    }
}

/// A floor's settings as floor_measure() and CellFloor take them: (focal, bar, outline, radius, min_bar_px, sight,
/// fade band, fade grain, fade steps)
fn tick_settings(settings: &Bound<'_, PyAny>) -> PyResult<tick::Settings> {
    let g = |k: usize| -> PyResult<f64> { settings.get_item(k)?.extract::<f64>() };
    Ok(tick::Settings {
        focal: g(0)?,
        bar: g(1)?,
        outline: g(2)?,
        radius: g(3)?,
        min_bar_px: g(4)?,
        sight: g(5)?,
        fade: settings.get_item(6)?.extract()?,
        fade_grain: g(7)?,
        fade_steps: g(8)?,
    })
}

/// `tick::measure`: a floor's tick measured (the add-on's FloorTick._take() up to the giant levels' edge), on a mesh
/// (MeshTopology) with each vertex's tile edge (corner_edges: the add-on's surface_substitution.corner_edges()), a world
/// of n cells across a face (levels of them; its map's rho), the levels shrinking as shrink says (a cells map's k, or a
/// substitution rule's name), the point below as under (face, I, J, (d0, d1), height, foot: the world's Below), the
/// camera, velocity, flown and descent, and settings (focal, bar, outline, radius, min_bar_px, sight, fade band,
/// fade grain, fade steps). Returns (r, tile0, px0, height, foot, speed, foot_soon, camera_soon, sight, sight_ahead,
/// finest, plain, drawable, then each level's shrink, outline reach and fade steps from level lo to the finest).
#[pyfunction]
#[pyo3(signature = (topology, corner_edges, n, levels, rho, shrink, under, camera, velocity, flown, descent, settings, lo))]
#[allow(clippy::too_many_arguments)]
fn floor_measure<'py>(
    py: Python<'py>,
    topology: &Bound<'py, MeshTopology>,
    corner_edges: Vec<f64>,
    n: &Bound<'py, PyAny>,
    levels: i64,
    rho: f64,
    shrink: &Bound<'py, PyAny>,
    under: &Bound<'py, PyAny>,
    camera: &Bound<'py, PyAny>,
    velocity: &Bound<'py, PyAny>,
    flown: f64,
    descent: f64,
    settings: &Bound<'py, PyAny>,
    lo: i64,
) -> PyResult<Bound<'py, PyAny>> {
    let shrink = if let Ok(k) = shrink.extract::<i64>() {
        tick::Shrink::Cells(k)
    } else {
        let name: String = shrink.extract()?;
        tick::Shrink::Rule(rule::Rule::shared(&name).ok_or_else(|| PyValueError::new_err(format!("no rule named {name}")))?)
    };
    let mesh = &topology.get().mesh;
    let (i, j) = (big(&under.get_item(1)?)?, big(&under.get_item(2)?)?);
    let under = tick::Under {
        face: under.get_item(0)?.extract()?,
        base: (&i, &j),
        d: floats::<2>(&under.get_item(3)?, "d")?,
        height: under.get_item(4)?.extract()?,
        foot: floats::<3>(&under.get_item(5)?, "foot")?,
    };
    if under.face >= mesh.len() || mesh.face_corners(under.face).iter().any(|&v| v >= corner_edges.len()) {
        return Err(PyValueError::new_err("a face or a corner the mesh or corner_edges hasn't"));
    }
    let settings = tick_settings(settings)?;
    let m = tick::measure(mesh, &corner_edges, &big(n)?, levels, rho, shrink, &under, floats::<3>(camera, "camera")?, floats::<3>(velocity, "velocity")?, flown, descent, settings);
    let triple = |x: [f64; 3]| (x[0], x[1], x[2]);
    let range = lo..=m.finest;
    let per = (range.clone().map(|d| m.shrink(d)).collect::<Vec<_>>(), range.clone().map(|d| m.outline_within(d)).collect::<Vec<_>>(), range.map(|d| m.fade_steps(d)).collect::<Vec<_>>());
    Ok((
        (m.r, m.tile0, m.px0, m.height, triple(m.foot), m.speed, triple(m.foot_soon), triple(m.camera_soon)),
        (m.sight, m.sight_ahead, m.finest, m.plain, m.drawable),
        per,
    )
        .into_pyobject(py)?
        .into_any())
}

/// A cells map's motif kept in the core (inside::CellMotif), made once: from [(kind, polygons, width, counts, edges,
/// paints)], each kind's pieces as numpy arrays (polygons float64, width corners a piece, flattened; counts, edges
/// and paints int64, one a piece)
#[pyclass(name = "CellMotif", module = "eternal_return_core._native", frozen)]
struct CellMotif {
    motif: inside::CellMotif,
}

#[pymethods]
impl CellMotif {
    #[new]
    fn new(kinds: &Bound<'_, PyAny>) -> PyResult<Self> {
        let mut motif = inside::CellMotif::default();
        for item in kinds.try_iter()? {
            let item = item?;
            let kind: i64 = item.get_item(0)?.extract()?;
            let width: usize = item.get_item(2)?.extract()?;
            let bars = inside::Bars {
                polygons: numbers::<f64>(&item.get_item(1)?, "polygons", "float64")?,
                reversed: Vec::new(),
                width,
                counts: numbers::<i64>(&item.get_item(3)?, "counts", "int64")?,
                edges: numbers::<i64>(&item.get_item(4)?, "edges", "int64")?.into_iter().map(|e| e != 0).collect(),
            };
            let paints = numbers::<i64>(&item.get_item(5)?, "paints", "int64")?;
            let pieces = bars.counts.len();
            if bars.polygons.len() != pieces * width * 2 || bars.edges.len() != pieces || paints.len() != pieces
                || bars.counts.iter().any(|&c| c < 3 || c as usize > width)
            {
                return Err(PyValueError::new_err("a kind's pieces don't fit their width, counts, edges and paints"));
            }
            motif.bars.insert(kind, bars);
            motif.paints.insert(kind, paints);
        }
        Ok(CellMotif { motif })
    }
}

/// `inside::cell`: whether the point below is in one of a cells map's level's pieces (the add-on's
/// surface_cells.inside()), its motif a CellMotif: on a world of n cells across a face (levels of them, k x k a level;
/// rho), level `level`, the point's face's sides, its base (I, J) and d, the face's sigma. Returns (None or (strip,
/// paint), clearance).
#[pyfunction]
#[pyo3(signature = (motif, n, levels, k, rho, level, sides, i, j, d, sigma))]
#[allow(clippy::too_many_arguments)]
fn cell_inside(
    motif: &Bound<'_, CellMotif>,
    n: &Bound<'_, PyAny>,
    levels: i64,
    k: i64,
    rho: f64,
    level: i64,
    sides: usize,
    i: &Bound<'_, PyAny>,
    j: &Bound<'_, PyAny>,
    d: &Bound<'_, PyAny>,
    sigma: f64,
) -> PyResult<(Option<(bool, i64)>, f64)> {
    if k < 2 || level < 0 {
        return Err(PyValueError::new_err("k under 2 or a level under 0"));
    }
    let (i, j) = (big(i)?, big(j)?);
    Ok(inside::cell(&big(n)?, levels, k, rho, level, sides, (&i, &j), floats::<2>(d, "d")?, sigma, &motif.get().motif))
}

/// A cells map's giant levels kept by the core (giants::Giants): their answers and the last tint walk. Each call takes
/// the tick's here: (today's world's text, its SurfaceWorld, levels, k, the MeshTopology, its chart (a SmoothChart or
/// None for the mesh's flat one), the face below, its sides and sigma, the base's I and J, d (two floats), the foot
/// (map units), the sight, the map's CellMotif); the chart's needs come back as needed() has them.
#[pyclass(name = "CellGiants", module = "eternal_return_core._native")]
struct CellGiants {
    giants: Mutex<(giants::Giants, below::Places)>,
}

impl CellGiants {
    fn with<'py, T: IntoPyObject<'py>>(
        &self,
        py: Python<'py>,
        here: &Bound<'py, PyAny>,
        f: impl FnOnce(&mut giants::Giants, &mut below::Places, &giants::Here) -> Result<T, smooth::Stop>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let item = |k: usize| here.get_item(k);
        let text: String = item(0)?.extract()?;
        let world = item(1)?.cast_into::<SurfaceWorld>()?;
        let topology = item(4)?.cast_into::<MeshTopology>()?;
        let chart_item = item(5)?;
        let smooth_chart = if chart_item.is_none() { None } else { Some(chart_item.cast_into::<SmoothChart>()?) };
        let motif = item(14)?.cast_into::<CellMotif>()?;
        let topology = topology.get();
        let handle = match &smooth_chart {
            Some(chart) => chart::Chart::Smooth(&chart.get().chart),
            None => chart::Chart::Flat(topology.flat.as_ref().ok_or_else(|| PyValueError::new_err("a mesh made without its positions"))?),
        };
        let (i, j) = (big(&item(9)?)?, big(&item(10)?)?);
        let world = world.borrow();
        let face: usize = item(6)?.extract()?;
        if face >= topology.mesh.len() {
            return Err(PyValueError::new_err("a face the mesh hasn't"));
        }
        let at = giants::Here {
            text: &text,
            world: &world.world,
            levels: item(2)?.extract()?,
            k: item(3)?.extract()?,
            mesh: &topology.mesh,
            chart: &handle,
            face,
            sides: item(7)?.extract()?,
            sigma: item(8)?.extract()?,
            base: (&i, &j),
            d: floats::<2>(&item(11)?, "d")?,
            foot: floats::<3>(&item(12)?, "foot")?,
            sight: item(13)?.extract()?,
            motif: &motif.get().motif,
        };
        if at.k < 2 {
            return Err(PyValueError::new_err("k under 2"));
        }
        let mut kept = self.giants.lock().map_err(|_| PyValueError::new_err("the giants' lock was poisoned"))?;
        let (giants, places) = &mut *kept;
        match f(giants, places, &at) {
            Ok(answer) => answer.into_bound_py_any(py),
            Err(smooth::Stop::Need(need)) => needed(py, need),
            Err(error) => Err(stop(error)),
        }
    }
}

#[pymethods]
impl CellGiants {
    #[new]
    fn new() -> Self {
        CellGiants { giants: Mutex::new((giants::Giants::default(), below::Places::default())) }
    }

    /// Giant level d's answer (giants::Giants::answer()): (None or (strip, paint), how far past the sight its nearest
    /// edge is)
    fn answer<'py>(&self, py: Python<'py>, here: &Bound<'py, PyAny>, d: i64) -> PyResult<Bound<'py, PyAny>> {
        self.with(py, here, |giants, places, at| giants.answer(places, at, d))
    }

    /// The coarsest level drawn from drawable (giants::Giants::edge()), drawn: the levels drawn now
    fn edge<'py>(&self, py: Python<'py>, here: &Bound<'py, PyAny>, drawable: i64, drawn: Vec<i64>) -> PyResult<Bound<'py, PyAny>> {
        self.with(py, here, |giants, places, at| giants.edge(places, at, drawable, |d| drawn.contains(&d)))
    }

    /// The tint (giants::Giants::tint()): None, or (the level it's from, (strip, paint))
    fn tint<'py>(&self, py: Python<'py>, here: &Bound<'py, PyAny>, top: i64) -> PyResult<Bound<'py, PyAny>> {
        self.with(py, here, |giants, places, at| giants.tint(places, at, top))
    }
}

/// A cells map's floor kept by the core (cell_floor::CellFloor), made once a map with each mesh vertex's tile edge
/// (the add-on's corner_edges()), its CellMotif and its Motion (shared with its 3D frames). Each call that works on today's map takes it as map: (the world's
/// text, its SurfaceWorld, levels, k, the MeshTopology, its chart (a SmoothChart, or None for the mesh's flat one), the
/// face below, its sides and sigma, the base's I and J, d (two floats), the drone's height and foot (the mesh's
/// units)); the chart's needs come back as needed() has them, nothing changed.
#[pyclass(name = "CellFloor", module = "eternal_return_core._native")]
struct CellFloor {
    floor: Mutex<cell_floor::CellFloor>,
    corner_edges: Vec<f64>,
    motif: Py<CellMotif>,
    motion: Py<PyMotion>,
}

impl CellFloor {
    fn with_map<'py>(
        &self,
        py: Python<'py>,
        map: &Bound<'py, PyAny>,
        f: impl FnOnce(&mut cell_floor::CellFloor, &cell_floor::Map) -> Result<Bound<'py, PyAny>, smooth::Stop>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let item = |k: usize| map.get_item(k);
        let text: String = item(0)?.extract()?;
        let world = item(1)?.cast_into::<SurfaceWorld>()?;
        let topology = item(4)?.cast_into::<MeshTopology>()?;
        let chart_item = item(5)?;
        let smooth_chart = if chart_item.is_none() { None } else { Some(chart_item.cast_into::<SmoothChart>()?) };
        let topology = topology.get();
        let handle = match &smooth_chart {
            Some(chart) => chart::Chart::Smooth(&chart.get().chart),
            None => chart::Chart::Flat(topology.flat.as_ref().ok_or_else(|| PyValueError::new_err("a mesh made without its positions"))?),
        };
        let (i, j) = (big(&item(9)?)?, big(&item(10)?)?);
        let world = world.borrow();
        let face: usize = item(6)?.extract()?;
        if face >= topology.mesh.len() || topology.mesh.face_corners(face).iter().any(|&v| v >= self.corner_edges.len()) {
            return Err(PyValueError::new_err("a face or a corner the mesh or corner_edges hasn't"));
        }
        let motif = self.motif.bind(py).get();
        let at = cell_floor::Map {
            text: &text,
            world: &world.world,
            levels: item(2)?.extract()?,
            k: item(3)?.extract()?,
            mesh: &topology.mesh,
            chart: &handle,
            corner_edges: &self.corner_edges,
            motif: &motif.motif,
            face,
            sides: item(7)?.extract()?,
            sigma: item(8)?.extract()?,
            base: (&i, &j),
            d: floats::<2>(&item(11)?, "d")?,
            height: item(12)?.extract()?,
            foot: floats::<3>(&item(13)?, "foot")?,
        };
        if at.k < 2 {
            return Err(PyValueError::new_err("k under 2"));
        }
        let mut floor = self.floor.lock().map_err(|_| PyValueError::new_err("the floor's lock was poisoned"))?;
        match f(&mut floor, &at) {
            Ok(answer) => Ok(answer),
            Err(smooth::Stop::Need(need)) => needed(py, need),
            Err(error) => Err(stop(error)),
        }
    }

    fn lock(&self) -> PyResult<std::sync::MutexGuard<'_, cell_floor::CellFloor>> {
        self.floor.lock().map_err(|_| PyValueError::new_err("the floor's lock was poisoned"))
    }
}

/// A Python error as a Stop, inside a call that answers with what the chart needs
fn bad(error: PyErr) -> smooth::Stop {
    smooth::Stop::Bad(error.to_string())
}

#[pymethods]
impl CellFloor {
    #[new]
    fn new(corner_edges: Vec<f64>, motif: Py<CellMotif>, motion: Py<PyMotion>) -> Self {
        CellFloor { floor: Mutex::new(cell_floor::CellFloor::default()), corner_edges, motif, motion }
    }

    /// A tick (cell_floor::CellFloor::tick()): the map, the camera (map units), the settings (floor_measure()'s), the
    /// tunables (floor_decide()'s), the time now and when the finished builds were collected, whether it's a start and
    /// whether there are workers, and the builds finished since: [(d, world text, record as built_of() takes it, the
    /// seconds it ran or None)], a failed one (d, None, None, None). Returns "start" (the host builds here and now), or
    /// floor_decide()'s answer, the actions already done to the records.
    #[pyo3(signature = (map, camera, settings, tunables, now, collected_at, start, workers, finished))]
    #[allow(clippy::too_many_arguments)]
    fn tick<'py>(
        &self,
        py: Python<'py>,
        map: &Bound<'py, PyAny>,
        camera: &Bound<'py, PyAny>,
        settings: &Bound<'py, PyAny>,
        tunables: &Bound<'py, PyAny>,
        now: f64,
        collected_at: f64,
        start: bool,
        workers: bool,
        finished: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let (camera, settings, tunables) = (floats::<3>(camera, "camera")?, tick_settings(settings)?, settle_tunables(tunables)?);
        let mut done = Vec::new();
        for item in finished.try_iter()? {
            let item = item?;
            let d: i64 = item.get_item(0)?.extract()?;
            let world = item.get_item(1)?;
            done.push(if world.is_none() {
                cell_floor::Finished::Failed { d }
            } else {
                let ran = item.get_item(3)?;
                cell_floor::Finished::Built {
                    d,
                    world: world.extract()?,
                    built: built_of(&item.get_item(2)?)?,
                    ran: if ran.is_none() { None } else { Some(ran.extract()?) },
                }
            });
        }
        let motion = self.motion.bind(py).get().motion.clone();
        let mut motion = motion.lock().map_err(|_| PyValueError::new_err("the motion's lock was poisoned"))?;
        self.with_map(py, map, |floor, at| match floor.tick(&mut motion, at, camera, settings, &tunables, now, collected_at, start, workers, done)? {
            cell_floor::Ticked::Start => "start".into_bound_py_any(py).map_err(bad),
            cell_floor::Ticked::Flight(decided) => settle_answer(py, decided).map_err(bad),
        })
    }

    /// After the tick's writes and builds (cell_floor::CellFloor::finish()): the map, the levels wanted ((d, shown,
    /// coarse), finest first) and whether a coarse level's bar holds the view. Returns (places: [(d, middle, scale)],
    /// tint: None or (level, (strip, paint)), the levels with objects finest first).
    fn finish<'py>(&self, py: Python<'py>, map: &Bound<'py, PyAny>, wanted: Vec<(i64, f64, bool)>, covered: bool) -> PyResult<Bound<'py, PyAny>> {
        self.with_map(py, map, |floor, at| {
            let done = floor.finish(at, &wanted, covered)?;
            let places: Vec<(i64, (f64, f64, f64), f64)> = done.places.into_iter().map(|(d, c, scale)| (d, (c[0], c[1], c[2]), scale)).collect();
            (places, done.tint, done.pushed).into_bound_py_any(py).map_err(bad)
        })
    }

    /// A build asked of the workers: level d, asked at (s), priority, center (map units), its world's text, coarse,
    /// urgent
    #[allow(clippy::too_many_arguments)]
    fn submitted(&self, d: i64, asked: f64, priority: f64, center: &Bound<'_, PyAny>, world: String, coarse: bool, urgent: bool) -> PyResult<()> {
        let center = floats::<3>(center, "center")?;
        self.lock()?.submitted(d, cell_floor::Job { asked, priority, center, world, coarse, urgent });
        Ok(())
    }

    /// A build still waiting rated again: its priority, and urgent if either is
    fn rerated(&self, d: i64, priority: f64, urgent: bool) -> PyResult<()> {
        self.lock()?.rerated(d, priority, urgent);
        Ok(())
    }

    /// Level d's build no longer under way (done here and now, or let go by the host)
    fn forget_job(&self, d: i64) -> PyResult<()> {
        self.lock()?.forget_job(d);
        Ok(())
    }

    /// Level d drawn as the host wrote it (a start's builds here and now): FloorRecords.set_drawn()'s
    fn set_drawn(&self, d: i64, has_object: bool, world: &str, built: &Bound<'_, PyAny>) -> PyResult<()> {
        let built = built_of(built)?;
        self.lock()?.records.set_drawn(d, has_object, world, built);
        Ok(())
    }

    /// Level d drawn no more
    fn forget_drawn(&self, d: i64) -> PyResult<()> {
        self.lock()?.records.forget_drawn(d);
        Ok(())
    }

    /// Level d's finished build kept to write: FloorRecords.set_ready()'s
    fn set_ready(&self, d: i64, world: &str, built: &Bound<'_, PyAny>) -> PyResult<()> {
        let built = built_of(built)?;
        self.lock()?.records.set_ready(d, world, built);
        Ok(())
    }

    /// Level d's finished build written or let go
    fn forget_ready(&self, d: i64) -> PyResult<()> {
        self.lock()?.records.forget_ready(d);
        Ok(())
    }

    /// The floor's state: (each level drawn as (d, has an object, its world's text, shown), the levels with builds to
    /// write, each job as (d, asked, priority, center, world text, coarse, urgent))
    #[allow(clippy::type_complexity)]
    fn summary(&self) -> PyResult<(Vec<(i64, bool, String, f64)>, Vec<i64>, Vec<(i64, f64, f64, (f64, f64, f64), String, bool, bool)>)> {
        let floor = self.lock()?;
        let (drawn, ready) = floor.records.summary();
        let jobs = floor.jobs.iter().map(|(d, j)| (*d, j.asked, j.priority, (j.center[0], j.center[1], j.center[2]), j.world.clone(), j.coarse, j.urgent)).collect();
        Ok((drawn, ready, jobs))
    }
}

/// A key as the add-on's tuples have it: (kind, a, b, c), the kind 0 a vertex, 1 an edge, 2 a point inside a face.
fn key_of(key: &Bound<'_, PyAny>) -> PyResult<mesh::Key> {
    let kind: i64 = key.get_item(0)?.extract()?;
    let a: usize = key.get_item(1)?.extract()?;
    Ok(match kind {
        0 => mesh::Key::Vertex(a),
        1 => mesh::Key::Edge(a, big(&key.get_item(2)?)?),
        2 => mesh::Key::Face(a, big(&key.get_item(2)?)?, big(&key.get_item(3)?)?),
        _ => return Err(PyValueError::new_err(format!("a key of kind {kind}"))),
    })
}

/// `mesh::Mesh::near`: a level's points (m cells across a face, a whole number of any size) near its point center (a
/// key tuple) out to radius cells, on a mesh (MeshTopology) and its chart (a SmoothChart). Returns their keys (kind,
/// a, b, c) as arrays: kinds (int8), a (int64), and b and c as int64 offsets from their face's or edge's least ones,
/// given once each in a dict {(kind, a): (b, c)} of Python ints (a deep level's are past int64, and made one by one,
/// a Python int a key's number, they were most of the call); then places, normals and slopes (float64: three, three
/// and one a point), inner (uint8), neighbors (int64, width a point), the width, edges (int64, two each) and the
/// center's row; or what the chart needs first.
#[pyfunction]
fn mesh_lattice_near<'py>(
    py: Python<'py>,
    topology: &Bound<'py, MeshTopology>,
    chart: &Bound<'py, SmoothChart>,
    m: &Bound<'py, PyAny>,
    center: &Bound<'py, PyAny>,
    radius: f64,
) -> PyResult<Bound<'py, PyAny>> {
    let (m, center) = (big(m)?, key_of(center)?);
    let (topology, chart) = (topology.get(), chart.get());
    let handle = chart::Chart::Smooth(&chart.chart);
    match py.detach(|| topology.mesh.near(&handle, &m, &center, radius)) {
        Ok(found) => {
            let count = found.points.len();
            // A shared point's key whole; one inside a face as its offsets from the face's grid's first point
            let parts: Vec<(i8, usize, IBig, IBig)> = found
                .points
                .iter()
                .map(|point| match point {
                    mesh::Point::Shared(mesh::Key::Vertex(v)) => (0i8, *v, IBig::ZERO, IBig::ZERO),
                    mesh::Point::Shared(mesh::Key::Edge(e, t)) => (1, *e, t.clone(), IBig::ZERO),
                    mesh::Point::Shared(mesh::Key::Face(f, i, j)) => (2, *f, i.clone(), j.clone()),
                    mesh::Point::Inside(f, x, y) => (3, *f, IBig::from(*x), IBig::from(*y)),
                })
                .collect();
            // Each face's and edge's least numbers (a face's: its grid's first point), and every key's from them
            let mut bases: BTreeMap<(i8, usize), (IBig, IBig)> = BTreeMap::new();
            for (f, origin) in found.origins.iter().enumerate() {
                if let Some((i, j)) = origin {
                    bases.insert((2, f), (i.clone(), j.clone()));
                }
            }
            for (kind, first, second, third) in &parts {
                // (A face walked keeps its grid's first point: what its inside points are offsets from)
                if *kind == 3 || (*kind == 2 && found.origins[*first].is_some()) {
                    continue;
                }
                let base = bases.entry((*kind, *first)).or_insert_with(|| (second.clone(), third.clone()));
                if *second < base.0 {
                    base.0 = second.clone();
                }
                if *third < base.1 {
                    base.1 = third.clone();
                }
            }
            let (mut kinds, mut a, mut b, mut c) = (Vec::with_capacity(count), Vec::with_capacity(count), Vec::with_capacity(count), Vec::with_capacity(count));
            let offset = |x: &IBig, from: &IBig| i64::try_from(x - from).map_err(|_| PyValueError::new_err("a lattice wider than int64 round its face"));
            for (kind, first, second, third) in &parts {
                kinds.push((*kind).min(2));
                a.push(*first as i64);
                if *kind == 3 {
                    b.push(offset(second, &IBig::ZERO)?);
                    c.push(offset(third, &IBig::ZERO)?);
                } else {
                    let base = &bases[&(*kind, *first)];
                    b.push(offset(second, &base.0)?);
                    c.push(offset(third, &base.1)?);
                }
            }
            let given = PyDict::new(py);
            for ((kind, first), (second, third)) in &bases {
                given.set_item((*kind, *first), (int_out(py, second)?, int_out(py, third)?))?;
            }
            let inner: Vec<u8> = found.inner.iter().map(|&x| x as u8).collect();
            let edges: Vec<i64> = found.edges.iter().flatten().copied().collect();
            Ok(PyTuple::new(py, [
                bytearray_of(py, &kinds, i8::to_ne_bytes)?.into_any(),
                bytearray_of(py, &a, i64::to_ne_bytes)?.into_any(),
                bytearray_of(py, &b, i64::to_ne_bytes)?.into_any(),
                bytearray_of(py, &c, i64::to_ne_bytes)?.into_any(),
                given.into_any(),
                bytearray_of(py, &found.places.concat(), f64::to_ne_bytes)?.into_any(),
                bytearray_of(py, &found.normals.concat(), f64::to_ne_bytes)?.into_any(),
                bytearray_of(py, &found.slopes, f64::to_ne_bytes)?.into_any(),
                bytearray_of(py, &inner, u8::to_ne_bytes)?.into_any(),
                bytearray_of(py, &found.neighbors, i64::to_ne_bytes)?.into_any(),
                found.width.into_pyobject(py)?.into_any(),
                bytearray_of(py, &edges, i64::to_ne_bytes)?.into_any(),
                found.center_row.into_pyobject(py)?.into_any(),
            ])?.into_any())
        }
        Err(smooth::Stop::Need(need)) => needed(py, need),
        Err(error) => Err(stop(error)),
    }
}

// ----- the frames' pieces laid out -----

/// `layout::lay_out`: the 3D frames' pieces on lattice points (points and normals float64, three a point; inner
/// int64 rows; neighbors int64, width a point; edges int64, two each; middle a row; slopes float64 or None) for
/// solids with a post's top, lowest point and plan reach, a beam's top and the height beams meet posts at. Returns
/// bytearrays: the posts' sizes, frames (nine each, axes as columns) and places; the middle post's index; and the
/// beams' scales (two each), frames, places, lengths, ups and tops.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
fn lay_out_pieces<'py>(
    py: Python<'py>,
    points: &Bound<'py, PyAny>,
    normals: &Bound<'py, PyAny>,
    inner: &Bound<'py, PyAny>,
    neighbors: &Bound<'py, PyAny>,
    width: usize,
    edges: &Bound<'py, PyAny>,
    middle: usize,
    slopes: Option<&Bound<'py, PyAny>>,
    vertex_top: f64,
    vertex_low: f64,
    vertex_plan: f64,
    edge_top: f64,
    meet: f64,
) -> PyResult<Bound<'py, PyTuple>> {
    let triples = |value: &Bound<'py, PyAny>, name: &str| -> PyResult<Vec<[f64; 3]>> {
        Ok(numbers::<f64>(value, name, "float64")?.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect())
    };
    let (points, normals) = (triples(points, "points")?, triples(normals, "normals")?);
    let inner: Vec<usize> = numbers::<i64>(inner, "inner", "int64")?.iter().map(|&r| r.max(0) as usize).collect();
    let neighbors = numbers::<i64>(neighbors, "neighbors", "int64")?;
    let edges: Vec<[usize; 2]> = numbers::<i64>(edges, "edges", "int64")?.chunks_exact(2).map(|e| [e[0].max(0) as usize, e[1].max(0) as usize]).collect();
    let slopes = slopes.map(|s| numbers::<f64>(s, "slopes", "float64")).transpose()?;
    let solids = layout::Solids { vertex_top, vertex_low, vertex_plan, edge_top, meet };
    let found = py
        .detach(|| layout::lay_out(&points, &normals, &inner, &neighbors, width, &edges, middle, slopes.as_deref(), &solids))
        .map_err(|error| PyValueError::new_err(error.0))?;
    let flat9 = |rows: &[[f64; 9]]| rows.concat();
    PyTuple::new(py, [
        bytearray_of(py, &found.sizes, f64::to_ne_bytes)?.into_any(),
        bytearray_of(py, &flat9(&found.frames), f64::to_ne_bytes)?.into_any(),
        bytearray_of(py, &found.places.concat(), f64::to_ne_bytes)?.into_any(),
        found.middle.into_pyobject(py)?.into_any(),
        bytearray_of(py, &found.edge_scales.concat(), f64::to_ne_bytes)?.into_any(),
        bytearray_of(py, &flat9(&found.edge_frames), f64::to_ne_bytes)?.into_any(),
        bytearray_of(py, &found.edge_places.concat(), f64::to_ne_bytes)?.into_any(),
        bytearray_of(py, &found.edge_lengths, f64::to_ne_bytes)?.into_any(),
        bytearray_of(py, &found.edge_ups.concat(), f64::to_ne_bytes)?.into_any(),
        bytearray_of(py, &found.edge_tops, f64::to_ne_bytes)?.into_any(),
    ])
}

// ----- the drone's motion over its surface (schedule.Motion) -----

/// `motion::Motion`: a map's drone over its surface for building ahead (the add-on's schedule.Motion and its Costs):
/// velocity(), wait(), travel(), took(), the descent, and the costs' guess() and took() (costs_guess, costs_took). One
/// motion a map, shared: a CellFloor made with it asks it in its ticks, and the map's 3D frames through this handle.
#[pyclass(name = "Motion", module = "eternal_return_core._native", frozen)]
struct PyMotion {
    motion: std::sync::Arc<Mutex<motion::Motion>>,
}

impl PyMotion {
    fn lock(&self) -> PyResult<std::sync::MutexGuard<'_, motion::Motion>> {
        self.motion.lock().map_err(|_| PyValueError::new_err("the motion's lock was poisoned"))
    }
}

#[pymethods]
impl PyMotion {
    #[new]
    fn new() -> Self {
        PyMotion { motion: std::sync::Arc::new(Mutex::new(motion::Motion::default())) }
    }

    /// The point below's velocity (map units of this world a second): world (this world's text), point (its map
    /// units), h, now (s), enabled (builds on worker threads), and placed: where the last point's world's map is in
    /// this one ((offset, scale)), needed only when the last point was another world's (last_world())
    #[pyo3(signature = (world, point, h, now, enabled, placed=None))]
    fn velocity(&self, world: &str, point: &Bound<'_, PyAny>, h: f64, now: f64, enabled: bool, placed: Option<(Bound<'_, PyAny>, f64)>) -> PyResult<(f64, f64, f64)> {
        let point = floats::<3>(point, "point")?;
        let placed = match &placed {
            Some((offset, scale)) => Some((floats::<3>(offset, "offset")?, *scale)),
            None => None,
        };
        let mut motion = self.lock()?;
        if placed.is_none() && motion.last.as_ref().is_some_and(|last| last.world != world) {
            return Err(PyValueError::new_err("the last point was another world's: placed (offset, scale) is needed"));
        }
        let v = motion.velocity(world, point, h, now, enabled, |_last| placed.expect("checked above"));
        Ok((v[0], v[1], v[2]))
    }

    /// The last point asked about: (its world's text, the point), or None
    fn last(&self) -> PyResult<Option<(String, (f64, f64, f64))>> {
        Ok(self.lock()?.last.as_ref().map(|last| (last.world.clone(), (last.point[0], last.point[1], last.point[2]))))
    }

    fn wait(&self, engine: &str) -> PyResult<f64> {
        Ok(self.lock()?.wait(engine))
    }

    fn travel(&self, seconds: f64) -> PyResult<f64> {
        Ok(self.lock()?.travel(seconds))
    }

    fn took(&self, engine: &str, seconds: f64) -> PyResult<()> {
        self.lock()?.took(engine, seconds);
        Ok(())
    }

    #[getter]
    fn descent(&self) -> PyResult<f64> {
        Ok(self.lock()?.descent)
    }

    #[pyo3(signature = (kind, units=1.0, first=motion::COST_FIRST))]
    fn costs_guess(&self, kind: &str, units: f64, first: f64) -> PyResult<f64> {
        Ok(self.lock()?.costs.guess(kind, units, first))
    }

    #[pyo3(signature = (kind, seconds, units=1.0))]
    fn costs_took(&self, kind: &str, seconds: Option<f64>, units: f64) -> PyResult<()> {
        self.lock()?.costs.took(kind, seconds, units);
        Ok(())
    }

    /// The motion taken as another's stands (the add-on's, made before this one): the last point below (None, or
    /// (world text, point, when, relative velocity, height)), each engine's latency, the descent, each kind's cost
    fn seed(
        &self,
        last: Option<(String, (f64, f64, f64), f64, (f64, f64, f64), f64)>,
        latency: BTreeMap<String, f64>,
        descent: f64,
        costs: BTreeMap<String, f64>,
    ) -> PyResult<()> {
        let mut motion = self.lock()?;
        motion.last = last.map(|(world, p, when, r, h)| motion::Last { world, point: [p.0, p.1, p.2], when, relative: [r.0, r.1, r.2], h });
        motion.latency = latency;
        motion.descent = descent;
        motion.costs.per = costs;
        Ok(())
    }
}

// ----- the view's reach -----

/// `view::shown`: which of a level's pieces are shown (points: float64, three a piece, its point its distance is
/// measured from), for a camera at camera with axes (nine floats: right, up and back as columns, row-major), its
/// widened tangents and window, and the level's point below it (center_point, center_up) and near: a bytearray of
/// int16, steps for a piece shown, 0 else.
#[pyfunction]
#[allow(clippy::too_many_arguments)]
fn view_shown<'py>(
    py: Python<'py>,
    points: &Bound<'py, PyAny>,
    camera: &Bound<'py, PyAny>,
    axes: &Bound<'py, PyAny>,
    tangents: (f64, f64),
    window: f64,
    center_point: &Bound<'py, PyAny>,
    center_up: &Bound<'py, PyAny>,
    near: f64,
    steps: i16,
) -> PyResult<Bound<'py, PyByteArray>> {
    let points: Vec<[f64; 3]> = numbers::<f64>(points, "points", "float64")?.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
    let axes = numbers::<f64>(axes, "axes", "float64")?;
    let axes: [f64; 9] = axes.try_into().map_err(|_| PyValueError::new_err("axes must be nine numbers"))?;
    let reach = view::Reach {
        camera: floats::<3>(camera, "camera")?,
        axes,
        tangents: [tangents.0, tangents.1],
        window,
        center_point: floats::<3>(center_point, "center_point")?,
        center_up: floats::<3>(center_up, "center_up")?,
        near,
    };
    // (Python's lock kept: in the tick, short, and the tick's thread let go of it waits for a worker thread to give it back,
    // often longer than the call took)
    let found = view::shown(&points, &reach, steps);
    bytearray_of(py, &found, i16::to_ne_bytes)
}

#[pymodule]
mod _native {
    #[pymodule_export]
    use super::{
        PyCommands, PyDroneParams, PyDroneState, PyStickSettings, PySticks, actual_rate, euler_xyz, flight_mode_params,
        Lattice, SmoothChart, Surface, level_children, level_lattice_given, level_from_point, level_keep_near, level_lattice_near, level_place_roots, level_side_offsets, patch_derivatives, patch_evaluate, patch_newton, patch_side_newton, patch_taylor_steps, patch_values,
        quat_from_euler_xyz, split_near, split_near_flat, face_topology, clip_half_planes, surface_cells, giant_level, surface_floor, ring_giant_level, floor_decide, frames_due, bar_at, bar_at_tiles, cells_floor, level_bars, PiecesShape, giant_pieces, split_shells, step, sticks_to_commands,
        MeshTopology, mesh_lattice_near, lay_out_pieces, SurfaceWorld, surface_below, view_shown, LevelTiles, PyMotion, FloorRecords, floor_measure, CellMotif, cell_inside, CellGiants, CellFloor,
    };

    use pyo3::prelude::*;

    #[pymodule_init]
    fn init(m: &Bound<'_, PyModule>) -> PyResult<()> {
        // What the level calls take beyond their first version: a smooth chart for level_keep_near
        m.add("LEVEL_SMOOTH", true)?;
        // giant_level takes float_within
        m.add("GIANT_FLOATS", true)?;
        m.add("__version__", env!("CARGO_PKG_VERSION"))
    }
}
