# Eternal Tide

*Eternal Tide Drone Sim*, by Parsec Voyager: an FPV drone flown through endless scale, on the desktop and on a
Meta Quest 3. This repo holds its engine and its Godot game (it was Eternal Return Core until December 2026).

The shared engine behind Eternal Tide: the math that doesn't depend on Blender or any game engine, written
once and used by both. Blender loads it as a Python wheel (from the Eternal Tide add-on); Godot loads it as a
GDExtension (`crates/godot`, the project in `godot/`), where the maps the add-on exports are flown.

- **Physics:** the drone's flight model as one pure `step(state, commands, params, dt)`, in float64 ([spec/physics.md](spec/physics.md)).
- **Rates:** raw stick positions to thrust and rotation rates ([spec/rates.md](spec/rates.md)).
- **Flight features:** the add-on's per-tick features on one float64 pose: scale, zoom, auto scale, lens clip, brake,
  orbit, tidal lock, gravity, loop and wrap ([spec/features.md](spec/features.md)).
- **Maps and hosts:** the map files a host loads, and what a host gives the core and gets back
  ([spec/maps-and-hosts.md](spec/maps-and-hosts.md)).

The endless-map engine is moving here too, a build at a time (`crates/engine`): what a map shows at the drone's
scale (its floors and frames at every level), worked out as flat arrays for the host to draw. In it now:
- **Tiling:** convex polygons cut by half planes (`tiling::clip_half_planes`), and cut near the camera for depth
  precision (`tiling::split_near`, padded; `tiling::split_near_flat`, each polygon's corners in a row).
- **Charts:** the shape a mesh's faces stand for, in floats and exactly (`chart::Bilinear`: flat and twisted faces).
- **Patches:** the polynomial pieces of a smooth chart's faces: values, steps from a point, nearest points (`patch`).
- **Rules:** substitution rules as data (`crates/engine/rules/`: Penrose's rhombs, Darb-i Imam's girih tiles) and the
  tables and exact tests the engine makes of them (`rule::Rule`).
- **Levels:** a level's tiles near the drone as arrays: the next level's from them (`level`), and which of them are
  near the point below, by their map places shallow and exactly, a face at a time, deep (`keep`).
- **Floor bars:** a floor level's bars as polygons on the surface, on flat and smooth charts (`bars::level_bars`):
  its tiles drawn whole where they can be, each one's place and frame times its prototile's bars; the rest cut
  into pieces short enough for their distance from the camera; a coarse level's cut to a box round the view.
- **Frames' lattice:** a level's corners and edges near a point, each corner once however many tiles and faces have
  it, on rhomb meshes and on meshes whose tiles are cut to their faces (`near`).
- **A mesh's lattice:** a level's points near a point on a mesh of quads and triangles (each face split M x M), found
  face by face, with their keys, places, normals, slopes, neighbors and edges: what a surface map's frames stand on
  (`mesh`).
- **Frames' pieces:** posts and beams laid out on a lattice's points, their sizes, frames and places, a beam's ends
  standing on its posts (`layout`).
- **The point below:** the point of a mesh's surface nearest a point, walked to over its faces from the anchor (or
  from the search of every face), with its face, lattice point, normal and height (`below`).
- **Cells:** a square or triangle map's cells near a point at one of its levels, face by face from the one below it,
  each face's root placed exactly from the anchor (`cells`).
- **Giant frames:** a giant level's 3D pieces, too big to be instances, worked out for the camera in floats or
  exactly and cut to a window round it (`pieces::giant_pieces`), and a wide window's faces split at cubes round the
  camera so the parts near it have their corners near (`pieces::split_shells`); on a mesh's lattice, what each piece
  stands on worked out exactly from its keys, then the pieces, all in one (`giant`); on a substitution map's, from its
  corners' exact points in Q(sqrt 5) (`giant::ring_level`).
- **Smooth charts:** a subdivision surface's points and derivatives in floats: regular faces' patches, irregular
  faces' trees walked down to the piece that holds a point, and points past a face's sides (`smooth`).
- **Numbers:** exact numbers and their way back to floats (`numbers`): the tilings' rings Z[zeta8] and Z[zeta10],
  Q(sqrt 5) and the golden ratio's powers, exact points, and correctly rounded quotients of whole numbers of any size.

Not here yet: the sphere maps' charts, and the builds the add-on still makes in Python.

## Layout

- `spec/`: what the core does, as math. The implementations are written from this.
- `vectors/`: golden test vectors recorded from the add-on's current behavior ([spec/vectors.md](spec/vectors.md));
  `vectors/engine/` holds the engine's, which must match to the bit.
- `crates/core`: physics, rates and flight features. `crates/engine`: the endless-map engine. Neither knows of any
  host. `crates/python`: the binding Blender loads (`eternal_return_core._native`). `crates/godot`: the Godot
  extension (the maps' nodes, the drone, the HUD's data, the settings panel's settings).
- `godot/`: the Godot project (main scene, fly script, HUD, fog, settings panel, its tests; maps exported into
  `godot/maps/` by the add-on's tools).
- `python/`: the pure-Python reference implementation and the vector tests. It's the readable spec in code, and the
  fallback when no compiled wheel is available.
- `tools/`: scripts that record the vectors by driving the add-on in headless Blender.

## Tests

```
cargo test
python3 -I python/tests/test_vectors.py
python3 -I python/tests/test_engine.py      (needs the compiled module)
```

## Wheels

GitHub Actions ([.github/workflows/wheels.yml](.github/workflows/wheels.yml)) builds and tests an abi3 wheel on
every platform Blender 5.2 ships for: macos-arm64, windows-x64, windows-arm64 and linux-x64 (manylinux_2_28). Each
run keeps the wheels as artifacts, and a `v*` tag publishes them as a release.

## License

MIT, see [LICENSE](LICENSE).

## How it was written

The physics and rates are a clean-room rewrite. The behavior was measured from the outside (`tools/`) and written up
in `spec/`; the implementations were written from `spec/` and `vectors/` alone, without access to the original
add-on's code.

The flight features and the engine are ports of the Eternal Tide add-on's own Python (its author's code, none of
it from the DroneCam add-on it was forked from), MIT licensed here: the features held to flights recorded through the
add-on (`vectors/features/`), each engine build to what the Python gave for inputs recorded in flight
(`vectors/engine/`). The Godot extension and project are written for Godot, their flight held to the add-on's.
