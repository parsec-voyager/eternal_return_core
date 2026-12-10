//! The host's hold on the scale's limits (scene::Live::set_hold_limits()): a float32 host's drone (Blender's) is held
//! within the scene's limits where the scene doesn't loop at them, as the add-on's own flight holds it; a float64
//! host's (Godot's, the default) is held only where the scene loops; a surface map's never, its loops being the host's.

use eternal_return_core::features::Target;
use eternal_return_flight::drone::Drone;
use eternal_return_flight::scene::{Live, configs};
use serde_json::Value;

/// The monkey map's scene (vectors/flight: its export, limits 0.125 to 1, scale factor 6 a second) with its loop off
fn scene() -> (Value, Value) {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../vectors/flight/scene_monkey_smooth.json");
    let mut data: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    data["scene"]["control_settings"]["loop"] = Value::Bool(false);
    (data["scene"].clone(), data["rig"].clone())
}

/// The drone's scale after the scale control is held down (the keyboard's override, full stick) for a minute at 60
/// frames a second with nothing selected, from scale 1
fn scaled_down(live: &Live) -> f64 {
    let flight = live.flight.as_ref().unwrap();
    let mut drone = Drone::new(Some(flight), [0.0, 0.0, 10.0], 1.0);
    let keys = |name: &str| (name == "scale").then_some(-1.0);
    let mut nothing = |_: [f64; 3]| -> Option<Target> { None };
    for _ in 0..3600 {
        drone.frame(flight, &flight.features, &[], &keys, 1.0 / 60.0, &mut nothing);
    }
    drone.pose.scale
}

#[test]
fn a_float32_host_holds_the_limits_without_a_loop() {
    let (settings, rig) = scene();
    let min_scale = settings["control_settings"]["min_scale"].as_f64().unwrap();
    // Held: at min_scale after a minute's scaling down, as the add-on's own flight holds it
    let mut live = Live::new(Some(settings.clone()), rig.clone(), configs(None), false);
    live.set_hold_limits(true);
    assert!(live.holds_limits() && live.flight.as_ref().unwrap().features.hold_limits);
    let held = scaled_down(&live);
    assert!((held / min_scale - 1.0).abs() < 1e-9, "held at min_scale {min_scale}: {held}");
    // Kept through a config's change and a setting's (the flight made again)
    live.apply_config(&serde_json::json!({"auto_scale": false}));
    live.set("control_settings", "auto_scale", Value::Bool(true)).unwrap();
    assert!(live.flight.as_ref().unwrap().features.hold_limits);
    // Not held (a float64 host's, as today): far below it
    let free = Live::new(Some(settings.clone()), rig.clone(), configs(None), false);
    assert!(!free.holds_limits() && !free.flight.as_ref().unwrap().features.hold_limits);
    let below = scaled_down(&free);
    assert!(below < min_scale * 1e-20, "unheld, it shrinks on: {below}");
    // Nor on a surface map, whose loops at the limits are the host's: held there, the drone would never pass them
    let mut surface = Live::new(Some(settings), rig, configs(None), true);
    surface.set_hold_limits(true);
    assert!(!surface.flight.as_ref().unwrap().features.hold_limits);
    assert!(scaled_down(&surface) < min_scale * 1e-20);
}
