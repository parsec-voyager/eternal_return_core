//! The flight as Godot's host flies it (eternal_return_flight), for Blender's add-on: Scene (a scene's settings
//! groups, its rig and its scaling configs made into the flight the core flies: flight::scene::Live) and Drone (the
//! drone flown by the controller's raw axes and the keyboard's overrides, measuring the selection through the host's
//! surroundings: flight::drone::Drone). The thin caller's next piece after Features (TODO.md section 9): the add-on
//! hands over what Godot's host is handed (its exporter's JSON: tools/export_common.scene_settings(), rig()), so the
//! two fly by the same code.
//!
//! JSON goes in and out as text. A pose is (position, orientation, frame, scale) as Features' are.

use super::*;
use eternal_return_flight::drone::Drone;
use eternal_return_flight::scene::{self, Live};
use serde_json::Value;

fn json(text: &str, what: &str) -> PyResult<Value> {
    serde_json::from_str(text).map_err(|e| PyValueError::new_err(format!("{what}: not JSON ({e})")))
}

/// A scene's flight: its settings groups (the add-on's names: control_settings, control_axes, stick_rates,
/// drone_physics, drone_hud, ...), its rig (the drone's scale, the camera's clip, lens and rotation) and its scaling
/// configs' frame (configs: the export's, None for an identity frame), surface: a surface map's (whose loops are its
/// world's), hold_limits: the scene's scale limits held where it doesn't loop at them (Blender draws in float32: its
/// drone scaled past them rounds to a scale of 0; never on a surface map, whose loops are the host's:
/// Live::set_hold_limits()). error is None while the settings make a flight, else what's wrong.
#[pyclass(name = "Scene", module = "eternal_return_core._native")]
pub(crate) struct PyScene(pub(crate) Live);

#[pymethods]
impl PyScene {
    #[new]
    #[pyo3(signature = (settings, rig, configs=None, surface=false, hold_limits=false))]
    pub(crate) fn new(
        settings: &str,
        rig: &str,
        configs: Option<&str>,
        surface: bool,
        hold_limits: bool,
    ) -> PyResult<Self> {
        let configs = configs.map(|c| json(c, "configs")).transpose()?;
        let mut live =
            Live::new(Some(json(settings, "settings")?), json(rig, "rig")?, scene::configs(configs.as_ref()), surface);
        if hold_limits {
            live.set_hold_limits(true);
        }
        Ok(Self(live))
    }

    #[getter]
    pub(crate) fn error(&self) -> Option<String> {
        self.0.flight.as_ref().err().cloned()
    }

    /// Whether the scene's scale limits are held where it doesn't loop (as made: hold_limits)
    #[getter]
    pub(crate) fn hold_limits(&self) -> bool {
        self.0.holds_limits()
    }

    /// The settings as they are now (JSON)
    #[getter]
    pub(crate) fn settings(&self) -> String {
        self.0.settings.to_string()
    }

    /// One setting changed (a group's property, the value as JSON), the flight made again
    pub(crate) fn set(&mut self, group: &str, prop: &str, value: &str) -> PyResult<()> {
        self.0.set(group, prop, json(value, "the value")?).map_err(PyValueError::new_err)
    }

    /// A scaling config applied (a click's: the add-on's set_scaling_config()), as JSON
    pub(crate) fn apply_config(&mut self, config: &str) -> PyResult<()> {
        self.0.apply_config(&json(config, "the config")?);
        Ok(())
    }

    /// Settings the scene lacks, at these defaults (group -> property -> value, JSON)
    pub(crate) fn fill(&mut self, defaults: &str) -> PyResult<()> {
        self.0.fill(&json(defaults, "the defaults")?);
        Ok(())
    }
}

/// The scene's flight, or the error its settings give
fn flight_of(scene: &PyScene) -> PyResult<&scene::Flight> {
    scene.0.flight.as_ref().map_err(|e| PyValueError::new_err(format!("the scene's settings make no flight: {e}")))
}

