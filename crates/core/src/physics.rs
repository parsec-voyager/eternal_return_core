//! The drone's flight model (`spec/physics.md`): one pure `step(state, commands, params, dt) -> state`.
//!
//! Everything lives in the **simulation frame**, the drone's own world before the host maps it into the scene
//! (in Blender, the space of the `Drone` object, which the add-on scales, turns and moves). Thrust, gravity and
//! drag all act in this frame, which is why the drone handles the same at any scale.
//!
//! The drone's local axes: +Z is up (thrust pushes along it); pitch turns about local X, roll about local Y and
//! yaw about local Z. Quaternions are (w, x, y, z) and map the drone's local axes into the frame.

use crate::InvalidInput;

/// A vector in the simulation frame (meters, m/s, m/s², …).
pub type Vec3 = [f64; 3];

/// A rotation as a quaternion ordered (w, x, y, z), unit length, mapping the drone's local axes into the frame.
pub type Quat = [f64; 4];

/// A 3x3 matrix indexed `m[row][column]`, acting on column vectors.
pub type Mat3 = [[f64; 3]; 3];

/// Where the drone is, how fast it's moving and which way it faces, all in the simulation frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DroneState {
    /// The drone's origin, meters.
    pub position: Vec3,
    /// Meters per second.
    pub velocity: Vec3,
    /// Maps the drone's local axes into the frame.
    pub orientation: Quat,
}

impl Default for DroneState {
    /// At rest at the origin, local axes aligned with the frame's.
    fn default() -> Self {
        Self { position: [0.0; 3], velocity: [0.0; 3], orientation: [1.0, 0.0, 0.0, 0.0] }
    }
}

/// What the pilot (through the rates module) asks of the drone for one step.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Commands {
    /// Newtons along the drone's local +Z. Negative is allowed: 3D mode pushes down.
    pub thrust: f64,
    /// rad/s about local X.
    pub pitch_rate: f64,
    /// rad/s about local Y.
    pub roll_rate: f64,
    /// rad/s about local Z.
    pub yaw_rate: f64,
}

/// The drone's physical constants and the flight mode's self-leveling, as the physics sees them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DroneParams {
    /// Kilograms, > 0.
    pub mass: f64,
    /// Acceleration in the frame, m/s². A vector rather than a height axis, because the add-on points gravity at
    /// the selected object ("gravity toward selected"), worked out in the frame every tick.
    pub gravity: Vec3,
    /// Dimensionless.
    pub drag_coefficient: f64,
    /// kg/m³; 0 turns drag off.
    pub air_density: f64,
    /// m².
    pub reference_area: f64,
    /// An optional floor plane z = ground_z in the frame.
    pub ground_z: Option<f64>,
    /// 0 = off; Horizon and Angle modes use 0..1 (the UI's percent / 100).
    pub auto_level_strength: f64,
    /// An optional maximum pitch and roll angle in radians (Angle mode).
    pub angle_limit: Option<f64>,
}

impl Default for DroneParams {
    /// The spec's defaults: a 0.5 kg drone in Earth gravity and sea-level air, no ground, no self-leveling.
    fn default() -> Self {
        Self {
            mass: 0.5,
            gravity: [0.0, 0.0, -9.81],
            drag_coefficient: 0.8,
            air_density: 1.225,
            reference_area: 0.04,
            ground_z: None,
            auto_level_strength: 0.0,
            angle_limit: None,
        }
    }
}

impl DroneParams {
    /// Checks the ranges the spec relies on: a positive mass (thrust and drag divide by it), non-negative drag
    /// terms (a negative one could reverse the velocity, which drag must never do), finite numbers everywhere.
    pub fn validate(&self) -> Result<(), InvalidInput> {
        let finite = |name: &str, value: f64| {
            if value.is_finite() {
                Ok(())
            } else {
                Err(InvalidInput(format!("{name} must be a finite number, got {value}")))
            }
        };
        let non_negative = |name: &str, value: f64| {
            finite(name, value)?;
            if value >= 0.0 { Ok(()) } else { Err(InvalidInput(format!("{name} must be >= 0, got {value}"))) }
        };
        finite("mass", self.mass)?;
        if self.mass <= 0.0 {
            return Err(InvalidInput(format!("mass must be > 0, got {}", self.mass)));
        }
        for g in self.gravity {
            finite("gravity", g)?;
        }
        non_negative("drag_coefficient", self.drag_coefficient)?;
        non_negative("air_density", self.air_density)?;
        non_negative("reference_area", self.reference_area)?;
        if let Some(ground_z) = self.ground_z {
            finite("ground_z", ground_z)?;
        }
        non_negative("auto_level_strength", self.auto_level_strength)?;
        if let Some(angle_limit) = self.angle_limit {
            non_negative("angle_limit", angle_limit)?;
        }
        Ok(())
    }
}

