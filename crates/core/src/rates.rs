//! Sticks to commands (`spec/rates.md`): raw stick positions to thrust in newtons and rotation rates in rad/s,
//! plus the flight mode's self-leveling settings for the physics.
//!
//! Mapping controller axes to sticks is the host's job; this module starts from normalized positions in [-1, 1].

use crate::InvalidInput;
use crate::physics::Commands;

/// How the drone flies: which throttle range it has and how much it levels itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FlightMode {
    /// Rates only, no self-leveling. The default.
    #[default]
    Acro,
    /// Acro with reversible thrust: throttle below center pushes down.
    ThreeD,
    /// Rates with a pull back toward level.
    Horizon,
    /// Horizon plus a hard limit on pitch and roll angles.
    Angle,
}

impl FlightMode {
    /// The mode's name as the add-on and the spec spell it: `ACRO`, `3D`, `HORIZON` or `ANGLE`.
    pub fn name(self) -> &'static str {
        match self {
            FlightMode::Acro => "ACRO",
            FlightMode::ThreeD => "3D",
            FlightMode::Horizon => "HORIZON",
            FlightMode::Angle => "ANGLE",
        }
    }

    /// Parses a mode name, ignoring case (so a hand-written config's `"angle"` works too).
    pub fn from_name(name: &str) -> Option<FlightMode> {
        match name.to_ascii_uppercase().as_str() {
            "ACRO" => Some(FlightMode::Acro),
            "3D" => Some(FlightMode::ThreeD),
            "HORIZON" => Some(FlightMode::Horizon),
            "ANGLE" => Some(FlightMode::Angle),
            _ => None,
        }
    }
}

/// Raw normalized stick positions in [-1, 1], as the controller reports them.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Sticks {
    pub throttle: f64,
    pub yaw: f64,
    pub pitch: f64,
    pub roll: f64,
}

/// One value per stick axis (throttle, yaw, pitch, roll).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StickAxes<T> {
    pub throttle: T,
    pub yaw: T,
    pub pitch: T,
    pub roll: T,
}

impl<T: Copy> StickAxes<T> {
    /// The same value on every axis.
    pub const fn all(value: T) -> Self {
        Self { throttle: value, yaw: value, pitch: value, roll: value }
    }
}

/// One value per rotation axis (yaw, pitch, roll): the throttle has no rate curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RotationAxes<T> {
    pub yaw: T,
    pub pitch: T,
    pub roll: T,
}

impl<T: Copy> RotationAxes<T> {
    /// The same value on every axis.
    pub const fn all(value: T) -> Self {
        Self { yaw: value, pitch: value, roll: value }
    }
}

/// The pilot's stick and rate settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StickSettings {
    pub mode: FlightMode,
    /// Flip an axis's sign. Defaults: throttle and yaw inverted, pitch and roll not.
    pub invert: StickAxes<bool>,
    /// Per axis, a fraction in [0, 1) of the stick's travel around center that reads as zero.
    pub deadzone: StickAxes<f64>,
    /// The throttle stick rests at its center (gamepads) rather than at its bottom (RC radios).
    pub throttle_centered: bool,
    /// Newtons at full throttle.
    pub max_thrust: f64,
    /// rad/s per unit of stick at the center: the rate curve's slope there.
    pub center_rate: RotationAxes<f64>,
    /// rad/s at full stick.
    pub max_rate: RotationAxes<f64>,
    /// 0..1: how strongly the rate curve bends from the center slope toward the max rate.
    pub expo: RotationAxes<f64>,
    /// Fraction 0..1 (the UI's percent / 100), used by Horizon and Angle modes.
    pub auto_level_strength: f64,
    /// Radians, used by Angle mode.
    pub angle_limit: f64,
}

