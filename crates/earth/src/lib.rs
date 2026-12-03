//! Eternal Return's Earth: OGC 3D Tiles (for Earth, Google's Photorealistic 3D Tiles) streamed, selected for a view
//! and measured for the flight, the add-on's tiles3d.py and its sphere maps' flight over tiles, for a host in float64:
//! tiles stay where they are (ECEF meters), up is the ellipsoid's normal and heights are over the ellipsoid.
//!
//! - geo: WGS84 and small vector arithmetic.
//! - records: a tileset's JSON flattened, its links resolved.
//! - content: a tile's model (glb) and texture (JPEG) decoded.
//! - loader: the threads that fetch and decode.
//! - ground: a tile's triangles, searched straight down and for their nearest point.
//! - tileset: the tree, what a view draws of it (the selection), what's loaded and dropped, the ground.
//! - flight: the ground's height, the valley level auto scale measures over, the floor that holds the drone off.
//! - synthetic: a small tileset written to a folder, for tests.

pub mod content;
pub mod flight;
pub mod geo;
pub mod ground;
pub mod loader;
pub mod records;
pub mod synthetic;
pub mod tileset;
