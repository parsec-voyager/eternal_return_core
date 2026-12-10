//! Eternal Return's flight for any host: a scene's settings made into the flight the core flies (scene), and the drone
//! flown by the controller's raw axes (drone). Godot's host and Blender's add-on (through the Python binding) both fly
//! by it, so a feature is written once (TODO.md section 9).

pub mod drone;
pub mod scene;

/// A point or a vector (f64; the map's or Blender's axes)
pub type V3 = [f64; 3];
