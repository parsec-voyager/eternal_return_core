# The sphere maps' 3D frames in the Godot host: what to call, what to keep, what's left

## Done: the host draws them, on both layouts

`ErSphere` (`crates/godot/src/sphere.rs`) draws the cube's frames and the icosahedron's (below: "The icosahedron in the
host") through `frames.rs`'s machinery, a third lattice kind
beside a cells map's and a substitution rule's (`frames::Lattice::Sphere`): one `Frames::tick`, one level builder
thread, one giant levels' thread, the same `due`, boundary, rising/sinking, instancing and giant meshes. What is the
sphere's own:
- sizes: `SphereKept` (frame thread) keeps the world of the last text (made from it) and each level's cells measured in
  it, the unit level measured alone and then `LEVEL_BATCH` levels at a time going finer, as `parts.wanted_levels()`
  measures them; a level more than `FLOAT_LEVELS` (1000) powers of 2 of a unit is infinite, never measured;
- builds: always on the level builder's thread (`On::Sphere`: the camera, its height and the world's text), which keeps
  its own world by text and its placers by digits (`SphereWorlds`) and calls `cube.center` + `sphere_pieces::build`;
  one `Cube` for the process (`OnceLock`); the first level is whole if `Cube::is_whole`, else "build" (Detail-scaled);
- placement: a build of another world placed by `sphere_pieces::transform` (`Here::place`), the giant windows too;
- giant windows: `sphere_giants::build` on the giant thread with its own `SphereWorlds`; a level whose window would be
  more than `GIANT_CELLS_MOST` (64) of its cells by `add_levels`' own measure is taken in with no faces (the corner
  case below: guarded, not tried);
- motion: the frames' tick measures the drone's motion (no floor tick does on a sphere), by the point below the camera,
  and `due` measures how far the drone has moved from a build by that point too. The add-on measures the camera (its
  `SphereLattice.ground()`), which is the point below's offset only while the drone is low: over the globe, radii up, a
  level's centre half a cell off the point below put the camera cells off it, and level 3 was built again every tick.

The frames hang under a node of the map's (Blender's) axes, ticked about the drone's camera after `keep_world()`, and that
node moved right before the frame is drawn (`follow_frames()`, `frame_pre_draw`) to where that camera is now, through
`transform` if a test relabelled the world in between: they stand where the floor's shader draws the floor's lattice.
`tools/sphere_map.py` carries a mesh map's `"frames"` and `"constants"."tunables"` into the sphere map of either layout
(`--no-frames` leaves them out; `first_level` at least 1).

Verified: `godot/tests/sphere_frames_flight.gd` (40 loops down and back, pictures with a loop and a recenter checked the
same, a whole level's posts and beams checked to close up round the sphere), `tools/sphere_frames_compare.py` (each
instanced level shown, built again by the add-on's `parts_sphere.Pieces` on the layout's chart: the lattice point,
posts, beams, unit and point), the sphere maps without frames and the surface maps' frames unchanged.

### The icosahedron in the host

