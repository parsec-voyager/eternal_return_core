# Golden test vectors

Recorded from the Eternal Return add-on's current behavior by `tools/record_reference_flights.py` and
`tools/record_reference_rates.py` (they drive the add-on from outside; they contain none of its code). Both the Rust
core and the Python reference must pass all of them.

## Physics: `vectors/physics/*.json`

```
{
  "name", "description", "source",
  "dt": 1/60,
  "params": { "mass", "gravity": [x, y, z], "drag_coefficient", "air_density", "reference_area",
              "ground_z": number | null, "auto_level_strength", "angle_limit": number | null },
  "initial": { "position": [3], "velocity": [3], "orientation": [w, x, y, z] },
  "steps": [ { "commands": { "thrust", "pitch_rate", "roll_rate", "yaw_rate" },
               "position", "velocity", "orientation" }, ... ]
}
```

`steps[i]` is the state after applying `steps[i].commands` for one `dt` to the previous state (`initial` for i = 0).

The recordings ran in float32, so compare with tolerances:
- position: `|Δp| ≤ 1e-4 · (1 + |p|)`
- velocity: `|Δv| ≤ 1e-4 · (1 + |v|)`
- orientation: the angle between the quaternions ≤ 5e-4 rad, q and −q being the same. Normalize both first (the
  recorded ones are float32, up to 1e-7 off unit length, which `acos` alone reads as almost 1e-3 rad), then use
  `4 · atan2(|q1 − s·q2|, |q1 + s·q2|)` with `s = sign(q1 · q2)`, which stays accurate near zero where `acos` doesn't.

Run two checks per file:
1. **Rollout:** start from `initial`, step through all commands with your own states, compare every step.
2. **One step:** for every i, step once from the *recorded* previous state, compare with `steps[i]`.

Measured headroom (both implementations, 2026-11-20): the tightest check is the `negative_thrust` rollout position
at about 25% of its tolerance; orientation stays within 5.6e-5 rad (11%). If a check fails by a lot, that's a real
bug, not noise. The recorded flights never level or limit from an orientation where the second Euler solution wins,
so the tests also check that choice directly: (3, 0.1, 3) must read back as (3 − π, π − 0.1, 3 − π).

## Rates: `vectors/rates/rates.json`

```
{ "cases": [ { "settings": { "name", "mode", "throttle_centered", "max_thrust",
                             "invert": {axis: bool}, "deadzone": {axis: fraction},
                             "center_rate": {yaw|pitch|roll: rad/s}, "max_rate": {...}, "expo": {...} },
               "samples": [ { "stick": x, "throttle", "yaw", "pitch", "roll" }, ... ] } ] }
```

Each sample puts the same raw position `stick` on all four axes and lists the four outputs. Tolerance:
`|Δ| ≤ 1e-5 · (1 + |expected|)` (the add-on stores its settings in float32).

## Engine: `vectors/engine/*.json`