/// Advances the drone by `dt` seconds (`dt >= 0`), following the seven steps of the spec in order.
///
/// The orientation at the *start* of the step is used for the Euler reading, the angle limit and the thrust
/// direction; this step's rotation is applied last. Bad numbers never panic, they propagate as NaN, so a host
/// should call [`DroneParams::validate`] once when the params change.
pub fn step(state: &DroneState, commands: &Commands, params: &DroneParams, dt: f64) -> DroneState {
    let r = rotation_matrix(state.orientation);
    let mut v = state.velocity;

    // 1. Gravity.
    v = add(v, scale(params.gravity, dt));

    // 2. Rotation for this step, as XYZ Euler angles applied in local space at the end (step 7).
    let mut rates = [commands.pitch_rate, commands.roll_rate, commands.yaw_rate];
    // The Euler reading is shared by auto-level and the angle limit; read it once, only if either needs it.
    let needs_euler = params.auto_level_strength > 0.0 || params.angle_limit.is_some();
    let e = if needs_euler { matrix_to_euler_xyz(&r) } else { [0.0; 3] };
    if params.auto_level_strength > 0.0 {
        // Pull pitch and roll back toward level, proportionally to how far off they are. Yaw is never leveled:
        // there is no "level" heading.
        rates[0] -= 10.0 * params.auto_level_strength * e[0];
        rates[1] -= 10.0 * params.auto_level_strength * e[1];
    }
    let mut d = scale(rates, dt);
    if let Some(limit) = params.angle_limit {
        // Add this step's turn to the current angle as if Euler angles were independent, and trim the turn so
        // the sum lands exactly on ±limit. It's an approximation, and intended: it's how the add-on has always
        // flown. Pitch and roll are limited symmetrically.
        for axis in 0..2 {
            let n = e[axis] + d[axis];
            if n.abs() > limit {
                d[axis] -= sign(n) * (n.abs() - limit);
            }
        }
    }

    // 3. Thrust along local +Z, turned by the orientation from the start of the step.
    let local_push = [0.0, 0.0, commands.thrust / params.mass * dt];
    v = add(v, mat_mul_vec(&r, local_push));

    // 4. Drag: quadratic, solved implicitly so that even a huge dt only shrinks the speed toward zero and never
    // reverses the velocity.
    v = apply_drag(v, params, dt);

    // 5. Move with the velocity after drag (semi-implicit Euler).
    let mut p = add(state.position, scale(v, dt));

    // 6. Ground: stop sinking through the floor, but keep x and y so the drone slides.
    if let Some(ground_z) = params.ground_z
        && p[2] < ground_z
    {
        p[2] = ground_z;
        v[2] = v[2].max(0.0);
    }

    // 7. Turn. Post-multiplying applies the turn in the drone's local axes.
    let q = normalize_quat(quat_multiply(state.orientation, quat_from_euler_xyz(d)));

    DroneState { position: p, velocity: v, orientation: q }
}

/// Step 4 of [`step`] on its own: quadratic drag, integrated implicitly.
///
/// With speed `u` and deceleration `a = ½·Cd·ρ·A·u²/m`, the new velocity is `v·u/(u + a·dt)`. The factor lies in
/// (0, 1] for any `dt >= 0`, so drag only ever shortens v, never flips it. A drone at rest stays at rest.
pub fn apply_drag(v: Vec3, params: &DroneParams, dt: f64) -> Vec3 {
    let u = norm(v);
    if u > 0.0 {
        let a = 0.5 * params.drag_coefficient * params.air_density * params.reference_area * u * u / params.mass;
        scale(v, u / (u + a * dt))
    } else {
        v
    }
}