impl StickSettings {
    // Degrees are converted as `deg · (π/180)`, the way `f64::to_radians` and Python's `math.radians` do, so the
    // defaults are bit-identical to the recorded settings and to the pure-Python implementation's.
    // (`deg · π / 180` and `FRAC_PI_3` each land one ulp away.)
    /// Default center rate: 145°/s.
    pub const DEFAULT_CENTER_RATE: f64 = 145.0 * (std::f64::consts::PI / 180.0);
    /// Default max rate: 533°/s.
    pub const DEFAULT_MAX_RATE: f64 = 533.0 * (std::f64::consts::PI / 180.0);
    /// Default angle limit: 60°.
    pub const DEFAULT_ANGLE_LIMIT: f64 = 60.0 * (std::f64::consts::PI / 180.0);

    /// Checks the ranges the formulas rely on. A deadzone of 1 or more would divide by zero (or below), and an
    /// expo outside [0, 1] makes `|x|^E` blow up at the center, so both are rejected rather than left to NaN.
    pub fn validate(&self) -> Result<(), InvalidInput> {
        let finite = |name: &str, value: f64| {
            if value.is_finite() {
                Ok(())
            } else {
                Err(InvalidInput(format!("{name} must be a finite number, got {value}")))
            }
        };
        let in_range = |name: &str, value: f64, max_inclusive: bool| {
            finite(name, value)?;
            let below_max = if max_inclusive { value <= 1.0 } else { value < 1.0 };
            if value >= 0.0 && below_max {
                Ok(())
            } else {
                let range = if max_inclusive { "[0, 1]" } else { "[0, 1)" };
                Err(InvalidInput(format!("{name} must be in {range}, got {value}")))
            }
        };
        let StickAxes { throttle, yaw, pitch, roll } = self.deadzone;
        for (axis, z) in [("throttle", throttle), ("yaw", yaw), ("pitch", pitch), ("roll", roll)] {
            in_range(&format!("deadzone[{axis}]"), z, false)?;
        }
        finite("max_thrust", self.max_thrust)?;
        for (axis, c, m, e) in [
            ("yaw", self.center_rate.yaw, self.max_rate.yaw, self.expo.yaw),
            ("pitch", self.center_rate.pitch, self.max_rate.pitch, self.expo.pitch),
            ("roll", self.center_rate.roll, self.max_rate.roll, self.expo.roll),
        ] {
            finite(&format!("center_rate[{axis}]"), c)?;
            finite(&format!("max_rate[{axis}]"), m)?;
            in_range(&format!("expo[{axis}]"), e, true)?;
        }
        finite("auto_level_strength", self.auto_level_strength)?;
        if self.auto_level_strength < 0.0 {
            return Err(InvalidInput(format!("auto_level_strength must be >= 0, got {}", self.auto_level_strength)));
        }
        finite("angle_limit", self.angle_limit)?;
        if self.angle_limit < 0.0 {
            return Err(InvalidInput(format!("angle_limit must be >= 0, got {}", self.angle_limit)));
        }
        Ok(())
    }
}

impl Default for StickSettings {
    /// The spec's defaults: Acro, throttle and yaw inverted, 10% deadzones, a centered throttle, 30 N, rates of
    /// 145°/s at center and 533°/s at full stick with expo 0.5, auto-level 20%, angle limit 60°.
    fn default() -> Self {
        Self {
            mode: FlightMode::Acro,
            invert: StickAxes { throttle: true, yaw: true, pitch: false, roll: false },
            deadzone: StickAxes::all(0.1),
            throttle_centered: true,
            max_thrust: 30.0,
            center_rate: RotationAxes::all(Self::DEFAULT_CENTER_RATE),
            max_rate: RotationAxes::all(Self::DEFAULT_MAX_RATE),
            expo: RotationAxes::all(0.5),
            auto_level_strength: 0.2,
            angle_limit: Self::DEFAULT_ANGLE_LIMIT,
        }
    }
}

