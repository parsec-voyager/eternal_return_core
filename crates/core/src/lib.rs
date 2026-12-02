//! Eternal Return Core: the math behind Eternal Return that doesn't depend on Blender or any game engine.
//!
//! - [`physics`]: the drone's flight model as one pure [`physics::step`], in f64 (`spec/physics.md`).
//! - [`rates`]: raw stick positions to thrust and rotation rates (`spec/rates.md`).
//! - [`features`]: the drone's scaling features (brake, auto scale, scale, zoom, lens clip) on its pose, in fixed steps.
//!
//! The crate has no dependencies and no host types, so the Python binding (for Blender) and a later Godot
//! binding wrap the same code. Bindings call the `validate` methods before stepping, because a panic must never
//! cross an FFI boundary into the host application.

#![forbid(unsafe_code)]

pub mod features;
pub mod physics;
pub mod rates;

pub use physics::{Commands, DroneParams, DroneState, Quat, Vec3, euler_xyz, quat_from_euler_xyz, step};
pub use rates::{
    FlightMode, RotationAxes, StickAxes, StickSettings, Sticks, actual_rate, flight_mode_params, sticks_to_commands,
};

/// A setting outside the range the spec allows, reported by the `validate` methods.
///
/// The math itself never panics on bad numbers (it just produces NaN or infinity), but a host wants to know
/// *why* a flight went wrong, so bindings turn this into the host's own error (a Python `ValueError`, say).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidInput(pub String);

impl std::fmt::Display for InvalidInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for InvalidInput {}