/// Reads an orientation as XYZ Euler angles `(ex, ey, ez)`, meaning `R = Rz(ez)·Ry(ey)·Rx(ex)`.
///
/// Auto-level and the angle limit act on these angles, so the choice between the two valid answers (and the
/// gimbal-lock fallback) follows the spec exactly: it changes how the drone flies.
pub fn euler_xyz(q: Quat) -> Vec3 {
    matrix_to_euler_xyz(&rotation_matrix(q))
}

/// The quaternion of XYZ Euler angles `d`: `qz(dz) ⊗ qy(dy) ⊗ qx(dx)`, so X turns first, then Y, then Z
/// (in the fixed frame), the inverse of [`euler_xyz`].
pub fn quat_from_euler_xyz(d: Vec3) -> Quat {
    let (sx, cx) = (0.5 * d[0]).sin_cos();
    let (sy, cy) = (0.5 * d[1]).sin_cos();
    let (sz, cz) = (0.5 * d[2]).sin_cos();
    let qx = [cx, sx, 0.0, 0.0];
    let qy = [cy, 0.0, sy, 0.0];
    let qz = [cz, 0.0, 0.0, sz];
    quat_multiply(quat_multiply(qz, qy), qx)
}

/// The Hamilton product `a ⊗ b`: rotate by `b` first, then by `a`.
pub fn quat_multiply(a: Quat, b: Quat) -> Quat {
    let [aw, ax, ay, az] = a;
    let [bw, bx, by, bz] = b;
    [
        aw * bw - ax * bx - ay * by - az * bz,
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
    ]
}

/// The rotation matrix (local to frame, `m[row][column]`) of the rotation `q` represents.
///
/// Scaling by `2/|q|²` instead of 2 makes this the matrix of `q/|q|`, so an input that has drifted slightly off
/// unit length (a float32 recording, say) still gives a pure rotation.
pub fn rotation_matrix(q: Quat) -> Mat3 {
    let [w, x, y, z] = q;
    let s = 2.0 / (w * w + x * x + y * y + z * z);
    [
        [1.0 - s * (y * y + z * z), s * (x * y - w * z), s * (x * z + w * y)],
        [s * (x * y + w * z), 1.0 - s * (x * x + z * z), s * (y * z - w * x)],
        [s * (x * z - w * y), s * (y * z + w * x), 1.0 - s * (x * x + y * y)],
    ]
}

/// The spec's Euler extraction from a rotation matrix `m` (`m[row][column]`).
fn matrix_to_euler_xyz(m: &Mat3) -> Vec3 {
    // Below this, cos(ey) is too small to tell ex and ez apart (gimbal lock); the threshold is the spec's
    // 16 float32 epsilons.
    const GIMBAL_LOCK: f64 = 16.0 * f32::EPSILON as f64;
    let cy = m[0][0].hypot(m[1][0]);
    if cy > GIMBAL_LOCK {
        let e1 = [m[2][1].atan2(m[2][2]), (-m[2][0]).atan2(cy), m[1][0].atan2(m[0][0])];
        let e2 = [(-m[2][1]).atan2(-m[2][2]), (-m[2][0]).atan2(-cy), (-m[1][0]).atan2(-m[0][0])];
        // Both describe the same rotation; prefer the smaller angles.
        let size = |e: Vec3| e[0].abs() + e[1].abs() + e[2].abs();
        if size(e1) > size(e2) { e2 } else { e1 }
    } else {
        [(-m[1][2]).atan2(m[1][1]), (-m[2][0]).atan2(cy), 0.0]
    }
}

/// `q / |q|`.
fn normalize_quat(q: Quat) -> Quat {
    let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    [q[0] / n, q[1] / n, q[2] / n, q[3] / n]
}

/// -1, 0 or 1. Unlike `f64::signum`, zero maps to zero.
fn sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        0.0
    }
}

fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: Vec3, s: f64) -> Vec3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn norm(a: Vec3) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

fn mat_mul_vec(m: &Mat3, v: Vec3) -> Vec3 {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}
