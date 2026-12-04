# The cube sphere map's 3D frames in the Godot host: what to call, what to keep, what's left

`crates/godot/src/sphere.rs` flies the sphere's floor today (its world, plan and shader, no frames).
`crates/godot/src/frames.rs` draws a mesh map's frames. The engine now has the cube sphere's side of those frames,
verified against the add-on's `parts_sphere.py` (`tools/record_engine_sphere_pieces.py`, `..._giants.py`;
`vectors/engine/sphere_pieces.json`, `sphere_giants.json`; `crates/engine/tests/sphere_pieces.rs`, `sphere_giants.rs`).
A sphere host is `frames.rs` with these in place of `mesh_pieces` and `mesh_giants`. Both modules return the mesh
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

## What the icosahedron (`parts_ico.py`) would add

Twenty triangles in the same mesh machinery (`Mesh` takes triangles, k = 3), so the walk, `lay_out`, `Pieces` and the
giants' selection stay; the chart behind them changes. Make `Cube` one of two charts (a trait or an enum on the calls
`sphere_pieces` and `sphere_giants` make: topology, `cell`, `key_of`/`key_point`, `world_point`, `placed`, `near`, `below`,
`center_point`, `to_corner`, `cell_place`, `distortion`, `cell_sizes`, `placer`):
- the 12 corners and 20 faces as the mesh, keys as a face's corners and whole weights, `key_point`/`point_key`;
- `offsets()`: the point folded into the 1/120 domain wall by wall (the walls' relabelling of the corners, the side decided
  exactly from the weights), through `sphere_chart::IcoReference`, back through the walls (`sphere_ico` has the world, the
  below point and the stars; not the lattice points' placement);
- `IcoPlacer`: the decimal series for the icosahedron in the folded anchor's frame, with a `turn` (a 3x3 of floats, the
  fold G, irrational) it leaves to `exact_piece`; so `Origin::Exact` carries the folded point and the turn, `Pieces::camera`
  measures in the folded frame and turns back, and `exact_piece` turns only the camera and the window's faces and negates
  the y axis when the turn mirrors (`det < 0`);
- `IcoChart.cell_place` from the anchor's weights, its `distortion`, and `cell_sizes` (`parts_ico.cell_sizes`).
Recorders for each (twins of the two here), and `is_whole` over twenty faces (`GLOBAL_POINTS` 20 000: whole up to M = 16,
level 4, where the cube's six faces keep level 5).
