# Drone physics

The flight model of the drone, as one pure function:

```
step(state, commands, params, dt) -> state
```

It must reproduce the reference flights in `vectors/physics/` (see [vectors.md](vectors.md)), which were measured
from the Eternal Return add-on's current physics. Everything here is in float64.

## Frame and units

Everything is in the **simulation frame**: the drone's own world, before the host maps it into the scene. In
Blender that's the space of the `Drone` object, whose transform the add-on scales, turns and moves (scale, zoom,
orbit, Keep Drone at Origin). The core never sees that transform. Because thrust, gravity and drag all live in this
frame, the drone handles the same at any scale.

- Lengths in meters, time in seconds, mass in kilograms, force in newtons, angles in radians.
- Right-handed axes. Before any rotation the drone's local axes are the frame's axes.
  - Local **Z** is the drone's up: thrust pushes along it.
  - **Pitch** turns about local X, **roll** about local Y, **yaw** about local Z.

## Types

- `Vec3 = [f64; 3]`
- `Quat = [f64; 4]`, ordered **(w, x, y, z)**, unit length, mapping the drone's local axes into the frame.

**State**
- `position: Vec3`: the drone's origin in the frame.
- `velocity: Vec3`: in the frame, m/s.
- `orientation: Quat`

**Commands** (the output of the rates module, see [rates.md](rates.md))
- `thrust: f64`: newtons along local +Z. Negative is allowed (3D mode pushes down).
- `pitch_rate`, `roll_rate`, `yaw_rate: f64`: rad/s about local X, Y, Z.

**Params**
| field | meaning | default |
|---|---|---|
| `mass` | kg, > 0 | 0.5 |
| `gravity` | acceleration vector in the frame, m/s² | (0, 0, −9.81) |
| `drag_coefficient` | dimensionless | 0.8 |
| `air_density` | kg/m³ (0 turns drag off) | 1.225 |
| `reference_area` | m² | 0.04 |
| `ground_z` | optional: a floor plane z = ground_z in the frame | none |
| `auto_level_strength` | 0 = off; Horizon and Angle modes use 0..1 (the UI's percent / 100) | 0 |
| `angle_limit` | optional: max pitch and roll angle in radians (Angle mode) | none |

Gravity is a vector, not just a height axis: the add-on points it at the selected object ("gravity toward
selected"), worked out in the frame every tick.

## Euler angles of an orientation

Auto-level and the angle limit read the drone's current orientation as XYZ Euler angles `e = (ex, ey, ez)`, meaning
the rotation matrix is `R = Rz(ez) · Ry(ey) · Rx(ex)` (column vectors, R maps local to frame). These must be
extracted exactly as follows, because the choice between the two valid answers changes the flight:

Let `m = R` (row, column indices), `cy = hypot(m[0][0], m[1][0])`.

- If `cy > 16 × 2⁻²³` (about 1.9e-6):
  - `e1 = (atan2(m[2][1], m[2][2]), atan2(−m[2][0], cy), atan2(m[1][0], m[0][0]))`
  - `e2 = (atan2(−m[2][1], −m[2][2]), atan2(−m[2][0], −cy), atan2(−m[1][0], −m[0][0]))`
  - Use `e2` if `|e1x|+|e1y|+|e1z| > |e2x|+|e2y|+|e2z|`, else `e1`.
- Otherwise (gimbal lock): `e = (atan2(−m[1][2], m[1][1]), atan2(−m[2][0], cy), 0)`.

The inverse, a quaternion from XYZ Euler angles `d`, is `q = qz(dz) ⊗ qy(dy) ⊗ qx(dx)`, where `qa(θ)` is the rotation
by θ about axis a.

## One step

Given `state (p, v, q)`, `commands`, `params`, `dt ≥ 0`, with `R = rotation matrix of q` (the orientation at the
**start** of the step), do these in order:

1. **Gravity.** `v += gravity · dt`
2. **Rotation for this step.** Rates `r = (pitch_rate, roll_rate, yaw_rate)`.
   - If `auto_level_strength > 0`: read `e` from `q` (above), then
     `r.x −= 10 · auto_level_strength · ex` and `r.y −= 10 · auto_level_strength · ey`. Yaw is never leveled.
   - The step's rotation is `d = r · dt` (XYZ Euler angles, applied in local space in step 7).
   - If `angle_limit` is set (call it L), for each of x and y separately: `n = e_axis + d_axis`. If `|n| > L`, then
     `d_axis −= sign(n) · (|n| − L)`, so the summed angle lands exactly on ±L. This is an approximation (it adds
     Euler angles as if they were independent), and that's intended: it's how the add-on has always flown. **Pitch
     and roll are limited symmetrically.** (In the add-on's current rig a stray Clamp switch on one node limits
     roll in one direction only; that's a bug, and the reference flights were recorded without it.)
     `e` here is the same reading as for auto-level (read it once, even if auto-level is off).
3. **Thrust.** `v += R · (0, 0, thrust / mass · dt)`. This uses the orientation from the start of the step, before
   this step's rotation.
4. **Drag** (quadratic, implicit, never reverses the velocity). `u = |v|`. If `u > 0`:
   `a = 0.5 · drag_coefficient · air_density · reference_area · u² / mass` (deceleration, m/s²), then
   `v ← v · u / (u + a · dt)`. If `u = 0`, v stays zero.
5. **Move.** `p += v · dt`, using the velocity after drag.
6. **Ground.** If `ground_z` is set and `p.z < ground_z`: `p.z = ground_z` and `v.z = max(v.z, 0)`. The x and y
   components are untouched (the drone slides).
7. **Turn.** `q ← q ⊗ q_from_euler_xyz(d)`, then renormalize `q`. Post-multiplying means the turn is in the drone's
   local axes.

Return the new `(p, v, q)`.

## Properties to test besides the vectors

- `dt = 0` returns the input state unchanged (up to renormalization), as long as the drone is inside the angle
  limit and above the ground. Past either one, the step's rules still pull it back to the limit or the ground: that
  correction doesn't scale with dt.
- With `air_density = 0`, no rotation and no ground, the motion is exact constant-acceleration (semi-implicit
  Euler): after n steps from rest, `v = n·dt·(g + thrust/mass along local Z)`.
- Terminal speed in free fall: call `vt = sqrt(2 · mass · |g| / (air_density · drag_coefficient · reference_area))`
  (about 15.8 m/s with the defaults). The speed never exceeds it. Since gravity is added before drag, it settles at
  the u solving `u · (u + |g| · dt) = vt²`, slightly below vt (about 0.08 m/s at 1/60 s), and reaches vt only as dt
  goes to 0.
- Drag never flips the direction of v, even with huge dt.
- Euler extraction followed by `q_from_euler_xyz` reproduces the same rotation to float64 precision, and near gimbal
  lock (inside the fallback band, where ez is set to 0) to about 2.5e-6 rad.
- A rotation of the whole problem (gravity, initial state) about the frame's origin rotates the result, as long as
  auto-level, angle limit and ground are off (those three depend on the frame's axes on purpose).
