# Maps and hosts

What a host loads (the map files) and what it hands the core and gets back (the flight, the floor and frames builds,
the scaling configs). A reference: every statement is from the code cited (`file:function`); where a reader and a writer
disagree, it's listed under [Found while writing](#found-while-writing). The flight features themselves are in
[features.md](features.md), the physics in [physics.md](physics.md), the stick rates in [rates.md](rates.md).

Hosts today: Godot's (`crates/godot`, a GDExtension: one node per map kind) and Blender's add-on, through the Python
binding (`crates/python`, `eternal_return_core._native`). The shared flight is `crates/flight` (`scene.rs`, `drone.rs`);
the flight features `crates/core/src/features.rs`; the map engine `crates/engine`; the Earth's tiles `crates/earth`.

## Map files

One JSON file a map. The host picks its reader by the file name's suffix (`godot/main.gd`), not by any field:

| Suffix | Kind | Godot node, reader | Writer |
|---|---|---|---|
| `.json` (none of the below) | surface map | `ErSurfaceMap`, `crates/godot/src/map.rs:Map::load` | add-on `tools/export_map.py` (also the core's copy `tools/addon/export_map.py`) |
| `.sphere.json` | sphere map | `ErSphere`, `crates/godot/src/sphere.rs:ErSphere::load` | core `tools/sphere_map.py` (by hand, flight from an exported surface map) |
| `.fractal.json` | endless fractal | `ErFractal`, `crates/godot/src/fractal.rs:ErFractal::load` | core `tools/addon/export_map.py:fractal_of` |
| `.mandelbrot.json` | Mandelbrot floor | `ErMandelbrot`, `crates/godot/src/mandelbrot.rs:ErMandelbrot::load` | core `tools/mandelbrot_map.py` (by hand) |
| `.earth.json` | Earth of 3D tiles | `ErEarth`, `crates/godot/src/earth.rs:ErEarth::load` | add-on `tools/export_earth.py` |
| `.scene.json` | scene of objects | `ErScene`, `crates/godot/src/scene.rs` (`load`) | add-on `tools/export_scene.py` |

The exported maps live in `godot/maps/` (not in git). Small copies of one map of each kind are in `vectors/maps/`.

Conventions, all kinds:
- Numbers are JSON numbers (f64). Vectors are lists of 3, quaternions lists of 4 as (w, x, y, z), colors lists of 4
  (RGBA). Positions are in the map's own axes, Blender's (Z up); Godot turns its drawing root -90 degrees about X
  (`sphere.rs`, `fractal.rs`: `set_rotation_degrees(-90, 0, 0)`).
- "Required" below means the reader returns an error without it (`map.rs:field`, `number`, `floats`, `ints`).
  "Optional" fields have the default given.
- A missing `scene` (or one that makes no flight) loads the map with no drone to fly: free flight only
  (`godot_warn!("... no drone to fly ...")` in each loader).

### The flight block (every kind)

Written by `tools/export_common.py` (add-on), from the add-on's `flight_settings.py`; read by
`crates/flight/src/scene.rs`.

| Field | Type | Meaning | Reader |
|---|---|---|---|
| `scene` | table, optional | the scene's settings groups by the add-on's names (below), plus `unit_scale` | `Live::new`, `flight_of` |
| `rig` | table, optional (null) | the drone rig as it stands (below) | `flight_of` |
| `configs` | table, optional | how scaling configs go into the map's frame (below) | `scene.rs:configs` |
| `config` | table or null, optional | the map's (selected object's) own scaling config, applied again when a click selects it | `Selection::new` |
| `sky` | table or null, optional | the Solid sky and fog (below); not read by `ErEarth` or `ErMandelbrot` | `map.rs:sky` |

The exporters apply the selected object's scaling config to the settings before writing them
(`export_common.py:apply_scaling_config`), so `scene` is the flight as it starts.