/// Turns stick positions into physics commands: each axis is inverted, range-mapped (throttle only),
/// deadzoned, then shaped (throttle squared, rotations through [`actual_rate`]).
pub fn sticks_to_commands(sticks: &Sticks, settings: &StickSettings) -> Commands {
    // Throttle. Outside 3D mode it never pushes down: an RC radio's throttle rests at the bottom of its travel,
    // so it is mapped from [-1, 1] to [0, 1] first, and anything below zero is clipped.
    let mut throttle = if settings.invert.throttle { -sticks.throttle } else { sticks.throttle };
    if settings.mode != FlightMode::ThreeD {
        if !settings.throttle_centered {
            throttle = (throttle + 1.0) / 2.0;
        }
        throttle = throttle.clamp(0.0, 1.0);
    }
    let throttle = apply_deadzone(throttle, settings.deadzone.throttle);
    let thrust = sign(throttle) * settings.max_thrust * throttle * throttle;

    // Rotations keep their full -1..1 range: invert, deadzone, then the rate curve.
    let rate = |x: f64, invert: bool, deadzone: f64, c: f64, m: f64, e: f64| {
        let x = if invert { -x } else { x };
        actual_rate(apply_deadzone(x, deadzone), c, m, e)
    };
    let (c, m, e) = (&settings.center_rate, &settings.max_rate, &settings.expo);
    let dz = &settings.deadzone;
    let inv = &settings.invert;
    Commands {
        thrust,
        yaw_rate: rate(sticks.yaw, inv.yaw, dz.yaw, c.yaw, m.yaw, e.yaw),
        pitch_rate: rate(sticks.pitch, inv.pitch, dz.pitch, c.pitch, m.pitch, e.pitch),
        roll_rate: rate(sticks.roll, inv.roll, dz.roll, c.roll, m.roll, e.roll),
    }
}

/// The rate curve: stick position `x` in [-1, 1] to rad/s, with center rate `C`, max rate `M` and expo `E`:
///
/// ```text
/// shaped = |x|^E · (E·x⁵ + (1 − E)·x)
/// rate   = C·x + (M − C)·shaped
/// ```
///
/// Full stick gives exactly ±M, the slope at center is C, and expo bends the curve between them. It's close to
/// Betaflight's "Actual" rates but not identical (Betaflight multiplies by `|x|`, this by `|x|^E`); it's the
/// curve the add-on has always flown, so it's kept exactly. `M < C` is allowed (the curve flattens toward the
/// edges), and `0^0 = 1` when E = 0 (as `f64::powf` defines it).
pub fn actual_rate(x: f64, center_rate: f64, max_rate: f64, expo: f64) -> f64 {
    let shaped = x.abs().powf(expo) * (expo * x.powi(5) + (1.0 - expo) * x);
    center_rate * x + (max_rate - center_rate) * shaped
}

/// The physics params a flight mode implies: `(auto_level_strength, angle_limit)`.
///
/// Acro and 3D fly on rates alone; Horizon adds the pull toward level; Angle adds the hard angle limit too.
pub fn flight_mode_params(settings: &StickSettings) -> (f64, Option<f64>) {
    match settings.mode {
        FlightMode::Acro | FlightMode::ThreeD => (0.0, None),
        FlightMode::Horizon => (settings.auto_level_strength, None),
        FlightMode::Angle => (settings.auto_level_strength, Some(settings.angle_limit)),
    }
}

/// Rescales `|x|` so the deadzone's edge reads 0 and full stick still reads 1; inside the deadzone the result
/// is exactly 0 (and x = 0 stays 0, never NaN).
fn apply_deadzone(x: f64, deadzone: f64) -> f64 {
    if deadzone > 0.0 { sign(x) * ((x.abs() - deadzone) / (1.0 - deadzone)).clamp(0.0, 1.0) } else { x }
}

/// -1, 0 or 1. Unlike `f64::signum`, zero maps to zero, so a centered stick gives no thrust or rate.
fn sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        0.0
    }
}
