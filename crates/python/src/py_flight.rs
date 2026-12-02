//! The drone's physics and stick rates: DroneState, Commands, DroneParams, step(), Sticks, StickSettings and
//! sticks_to_commands().

use super::*;

/// The drone's position, velocity and orientation in the simulation frame.
#[pyclass(name = "DroneState", module = "eternal_return_core._native", frozen, eq)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyDroneState(pub(crate) physics::DroneState);

#[pymethods]
impl PyDroneState {
    /// `position` and `velocity` are 3 numbers, `orientation` a unit quaternion (w, x, y, z).
    #[new]
    pub(crate) fn new(position: &Bound<'_, PyAny>, velocity: &Bound<'_, PyAny>, orientation: &Bound<'_, PyAny>) -> PyResult<Self> {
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
    pub(crate) fn position(&self) -> (f64, f64, f64) {
        let [x, y, z] = self.0.position;
        (x, y, z)
    }

    #[getter]
    pub(crate) fn velocity(&self) -> (f64, f64, f64) {
        let [x, y, z] = self.0.velocity;
        (x, y, z)
    }

    #[getter]
    pub(crate) fn orientation(&self) -> (f64, f64, f64, f64) {
        let [w, x, y, z] = self.0.orientation;
        (w, x, y, z)
    }

    pub(crate) fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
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
pub(crate) struct PyCommands {
    pub(crate) thrust: f64,
    pub(crate) pitch_rate: f64,
    pub(crate) roll_rate: f64,
    pub(crate) yaw_rate: f64,
}

impl PyCommands {
    pub(crate) fn to_core(&self) -> physics::Commands {
        physics::Commands {
            thrust: self.thrust,
            pitch_rate: self.pitch_rate,
            roll_rate: self.roll_rate,
            yaw_rate: self.yaw_rate,
        }
    }

    pub(crate) fn from_core(c: physics::Commands) -> Self {
        Self { thrust: c.thrust, pitch_rate: c.pitch_rate, roll_rate: c.roll_rate, yaw_rate: c.yaw_rate }
    }
}

#[pymethods]
impl PyCommands {
    #[new]
    #[pyo3(signature = (thrust=0.0, pitch_rate=0.0, roll_rate=0.0, yaw_rate=0.0))]
    pub(crate) fn new(thrust: f64, pitch_rate: f64, roll_rate: f64, yaw_rate: f64) -> Self {
        Self { thrust, pitch_rate, roll_rate, yaw_rate }
    }

    pub(crate) fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        let [thrust, pitch_rate, roll_rate, yaw_rate] =
            [self.thrust, self.pitch_rate, self.roll_rate, self.yaw_rate].map(|x| float_repr(py, x));
        Ok(format!(
            "Commands(thrust={}, pitch_rate={}, roll_rate={}, yaw_rate={})",
            thrust?, pitch_rate?, roll_rate?, yaw_rate?
        ))
    }
}

pub(crate) fn float_repr(py: Python<'_>, x: f64) -> PyResult<String> {
    Ok(pyo3::types::PyFloat::new(py, x).repr()?.to_string())
}

pub(crate) fn optional_float_repr(py: Python<'_>, x: Option<f64>) -> PyResult<String> {
    match x {
        Some(x) => float_repr(py, x),
        None => Ok("None".to_owned()),
    }
}

/// The drone's physical constants and the flight mode's self-leveling. Validated once here, so `step` never
/// has to re-check them.
#[pyclass(name = "DroneParams", module = "eternal_return_core._native", frozen, eq)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyDroneParams(pub(crate) physics::DroneParams);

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
    pub(crate) fn new(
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
    pub(crate) fn mass(&self) -> f64 {
        self.0.mass
    }

    #[getter]
    pub(crate) fn gravity(&self) -> (f64, f64, f64) {
        let [x, y, z] = self.0.gravity;
        (x, y, z)
    }

    #[getter]
    pub(crate) fn drag_coefficient(&self) -> f64 {
        self.0.drag_coefficient
    }

    #[getter]
    pub(crate) fn air_density(&self) -> f64 {
        self.0.air_density
    }

    #[getter]
    pub(crate) fn reference_area(&self) -> f64 {
        self.0.reference_area
    }

    #[getter]
    pub(crate) fn ground_z(&self) -> Option<f64> {
        self.0.ground_z
    }

    #[getter]
    pub(crate) fn auto_level_strength(&self) -> f64 {
        self.0.auto_level_strength
    }

    #[getter]
    pub(crate) fn angle_limit(&self) -> Option<f64> {
        self.0.angle_limit
    }

    pub(crate) fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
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
pub(crate) fn step(state: &PyDroneState, commands: &PyCommands, params: &PyDroneParams, dt: f64) -> PyResult<PyDroneState> {
    if !(dt.is_finite() && dt >= 0.0) {
        return Err(PyValueError::new_err(format!("dt must be a finite number >= 0, got {dt}")));
    }
    Ok(PyDroneState(physics::step(&state.0, &commands.to_core(), &params.0, dt)))
}

/// XYZ Euler angles (x, y, z) of a quaternion (w, x, y, z), read exactly as the physics reads them.
#[pyfunction]
pub(crate) fn euler_xyz(q: &Bound<'_, PyAny>) -> PyResult<(f64, f64, f64)> {
    let q: physics::Quat = floats(q, "q")?;
    if q.iter().all(|&c| c == 0.0) {
        return Err(PyValueError::new_err("q must be a nonzero quaternion (w, x, y, z)"));
    }
    let [x, y, z] = physics::euler_xyz(q);
    Ok((x, y, z))
}

/// The quaternion (w, x, y, z) of XYZ Euler angles (x, y, z): qz ⊗ qy ⊗ qx.
#[pyfunction]
pub(crate) fn quat_from_euler_xyz(e: &Bound<'_, PyAny>) -> PyResult<(f64, f64, f64, f64)> {
    let [w, x, y, z] = physics::quat_from_euler_xyz(floats(e, "e")?);
    Ok((w, x, y, z))
}

/// Raw normalized stick positions in [-1, 1].
#[pyclass(name = "Sticks", module = "eternal_return_core._native", frozen, eq, get_all)]
#[derive(Clone, PartialEq)]
pub(crate) struct PySticks {
    pub(crate) throttle: f64,
    pub(crate) yaw: f64,
    pub(crate) pitch: f64,
    pub(crate) roll: f64,
}

#[pymethods]
impl PySticks {
    #[new]
    #[pyo3(signature = (throttle=0.0, yaw=0.0, pitch=0.0, roll=0.0))]
    pub(crate) fn new(throttle: f64, yaw: f64, pitch: f64, roll: f64) -> Self {
        Self { throttle, yaw, pitch, roll }
    }

    pub(crate) fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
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
pub(crate) struct PyStickSettings(pub(crate) rates::StickSettings);

/// A per-axis field of [`rates::StickAxes`] by name (the name was checked against `AXIS_NAMES` already).
pub(crate) fn stick_axis<'a, T>(axes: &'a mut rates::StickAxes<T>, axis: &str) -> &'a mut T {
    match axis {
        "throttle" => &mut axes.throttle,
        "yaw" => &mut axes.yaw,
        "pitch" => &mut axes.pitch,
        _ => &mut axes.roll,
    }
}

/// A per-axis field of [`rates::RotationAxes`] by name (checked against `ROTATION_AXIS_NAMES` already).
pub(crate) fn rotation_axis<'a, T>(axes: &'a mut rates::RotationAxes<T>, axis: &str) -> &'a mut T {
    match axis {
        "yaw" => &mut axes.yaw,
        "pitch" => &mut axes.pitch,
        _ => &mut axes.roll,
    }
}