`scene` (`flight_settings.py:scene_settings`): the groups `control_settings`, `control_axes`, `stick_rates`,
`drone_physics`, `drone_hud` (`SETTINGS_GROUPS`), each every property of the add-on's PropertyGroup by its identifier
(numbers, booleans, strings for enums, lists for vectors), and `unit_scale` (meters a unit; the Earth's export sets 1).
`flight_of` needs all five groups and these values (an error otherwise):

| Group | Required numbers (or text) | Unit |
|---|---|---|
| `control_settings` | `flight_mode` (text: `FlightMode::from_name`), `throttle_deadzone`, `yaw_deadzone`, `pitch_deadzone`, `roll_deadzone` (percent, capped at 99.9), `max_thrust` (N), `level_strength` (percent), `angle_limit`, `default_clip_start` (drone m), `brake_factor`, `min_scale`, `max_scale`, `loop_factor` | as named |
| `stick_rates` | `{yaw,pitch,roll}_center_sensitivity`, `{yaw,pitch,roll}_max_rate`, `{yaw,pitch,roll}_expo` | as [rates.md](rates.md) |
| `drone_physics` | `mass` (kg), `drag_coefficient`, `air_density` (kg/m^3), `reference_area` (m^2), `gravity` (pull's strength), `camera_tilt` (rad) | |

Everything else `flight_of` reads has a default: booleans default false (`flag`); `control_axes.<control>` is a
controller axis index as text ("none" or anything unparsable: unmapped) for `throttle`, `yaw`, `pitch`, `roll`,
`click` and the feature controls `brake`, `camera`, `lens_clip`, `orbit`, `scale`, `zoom`; each feature control's
`<c>_invert`, `<c>_centered`, `<c>_deadzone` (percent, default 10), `<c>_factor` (default 1); `click_deadzone`
(default 10); `auto_scale_max_distance` (default 0: none); `auto_scale_max_at_start` (default true);
`scale_lens_clip_with_camera` (default true); `orbit_axes` (`selected_obj_axes`, `world_axes`, else drone axes);
`wrap_range`, `wrap_range_{x,y,z}` (default (-10, 10)); `{wrap,auto_scale,tidal_lock}_rotation` (XYZ Euler, rad,
default 0); `wrap_pivot` (scene units, default origin; on only with `wrap_custom_pivot`); `selected_obj` (a pinned
selection, empty: none); `drone_hud.{ring, crosshairs, gimbals, gimbal_values, deadzones, translucent, orbit_pivot}`
and the readouts `altitude`, `speed`, `scale`, `scale_speed`, `date_time`. A setting the map lacks can be filled from
the add-on's defaults (`Live::fill`, from `godot/settings_schema.json`, written by the add-on's
`tools/export_settings_schema.py`); `fill` never changes a setting the map has.

`rig` (`flight_settings.py:rig`; all optional in `flight_of`):

| Field | Type | Meaning | Default |
|---|---|---|---|
| `drone_scale` | number | world units a drone meter at the start | 1 (also for 0 or less) |
| `clip` | [start, end] | the camera's clip planes, drone meters | [0.1, 10000] |
| `lens` | {`lens` mm, `sensor` mm, `fit` text, `aspect`} | the field of view (`scene.rs:field_of_view`) | none; `fit` AUTO, `aspect` 16/9 |
| `camera_rotation` | quaternion | the camera's turn in the map's axes at the start | none (drone unturned) |
| `camera` | quaternion | the camera's turn on the drone | identity |

`configs` (`export_common.py:configs`; `scene.rs:configs`): `default` (the scene's `default_config` Text as a table, or
null: applied when the drone lets go), `frame_inverse` (4 rows of 4: the map object's inverse matrix; default
identity), `frame_rotation` (quaternion; default identity), `world_offset` (Keep Drone at Origin's offset; default 0).
Wrap's pivot is taken from scene coordinates into the frame by these (`flight_of`: `pivot`), the Split Axes and wrap
rotations by `frame_rotation`'s inverse (`turn`).

`sky` (`export_common.py:sky`; `map.rs:sky`): `color` (linear RGB, required if `sky` is given), `sun` (null or
{`direction` in the map's axes, `color`, `whole` and `starts` (cosines), `brightness`, `glow`: list of [strength,
width]}), `fog` (null or {`distance` world units at scale 1, `extinction` and `airlight` per channel in fog
distances}). A malformed `sun` or `fog` reads as none.

### Surface map (`<name>.json`)

`map.rs:Map::load`. `format` 1 is a cells map (flat-faced or smooth), 2 a substitution rule's map; the reader takes 1
and 2 (default 1) and refuses others. There is no `kind` field.

| Field | Type | Meaning | Required |
|---|---|---|---|
| `format` | 1 or 2 | see above | no (1) |
| `name` | text | the object's name | yes (non-text reads "map") |
| `mesh.corners` | list of lists of vertex indices | each face's corners | yes |
| `mesh.positions` | flat list, 3 a vertex | vertex positions, map units | yes |
| `mesh.sigma_lo`, `mesh.sigma_hi`, `mesh.bend` | flat lists | each face's stretch range and bend (`Mesh::new`) | yes |
| `mesh.middle`, `mesh.radius` | flat lists | each face's ball, for the point below's search | yes |
| `mesh.chart` | text | `bilinear` (flat faces) or a smooth chart's name (`catmull_clark`, `loop`, `stam_loop`): the host makes the smooth chart from the mesh (`Supplier::new`) | no (`bilinear`) |
| `search` | null or {`order`, `patches`} | a smooth chart's search polynomials, order x order x 3 a face | no |
| `world` | {`text`, `rho`, `k`} | the world the map was saved in (`World::from_text`), rho, the split factor | yes |
| `corner_edges` | flat list | each vertex's tile edge | yes |
| `faces` | table | format 1: `sigma`, `sigma_hi`; format 2: `export_map.py:rule_faces` (`clip`, `shapes`, `shape_of`, `tile_sets`, `tiles_of`, `middle`, `radius`, and with `clip` `turn`, `first`; whole numbers as decimal strings, fractions as [num, den] strings) | yes |
| `rule` | table | format 1: `kinds`, `orient`, `middles`, `radii`; format 2: `name` (`penrose` or `darb_imam`: `Rule::shared`) | yes |
| `motif` | {`style`, `half_width`, `outline`} or null | format 2's motif; the host makes its bars (`motif::rule_motifs`) | format 2 |
| `bars` | {`outlined`, `cores`} or null | format 1: each kind's bars (`kind`, `polygons`, `width`, `counts`, `codes`, `span`, `outermost`); `cores` null when the same as `outlined` | format 1 |
| `pieces` | list or null | format 1: each kind's motif pieces (`kind`, `polygons`, `width`, `counts`, `edges`, `paints`) | format 1 |
| `colors` | {`floor`, `outline`, `share`, `palette`, `paints`} | linear RGBA; `paints` null or a list of (null or colors) | yes |
| `settings` | {`focal`, `half_width`, `outline`, `radius`, `min_bar_px`, `window`, `fade`} | the floor's settings (`map.rs:Settings`) | yes |
| `constants` | table | the add-on's constants the builds and tick use: `tunables` (exactly 12, in `map.rs:tunables`' order), `measures` (exactly 6), `cell_reach`, `coarse_coef`, `box_corner`, `cover_share`, `split_ahead`, `split_tile`, `split_ratio`, `stale_height`, `fade_grain`, `fade_steps`, `push_step`, `recenter_units`, `recenter_heights`; `fresh` optional (0.25) | yes |
| `frames` | null or table | the 3D frames (below) | no |
| `camera` | null or [x, y, z] | where the drone's camera starts, map units | present (may be null) |
| `scene`, `rig`, `configs`, `config`, `sky` | | the flight block | no |

