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


mod py_convert;
mod py_flight;
mod py_shapes;
mod py_levels;
mod py_smooth;
mod py_pieces;
mod py_surface;
mod py_floor;
mod py_features;
mod py_drone;

use py_convert::*;
use py_flight::*;
use py_shapes::*;
use py_levels::*;
use py_smooth::*;
use py_pieces::*;
use py_surface::*;
use py_floor::*;
use py_features::*;
use py_drone::*;

/// The Eternal Return Core's compiled engine: drone physics and stick rates in f64.
#[pymodule]
mod _native {
    #[pymodule_export]
    use super::{
        PyCommands, PyDrone, PyDroneParams, PyDroneState, PyFeatures, PyScene, PyStickSettings, PySticks, actual_rate, euler_xyz, flight_mode_params,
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
