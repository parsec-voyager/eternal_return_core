//! Eternal Return's endless-map engine: what a map shows at the drone's scale, worked out as plain arrays for a host
//! (Blender, Godot) to draw.
//!
//! - [`tiling`]: convex polygons kept as padded corner arrays, and cut near the camera for depth precision.
//!
//! Nothing here panics on bad numbers (NaN and infinity flow through as they would in the math), and the shapes of
//! the arrays are checked by the functions that take them, because a panic must never cross into the host.

#![forbid(unsafe_code)]

pub mod tiling;