/// The drone as the core flies it (flight::drone::Drone): started at position (the camera's place), scale (world
/// units a drone meter), the scene's camera and clip
#[pyclass(name = "Drone", module = "eternal_return_core._native")]
pub(crate) struct PyDrone(pub(crate) Drone);

#[pymethods]
impl PyDrone {
    #[new]
    pub(crate) fn new(scene: &PyScene, position: &Bound<'_, PyAny>, scale: f64) -> PyResult<Self> {
        if !(scale > 0.0 && scale.is_finite()) {
            return Err(PyValueError::new_err("the drone's scale must be a positive number"));
        }
        Ok(Self(Drone::new(scene.0.flight.as_ref().ok(), floats(position, "position")?, scale)))
    }

    /// A frame of dt seconds: the controller's raw axes (as SDL reads them: -1 to 1 each, NaN for one not reported
    /// yet), the keyboard's overrides (a control's name to its effect), the selection measured through surroundings
    /// (see Features.frame()). (steps flown, the last step's distance to what auto scale measures to or None)
    #[pyo3(signature = (scene, axes, keys, dt, surroundings=None))]
    pub(crate) fn frame(
        &mut self,
        scene: &PyScene,
        axes: Vec<f64>,
        keys: BTreeMap<String, f64>,
        dt: f64,
        surroundings: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<(u32, Option<f64>)> {
        if !dt.is_finite() || dt < 0.0 {
            return Err(PyValueError::new_err("dt must be a number of seconds, 0 or more"));
        }
        let flight = flight_of(scene)?;
        let mut around = PySurroundings::new(surroundings);
        let flown = self.0.frame(flight, &flight.features, &axes, &|name: &str| keys.get(name).copied(), dt, &mut around);
        around.raise()?;
        Ok((flown.steps, flown.distance))
    }

    /// The pose as the core has it after its last step
    #[getter]
    pub(crate) fn pose(&self) -> PoseOut {
        pose_out(&self.0.pose)
    }

    /// The pose to draw now (between the last two steps)
    pub(crate) fn shown(&self) -> PoseOut {
        pose_out(&self.0.shown())
    }

    /// The clip planes as the core has them after its last step (world units)
    #[getter]
    pub(crate) fn clip(&self) -> (f64, f64) {
        (self.0.features.clip_start, self.0.features.clip_end)
    }

    /// The clip planes to draw now (world units)
    pub(crate) fn shown_clip(&self) -> (f64, f64) {
        self.0.shown_clip()
    }

    /// Which way the camera looks (a unit vector)
    pub(crate) fn view(&self, scene: &PyScene) -> (f64, f64, f64) {
        let [x, y, z] = self.0.view(scene.0.flight.as_ref().ok());
        (x, y, z)
    }

    /// The HUD's readouts the scene shows, a line each, Date and Time as the host's clock gives it (text)
    pub(crate) fn readouts(&self, scene: &PyScene, clock: &str) -> PyResult<String> {
        let clock = clock.to_string();
        Ok(self.0.readouts_with(flight_of(scene)?, &move || clock.clone()))
    }

    /// The drone as drawn, as the spectator view's state (JSON)
    pub(crate) fn state(&self) -> String {
        self.0.state().to_string()
    }

    /// The drone set to a state (state()'s JSON: a pilot's, or the host's own drone where it flies it itself) and held
    /// there: nothing shown between steps till the next is flown
    pub(crate) fn follow(&mut self, state: &str) -> PyResult<()> {
        self.0.follow(&json(state, "the state")?).map_err(PyValueError::new_err)
    }

    /// Moved by the host (not flown: a jump), d world units
    pub(crate) fn moved(&mut self, d: &Bound<'_, PyAny>) -> PyResult<()> {
        self.0.moved(floats(d, "d")?);
        Ok(())
    }

    /// The host's world relabeled: its units s times bigger, its origin moved to offset (a loop, a recenter)
    pub(crate) fn rescale(&mut self, s: f64, offset: &Bound<'_, PyAny>) -> PyResult<()> {
        self.0.rescale(s, floats(offset, "offset")?);
        Ok(())
    }
}