The sphere lattice kind serves both layouts with one copy of the scheduling (the tick, `due`, the boundary, the builder
and giant threads, instancing, the giant meshes): what differs is the engine's calls, behind two small enums in
`frames.rs` that match once on the layout. `Layout` (told by the world's text, as the add-on's: the icosahedron's starts
with `ico`) gives what the tick asks with no world, the unit level (`n + LEVEL_SHIFT`: the cube's 1, the
icosahedron's 0) and the first level's radius (`Cube::first_radius`, `Icosahedron::first_radius`). `SphereWorld` (the
cube's `World` or `IcoWorld`, made from the text) and its `Placer` (`LazyPlacer` or `IcoLazyPlacer`) make the calls in
a world: `cell_sizes`, `transform`, `build` (the layout's `Below`, `center` and `build`), `giants` (`sphere_giants::build`
or `sphere_ico_giants::build`). `SphereKept`, the builder's and giant thread's `SphereWorlds` keep them by text, as for
the cube. One `Icosahedron` for the process (`OnceLock`, as the `Cube`). `sphere.rs`'s frames are no longer the cube's
only: `tick_frames` and `follow_frames` call the `Globe`'s `height`, `text`, `n` and `rho`. The cube's path is unchanged:
its calls are the ones it made, moved behind the enum.

Where the host parts from the add-on: an icosahedron's level is walked `ICO_TIE` (half a cell) further than the radius
asked (the whole radius's ties, below), and its pieces keep the radius asked: `frames::due` builds a level again whose
radius isn't the one it wants, and told the walk's it asked for every level every tick (found by the test: no shot
settled). `tools/sphere_frames_compare.py` walks the add-on's levels as far.

Flown (`sphere_ico_sierpinski`, `sphere_ico` the stars; Forward+ and Mobile): PASS, every shot settled; the globe's
level 1 whole, 42 posts and 120 beams (the 12 corners where five meet and the 30 edges' middles), closed round the
sphere; down to 2^120 and back, 20 instanced levels (58,580 pieces) and 6 to 8 giant levels (11,000 to 20,000 faces)
from 2^30 on; the loops' and the recenters' pictures the same (0.00 to 0.04% of the pixels, but the globe's recenter's
0.29%: the anchor leaves corner 0, where the cells measured are pinched, and a finer level is wanted, as the add-on's
measure at the anchor wants it); the frames' tick at most 2.6 to 3.8 ms; dive and climb 28 and 34 fps (the stars' 23
and 29) on Forward+, 43 and 59 (32 and 47) on Mobile, against 31 and 37 on the cube's Sierpinski map and 41 and 53
without frames. The compare tool: every instanced level shown the add-on's, 247 of 247 in each of the four flights
(lattice point, posts, beams, unit, point: near ones to 3e-16 of their size, the 21 to 24 exact ones by the fold's
floats).

A corner was dived onto too, by hand (a map whose drone starts straight over corner 0, taken down by
`ErSphere.descend()`, not a committed test): every level built round the corner, 631 posts and 1810 beams a level (a
face's 757 and 2172), settled at every depth, the same view at 2^6 and 2^30, every level the add-on's; from about 2^45
on `descend()`'s float steps had drifted the point below off the corner, and the levels were a face's again.

## Still left

- A committed test of a dive onto one of the icosahedron's 12 corners (the one above was by hand, and float steps leave
  the corner at about 2^45: a host can't hold the drone nearer a corner than a float's rounding of its place, below).
- Exact origins past a float's range for instanced levels: their point is the float of its decimals; a level whose point
  isn't a number in today's map is hidden (none met: the anchor follows the drone, so instanced levels are near it).
  The giant levels past 2^1024 are `sphere_giants`' and its tests'; the host flew 2^120.
- The corner case below (a coarse level's window by a cube corner): guarded by `GIANT_CELLS_MOST`, not flown.
- The fade's sinking, the view's reach (as for mesh maps), and the lay-out cache by (level, key, radius): builds are
  1 to 5 ms on the builder's thread and the frames' tick under 2 ms, so not needed yet.

## What the engine had (the plan this host followed)

`crates/godot/src/sphere.rs` flew the sphere's floor (its world, plan and shader, no frames).
`crates/godot/src/frames.rs` drew a mesh map's frames. The engine now has the cube sphere's side of those frames,
verified against the add-on's `parts_sphere.py` (`tools/record_engine_sphere_pieces.py`, `..._giants.py`;
`vectors/engine/sphere_pieces.json`, `sphere_giants.json`; `crates/engine/tests/sphere_pieces.rs`, `sphere_giants.rs`).
A sphere host is `frames.rs` with these in place of `mesh_pieces` and `mesh_giants`. The icosahedron's twin of both is in the last section. Both modules return the mesh
maps' own types (`mesh_pieces::Pieces`, `mesh_giants::Level`), so instancing, chunking and drawing are shared.

## What the engine has

| Engine | Add-on |
|---|---|
| `sphere_pieces::Cube` (the cube as a six-square mesh, its kept whole lattices): `center`, `key_of`, `key_point`, `world_point`, `first_radius`, `is_whole` | `CubeChart`, `SphereLattice.center`, `.first_radius` |
| `sphere_pieces::build` (a level's pieces round a key, to a radius, as `Pieces { built: mesh_pieces::Pieces, laid, points, normals, edge_scales, origin: Origin, ... }`) | `LocalPieces`, `Pieces` |
| `Pieces::camera`, `::scale`, `::piece_rows`, `::key`, `::exact_placed`; `LazyPlacer`; `Origin::{Near, Exact}` | `Pieces.camera/scale/piece_rows/exact_placed/origin`, the `placer()` lambda |
| `sphere_pieces::{cell_sizes, transform, near, on_level, placed, exact_placed, cell_place, to_corner, distortion, unit_level}` | `CubeChart` and `SphereLattice` of the same names |
| `sphere_giants::add_levels` (the pieces found, per piece: level, kind, keys, whether exact, faces), `levels_of` (a level's faces joined, split at the view), `build` (both), `exact_piece` | `parts_sphere.add_levels`, `parts.exact_piece`, `parts.exact_build` |

The sphere's lay-out and giant kernels were already the mesh maps' (`layout`, `pieces`, `solids`, `mesh_giants::GiantShape`,
`frames::due`, `view`), and `sphere_world`, `sphere_plan::Below` and `sphere_exact::Placer` are the world.

## What the host calls, in a tick

Given the sphere node's `World` and the camera in map coordinates (its pose already is):

1. `q` = the camera (lifted by `ldexp(lift * rho, n)` along `world.normal()` only for a planet of tiles: none today),
   `h = max(|sphere_world::height(world, q)|, 1e-300)`, `below = sphere_plan::Below::new(&mut world, q)`.
2. The levels wanted and their cells (`parts.wanted_levels`, see "Left"): `sphere_pieces::cell_sizes(&mut world, &batch)`,
   `unit_level(world)`. The frames' due list: `frames::due(tick, tunables, levels)`, whose per-level inputs are those
   sizes and the last build's `(offset, scale)` = `sphere_pieces::transform(&mut world, &built_world_text)`.
3. For each instanced level due, on the level builder's thread: `let center = cube.center(&world, &below, level)`,
   `radius = cube.first_radius(level, build)` for the first level else `build`, then
   `sphere_pieces::build(&cube, &mut world, level, &center, radius, &giant.solids, giant.posts, giant.beams, &mut placer)`.
   Draw `pieces.built` as a mesh level: map position = `origin + scale * places` (`built.origin` is the float of
   `pieces.origin`, infinite past a float's range, as the add-on's), sizes and frames as in `frames.rs`. A level built for
   an earlier world text is placed by `transform`'s offset and scale (a dive, a climb, a recenter).
4. The giant levels (cells past `exact_from` drone heights), on their own thread as `mesh_giants` is:
   `sphere_giants::build(&cube, &mut world, camera, q, h, view, &[(level, window, size)], &giant, &mut placer)`, levels
   coarsest first, windows from `level_windows` (below); it returns `mesh_giants::Level`s with faces as `(corners, sizes,
   index)`; `index` says which of the settings' pieces a face is of (colour by `piece_color(pieces[index], level % phases)`).
   `add_levels` + `levels_of` apart gives each picked piece (kind, keys, exact or not) for a host that wants them.
5. `giant = GiantShape::of(&settings pieces)` once per map (its `solids`, `posts`, `beams`, `plan`, `floor`, `core`).

## What the host keeps (the add-on's module-level caches)

- One `Cube` for the process (`Sync`; holds the whole lattices of levels 1 to 5, `Topology.level_lattice`).
- Each world's cell sizes by world text: the add-on keeps `{level: size}` per text and asks for the missing levels in a
  batch; a level's size is the same to the last bits only in the same batch, so keep what was measured.
- Placers: one `LazyPlacer::new(n, rho, h)` per (world text, digits) (`digits_for(n, h / rho)`): it makes the decimal
  `Placer` on first use and the placer keeps its directions, so a new one every tick would redo them. A builder thread
  has its own `World` (it is `Clone`; `placed` fills its charts' cache) and its own placer.
- Each level's last build: its `Pieces` (or `built`), the lattice point (`center`), radius, world text, and its
  `(offset, scale)` for that text: `frames::due` and `transform` read them.
- Optionally the lay-out by (level, key, radius): the add-on's `parts._local` kept `LocalPieces` (everything but the
  point's place) for 256 points. `build` makes both every call (a lattice walk and a few thousand placements, a few ms);
  splitting the two is the cache's first step if the builds show in a frame.
- The giant windows (the add-on's `Exact`): per level its faces, its `reach`, the world text and camera it was built for.
- Decimal precision is a thread-local of `sphere_giants` (Python's `localcontext`): call `exact_piece`/`add_levels` on
  one thread end to end, as above.

## What of `parts.py` is not in the engine for spheres

(All of it but the fade and the view's reach is now `frames.rs`'s for the cube as for mesh maps: see "Done". The corner
case below is guarded by `GIANT_CELLS_MOST`, the levels past a float's range by `FLOAT_LEVELS`, level 0 by the map's
loading and `tools/sphere_map.py`.)

The kernels are; the scheduler glue round them is Python's and is what `crates/godot/src/frames.rs` has for mesh maps
(it can be taken over with a sphere's `Lattice` in place of `Mesh`): `wanted_levels` (`unit_level`, `cell_sizes`,
`first_level`, fade/`fine`), `exact_ratio`, `level_windows` and `view_growth` (a window = LEVEL_CELLS of the level's cells or
`views` times the view's, whichever is less, never less than the view's), `settle_exact`'s due test (the build's distance
from its centre, `SHELL_STEP`, `OVERBUILT`, loops), `level_phase`/`face_colors`, the fade's sinking and the view's reach
aim (not in `frames.rs` either), and `loop`/`recenter` keeping the world (already in `sphere.rs`). Also not guarded: an
anchor within a few units of a cube corner with a coarse level asked for gives the add-on a window of 1e13 cells and its
`add_levels` fails (`MemoryError`); `Mesh::near` is handed the same radius here and what it does with it was not tried. A level whose cells are past a float's
range (coarser than `n - 1000`) has no size (Python raises, `cell_sizes` gives infinity): never ask for it. Level 0 (the
cube's corners alone) isn't a lattice the domain's walls allow; `first_level` is at least 1.

## The icosahedron (`parts_ico.py`): what a host calls, and what differs from the cube

The engine has it too, as a twin of the cube's two modules, verified against the add-on's `parts_ico.py` with
`parts_sphere.py` (`tools/record_engine_sphere_ico_pieces.py`, `..._ico_giants.py`; `vectors/engine/sphere_ico_pieces.json`,
`sphere_ico_giants.json`; `crates/engine/tests/sphere_ico_pieces.rs`, `sphere_ico_giants.rs`). It is a second pair of
modules, not a generic over a chart: the cube's modules are untouched but for `sphere_giants`'s exact work, split into
`float_faces` and `exact_faces` (which the icosahedron's `exact_piece` calls too, with its turn), and the two share
everything else the add-on shares (`mesh`, `layout`, `mesh_pieces`, `pieces`, `mesh_giants::GiantShape`, `frames::due`,
`sphere_giants::{Piece, Faces, levels_of}`, `sphere_pieces::{Origin, REDUCED, NEAR_*, DISTORTION_LIMIT, SAG}`). A host
that flies both layouts matches on the world (`sphere_world::World` or `sphere_ico::IcoWorld`, whose `text()` starts with
`ico`) and calls the layout's functions with the same arguments.

| Engine (`sphere_ico_pieces`, `sphere_ico_giants`) | Add-on |
|---|---|
| `Icosahedron` (the 20 triangles as a mesh and their kept whole lattices): `center`, `key_of`, `key_point`, `world_point`, `first_radius`, `is_whole` | `IcoChart`, `topology()`, `key_point`, `point_key` |
| `Point` = a face's corners and weights on them (`RBig`s); `scaled` | `(corners, weights)`, `scaled` |
| `offsets`, `placed` (floats, through the fold and the chart's walls), `near`, `on_level`, `Below`, `to_corner`, `cell_place`, `distortion`, `cell_sizes`, `transform`, `unit_level` | the functions and `IcoChart` methods of those names |
| `IcoPlacer` (`offsets`, `placed_points`, `unfold`, the `turn`), `IcoLazyPlacer` | `IcoPlacer`, the `placer()` lambda |
| `build` (a level's pieces round a key) returning `Pieces { built: mesh_pieces::Pieces, laid, points, normals, edge_scales, origin, turn, ... }` with `camera`, `scale`, `piece_rows`, `key`, `exact_placed` | `LocalPieces`, `Pieces` |
| `sphere_ico_giants::{add_levels, exact_piece, build}` (and `sphere_giants::levels_of`) | `parts_sphere.add_levels`, `parts.exact_piece` |

The tick is the cube's (above), with `Below::new(&mut world, q)` and `ico.center(&world, &below, level)` for
`sphere_plan::Below` and `cube.center`, `sphere_ico_pieces::{cell_sizes, transform, unit_level}` for the cube's,
`IcoLazyPlacer::new(n, rho, h)` for `LazyPlacer`, `sphere_ico_pieces::build(&ico, &mut world, level, &center, radius,
&solids, posts, beams, &mut placer)` for `sphere_pieces::build`, and `sphere_ico_giants::build(&ico, &mut world, camera,
q, h, view, &levels, &giant, &mut placer)` for `sphere_giants::build`. The per-world things a host keeps are the same
(cell sizes by world text, one placer per world text and digits, each level's last build and its `transform`). What
differs from the cube:
- A lattice point is `Point`, a face's corners and weights (not three coordinates); a level's cells are N / 2^level units
  (the cube's 2N / 2^level), so `unit_level` is `n`, not `n + 1`; level 0 (the 12 corners) is not one the tests cover
  (`first_level` is at least 1, as the cube's).
- Placing is `offsets()`: the point is folded into the 1/120 domain wall by wall, from its weights exactly, so a level's
  points are placed from their keys, not from the flat triangles' places (which only pick which points are near which).
  A point folded across a wall far past the view has no float placement (the add-on raises; `placed` and `offsets` give
  `None`, `near` is false).
- The anchor's fold G is irrational. `IcoPlacer` works in the folded anchor's frame: `Origin::Exact` holds the point
  there (and `Pieces::turn` the fold, floats), `Pieces::camera` turns the camera in and the difference back, and
  `build`'s `built.origin` (the point in the map, for a level object's place) is unfolded with G's floats. `exact_piece`
  (through `sphere_giants::exact_faces`) turns only the camera, near the anchor, and the window's faces, a window across,
  and negates the frame's y axis when the fold mirrors (`det < 0`); never turn the far points.
- `cell_place` gives the 16 distances from the lattice corners round the point (sorted; the cube's four), and the side
  distance to the nearest of the three line families. `distortion` is the cube's with the pinch exponent `n - level`.
- `is_whole` holds up to level 4 (20 faces, `GLOBAL_POINTS` 20,000; the cube's six faces keep level 5).
- The flat icosahedron's places are irrational floats, so a lattice point exactly a whole radius from the point a level is
  built round (on an edge through it, or at a corner) is in or out by the rounding of the sums the walk makes; the add-on's
  order of sums isn't this one's, so the two can differ there by a piece (the vectors use half-cell radii). The setting's
  radius is a whole number of cells at present, so a host that wants the same pieces as the add-on at such a point asks
  for a radius a half cell more.
- A world deep enough that the chart is smaller than a float's rounding of the drone's place (a lattice unit near an
  icosahedron corner is 2^(-n / 5) map units: n of several hundred) cannot tell the point below from the anchor in any
  host; the vectors keep clear of that (a corner anchor in a world past 2^400 is recorded 2^(n - 120) units from the
  corner).
- Not here: a trait over the two layouts (a host with both matches on the world once, at its sphere node), and the
  scheduler glue round the kernels, which is the same as the cube's (above). The Godot host does both in `frames.rs`
  ("The icosahedron in the host", above).