A format 2 map's faces must fit its rule (`Faces::fits`) and number one per mesh face (`rule_floor`).

`frames` (`export_map.py:frames_of`; `frames.rs:load`): `settings` (`first_level`, `build`, `ahead`, `margin`, `fine`,
`exact_from`, `window`, `count`: required numbers; `fade` optional [a, b] or null), `pieces` (required list: each
`polygon` (3 or more [u, v]), `on` (`vertex` or `edge`; default vertex), `axes` (two of x, y, z; default `xy`), `low`,
`high` (defaults 0, 1), `open` (list of text), `colors` (default one 0.8 gray)), `constants` (required numbers:
`build_budget`, `loops_stale`, `ink`, `lead_most`, `cost_first`, `rising_late`, `global_points`, `first_reach`,
`level_cells`, `climb_lead`, `views_least`, `views_most`, `shell_step`, `overbuilt`).

### Sphere map (`<name>.sphere.json`)

`sphere.rs:ErSphere::load`; written by `tools/sphere_map.py`.

| Field | Type | Meaning | Required |
|---|---|---|---|
| `rho` | number > 0 | map units a unit | yes |
| `world` | text | a cube sphere's or icosahedron's world (`Globe::from_text`) | yes |
| `camera` | [x, y, z] | the start, over the sphere (height > 0) | yes |
| `name` | text | | no (`sphere`) |
| `motif` | text | `sierpinski` or `stars` (`Motif::of_map`) | no |
| `frames` | table | as a surface map's; `first_level` at least 1; then `constants.tunables` is required | no |
| `planet`, `planet_handoff`, `planet_level_bias` | text, number, number | a planet tile pyramid's folder under the motif, its handoff (texels) and level bias | no (none, `PLANET_HANDOFF`, `PLANET_LEVEL_BIAS`) |
| `resolution`, `auto_resolution`, `tile_pass` | number, flag, flag | drawing passes | no (device's, device's, true) |
| `format`, flight block | | | no |