pub(crate) fn stick_axes_dict<'py, T: Copy + IntoPyObject<'py>>(
    py: Python<'py>,
    axes: &rates::StickAxes<T>,
) -> PyResult<Bound<'py, PyDict>> {
    let dict = PyDict::new(py);
    for (name, value) in AXIS_NAMES.into_iter().zip([axes.throttle, axes.yaw, axes.pitch, axes.roll]) {
        dict.set_item(name, value)?;
    }
    Ok(dict)
}

pub(crate) fn rotation_axes_dict<'py>(py: Python<'py>, axes: &rates::RotationAxes<f64>) -> PyResult<Bound<'py, PyDict>> {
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
    pub(crate) fn new(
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
    pub(crate) fn mode(&self) -> &'static str {
        self.0.mode.name()
    }

    #[getter]
    pub(crate) fn invert<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        stick_axes_dict(py, &self.0.invert)
    }

    #[getter]
    pub(crate) fn deadzone<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        stick_axes_dict(py, &self.0.deadzone)
    }

    #[getter]
    pub(crate) fn throttle_centered(&self) -> bool {
        self.0.throttle_centered
    }

    #[getter]
    pub(crate) fn max_thrust(&self) -> f64 {
        self.0.max_thrust
    }

    #[getter]
    pub(crate) fn center_rate<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        rotation_axes_dict(py, &self.0.center_rate)
    }

    #[getter]
    pub(crate) fn max_rate<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        rotation_axes_dict(py, &self.0.max_rate)
    }

    #[getter]
    pub(crate) fn expo<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        rotation_axes_dict(py, &self.0.expo)
    }

    #[getter]
    pub(crate) fn auto_level_strength(&self) -> f64 {
        self.0.auto_level_strength
    }

    #[getter]
    pub(crate) fn angle_limit(&self) -> f64 {
        self.0.angle_limit
    }

    pub(crate) fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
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
pub(crate) fn sticks_to_commands(sticks: &PySticks, settings: &PyStickSettings) -> PyCommands {
    let sticks = rates::Sticks { throttle: sticks.throttle, yaw: sticks.yaw, pitch: sticks.pitch, roll: sticks.roll };
    PyCommands::from_core(rates::sticks_to_commands(&sticks, &settings.0))
}

/// The rate curve: stick position `x` in [-1, 1] to rad/s.
#[pyfunction]
pub(crate) fn actual_rate(x: f64, center_rate: f64, max_rate: f64, expo: f64) -> f64 {
    rates::actual_rate(x, center_rate, max_rate, expo)
}

/// `(auto_level_strength, angle_limit or None)` for the physics params, from the settings' flight mode.
#[pyfunction]
pub(crate) fn flight_mode_params(settings: &PyStickSettings) -> (f64, Option<f64>) {
    rates::flight_mode_params(&settings.0)
}
