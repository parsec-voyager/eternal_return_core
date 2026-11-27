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
use eternal_return_engine::{chart, keep, level, patch, rule, tiling};
use std::collections::BTreeMap;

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
    chart: chart::Bilinear,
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
    #[pyo3(signature = (rule_name, positions, sides, corners, ev_x, ev_y, sigma, sigma_hi, q_ev_x, q_ev_y, polygon=None, side_normals=None, side_lengths=None))]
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
    ) -> PyResult<Self> {
        let rule = rule::Rule::shared(rule_name).ok_or_else(|| PyValueError::new_err(format!("no rule named {rule_name}")))?;
        let points: Vec<[f64; 3]> = numbers::<f64>(positions, "positions", "float64")?.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
        let (sides, flat) = (numbers::<i64>(sides, "sides", "int64")?, numbers::<i64>(corners, "corners", "int64")?);
        let mut faces = Vec::with_capacity(sides.len());
        let mut at = 0usize;
        for &count in &sides {
            let end = at + count.max(0) as usize;
            let face = flat.get(at..end).ok_or_else(|| PyValueError::new_err("corners is shorter than sides says"))?;
            faces.push(face.iter().map(|&v| v.max(0) as usize).collect::<Vec<usize>>());
            at = end;
        }
        let chart = chart::Bilinear::new(&points, &faces).map_err(|error| PyValueError::new_err(error.0))?;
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
        self.chart.len()
    }
}

/// `keep::keep_near`: the rows of a level's tiles that come within `window` of the point below.
///
/// The level: d, scale, its tiles' arrays (as `level_children` takes them) and rel (float64, two a tile); roots: a
/// list of (face, (four whole numbers), None or (x, y, z, u_r, v_r)). The world: n, rho, and its anchor's exact
/// point ((three whole numbers), denominator). centers: deep down, a list of (face, (xa, xb), (ya, yb), extra).
/// Returns (rows as a bytearray of int64, the window covered, the roots placed on the way as (face, x, y, z, u_r,
/// v_r), whether no tile was the level's own to begin with).
#[pyfunction]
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
) -> PyResult<(Bound<'py, PyByteArray>, f64, Vec<(i64, f64, f64, f64, f64, f64)>, bool)> {
    let tiles = level::Tiles {
        face: numbers::<i64>(face, "face", "int64")?,
        kind: numbers::<i8>(kind, "kind", "int8")?,
        rot: numbers::<i8>(rot, "rot", "int8")?,
        mirror: numbers::<u8>(mirror, "mirror", "bytes")?.into_iter().map(|m| m != 0).collect(),
        coef: numbers::<i64>(coef, "coef", "int64")?,
    };
    let rel: Vec<[f64; 2]> = numbers::<f64>(rel, "rel", "float64")?.chunks_exact(2).map(|p| [p[0], p[1]]).collect();
    let mut level_roots = BTreeMap::new();
    for item in roots.try_iter()? {
        let item = item?;
        let placed = item.get_item(2)?;
        let placed = if placed.is_none() {
            None
        } else {
            let p = floats::<5>(&placed, "a root's place")?;
            Some(([p[0], p[1], p[2]], p[3], p[4]))
        };
        level_roots.insert(item.get_item(0)?.extract::<i64>()?, keep::Root { tau: element(&item.get_item(1)?)?, placed });
    }
    let point = anchor.get_item(0)?;
    let world = keep::World {
        n,
        rho,
        anchor: ExactPoint { x: vec![big(&point.get_item(0)?)?, big(&point.get_item(1)?)?, big(&point.get_item(2)?)?], d: big(&anchor.get_item(1)?)? },
    };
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
    let (kept, level_roots) = py
        .detach(|| {
            let mut level = keep::Level { d, scale, tiles: &tiles, rel: &rel, roots: level_roots };
            keep::keep_near(surface.rule, &surface.chart, &surface.frames, &world, &mut level, &seen, window, center).map(|kept| (kept, level.roots))
        })
        .map_err(|error| PyValueError::new_err(error.0))?;
    let placed = kept
        .placed
        .iter()
        .filter_map(|f| level_roots.get(f).and_then(|root| root.placed).map(|(p, ur, vr)| (*f, p[0], p[1], p[2], ur, vr)))
        .collect();
    let rows: Vec<i64> = kept.rows.iter().map(|&row| row as i64).collect();
    Ok((bytearray_of(py, &rows, i64::to_ne_bytes)?, kept.window, placed, kept.none_its_own))
}

#[pymodule]
mod _native {
    #[pymodule_export]
    use super::{
        PyCommands, PyDroneParams, PyDroneState, PyStickSettings, PySticks, actual_rate, euler_xyz, flight_mode_params,
        Surface, level_children, level_keep_near, patch_derivatives, patch_evaluate, patch_newton, patch_side_newton, patch_taylor_steps, patch_values,
        quat_from_euler_xyz, split_near, step, sticks_to_commands,
    };

    use pyo3::prelude::*;

    #[pymodule_init]
    fn init(m: &Bound<'_, PyModule>) -> PyResult<()> {
        m.add("__version__", env!("CARGO_PKG_VERSION"))
    }
}
