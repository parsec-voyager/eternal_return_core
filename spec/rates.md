# Rates: sticks to commands

Turns raw stick positions into the physics [commands](physics.md): thrust in newtons and rotation rates in rad/s.
It must reproduce `vectors/rates/rates.json` (see [vectors.md](vectors.md)).

```
sticks_to_commands(sticks, settings) -> commands
flight_mode_params(settings) -> (auto_level_strength, angle_limit)   # feeds the physics params
```

## Input

`sticks`: `throttle, yaw, pitch, roll`, each a raw normalized stick position in [−1, 1], as the controller reports
it (already mapped to axes by the host; mapping SDL axes to sticks is not part of this module).

## Settings

| field | meaning | default |
|---|---|---|
| `mode` | `ACRO`, `3D`, `HORIZON` or `ANGLE` | `ACRO` |
| `invert` | per axis (throttle, yaw, pitch, roll): flip the sign | throttle and yaw true, pitch and roll false |
| `deadzone` | per axis, fraction 0..1 | 0.1 each |
| `throttle_centered` | the throttle stick rests at its center (gamepads) instead of its bottom (RC radios) | true |
| `max_thrust` | newtons at full throttle | 30 |
| `center_rate` | per rotation axis (yaw, pitch, roll): rad/s, the rate's slope at the stick center | 145°/s each |
| `max_rate` | per rotation axis: rad/s at full stick | 533°/s each |
| `expo` | per rotation axis: 0..1 | 0.5 each |
| `auto_level_strength` | fraction 0..1 (UI percent / 100) | 0.2 |
| `angle_limit` | radians | 60° |

## Per axis

For each axis with raw position `x`, in this order:

1. **Invert.** If the axis is inverted, `x = −x`.
2. **Throttle range** (throttle only, and not in `3D` mode). If not `throttle_centered`, map [−1, 1] to [0, 1]:
   `x = (x + 1) / 2`. Then clamp x to [0, 1], so throttle never pushes down. In `3D` mode the throttle keeps its
   full −1..1 range: below center is reverse thrust.
3. **Deadzone** `z` (if `z > 0`): `x = sign(x) · clamp((|x| − z) / (1 − z), 0, 1)`. A stick inside the deadzone
   gives exactly 0 (with x = 0 keep 0, never NaN). `z` must be below 1: a deadzone covering the whole stick is
   rejected as invalid settings. Rotation axes aren't clamped, so a stick reported past ±1 with no deadzone passes
   through to the rate curve as it is.
4. **Output.**
   - Throttle: `thrust = sign(x) · max_thrust · x²`.
   - Yaw, pitch, roll: the rate curve below.

## Rate curve

With center rate `C`, max rate `M` and expo `E`, for `x` in [−1, 1]:

```
shaped = |x|^E · (E · x⁵ + (1 − E) · x)
rate   = C · x + (M − C) · shaped
```

So at full stick the rate is exactly ±M, and expo bends the curve between the center and the edges. For E > 0 the
slope at the center is C (approached as x^E, so only very close to 0); at E = 0 the curve is the straight line M · x.
This is the curve the add-on has always flown; it's close to Betaflight's "Actual" rates but not identical
(Betaflight multiplies by `|x|`, this by `|x|^E`), so keep it exactly as written. `M < C` is allowed and just makes
the curve flatten toward the edges. `0^0 = 1` when E = 0.

## Flight modes in the physics

`flight_mode_params(settings)`:
- `ACRO`, `3D`: auto-level 0, no angle limit.
- `HORIZON`: auto-level `auto_level_strength`, no angle limit.
- `ANGLE`: auto-level `auto_level_strength`, angle limit `angle_limit`.