The drone starts at `camera`, sized `DRONE_HEIGHT` (10) of its meters under its height over the sphere
(`Drone::new(..., over / DRONE_HEIGHT)`), not by `rig.drone_scale`.

### Endless fractal (`<name>.fractal.json`)

`fractal.rs:ErFractal::load`, `crates/engine/src/fractal.rs:Fractal::from_settings`; written by the core's
`tools/addon/export_map.py:fractal_of`.

| Field | Type | Meaning | Required |
|---|---|---|---|
| `endless` | table | the add-on's endless settings: `factor` (whole, at least 2), `axes` (must be [0, 1, 2]), `step`, `fractal` {`cell`, `kept` (digit triples), `open` [r_in, r_out], `palette` (at least one color a kept digit), `window`, `finest`, `margin`, `closed`, `middle` (lists of {`kind`: `tetra` or `octa`, `size`}), `bud` (default false)}, `random` (optional {`from`, `to`, `background`, `background_depth` (12)}) | yes |
| `camera` | [x, y, z] | the start, map units from the object's origin | yes |
| `shapes` | {`closed`, `middle`} | each cell shape's mesh: `positions`, `faces`, `tints` (required), `parts` (optional accent flags) | yes |
| `anchor` | text | the exact anchor, three whole numbers (hex) | no ("") |
| `horizon` | whole | | no |
| `pool` | whole | level objects held at once | no (16) |
| `reach` | number > 0 | how far the fog lets levels draw | no (infinite) |
| `accent` | number | the accent faces' turn of hue | no (0) |
| `name`, `kind`, `format`, flight block | | | no |

### Mandelbrot floor (`<name>.mandelbrot.json`)

`mandelbrot.rs:ErMandelbrot::load`; written by `tools/mandelbrot_map.py`.

| Field | Type | Meaning | Required (default) |
|---|---|---|---|
| `name` | text | | yes |
| `camera` | [x, y, z] | the start in meters from the center, z > 0 over the floor | yes |
| `units` | number > 0 | complex units a meter | yes |
| `center` | [text, text] | the center's real and imaginary parts, decimal strings exact to their last digit | yes |
| `iterations`, `iterations_per_decade` | numbers | | 200, 250 |
| `fog_distance`, `fog_color` | number, RGB | | 23000, the node's own |
| `resolution`, `auto_resolution`, `skip_ahead` | number, flag, flag | | 0.5, true, true |
| `palette`, `color_density`, `color_speed`, `filament_glow`, `smooth_filaments` | text (`earth`, anything else the rainbow), numbers, flag | | `earth`, 0.03, 0, 1, false |
| `format`, flight block | | | |

The drone starts sized by its height (`camera[2] / DRONE_HEIGHT`), not by `rig.drone_scale`. The floor's own settings
join the flight's as a settings group `mandelbrot` (the panel edits them alike).

### Earth (`<name>.earth.json`)