The endless-map engine's vectors hold it to what Eternal Return's Python engine gave, exactly: these are whole numbers
and correctly rounded floats, not measurements, so there are no tolerances. Recorded by `tools/record_engine_*.py`,
which run the add-on's own Python (the port's oracle, for as long as it exists) outside Blender, on random and edge
cases and on the calls that builds recorded in flight make (the add-on's `tools/probes/record_builds.py`).

- A float is written as its 64 bits, an integer (JSON's decimal floats don't all round-trip).
- A whole number of any size is a decimal string; a fraction is `[numerator, denominator]`.
- Two results are the same when their bits are, or when they're equal (a zero of either sign).

`split_near.json`: `cases` is a list of calls of `tiling::split_near`.
`bars.json`: `cases` is a list of calls of `bars::level_bars` (plain levels, and coarse ones cut to their box) on maps with flat charts, each a recorded floor build cut
down to the tiles nearest the camera. The polygons are held as sets (each of the Python's is one of the engine's),
their corners to a billionth of their size: numpy sums a tile's products in another order than a loop does.
`pieces.json`: `cases` is a list of calls of `pieces::giant_pieces`, each a level's pieces from a recorded giant-levels
build cut down to the first few, the camera in floats or exactly. The faces are held as sets (each of the Python's is
one of the engine's, from the same piece of the shape), their corners to a billionth of the window: the Python's sums
run in another order than the engine's.
`clip.json`: `cases` is a list of calls of `tiling::clip_half_planes`, on polygons made by the script (two, three and
five coordinates, padding that isn't a number, corners on the plane, offsets at infinity). To the bit.
`chart_bilinear.json`: `cases` is a list of meshes, each with what the chart makes of it and calls of its methods.
All to the bit except `nearest`: the Python solves its least squares with LAPACK, so the nearest point is held to
1e-9 of the face's size (and the sides it's past, exactly).
`patch.json`: `cases` maps each function of `patch` to its calls, on random patches. numpy runs these as matrix
products, whose sums round in another order than a loop's, so they're held to a share of each result's size (1e-12;
the nearest points to 1e-9), not to the bit.
`rules.json`: for each built-in rule, the tables a `Rule` makes of its data (`crates/engine/rules/<name>.json`, written
by the same script from the Python rules) and calls of its functions. To the bit; the children's float tables as
their first numbers and a sum of all their bits. `size` is the platform's `exp`: give or take the last place.
`keep.json`: `cases` is a list of calls of `keep::keep_near`: the part of a map's surface a level is on (its faces
renumbered), the level's tiles and roots, the world, the point below, and what was kept (rows, the window covered, the
roots placed). From calls recorded in flight, shallow and deep, thinned to a few hundred tiles. To the bit.
`smooth.json`: `cases` is a list of small meshes' smooth charts as `smooth::Smooth` is given them, what their trees
were given as the asks went (shapes, children as sparse matrices of the case's `weights`, limit masks, roots), and the
asks (faces, u, v, the derivatives wanted, the depth) with the answers and each point's `slack`. A value passes within
1e-9 of its size, or within its point's slack.
Under `exact`: what the exact trees were given (`patches`, `nodes`, `corners`) and the exact asks (`point` in fractions,
`q5` in pairs of fractions, `offsets`: a lattice's steps, floats within 1e-9 of a call's biggest). Fractions must match to
the last digit.
`near.json`: `cases` is a list of calls of `near::lattice_near`: a level cut down to the tiles round a point, on the
part of a map's mesh they're on (faces, edges and vertices renumbered in order), and for every tile given and for a
smaller reach, the corners, edges and neighbors found; on rhomb meshes also with the corners on faces' sides taken one
at a time (`slow`). Whole numbers to the last, floats to a few last bits.
`level.json`: `cases` is a list of levels' tiles (face, kind, rot, mirror, and coef: four whole numbers a tile) and
the next level's made from them, in order. Whole numbers: exactly.
`mesh_pieces.json`: `maps` is a list of flat-faced surface maps (their mesh, world, the solids the lay-out needs, and
whether they have posts and beams), each with frames levels the add-on's `surface.MeshPieces` built at points over
it (`mesh_pieces::lattice_point` then `mesh_pieces::build`; a level kept whole from `Mesh::whole`): the point below
(face, base, offset), the level and radius, and what was built (the lattice point's key, its place in the map and the
level's scale, the posts and beams counted, the point's own frame, every 97th piece whole and every piece in the sums).
Keys and counts exactly, places and scales to their last bits, the pieces to a billionth of a cell: the Python walks
and lays out with numpy.
`mesh_giants.json`: `maps` is a list of flat-faced surface maps (their mesh, world and pieces as the map's settings
give them), each with the pieces' measures the add-on's `parts.Shape` worked out (`solids::Measures`), and cases of
`mesh_giants::build` the add-on's `surface.add_levels` and `parts.exact_build` worked out at points near and very near
its surface with two view windows: the point below, the camera, the drone's height, the view's window, and for each
giant level its window and cells' size, the pieces picked for it (each one's kind and keys, in order: exactly) and the
faces cut to it (counted, their corners counted and summed, every 31st whole: to a billionth of the window).
`numbers.json`: `cases` maps each function of `numbers` to its calls. `power` and `log_k` are the platform's own
`pow` and `log2` (as they are in Python), so those two are held to the recording give or take the last place.

## Flight features: `vectors/features/*.json`

Recorded from the add-on's flight.py by `tools/record_reference_features.py`: each scenario flown through the add-on's
flight harness (its `tools/flight_sim.py`, the real tick every 0.01 s), `tools/features_probe.py` logging every tick.
The drone stays at rest, so the features alone move it: the scale control (up, and down through a loop), zoom (about
the selected object, and about the camera with nothing selected), lens clip (Bounded and not) and orbit (yaw about
the view axis, pitch round the object). Auto scale needs flight: `"moved": true` marks a flight the thrust moves (Max
Distance's), whose physics the add-on steps a frame at a time (60 a second) between its ticks; the replay follows the
add-on's path instead (a tick's features where the last step left the drone, then this step's place) and holds the
features to what they made of it, the scale and the clip planes.

```
{
  "name", "description", "source", "dt": 0.01,
  "settings": { the scene's control_settings the features read, "camera_tilt", "gravity" },
  "initial": { "position": [3], "orientation": [w, x, y, z] (the drone camera's), "scale", "clip": [start, end],
               "camera_on_drone": [w, x, y, z] (the camera's turn on the drone) },
  "moved": true (optional: a flight the thrust moves),
  "steps": [ { "controls": { the add-on's converted controls: "throttle" (N), "yaw", "pitch", "roll" (rad/s),
               "scale", "zoom", "lens_clip", "brake", "camera" (factors a second), "orbit", "click" (0 to 1) },
               "position", "orientation", "scale", "clip", "selected": [3] | null (the selected object's origin) }, ... ]
}
```

`steps[i]` is what the add-on left after its tick with `steps[i].controls` and that selection. Replay every tick in
turn (`crates/core/tests/features_vectors.rs`: the drone's turn the camera's turned back by its turn on the drone, the
selection's origin as the target with Mesh off) and compare: a place to 1e-4 of the lengths it
was worked from (its distance from the origin plus its distance from the selected object), a turn to 5e-4 rad, the
scale and clip planes to 1e-4 of themselves. Measured (2026-12-02): the worst is the yaw orbit's place at 9e-6 and
turn at 1.6e-5 rad (the add-on's float32 camera drifts round the 60-unit lever), everything else under 3.4e-6.

## Map files: `vectors/maps/*.json`

One small map file of each kind (a surface map of cells and one of a substitution rule, a sphere, an endless fractal,
a Mandelbrot floor, the Earth, a scene's JSON without its `.glb` and `.triangles`), copied from maps the exporters wrote
into `godot/maps/`. `crates/flight/tests/maps.rs` holds each to the fields [maps-and-hosts.md](maps-and-hosts.md) lists
as required for its kind and flies its flight block's settings through `scene::Live`.
