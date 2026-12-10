//! The Godot host's side of the drone (eternal_return_flight::drone: the drone as the core flies it, shared with
//! Blender's add-on): Godot's axes and Basis, its clock for the readouts, the HUD's dictionary, and the gdext class.

pub use eternal_return_flight::drone::*;
use crate::map::Flight;
use eternal_return_core::rates::FlightMode;
use eternal_return_engine::chart::V3;
use godot::prelude::*;

/// What the Godot host adds to the drone: its camera as a Basis in Godot's axes, and the readouts with Godot's clock
pub trait GodotDrone {
    fn camera_basis(&self, flight: Option<&Flight>) -> Basis;
    fn readouts(&self, flight: &Flight) -> String;
    fn readouts_over(&self, flight: &Flight, altitude: Option<f64>) -> String;
}

impl GodotDrone for Drone {
    /// The camera's rotation (shown) in Godot's axes: the drone's, then the camera's own on it
    fn camera_basis(&self, flight: Option<&Flight>) -> Basis {
        let r = self.camera_rotation(flight);
        let column = |j: usize| godot_axes([r[0][j], r[1][j], r[2][j]]);
        Basis::from_cols(column(0), column(1), column(2))
    }

    fn readouts(&self, flight: &Flight) -> String {
        self.readouts_with(flight, &clock)
    }

    fn readouts_over(&self, flight: &Flight, altitude: Option<f64>) -> String {
        self.readouts_over_with(flight, altitude, &clock)
    }
}

/// A vector of the map's or Blender's axes (z up) in Godot's (y up): (x, z, -y)
pub fn godot_axes(v: V3) -> Vector3 {
    Vector3::new(v[0] as f32, v[2] as f32, -v[1] as f32)
}

/// A vector of Godot's axes in the map's or Blender's: (x, -z, y)
pub fn map_axes(v: Vector3) -> V3 {
    [v.x as f64, -v.z as f64, v.y as f64]
}


/// The keyboard's overrides as the fly script hands them (a control's name to its effect)
pub fn overrides(keys: &godot::prelude::VarDictionary) -> std::collections::BTreeMap<String, f64> {
    use godot::prelude::GString;
    keys.iter_shared()
        .filter_map(|(k, v)| Some((k.try_to::<GString>().ok()?.to_string(), v.try_to::<f64>().ok()?)))
        .collect()
}


/// This machine's date and time, local, as YYYY-MM-DD Www HH:MM:SS, the day of the week (Wed) between the date and the
/// time (Godot's Time: the system's clock and zone; its weekday counts from Sunday = 0)
fn clock() -> String {
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let now = godot::classes::Time::singleton().get_datetime_dict_from_system_ex().utc(false).done();
    let part = |key: &str| now.get(key).and_then(|v| v.try_to::<i64>().ok()).unwrap_or(0);
    format!(
        "{:04}-{:02}-{:02} {} {:02}:{:02}:{:02}",
        part("year"),
        part("month"),
        part("day"),
        DAYS[part("weekday").rem_euclid(7) as usize],
        part("hour"),
        part("minute"),
        part("second")
    )
}


/// The HUD's settings for main.gd's hud.gd: its switches, the velocity marker's, and each gimbal axis's (0-3)
/// deadzone band (the stick positions the deadzone of the control on that axis takes in, low to high, NaN for none:
/// the add-on's hud.deadzone_band())
pub fn hud_dictionary(flight: &Flight, features: &crate::map::Features, drone: &Drone) -> godot::prelude::VarDictionary {
    use godot::prelude::{Array, ToGodot, Variant, Vector2};
    let mut out = godot::prelude::VarDictionary::new();
    let h = flight.hud;
    out.set("ring", h.ring);
    out.set("crosshairs", h.crosshairs);
    out.set("gimbals", h.gimbals);
    out.set("gimbal_values", h.gimbal_values);
    out.set("deadzones", h.deadzones);
    out.set("translucent", h.translucent);
    out.set("orbit_pivot", h.orbit_pivot);
    out.set("velocity", features.velocity);
    let mut bands: Array<Variant> = Array::new();
    for axis in 0..4 {
        let band = deadzone_band(flight, axis).unwrap_or((f64::NAN, f64::NAN));
        bands.push(&Vector2::new(band.0 as f32, band.1 as f32).to_variant());
    }
    out.set("bands", &bands);
    // Orbit's pivot from the camera (Godot's axes, world units; zero with orbit off or nothing selected): held within
    // FAR, the way to it kept
    let pivot = drone.pivot_from_camera().map_or(godot::prelude::Vector3::ZERO, |v| {
        let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let k = if length > FAR { FAR / length } else { 1.0 };
        godot_axes([k * v[0], k * v[1], k * v[2]])
    });
    out.set("pivot", pivot);
    out
}

/// The deadzone band of the control on controller axis `axis` (the add-on's hud.deadzone_band()): about the center,
/// or for a one-way control on its whole stick (a throttle not centered, outside 3D) at its resting end
fn deadzone_band(flight: &Flight, axis: i64) -> Option<(f64, f64)> {
    let s = &flight.settings;
    let three_d = s.mode == FlightMode::ThreeD;
    let sticks = [
        (flight.axes[0], s.deadzone.throttle, s.invert.throttle, !s.throttle_centered && !three_d),
        (flight.axes[1], s.deadzone.yaw, s.invert.yaw, false),
        (flight.axes[2], s.deadzone.pitch, s.invert.pitch, false),
        (flight.axes[3], s.deadzone.roll, s.invert.roll, false),
    ];
    // The add-on's order of controls: the sticks, then the rest (the click among them)
    let found = sticks
        .iter()
        .find(|(a, ..)| *a == Some(axis))
        .map(|&(_, d, i, w)| (d, i, w))
        .or_else(|| {
            flight
                .controls
                .iter()
                .find(|(_, c)| c.axis == Some(axis))
                .map(|(_, c)| (c.deadzone, c.invert, c.one_way && !c.centered))
        })
        .or_else(|| {
            (flight.click == Some(axis)).then_some((flight.click_deadzone, flight.click_invert, !flight.click_centered))
        });
    let (deadzone, invert, whole_stick) = found?;
    let deadzone = deadzone.min(1.0);
    if deadzone <= 0.0 {
        return None;
    }
    if whole_stick {
        let edge = 2.0 * deadzone - 1.0;
        return Some(if invert { (-edge, 1.0) } else { (-1.0, edge) });
    }
    Some((-deadzone, deadzone))
}


/// For link.gd: `ErFlight.blend(a, b, t)`
#[derive(GodotClass)]
#[class(base = Object, no_init)]
pub struct ErFlight {}

#[godot_api]
impl ErFlight {
    /// blend_states(): the flight state a share t of the way from a to b
    #[func]
    fn blend(a: GString, b: GString, t: f64) -> GString {
        GString::from(blend_states(&a.to_string(), &b.to_string(), t.max(0.0)).as_str())
    }
}