`earth.rs:ErEarth::load`; written by `tools/export_earth.py`. Units are meters; the map's axes are ECEF.

| Field | Type | Meaning | Required (default) |
|---|---|---|---|
| `name` | text | | yes |
| `camera` | [x, y, z] | the start, ECEF meters | yes |
| `tiles` | text | `google`, or a tileset's URL or path (`res://`, `user://` made global) | yes |
| `earth` | {`error`, `motion`, `scale_by`, `valley`, `floor`, `base`} | the tiles' screen-space error, whether motion counts, auto scale by `surface` or `valley`, the valley's reach, the floor, the lowest valley level (m) | no (16, true, `surface`, 2, 1.1, -430) |
| `air` | {`color`, `distance`, `extinction`, `haze_height`, `clear`, `clear_height`} | the Earth's air | no (the node's own) |
| `kind`, `format`, flight block | | `rig.drone_scale` is in meters | |

The `earth` table becomes a settings group `earth` (`tiles_error`, `tiles_motion`, `tiles_scale_by`, `tiles_valley`,
`tiles_floor`, `tiles_base`: `ErEarth::apply_earth`).

### Scene of objects (`<name>.scene.json`)

`scene.rs` (`ErScene`'s load); written by `tools/export_scene.py` beside `<name>.glb` (the meshes, no materials) and
`<name>.triangles` (every triangle, 9 little-endian f64 each, world units, objects in `order`).

| Field | Type | Meaning | Required |
|---|---|---|---|
| `name` | text | | yes |
| `colors` | {`outline`, `background`} | RGBA | yes |
| `camera` | [x, y, z] | the start, world units | yes |
| `objects` | table: name to {`location`, `color`, `triangles`, `rotation`, `size`, `flat`, `config`, `target`, `level`} | each object's origin (required), color (sRGB RGBA, required), its count of triangles (required for objects in `order`), rotation (default identity), size (default 0), flat shading (default false), scaling config (or null), the object a click on it selects instead (or null) | yes |
| `order` | list of names | the objects in the triangles file's order | yes |
| `triangles`, `glb` | text | the files beside it | yes |
| `selected` | text or null | selected at the start, after a pinned `selected_obj` | no |
| `kind`, `format`, flight block | | `Live::new(..., surface = false)`: the scene's loop applies | |

The triangles file must hold exactly as many triangles as `order`'s objects count.

## Host interface

### The scene's flight: `Live` (`crates/flight/src/scene.rs`)

| Call | What it does |
|---|---|
| `Live::new(settings, rig, configs, surface)` | the flight derived (`flight: Result<Flight, String>`); `surface`: a map whose loops are the host's (every kind but a scene): the scene's loop is forced off (`derive`) |
| `set_hold_limits(on)` | hold the scene's scale limits where it doesn't loop (never on a surface map); off at first |
| `apply_config(config)` | a scaling config applied as a click applies it (below) |
| `set(group, prop, value)` | one setting changed; refused (and undone) if the type differs or the flight fails |
| `fill(defaults)` | settings the map lacks, at defaults (group to property to value) |
| `Selection::{new, click, release, nearest, follow}` | a whole-world map's selection: selected at the start; a click on it applies `config`, at empty sky lets go; release with Auto Deselect lets go and applies `configs.default`; Select Nearest reselects |

Binding: `_native.Scene(settings, rig, configs=None, surface=False, hold_limits=False)` (JSON text in), with `error`
(None or the reason), `hold_limits`, `settings` (JSON text), `set(group, prop, value_json)`, `apply_config(json)`,
`fill(json)` (`py_drone.rs:PyScene`).

### Float64 and float32 hosts

The core's drone is f64. A float64 host (Godot's, which draws about the camera) holds no limits of its own: the scale's
limits apply only where the scene loops at them (`drone.rs:frame`: `held = loop_on || hold_limits`; otherwise 0 to
infinity). A float32 host (Blender's) passes `hold_limits` so its drone's matrix never scales to 0; held as the add-on's
own flight holds them (`Live::set_hold_limits`, `crates/flight/tests/hold_limits.rs`). With the loop on, its factor is
at most `max_scale / min_scale`.

### The drone: `Drone` (`crates/flight/src/drone.rs`)

`Drone::new(flight, position, scale)`: the camera at `position` (world or map units, f64), `scale` world units a drone
meter, turned as `rig.camera_rotation` less `rig.camera`, its clip planes `rig.clip` times `scale`.
`set_host_clip_start(drone_meters)`: the host's own clip start (its depth buffer's) in place of the scene's.

