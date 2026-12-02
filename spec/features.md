# Flight features

What the Eternal Return add-on's flight features (flight.py's `FlightFeatures`) do to the drone, as the core does it
(`crates/core/src/features.rs`) for any host: the brake, auto scale, the scale and zoom controls, lens clip, stop at
surface, tidal lock, gravity, orbit, wrap, loop, and the HUD's readouts. The add-on is the reference: a host flies the
same as Blender, checked against flights recorded from it (`vectors/features/`, `spec/vectors.md`).

## What goes in and out

- **Pose** (the host's to keep): the drone camera's `position` (world or map units, f64), the drone's `orientation`
  (w, x, y, z, in the world's axes), the physics' `frame` (the add-on's Drone object's rotation: the physics flies in
  its axes; tidal lock and orbit turn it, so the velocity and the way auto leveling levels turn with the drone), and
  `scale` (world units a drone meter).
- **DroneState**: the physics' velocity (world axes, drone meters a second); its position and orientation are unused.
- **Controls**, each frame: the flight's commands (`spec/rates.md`), the scale, zoom, lens clip and brake controls as
  factors a second (1 at rest: `convert_control`, the add-on's `controls.convert_control`), and the orbit switch's
  position (0 to 1: `control_position`).
- **Settings**: the scene's (the add-on's `control_settings`, its physics, and its camera's rotation on the drone and
  tilt). The scale's limits and the loop are settings (see "A float64 host").
- **Surroundings**, the host's answers: `measure(p)`, the selected object from the camera at p (a `Target`: its
  origin, the nearest point of its surface if the host has one, whether it's always measured to its surface, its
  rotation, which selection it is), or nothing selected; `crossing(a, b)`, whether a move crosses its surface (the
  signed distances of a and b from it); `floor(p)`, how near any surface the drone may come (a float32 host's
  precision, selected or not).
- Out: the pose, the clip planes (`clip_start`, `clip_end`, world units), the readouts, and `shown()`, the pose to
  draw.

## Time

The features step in fixed `STEP`s of 0.01 s (the add-on's modal tick), whatever the host's frame rate; a frame's time
is capped at `MOST_FRAME` (0.1 s). The host draws `shown()`: the pose between the last two steps by how far the frame
got toward the next (positions in a straight line, the scale by the same share of its ratio, turns the shorter way).
A jump (a wrap, a loop, the host's own rescale) moves the pose a step ago with it, so nothing streaks across.

## One step, in the add-on's order

1. **Brake**: with no thrust and Auto Brake on, or the brake control held, the air thickens by (factor x 100) a second,
   up to `MAX_DRAG`; the scene's air again once it lets go.
2. **Physics** (`spec/physics.md`) in the frame's axes, gravity's pull as the last step left it (with nothing selected,
   down the frame's Z at its strength); the move is scaled into world units by the drone's scale. While orbiting
   (the switch on, something selected as of the last step) only the throttle flies: orbit turns the drone itself.
3. **The host's floor**: no nearer the surface than `floor` allows, the speed into it removed.
4. **Measure** the selected object. Nothing selected: the scale control (unbounded) and zoom (about the camera: the
   add-on's selection falls back to the drone camera), then lens clip, wrap about the world's origin (or the Pivot),
   and the readouts; nothing else.
5. **Stop at surface** (with auto scale): a step that crossed the surface auto scale measures to (the host's `crossing`
   with the Mesh setting or on a surface map; a plane with Split Axes on one axis) goes back to halfway to it, no
   nearer than half the lower bound (`default_clip_start` x scale).
6. **Tidal lock**: the drone turned about its camera by how much the way to its point (origin, or nearest point with
   its Mesh setting, along its Split Axes) changed since the last step; not across a selection change or more than
   `TIDAL_LOCK_MOST` (90 degrees).
7. Another selection: auto scale starts over. **Outside the scale's limits** (a click's config changed them): within
   them at once, looping if the scene loops, else held in place (the add-on's `fit_scale_range`).
8. **Wrap**, before measuring too: back within the ranges by whole ranges, a jump; the selected object measured again.
9. **Auto scale** (on): the drone's scale kept in step with its distance (to the origin, or the nearest point with its
   Mesh setting, along its Split Axes) since the selection; within the lower bound, shrunk until it's that far;
   nothing while zoom is held. With **Max Distance** (`auto_scale_max_distance`, 0 for none) both distances of a step
   are taken at most that far: past it the scale holds, back within it auto scale goes on from there. It's measured
   where the object was selected: loops, the scale limits' fit and the host's rescales carry it, as they carry the
   reference distance (zoom, which moves the drone, doesn't). With **From the Start** (`auto_scale_max_at_start`, the add-on's default) the cap is
   instead the distance auto scale first measured in the flight, carried the same way and kept when another object is
   selected: the drone grows no bigger than it started.
10. **Scale control**: about the camera; Bounded with auto scale, grown only until the distance is a lower bound away;
    what auto scale still owes scales with it.
11. **Zoom**: about the selected object's origin; the distance and auto scale's reference scale with it (measured
    again toward a surface).
12. A **loop** in 9-11 (the scale past its limits, the scene looping): the drone scaled by the loop factor's power that
    brings it within them, about auto scale's point, the clip planes with it, a jump; auto scale's reference scaled by
    the jump.
13. **Orbit** (the switch past 0): the sticks' turns this step (yaw, pitch, roll, as euler (pitch, -roll, -yaw) with the
    camera tilted past 45 degrees, else (pitch, yaw, -roll)) turn the drone about the selected object's origin, in the
    camera's, the object's or the world's axes.
14. **Lens clip**: the clip start moved by the control (Bounded: only toward a little short of the distance, never
    nearer than the lower bound; else the clip end with it).
15. **Wrap** again. Then what the next step reads: where it ended (stop at surface), the way tidal lock keeps,
    gravity's pull (its strength toward the origin, or the surface with its Mesh setting, along auto scale's Split
    Axes; negative pulls in).
16. **Readouts**, every `READ_STEPS` (0.1 s): Altitude (the distance auto scale measures, or the height over Z = 0 with
    nothing selected), Speed (the path flown, jumps left out), Scale (the drone's in the world's meters) and Scale
    Speed, as log10s; a world that goes deeper (a surface map's loop, the host's rescale) relabels its meters.

Composed quaternions are renormalized every step: a turn's rounding fed through the frame and the camera into the
next turn grew without bound.

## The host

- Draws `shown()`, sets its camera's clip planes after the frame's step, and moves its own world (a map's loop or
  recenter) with `rescale(s, offset)`.
- Picks: a click selects what the view points at (an object's `scaling_target` in its place), applying its scaling
  config (the add-on's `set_scaling_config`: only the keys it has); a click at nothing selects nothing; letting go
  with Auto Deselect selects nothing and applies the scene's `default_config`; a selection the scene pins stays.
  With Select Nearest (`select_nearest`), every 0.1 s the object whose surface is nearest the camera is selected as a
  click on it would be (its target, its config), once it's a tenth nearer than the selected one's surface; a pinned
  selection stays.
- Measures as the add-on does: the selected object's own surface with the Mesh settings; a surface map always to its
  surface, its origin the mesh's (a torus's center), the point below past float32's range.

## A float64 host

The add-on's scale limits (`min_scale`, `max_scale`) keep a float32 drone in range; a float64 host passes none (0 and
infinity) unless the scene loops, where the limits are where it loops and the scene is self-similar by the loop
factor. A surface map's loops are its world's (the host's), so the core's loop stays off there. Keep Drone at Origin
(float32) and the camera control (a VR viewer's scale) aren't the core's.