`frame(flight, features, axes, overrides, dt, surroundings) -> Frame { steps, distance }`:

- `axes`: the controller's raw axes, -1 to 1, indexed as `control_axes` maps them; NaN or missing: at rest.
- `overrides(name)`: the keyboard's (or gamepad's) effect on a control by name, -1 to 1 (one-way controls 0 to 1),
  inverts not applied: `throttle`, `yaw`, `pitch`, `roll`, `scale`, `zoom`, `lens_clip`, `brake`, `orbit`, `camera`;
  `thrust` (newtons, in place of the throttle stick; negative only in 3D mode); `shift_x`, `shift_y`, `shift_z` (the
  host's own move this frame, world units in Godot's axes, all three or none).
- `dt` seconds; the features step in fixed `STEP`s of 0.01 s, a frame's time capped at `MOST_FRAME` 0.1 s
  (`features.rs:Features::frame`).
- Out: `steps` flown and the last step's distance to what auto scale measures to (None: nothing).

Binding: `_native.Drone(scene, position, scale)`; `frame(scene, axes, keys, dt, surroundings=None) -> (steps,
distance)`, where `keys` is a dict name to effect and an exception raised in `surroundings` is raised again after the
frame (`py_drone.rs:PyDrone::frame`).

### Surroundings: what the host measures (`crates/core/src/features.rs:Surroundings`)

| Method | Answers | Default |
|---|---|---|
| `measure(p) -> Option<Target>` | the selected object as seen from p; None: nothing selected | required |
| `crossing(a, b) -> Option<(f64, f64)>` | whether the straight move a to b crosses the selected object's surface: the signed distances of a and b from it | None |
| `floor(p) -> Option<(point, nearest)>` | the host's own floor, selected or not: the nearest surface point and how near the drone may come to it (a float32 host's precision) | None |

`Target`: `origin` (zoom and orbit's pivot; what auto scale, tidal lock and gravity measure to without their Mesh
settings), `nearest` (the nearest surface point, if the host has one), `surface_only` (always measured to the surface:
a surface map, whose origin is its center), `rotation` (orbit about its axes), `selection` (a number; another starts auto
scale over). All in the pose's units and axes.

In Python, `surroundings` is any object with these methods (missing ones answer None): `measure(p)` returns None or
`(origin, nearest | None, surface_only, rotation, selection)`, `crossing(a, b)` None or `(from, to)`, `floor(p)` None
or `(point, nearest)` (`py_features.rs:PySurroundings`). A plain function `p -> Option<Target>` is a `Surroundings`
too (Rust).

Godot's surface map answers `measure` with the point below (`lib.rs:MapAround`: `surface_only`, `selection` 1, its
origin the mesh's center, the point below past float32's range) and `crossing` from the drawn surface's rays and the
point below's heights.

### Out: the pose and what to draw

| Call | Gives |
|---|---|
| `pose` | after the last step: `position`, `orientation` (the drone's), `frame` (the physics' frame), `scale` (world units a drone meter) |
| `shown()` | the pose to draw now, between the last two steps |
| `shown_clip()` | the clip planes to draw now (world units) |
| `view(flight)`, `camera_rotation(flight)` | where the camera looks, its 3 x 3 rotation (shown) |
| `view_scale()` | world units a viewer's meter (`shown().scale * camera_scale`) |
| `fog_distance(scene)` | the fog's distance for the scene's (drone m), following lens clip |
| `readouts_with(flight, clock)` | the HUD's readout lines |
| `state()` / `follow(state)` | the drone as drawn, as JSON (the spectator view's), and set to one (held: no step flown) |

Binding: `pose`, `shown()`, `clip`, `shown_clip()`, `view(scene)`, `readouts(scene, clock)`, `state()`,
`follow(json)`.

### Relabels: the host's own moves

The host keeps its world in its own units and tells the drone when it relabels them, so nothing streaks between steps:

| Call | When | Effect |
|---|---|---|
| `moved(d)` | the host moved the camera itself (free flight; a jump) | position += d; the step between held (`Features::hold`) |
| `rescale(s, offset)` | the host's units made s times bigger, origin to offset (a surface map's loop or recenter, an endless anchor's, Keep Drone at Origin) | position to offset + s p, scale times s, the features' references, clip planes and last pose with it (`Features::rescale`) |
| `rescale_about_camera(k)` | the drone made k times its size where it is (the host put it somewhere else) | scale and clip planes times k, velocity zeroed |

Binding: `moved(d)`, `rescale(s, offset)`.

### Scaling configs (`scene.rs:apply_config`)

A config is JSON with the keys of the add-on's `eternal_return/default_config.json`; any subset. Each key it has sets
the `control_settings` property `CONFIG_PATHS` names (the add-on's `flight.SCALING_CONFIG_PATHS`, the same 34 keys); a
missing key leaves its setting alone.

| Config key (path) | Setting | Notes |
|---|---|---|
| `loop`, `loop_factor`, `min_scale`, `max_scale` | same names | |
| `wrap`; `wrap_config.{wrap_split_axes, wrap_range, wrap_split_axes_x/y/z, wrap_range_x/y/z}` | same names | ranges [lo, hi] |
| `wrap_config.wrap_rotation`, `auto_scale_config.auto_scale_rotation`, `tidal_lock_config.tidal_lock_rotation` | same names | degrees in the config, radians in the settings |
| `wrap_config.wrap_pivot` | `wrap_pivot`, `wrap_custom_pivot` | a point turns the pivot on; null turns it off |
| `auto_scale`; `auto_scale_config.{auto_scale_mesh, auto_scale_max_distance, auto_scale_max_at_start, auto_scale_split_axes, auto_scale_x/y/z}` | same names | |
| `tidal_lock`; `tidal_lock_config.{tidal_lock_mesh, tidal_lock_split_axes, tidal_lock_x/y/z}` | same names | |
| `horizon`; `horizon_config.horizon_mesh`; `gravity_config.gravity_mesh` | same names | |

When: the selected object's config on a click that selects it; `configs.default` when the drone lets go
(`Selection`). A config that puts the drone outside the scale's limits brings it within them at once
([features.md](features.md), step 7).

### Floor and frames builds

Godot's surface map (`crates/godot/src/lib.rs`, `workers.rs`, `frames.rs`), each frame on the main thread
(`ErSurfaceMap::process` → `tick`):

1. `keep_world`: a loop or recenter when the drone is under `LOW`, over `LOW k^2`, or further than `recenter_units`
   (or `recenter_heights` heights) from the anchor; the drone relabeled by `Drone::rescale`.
2. The point below the shown camera: `engine::below::below(mesh, chart, search, world, camera, start)`, from where the
   last was found (map units in, a `Below` out: face, lattice point, foot, height). A smooth chart's missing tree nodes
   are supplied and the question asked again (`Map::asked`).
3. The floor's decisions (`settle::decide`, through `cell_floor` or `sub_tick`): levels to write, recolor, ask for, let
   go and cancel. Asked levels go to the worker threads as a `Job` (level, priority, `BuildAsk`, the world and its
   text, the camera and on a substitution map the point below); lower priority first, a waiting ask re-rated in place.
4. Worker threads build (`cell_floor::build`, or `sub_floor::build` with levels cut by the shared `levels::Levels`) on
   the map shared read-only; finished builds are taken up on the main thread (`workers.finished()`) and drawn as
   meshes about the camera.
5. Frames (`frames.rs:Frames::tick`): levels the drone's height wants, builds due within the budget (`frames::due`),
   instanced pieces placed exactly from the anchor; giant levels' windows (`mesh_giants`, `sub_giants`) built on a
   thread of their own; a substitution map's frame levels on the level builder's thread.

Blender's add-on calls the same engine through the binding a piece at a time (`surface_below`, `floor_decide`,
`frames_due`, `cells_floor`, `giant_level`, `surface_floor`, `lay_out_pieces`, `view_shown`, ...: `crates/python/src/
py_surface.rs`, `py_floor.rs`); the tick as one call into the engine is still to do (`TODO.md` section 9).

## Vectors

All under `vectors/`; formats in [vectors.md](vectors.md).

| Folder | Holds | Read by |
|---|---|---|
| `physics/` | recorded flights: params, commands, states a step | `crates/core/tests/vectors.rs`, `python/tests/test_vectors.py` |
| `rates/` | stick settings and raw positions to commands | the same two |
| `features/` | the add-on's flight features, tick by tick | `crates/core/tests/features_vectors.rs` |
| `engine/` | the map engine against the add-on's Python, exactly (bars, below, levels, frames, spheres, fractals, Mandelbrot, whole maps `map_<name>.json`) | `crates/engine/tests/*.rs` (`common::vectors`, `common/sub_map.rs`), parts in `python/tests/test_engine.py` |
| `flight/` | `scene_monkey_smooth.json`: a map's `scene`, `rig`, `configs` | `crates/flight/tests/hold_limits.rs`, `python/tests/test_engine.py` (`test_drone`) |
| `maps/` | one small map file of each kind, copied from `godot/maps/` | `crates/flight/tests/maps.rs` |

`crates/flight/tests/maps.rs` holds each file in `vectors/maps/` to the required fields and types this spec lists for
its kind (by suffix), and checks its flight block makes a flight (`Live::new`), with its `config` and its
`configs.default` applied, and that the scene's loop stays off on every kind but a scene. It doesn't run the Godot
readers (they need Godot's file access).

## Found while writing

1. **`kind` is never read.** The fractal, Earth and scene writers write `kind`; the surface, sphere and Mandelbrot
   writers don't. The host picks the reader by suffix (`godot/main.gd`). `format` is read only by the surface reader;
   the other kinds write 1 and no reader checks it.
2. **`frames.constants.level_batch`** is written (`export_map.py:frames_of`: `parts.LEVEL_BATCH`) but `frames.rs:load`
   never reads it.
3. **Scene objects' `level`** is written (`export_scene.py`) but `scene.rs` never reads it (only the `color` the
   exporter derived from it).
4. **`earth.scale_by`** is read (`earth.rs:load`, default `surface`) but `export_earth.py` never writes it.
5. **Sphere `resolution`, `auto_resolution`, `tile_pass`** are read but `tools/sphere_map.py` never writes them.
6. **`rig.drone_scale` is ignored on sphere and Mandelbrot maps**: the drone is sized by its height (`DRONE_HEIGHT`);
   their writers set it to 1.
7. **The Mandelbrot map in `godot/maps/` predates its writer's fields**: it has no `skip_ahead`, `resolution`,
   `auto_resolution`, `palette`, `color_density`, `color_speed`, `filament_glow`, `smooth_filaments`; the reader's
   defaults equal what `tools/mandelbrot_map.py` writes now, so it flies the same. Mandelbrot maps carry no `sky`.
8. **Three writers live outside the add-on**, and the add-on's exporter has two copies: the core's
   `tools/addon/export_map.py` has `fractal_of()` (the only `.fractal.json` writer), which the add-on's
   `tools/export_map.py` lacks; the core's `tools/addon/export_common.py` inlines `scene_settings()` and `rig()` where
   the add-on's imports them from `flight_settings.py`. Sphere and Mandelbrot maps are written by hand (`tools/
   sphere_map.py`, `tools/mandelbrot_map.py`) from an exported surface map's flight block.
9. **`default_config.json` lacks two keys the configs accept**: `auto_scale_config.auto_scale_max_distance` and
   `auto_scale_max_at_start` are in `CONFIG_PATHS` and `SCALING_CONFIG_PATHS` but not in the reference config.
10. **`search` is missing in older surface maps** (`godot/maps/plane_2x2_strapwork.json`); the writer always writes it
    (null for a flat chart) and the reader treats it as optional, so nothing breaks.
11. **A surface map's `camera` must be present** (`field()`), though it may be null; every other field of the flight
    block is optional there.
