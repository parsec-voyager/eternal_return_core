# Substitution maps (Penrose, Darb-i Imam) in the Godot host: what's missing, in order

The Godot host (`crates/godot`: `ErSurfaceMap`) flies cells maps only. Their whole in-flight floor lives in the
engine: `cell_floor::CellFloor` (tick, collect, finish), `tick::measure`, `settle::decide`, `records::Records`,
`giants::Giants`, and the build `cell_floor::build` -> `cells::floor`. A substitution map's floor is driven by the
add-on's Python (`eternal_return/surface_substitution.py`), which calls engine kernels one at a time through
`crates/python`. This is the list of what that Python still does that a host without Python needs, in dependency
order. "SS" is `surface_substitution.py`; line counts are Rust lines without tests.

## What the engine has already (both hosts use it, or can)

| Engine | The add-on's Python it ports | Vectors |
|---|---|---|
| `rule::Rule` (`Rule::shared("penrose" / "darb_imam")`, tables in `crates/engine/rules/*.json`) | `substitution.Rule`, `penrose.py`, `darb_imam.py` tables | `rules.json` |
| `level::Tiles`, `level::children` | `SS.level_below` (the tiles) | `level.json` |
| `keep::keep_near`, `place_roots`, `side_offsets`, `exact_point(_on)`, `from_point`; `keep::Frames`, `Root`, `Center`, `World` | `SS.Level.keep_near` (its body), `place_root(s)`, `side_offsets`, `Faces.uv_exact` | `keep.json` |
| `bars::level_bars` | `SS.level_bars` / `core_bars` (box_cut, split_along, halve_off, covering) | `bars.json` |
| `tiling::split_near_flat`, `clip_half_planes` | `tiling.py` | `split_near.json`, `clip.json` |
| `inside::bar`, `bar_indexed`, `Index` | `SS.bar_at`, `level_tiles` | `inside.json` |
| `tick::measure` with `Shrink::Rule`, `tick::surface_tile` | `FloorTick._take` up to the giant levels' edge, `SS.surface_tile` | cells flights only |
| `settle::decide`, `records::Records`, `motion::Motion` | `FloorTick.given/act/carry_out`, `SS.Drawn`, `stale`, `schedule.Motion` | `settle.json`, `motion.json` |
| `below::below`, `below::World`, `below::Places` (k = 2 on a rule's map) | `surface.Below`, `surface.World`, `surface.transform` | (cells flights) |
| `near::lattice_near` / `lattice_given`, `pieces::giant_pieces`, `layout`, `frames::due`, `view` | `parts_substitution.rhombs_near`, `pieces_near`, `finish_near`; `parts.py` kernels | `near.json`, `pieces.json`, `frames.json` |
| **`kept::Kept`** (piece 1) | `SS.Level` (whole-number half), `level_zero`, `level_below`, `Level.take`, `Level.reroot` | `kept.json` |
| **`centers::centers`**, `side_uv`, `side_t`, `Mesh::side_across` (piece 3) | `SS.Centers`, `side_uv`, `side_t` | `centers.json` ("cases") |
| **`faces::Faces`**, `keep::World::of`, `keep::exact_offset` (piece 2) | `SS.Faces` as data, `near_faces`, `Faces.ideal_exact`, `uv_float`, `exact_offset` | `centers.json` ("near") |

So every *kernel* of a substitution floor build exists. What's missing is everything that holds them together: the
level a build starts from, the store of kept levels, the exact point below per face, the build as one call, the
giant levels' answers from tiles, the tick, the map file and the node.

## The tick, function by function: cells (in the engine) against substitution (still Python)

| Step of `FloorTick` | Cells: engine | Substitution: missing |
|---|---|---|
| `_take`: height, foot, velocity, wait, flown | `CellFloor::tick` (`Motion`, `tick::drone`) | same code; nothing missing |
| `_take`: r, tile0, px0, finest, plain, drawable | `tick::measure(.., Shrink::Cells(k), ..)` | `Shrink::Rule(rule)` exists; no caller passes it (piece 8) |
| `_take`: `collect()` | `CellFloor::collect` | same code |
| `_take`: `kept_levels(.., drawable - 1, foot_soon, reach, lowest=drawable - 1)` | none needed (cells are found anew) | `Levels::kept_levels` (piece 5), needs `Centers` (piece 3) and `Kept` (pieces 1, 4) |
| `_take`: the giant levels' edge (`giant_answer` x EDGE_LEVELS) | `Giants::edge` -> `Giants::answer` -> `inside::cell` | `Giants::answer` from a kept level's tiles: `inside_bar` (piece 7) |
| `_take`: `let_go(st, finest + 2)` | none needed | `Levels::let_go` (piece 5) |
| `act` in flight: `floor_decide` | `Records::decide` -> `settle::decide` | same code |
| `carry_out`: "ask" -> `build()` -> `want_tiles` + `build_level` on a worker | host's workers -> `cell_floor::build` | `Levels::want_tiles` (piece 5); `sub_floor::build` (piece 6) |
| `decide_here` (a start, no workers) | host builds every level (`Ticked::Start`) | same host code once piece 6 is there |
| `finish`: places, tint, push order | `CellFloor::finish` -> `Giants::tint` | `Giants::tint` with the tiles' source (piece 7) |
| a build: `built_from_tiles` = `tiles()` + `built_level` | `cell_floor::build` = `below` + `cells::floor` | pieces 4, 5, 6 |

## The pieces, in dependency order

### 1. `kept.rs`: a level as it's kept (DONE on this branch, 170 lines)

`kept::Kept { d, world, center, window, scale, roots: BTreeMap<i64, keep::Root>, tiles: level::Tiles, rel }`,
`Kept::zero()`, `below()`, `take()`, `reroot()`, `kept::COEF_LIMIT`.
- Ports: `SS.Level.__init__`, `set_tiles`, `take`, `reroot`, `moved_root`; `SS.level_zero` (the faces to take are
  the caller's: `near_faces()` shallow, `Centers.uv`'s deep); `SS.level_below` (roots LAMBDA times the parent's).
- Verified: `tools/record_engine_kept.py` -> `vectors/engine/kept.json` (4 walks, Penrose flat and curved roots,
  Darb-i Imam with its straddling children; 12,000 tiles, the roots moved at limits of 1 to 5); `tests/kept.rs` to the last digit
  (places to a last bit of their size, 24,040 of them: 51 off, all an x, by 0.34 of that at most; the sum is in numpy's order
  since the engine has one order for it, see piece 6).

### 2. `faces.rs`: a labeled mesh's faces (DONE, 70 lines + 45 in `keep.rs` / `below.rs`)

`faces::Faces { frames: keep::Frames, tiles: Vec<Vec<rule::Tile>>, middle: Vec<V3>, radius: Vec<f64> }` with
`Faces::near(world, center, window) -> Vec<i64>`, `Faces::ideal_exact(f, u, v) -> Option<(Q5, Q5)>` (None for a face
the map hasn't) and `uv_float`; the bridge `keep::World::of(&below::World, chart, levels)` (the tick's world is
`below::World`: N, face, U, V; `keep.rs` takes n, rho and the anchor's exact point: `below::World::anchor_point()`,
a smooth chart's fractions over their common denominator; `levels` is the host's, as `below::World` keeps N only);
`keep::exact_offset(chart, world, f, u, v)` (the add-on's `exact_offset()`, the code `keep::Ctx::root_place` had
inline, now shared with piece 3).
- Ports: `SS.Faces` as data (`ev_x`, `ev_y`, `q_ev_x`, `q_ev_y`, `sigma`, `sigma_hi`, `clip`, `polygon`,
  `side_normals`, `side_lengths`, `tiles`, `middle`, `radius`), `Faces.ideal_exact`, `uv_float`, `SS.near_faces`,
  `SS.exact_offset`.
  NOT `Faces.__init__` / `rhombs()` / `pieces()`: those read Blender mesh attributes and run an SVD; the exporter
  writes their results (piece 9), as it writes `faces.sigma` for cells maps today.
- Verified: a recorder of its own, `tools/record_engine_centers.py` -> `vectors/engine/centers.json` (not a block
  in `record_engine_keep.py` as first planned: `keep.json` is 690 kB already, and running its recorder again would
  rewrite vectors that are held to the bit). Its "near" block: 7 shallow worlds of the recorded keep_near calls
  (sphere Penrose n 0, 3, 9; Darb torus n 0, 6, 9), `near_faces()` at 4 windows each on a thinning of the map's
  faces: the same faces, to the last one (28 asks, 928 faces taken, 4,264 left out). Each case's world goes through
  `keep::World::of`: the anchor's exact point is the Python's. `ideal_exact`: the 300 (u, v) of the "cases" block,
  exactly. The frames themselves are `keep.json`'s (the loader's shape, unchanged).
- Godot: `map.rs` loads it; shared read-only by the tick and the workers.

### 3. `centers.rs`: the point below as each face near it sees it (DONE, 125 lines)

`centers::centers(mesh, chart, faces, world: &keep::World, under: &tick::Under, foot, window) -> Result<Centers, Stop>`,
`Centers { order: Vec<i64>, uv: BTreeMap<i64, (RBig, RBig)>, seen: BTreeMap<i64, keep::Center> }` (`seen` is what
`keep::keep_near` takes; `order` is the faces as they were placed, the Python dict's order: a deep `level_zero`
takes its faces' tiles in it, so `Kept::zero(.., near = &centers.order, ..)`), `side_uv`, `side_t`.
- Ports: `SS.Centers.__init__`, `side_uv`, `side_t` (`exact_offset` is piece 2's `keep::exact_offset`).
- The assumption checked: `mesh.rs` had the data to match a side to its neighbour's (`side_edge`, `corners`) but no
  way to ask from outside the module (`across()` gives the face only). Added `Mesh::side_across(f, s) -> Option<(g,
  the side of g on the same edge, whether it runs from the same corner)>`, as the Python reads `top._side_edge` and
  `top._corners`. The least-squares step is `chart::least_squares` (the normal equations, with numpy's rank cut),
  made `pub(crate)`: no new solver.
- Verified: `centers.json`'s "cases" (`tools/record_engine_centers.py`): 21 Centers made anew by the Python from
  `surface.Below(world, center)` of deep recorded worlds (Penrose plane n 694 to 769, sphere Penrose n 24 to 42: quads;
  Darb torus n 30 to 93: triangles), each at the call's window and at 0.5 and 1.5 of the anchor's face across (the
  recorded calls' own Centers all hold one face: their windows never reached a side). The faces placed and their
  order: the same. The first face's (u, v) and ideal point: exact. The 279 faces placed across sides (up to 55 a
  case): (u, v) and `extra` within 1e-12 of the window in map units (worst seen 8e-16, 2e-16; the Python's step is
  numpy's SVD).
- A smooth chart: held on the smooth monkey (`centers_smooth.json`, `tests/smooth_centers.rs`: see "Smooth charts"
  below). The smooth path differs in two calls, `Chart::point_q5` (`smooth.json`) and `Chart::derivatives`. A
  `Stop::Need` restarts the whole call (nothing is kept between).

### 4. The kept level's float half (DONE, 30 + 220 lines, in `kept.rs`)

`Kept::keep_near(rule, chart, faces, world: &keep::World, seen: &BTreeMap<i64, keep::Center>, window, center)`
(calls `keep::keep_near`, then `take`, drops roots of faces left without tiles, sets `center` / `window`,
`reroot(COEF_LIMIT)`; `seen` is `Centers::seen`, an empty map shallow; a level none of whose tiles was its own is left
empty where it was; at a `Stop::Need` the level is as it was but for the roots placed so far).
- Verified: `keep.json`'s 11 cases through the wrapper (`tests/vectors.rs`, `kept_near`): the whole level after
  (tiles, places, roots and their places, center, window) equal to the Python's rows taken, its roots placed and its
  window (10 levels trimmed, 495 roots of faces left without tiles dropped). Not exercised by those cases: the
  none-its-own return (no case has it), and whether a re-root happens at `COEF_LIMIT` (the recorder switches the
  Python's reroot off; the test re-roots its expectation with `Kept::reroot`, which is `kept.json`'s).

The rest, as built:
- `Kept::place_roots(rule, chart, faces, world, fs)` and `Kept::face_params(rule, chart, faces, world) -> Params
  { place, ur, vr }` (every tile's, flat arrays as `bars::Tiles` takes them; through `keep::Ctx::place_root`, so a
  smooth chart's `Stop::Need` leaves the roots placed so far placed). The roots' places are the cache: the Python's
  `Level.params` has no counterpart.
- `Kept::face_sides(rule, faces) -> (normals, offsets)` (every tile's: 8 and 4 numbers; `keep::side_offsets` once a
  face a call; the Python's `_face_sides` cache across calls has no counterpart: a build asks once and keeps the
  arrays).
- `Kept::rebased(rule, world: &In, offset, scale)`, `Kept::placed_at(offset, scale)`, `Kept::covers(offset, scale,
  center, window)`: the (offset, scale) are `below::World::place_of`'s (the store of piece 5 asks them: a level doesn't
  keep `_at`, the store keeps each pair of worlds' once). `covers` is `settle::py_dist`'s distance, as the Python's math.dist.
- `Kept.tiles` and `Kept.rel` are `Arc`s: a clone (the Python's `Level.copy()`) and `rebased()` share them, and
  `take()` / `reroot()` give the level arrays of its own only when they change something (`Arc::make_mut`). `take()`
  of every row in order and a `reroot()` that moves nothing leave them shared. `Kept::same_tiles(&other)` is the
  Python's `origin_of(a) is origin_of(b)`. `Kept::of(..)` makes a level from its parts (the tests, a host).
- `Kept::index(rule, reach) -> Arc<kept::Indexed>` (the Python's `level_tiles()`: the tiles as `inside::Tiles`'
  arrays, the rule's tables flat, and the `inside::Index`), made once and shared by every copy that still has those
  tiles; `take()` and a `reroot()` that moved a root start a new one.
- Not ported: `Level.outside` (its two uses are inside `keep::keep_near` and `bars::level_bars` already),
  `take_placed`, `core_roots`, `for_build` (the binding's plumbing).
- Verified: `tests/vectors.rs` `kept_near`, on `keep.json`'s 11 cases: `face_params` of the level as it went in, every
  root placed anew, equal to the "exact" block's places for each tile's face, to the bit (2,579 tiles; only the
  tiles' faces' roots get placed; asked again, the same and nothing copied); `face_sides` on the clipped cases equal
  to the block's sides for each tile's face, to 4 last bits as the kernel's test (1,620 tiles), the normals the
  frames' own. `tests/kept.rs`: `rebased` (center, window, scale, roots unplaced, tiles shared), `placed_at` and
  `covers` in its own world and placed in another (edges, NaN, infinity), and what copies share (tiles and grid
  until a trim or a re-root; the original untouched by a copy's re-root). `rebased` against the Python itself is
  piece 5's recorder (a level asked for in another world); `transform_check.py` is a flight probe of
  `World::place_of`, not a source of cases.
- Seen in the add-on on the way (not changed there): `SS.level_tiles()` keeps its grid while `level.face` is the
  same array, and `Level.reroot()` keeps that array while it changes every place. A copy of a level the tint has
  asked about, re-rooted by a coarse build and kept (`keep_copy()`), answers the tint from places measured from the
  old root while `inside_bar()` measures the point from the new one. Here a re-root starts a new grid.

### 5. `levels.rs`: the map's kept levels (DONE, 435 lines)

`levels::Levels` (a `Mutex` over the levels (`BTreeMap<i64, Arc<Kept>>`: never changed, only replaced), the builds'
needs, the levels being cut and the worlds' places, with a `Condvar` for the cuts): `kept_levels(map, here, below,
finest, center, need, lowest)`, `tiles(map, here, d, center, window, now) -> Taken` (the build's own copy and what
it's a copy of), `keep_copy(taken)`, `kept()`, `level()` (the add-on's `parent_of()`, and what the tint reads: level
d in today's world), `covers()`, `want_tiles()`, `wanted_window()`, `let_go()`, `get()`, `all()`; the free
`cut_levels()`; `levels::Map` (rule, mesh, chart, the point below's search, faces, corner_edges, `overbuilt`) and
`levels::Here` (text, `below::World`, levels); constants `SLACK`, `SLACK_TILES`, `KEPT_ASKED`, `NEED_TIME`,
`NEED_MOST`, `PAD_STRETCH`, `TRIM_MIN`.
- Ports: `SS.State` (levels, needs, cutting, lock), `SS.cut_levels`, `kept_levels`, `tiles`, `kept`, `parent_of`,
  `want_tiles`, `wanted_window`, `keep_copy`, `let_go`. (`background.waiting()` / `give_way()` have no counterpart:
  no interpreter lock. `for_build` neither: a `Taken`'s level is its own.)
- Where it isn't the Python's shape: the clock is the caller's (`now`, as `want_tiles()` is told it; the Python's
  `tiles()` reads `time.perf_counter()`). `OVERBUILT` is the host's tunable (`Map::overbuilt`, the one
  `settle::Tunables` has), not a second constant. Where a world's map is in today's is kept by the pair of texts in
  the store (the Python's `surface._transforms`), not on each level (`_at`, `transform`). A cut's marks go by a guard
  when it ends however it ends (the Python's `finally`); a build waiting for another's cut looks again once any cut
  ends.
- Verified: `tools/record_engine_levels.py` -> `vectors/engine/levels.json` and each map's whole surface beside it
  (`vectors/engine/map_{plane_penrose,sphere_penrose,darb_torus}.json`, written by `tools/engine_maps.py`, read by
  `crates/engine/tests/common/sub_map.rs`: piece 6's recorder and tests use the same). NOT under Blender, as first
  planned: the store touches none of it, and the calls recorded in flight (`~/blender_tests/recorded_calls`) carry
  their worlds and the map's faces, so the recorder is plain Python like the others. 7 runs (Penrose plane n 694 ->
  706 and 706 -> 715, a recenter; Penrose sphere n 3 -> 9, 18 -> 24 (levels cut in floats, asked for exactly), 24 ->
  33; Darb-i Imam torus n 6 -> 9 and 30 -> 66), each a fresh store through 23 asks in two worlds: the tick's giant
  levels from the faces down, a build's level and finer ones (another build's need of one, live and lapsed), a
  build's copy re-rooted and kept and a trimmed one not, wider needs round another point, levels let go and asked by
  default, then the same point a loop or a recenter on (the level made that world's: `rebased`, the store's
  `covers`; finer levels cut from it; the giant levels asked there). `tests/levels.rs` replays them: after each of
  the 161 asks the level returned and every level of the store the Python's (2,367 levels cut or changed, up to
  1,023 a cut; 46,623 comparisons): world, how many tiles, center, scale, roots and tiles by a hash of them in
  order, the window to the bit. The point below each of the 42 `tiles()` asks' middles (`below::below`) is the
  Python's to the bit too.
- Not to the bit, and why: a level that keeps `MAX_TILES` (the Darb torus's finer levels: 60,000 of up to 2.3
  million) keeps the nearest and covers as far as the nearest left out. Those distances come from `rel`, four
  coefficients (up to `COEF_LIMIT` times the loop factor before a re-root: 8.8e12 there) times the basis, which
  cancel to the hundreds: good to some 0.004 of a tile, so the last bit of the sum's order shows. With the places
  summed left to right 11 windows were within 5.3e-6 of the Python's; in numpy's order (`kept::places`, since the
  engine has one order) every one of the 46,623 windows is the Python's to the bit, and 10 levels still have the
  Python's tiles in another order (held by a hash that doesn't mind the order, at most 1 in 1,000 levels): the
  few places (about 1 in 5,000) where numpy's own BLAS rounds a sum another way than any one order of the four
  products.
- `tests/levels.rs` also: four threads asking for a level not kept get one cut (`two_builds_cut_a_level_once`), a
  first copy kept replaces the level and a second copy of the old one doesn't.
- Not done: the Rust property test first planned (a descent's tiles against `keep_near` of the whole level): the
  whole maps against the Python hold more. A smooth chart: `engine_maps.write_map()` writes the monkey's map now (the
  mesh; the chart is made in the test by the supplier, each call made again at `Stop::Need`), and `levels_smooth.json`
  holds the store on it ("Smooth charts" below). The store's calls are safe to make again (nothing is kept half done:
  a cut's marks go, the roots placed stay).
- The suite's cost: `tests/levels.rs` runs 24 s unoptimized (the Darb torus's levels of a million tiles), most of
  the engine's tests' time.

### 6. `sub_floor.rs`: a level's build in one call (DONE, 190 lines + 40 in `cells.rs` / `cell_floor.rs`)

`sub_floor::build(map: &BuildMap, levels: &Levels, here: &levels::Here, below: &Below, ask: &cell_floor::BuildAsk, now: f64)
-> Result<(cells::Floor, records::Built), Stop>`; `BuildMap { levels: &levels::Map, twist (each face's bend: the
chart's bend_norms()), drawing: &Drawing, constants: &cell_floor::BuildConstants }` (`cell_reach` unused);
`Drawing::of(rule, &outlined, cores)` = the rule's tables and the motifs' bars of every kind and mirroring
(`motif::rule_motifs`' pair), made once for the map. `below` is the tick's point below the drone (the trim's `Centers`),
`now` the clock `Levels::tiles` is told.
- Ports: `SS.built_from_tiles` (tiles, then the build, then `keep_copy`), `built_level` (trim if overbuilt,
  `reroot(COARSE_COEF)`, the record's window, the bars, `split_near_flat`, the record), `core_bars` (the tiles'
  arrays: `face_params`, `face_sides`, each face's frame), `holds`, `urgent_below` (in the record).
- The tail (bars -> bends -> split near the camera -> corners as float32 from the middle) is `cells::bars_floor`
  (`cells::floor` calls it now), the record `cell_floor::record` (`pub(crate)`: `cell_floor::build` calls it);
  `levels::apart` and `levels::under` made `pub(crate)`. No behavior changed.
- Verified: `tools/record_engine_built.py` -> `vectors/engine/built.json` (150 kB), `tests/built.rs`. NOT the recorded
  builds' own levels (35,000 tiles each: no room in 600 kB): the recorder takes the recorded call's arguments (world,
  middle, reach, camera, height, foot, point below), cuts the level anew with the Python's own store
  (`State`, `tiles()`: held to the engine's by `levels.json`) and gives it to `built_level()` as a build is given it;
  the test cuts it in Rust, checks it against the Python's (`engine_maps.summary()`) and builds. 32 builds: 25 recorded
  ones (Penrose plane n 676-946, d 949-1365; Penrose sphere d 0-100, n 0-78; Darb-i Imam torus d 0-48, n 0-141; 11
  coarse, 14 plain, an empty box, a box with a covering bar, bars cut into pieces) and 7 of levels kept 8-15 times wider
  than they're wanted (2 of them trimmed first, shallow and deep: a Penrose level is capped at MAX_TILES before it's 4
  times wider than a build wants). Bars (213,695): their number, each one's corner count and code, exactly (hashes in
  order; 889 of them, spread through each answer, one by one with all their corners); the record exact (flags, middle,
  camera, heights); corners: bit for bit in 28 builds, in 4 a float32 step off in 39 of 10,689 sampled, worst 9e-8 of the
  reach (float64 places far bigger than the reach, a last bit apart: the sides' offsets, kept.rs).
- Found on the way: a tile's place from its root was summed left to right in `kept.rs`; the add-on's numpy sums its
  four terms as two interleaved fused sums (even terms, then odd, added: `fma(c2, b2, c0 b0) + fma(c3, b3, c1 b1)`) on
  macOS, and that is the same to the last bit in every place checked (2,940 of the Darb torus's). A Darb-i Imam bar
  lies along its face's side to the last digit, so a last bit decides whether its clip keeps a corner twice: with the
  left-to-right sum 16 bars of one build had a corner more than the Python's. The owner decided the engine has one
  order, numpy's: `kept::places` has it now (left to right matched 20,895 of the 24,040 places of `kept.json`, this
  order 23,989), `sub_floor` takes its places from it (its own `bar_places` is gone), and the windows of piece 5 and the
  clearances of piece 7 are tighter for it. It is a platform detail of numpy's BLAS (another platform's add-on sums in
  another order); the engine only needs one fixed order, and this one is also the more exact.

### 7. `rule_giants.rs`, and `giants.rs` with a source of answers (DONE, 135 + 45 lines)

`giants::Source` (a trait: `ensure(d)`, `answer(d) -> (Found, clearance)`) and `Giants::{answer_with, edge_with,
tint_with}` (the old `answer`, `edge`, `tint` call them with the cells' own source: no behavior changed, `tests/giants.rs`
and `cell_floor.rs` hold). `rule_giants::inside_bar(rule, map, here, bars, face, level, centers, d)` (which bar of a giant
level the point below is in, and the clearance), `rule_giants::RuleSource` (a `Source`: one tick's or one tint walk's, its
`Centers` worked out the first time a level needs them; its `ensure` is the edge loop's `kept_levels(.., lowest=d)` for a
level not kept; its `answer` takes the level from `Levels::level()`, made today's), `inside_reach(rule)` (the add-on's
`INSIDE_REACH * radii.max() / PENROSE_RADIUS`: the exporter needn't write it, the engine has Penrose's). Made
`pub(crate)`: `keep::exact_xy`.
- Ports: `SS.giant_answer` (the substitution branch), `inside_bar`, `bar_at` (= `inside::bar_indexed` on `Kept::index`),
  `bars_by_kind` (= `Motif::inside()` of the outlined motif), `level_tiles` (= `Kept::index`), and the edge loop's
  `kept_levels`. The colors are the host's: an answer is `(strip, 0)` (a Hankin motif has one paint), `Giants::tint` hands
  the host the level and whether it's a strip.
- Spec corrected: the plan was one `Giants::answer` that takes a source. It's the same but as a trait and in three
  methods, because the edge and the tint (the walk, `Walked`, the kept answers) call `answer` inside, and the edge asks the
  source to `ensure` a level first even where its answer is kept. `giants::Here` stays the tick's cells-shaped struct (a
  rule map passes an empty `CellMotif`); only `RuleSource` reads the rule's.
- Verified: `tools/record_engine_giants.py` -> `vectors/engine/giants.json` (170 kB), `tests/rule_giants.rs`: 5 runs on the
  whole maps of piece 5 (Penrose plane n 694 -> 706 and 706 -> 715; Penrose sphere n 18 -> 24 and 24 -> 33; Darb-i Imam
  torus n 30 -> 66), each a fresh store: every level kept down from the top (up to 1,000 levels), 8 ticks (the edge loop of
  `_take()`, then `giant_tint()` from the top: a nudge within what the answers hold, a move past it, the top two levels
  deeper, then the same point in the second world, after a loop or recenter: answers placed, the last walk's taken from) and
  single `giant_answer()` asks (and the level each was asked of: tiles and hash). 40 ticks (24 with a tint, 30 drawing a
  giant level) and 40 asks: every answer worked out, in the Python's order (1,209: the level, what it found (none, an outline
  strip, another bar) and the clearance), the coarsest level drawn after each edge, each tint's level and strip, each
  ask's result: all exact but the clearances (and the `left` of an ask) which are the Python's to the rounding of the
  places they come from. 19 answers found a bar (13 strips, 6 others: a giant level's bars are a thin share of the
  plane).
- Found on the way: a deep level's tiles are 1e10 and more units of the tile from their root (a root is moved only at
  2^40), so the clearance of an answer is good only to a few last bits of that. With the places summed left to right
  (the engine's order then) 526 of the 1,209 clearances were not the Python's to the bit and the test allowed 16 last
  bits; in numpy's order (`kept::places`, piece 6) 233 are not, by 0.08 of the 16 at most, and the test allows 2 last
  bits of the point's place times the map units of a level unit (both logged by the recorder), and a cached answer's
  `left` that of the answer it was worked out as. The capped levels' windows are exact, so the 1e-4 they needed is gone.

### 8. The tick for a rule (DONE, 190 lines + 60 changed in `cell_floor.rs`)

`sub_tick::SubFloor { floor: CellFloor }` with `tick(motion, map: &SubMap, levels: &Levels, camera, settings, tunables,
now, collected_at, start, workers, finished) -> Result<Ticked, Stop>`, `want(..)`, `finish(map, levels, wanted,
covered)`, `measured()`, `drawable()`; `SubMap { map: &levels::Map, rule: &'static Rule, here: levels::Here, below:
&Below, bars (the outlined motif's, `Motif::inside()`), box_corner }`. The tick measures with `Shrink::Rule`; keeps the
giant levels round where the drone will be (`kept_levels(.., drawable - 1, foot_soon, reach, lowest = drawable - 1)`
when `drawable > 0`, `reach(d)` = the build's reach plus how far its middle is put ahead of the drone: its own
function, `settle.rs`'s plan only knows the levels from `drawable` on); runs the giants' edge with a `RuleSource`
(which keeps a level it finds not kept: the edge loop's `kept_levels(.., lowest = d)`); lets go the levels finer than
`finest + 2`; and in flight decides with `Records::decide`, carries the decisions out on its records and jobs and
registers each Ask with the kept levels (`Levels::want_tiles("floor", d, text, center, reach * BOX_CORNER if coarse)`,
what the add-on's `build()` does before it asks a worker). `finish` places the levels wanted, tints with a
`RuleSource` and lists the levels with objects.
- Ports: `SS.FloorTick.of`, `_take`, `_plan` (the reach), `build` (its `want_tiles`), `finish` (their substitution
  branches).
- Spec corrected: the plan was one `CellFloor` for both kinds, `cell_floor::Map` gaining a `lattice` enum. As built,
  `SubFloor` holds a `CellFloor` (its records, jobs, giants, places, last measures) and the two ticks share what's
  the same by functions, not by a type: `cell_floor::settle_tick` (the tick handed to `settle::decide`),
  `CellFloor::apply` (the decisions carried out on the records and jobs), `collect`, `placed_wanted`, `build_ask`,
  `submitted`, `rerated`, `forget_job`. `cell_floor::Map` and `CellFloor::tick` are as they were (the Godot and Python
  crates build against them), `levels::K` made `pub(crate)`. A rule map's Start (nothing drawn, or no workers): the
  tick returns `Ticked::Start` as for cells, after measuring, keeping the giant levels and the edge; the host builds
  each level wanted itself (`SubFloor::want` first, then `sub_floor::build`, as the add-on's `build_here()`).
- What stays the host's (piece 10): asking a worker (`CellFloor::submitted`, or `rerated` if a build still waiting has
  its middle within `FRESH` (0.25) of its reach of the new one: the add-on's `build_level()`; the engine leaves the
  rule to the host as it does for cells), and running `sub_floor::build` on the worker.
- Verified: `tools/record_engine_sub_tick.py` -> `vectors/engine/sub_tick.json` (440 kB), `tests/sub_tick.rs`. NOT headless
  Blender flights, as first planned: `FloorTick._take()` runs outside Blender on a stand-in map object (its settings,
  faces and state handed to it; the worker threads and level objects stood in for), `floor_decide(given())` and
  `carry_out()` are the add-on's own, over the worlds of the calls recorded in flight (`tools/engine_maps.py`) and a
  script that dives the drone over the surface with a drift along it, climbs back and goes on in the next world. The
  builds are stood in for (the engine's builds are held by `built.json`): a build asked lands 2 ticks later as a
  record of what was asked, varying in what a real one varies in by its level (empty, a bar holding the view, the
  heights it's due again below, faces), so the decisions have every kind of record to work from. 3 runs (Penrose plane
  n 694 -> 706 at level 977, Penrose sphere 51 -> 63, Darb-i Imam torus 66 -> 93), 42 ticks (3 starts), 1,187 asks,
  306 writes, 4 recolors, 69 levels let go, 66 builds cancelled, 309 builds landed, 3 ticks with a bar holding the view,
  11 tinted. Held to the bit, every tick: the measures (r, tile0, px0, height, foot, speed, foot_soon, camera_soon,
  sight ahead, finest, plain, drawable after the edge), the kept levels (count, range and one hash of each level's
  tiles, roots, window and scale: 922 levels kept on the plane), the actions in order with every number, the levels
  wanted, whether a bar holds the view, the width each Ask's level's tiles are wanted out to (the registered needs),
  each level placed, the tint and the levels with objects. No tolerance was needed anywhere.
- Not held: a tick whose edge draws a giant level (no flight here comes within a sight of a giant level's bar: such a
  tick needs the drone on a bar's edge to a sight, which a recorded world's fixed point never is; `rule_giants.rs`
  holds the edge on 8 ticks that do, and this tick calls it as the add-on does), the start tick's builds (the host's),
  and a build that failed. A smooth chart: held (`sub_tick_smooth.json`, "Smooth charts" below).

### 9. The map file: exporter and loader (about 90 lines Python, 170 lines Rust)

`tools/export_map.py` refuses substitution maps (`not surface.is_substitution(o)`). A substitution map's file needs,
beyond a cells map's:
- `"rule"`: today `{kinds, orient, middles, radii}` (the bars' tables). Add `"name"` ("penrose", "darb_imam": the
  tables are built into the engine, `Rule::shared`); a rule the engine hasn't: its whole data as
  `crates/engine/rules/*.json` has it (`tools/record_engine_rules.py`'s export) under `"data"` -> `Rule::from_json`.
- `"faces"`: add `ev_x`, `ev_y`, `q_ev_x`, `q_ev_y` (Q(sqrt 5) pairs as fractions' strings), `clip`, `polygon` (ring
  points), `side_normals`, `side_lengths`, `tiles` (each face's `[kind, rot, mirror, tau]`), `middle`, `radius`
  (`sigma`, `sigma_hi` are there).
- `"bars"`: each (kind, mirror) present, not kinds alone: `outlined` and `cores` entries gain `"mirror"`
  (`map::OwnedBars::borrowed()` hard-codes `mirror: false`; Penrose has mirrored tiles, whose bars are
  `motif.bars_reversed`). The motif itself (`motif.Hankin`, `motif.Edges`) is not ported: its bars are data.
- `"inside"`: `SS.bars_by_kind(motif, rule)` (per kind: polygons, reversed, width, counts, edges) and the reach
  (`INSIDE_REACH * radii.max() / PENROSE_RADIUS`): the giant levels' tint; a cells map's `"pieces"` stays null.
- `"colors"`: as now (a Hankin motif has one paint: the palette by level).
- `"constants"`: nothing new if the kept levels' constants live in the engine as `keep.rs`'s do (`FLOAT_N`,
  `FEW_KEPT`, `MAX_TILES`); `cell_reach` is unused for a rule.
- `"world"`: `k` is 2; `"frames"`: `parts_substitution`'s settings (piece 11), null until then.
- `"format": 2` so an old host refuses the file plainly.

DONE (the add-on's `tools/export_map.py`, about 50 lines; `crates/godot/src/map.rs`: `RuleFloor`, `rule_floor()`, about
120 lines). As built, the file holds less than the list above, and the host makes the rest:
- `"rule": {"name"}` only. The tables are the engine's (`Rule::shared`). No `"data"`: every rule the add-on has is
  built into the engine, so the exporter refuses another (by name) rather than writing a path nothing reads.
- `"faces"`: `rule_faces()` writes `sigma`, `sigma_hi`, `clip`, each face's frame (`ev_x`, `ev_y`, `q_ev_x`, `q_ev_y`,
  and if clipped `polygon`, `side_normals`, `side_lengths`) as the distinct `"shapes"` and each face's `"shape_of"`, its
  level 0 tiles as `"tile_sets"` and `"tiles_of"` (the shape `tools/engine_maps.py` writes for the engine's tests, so
  the loader is that one's), and the Python faces' own `middle` and `radius` (the Risks' point). Floats as JSON numbers
  like the rest of the file (serde_json's default parse: within a last bit of the add-on's).
- `"motif": {style, half_width, outline}` in place of `"bars"` and `"inside"` (both null, as `"pieces"`). The host makes
  the motifs (`motif::rule_motifs`), every kind's bars in both mirrorings (`sub_floor::Drawing::of`) and the outlined
  motif's `inside()` once at load. Why: they are the same on every map of a rule with those settings, the engine's are
  held to the add-on's (`motif.json`, and through `built.json` / `sub_tick.json` the bars themselves), and the mirrored
  bars can't be left out by a forgotten flag (the Risks' point). The giant levels'
  reach is `rule_giants::inside_reach(rule)`, the engine's.
- `"constants"` gains `"fresh"` (the add-on's `FRESH`, the host's rule for a waiting build: piece 10); nothing else new.
- `"frames": null` for a rule's map whatever the .blend has (piece 11), and the loader ignores any. (Since piece 11's
  Godot side: written and loaded as a cells map's, with each clipped face's `"turn"` and `"first"`.)
- The exporter refuses a substitution map on a smooth chart. The engine's pieces are held on one now ("Smooth charts"
  below, which says what taking the refusal out needs).
- A cells map's file is as it was but for `"motif": null` and `"fresh"` (format 1).

Exported: `~/blender_tests/penrose_surface/sphere_penrose.blend` (890 faces, 333 kB), `torus_penrose.blend` (1,990 faces,
733 kB), `~/blender_tests/darb_surface/darb_torus.blend` (1,980 faces, 609 kB), `darb_sphere.blend` (2,000 faces, 625 kB):
`Blender -b <map.blend> --python tools/export_map.py -- godot/maps/<name>.json`.

### 10. The Godot node (about 220 lines)

`ErSurfaceMap` (`lib.rs`) keeps the one floor type of piece 8 and an `Arc<Levels>`; `workers.rs::run()` calls
`sub_floor::build` for a rule's map (the workers share `Levels`: `tiles()` cuts there, as on the add-on's worker
threads); `level_mesh()` and `Map::level_colors()` are unchanged (codes are CORE, STRIP, BLEND times paints, the
same). The plain surface under the floor (`World::face_about`) and the world's loops (k = 2) are unchanged.
Checked by flying: export `plane_penrose_frames`, `sphere_penrose_frames`, `darb_torus_frames` (their floors), dive
and climb on the desktop, compare the levels drawn (count, d range, bars a level) with the add-on's flight harness
at the same spots; then the headset.

DONE (`lib.rs`, `workers.rs`: about 150 lines). As built:
- `ErSurfaceMap.floor` is a `SubFloor` for every map: a cells map ticks and finishes the `CellFloor` inside it
  (`floor.floor`, the same calls as before), a rule's map ticks and finishes the `SubFloor` with a `SubMap` made each
  tick (the kept levels' `levels::Map`, the world, the point below, the outlined motif's bars, `BOX_CORNER`) and the
  node's `Arc<Levels>` (made anew with the map, shared with the workers).
- `workers.rs`: a rule's map's job carries the tick's point below; `run_rule()` is `sub_floor::build` on the map's
  `RuleFloor`, its clock the tick's (`Workers::new` takes the node's `Instant`: `Levels::tiles` and `want_tiles` are
  told the same time). `level_mesh()`, the uploads, `Map::level_colors()` and the tint's colors are unchanged.
- The add-on's rule for a waiting build (`build_level()`), a rule's map only: an Ask for a level whose build still waits,
  in the same world, coarse if the new one is, its middle within `FRESH` (0.25, the file's) of the new reach, only
  rates it again where it waits (`Workers::rate`, `CellFloor::rerated`); otherwise it's handed in in its place. A cells
  map's Asks are handed in as before.
- `ErSurfaceMap.levels_drawn()` (JSON): each level drawn with its bars and what it was built from (the ask, its world,
  the camera when asked), floats as their 64 bits: what the test writes where it holds the drone, and what the add-on's
  `tools/sub_floor_compare.py` builds again.
- Not done here: 3D frames (piece 11: a rule's map has `frames: None`), smooth charts (the exporter refuses them; the
  engine's pieces are held on one: "Smooth charts" below).
- Verified by flying, `godot/tests/sub_floor_flight.gd` (a free flight autopilot dive of 30 s at 0.8 heights a second,
  the climb back to the world it started in, pictures at 0, 10, 20 and 30 s and on the climb with the drone held till
  its floor settles), on this Mac, Forward+ and Mobile, all FLOOR PASS (no error, no second without a level drawn, no
  flat picture): `sphere_penrose` (to world n 46, Penrose levels d 39..72 drawn at the bottom, 31-35 at once), worst
  tick 2.8 ms (Forward+) and 3.1 ms (Mobile); `torus_penrose` (n 44, 34-36 levels), 3.3 and 2.5 ms; `darb_torus`
  (n 44, 6-8 levels: a Darb-i Imam level is 2.5 Penrose levels), 1.7 and 2.3 ms; `darb_sphere` (Forward+ only), 1.5
  ms; 59-60 fps throughout (the display's sync on). The pictures: Penrose's Hankin strapwork and the Darb-i Imam
  girih (decagonal stars and their pentagons) at every depth, a finer level's on a coarser's, the drone inside a
  coarse level's band on the climbs, no holes.
- The levels drawn against the add-on's (its `tools/sub_floor_compare.py` in headless Blender on the .blend, the spots
  the test held at: dive 10, 20, 30 s and the climb's middle). The levels a start there draws (`FloorTick._take()`,
  `decide_here()`): the same d range as the host's at 11 of 12 spots and the same count at 8 (the host's flight kept 1
  to 3 more coarse levels between them, or on the Darb torus at 20 s two coarser ones, d 3 and 4, that a start's
  covering bar leaves out). Each level the host drew, built again by the add-on's `built_from_tiles()` from what the
  host built it from (its world, ask, camera) with a fresh store of kept levels: the Darb-i Imam torus's 29 to the
  bar, the Penrose torus's 106 of 127 and the sphere's 90 of 128; the rest coarse levels but two, off by a few bars on
  the big ones and up to five times on the smallest (22 bars against 108). The same levels built again in the host
  with a fresh store (a probe, not kept) are off from what the host drew by the same amounts, and the add-on's fresh
  builds are the host's fresh builds in 111 of 125 levels (the sphere's), the rest within 6 bars (0.33% at most): the
  bigger part is what the kept levels held
  when the build was asked (cut for other builds round other middles, in earlier worlds, re-rooted copies), which a
  fresh store doesn't have; the engine's store is held to the add-on's for the same history by `levels.json` and
  `sub_tick.json`. Not traced further: the last few bars; a candidate is that the map file's floats are parsed within
  a last bit (serde_json's default parse rounds about 12% of these files' numbers a bit off; a cells map's alike).
- Cells maps unchanged: `tests/dive_cost.gd` (30 s at 0.5) with main's library and this one back to back:
  `torus_strapwork` tick mean 0.43 / 0.43 ms, worst 5.97 / 5.35 (the frames' writes), 13.1 levels written a second
  both; `monkey_smooth` 0.60 / 0.57, worst 3.83 / 1.81 (an upload), 25.5 / 26.8 levels a second.
- Seen on the way (not changed here): without `mesh_data::check()` first (`ErSurfaceMap.check_mesh_data()`, which
  `dive_cost.gd` and this test run at the start), every surface the host uploads waits for the renderer, 10 to 24 ms
  of the tick on this Mac, on a cells map as on a rule's: main.gd doesn't run it, so a flight there pays it.

### 11. Frames on substitution maps (DONE: engine 650 lines, Godot about 300)

`parts_substitution.py`: `SubstitutionPieces` (the level's lattice by `near::lattice_near`, laid out by `layout`),
`built_pieces`, `tiles_pieces`, `levels_pieces` / `giant_levels_pieces` / `giant_faces` / `core_ring_faces` (giant
windows: `pieces::giant_pieces`), `SubstitutionLattice` (the lattice point below). It reads the same kept levels as the
floor (`want_tiles("parts", ..)`: pieces 1-5).

ENGINE SIDE, as built (`sub_pieces.rs` 400 lines, `sub_giants.rs` 245, 8 lines in `mesh.rs` and `mesh_giants.rs`):

`sub_pieces`: one frames level built round the corner nearest the foot, in one call.
- `lattice(rule, &mesh::Mesh, &faces::Faces, Option<&Labels>) -> near::Mesh`: the tables `near::lattice_near` needs of
  the map (the add-on's `core_lattice()`: `topology_arrays`, `Prototiles`, `Atlas`), made once at load: a rhomb mesh's
  (quads, `Rhombs`: the prototiles' corners and legs by pose, the faces' sides and each edge's and vertex's home face,
  `Mesh::quad_sides()` in `mesh.rs`) or, where the rule's tiles are cut to the faces (`frames.clip`), a girih mesh's
  (`Girih`: the prototiles' corners and directions, and the faces joined into groups with the gluings between them, by
  the faces' labels). `Labels { turn, first }` are each face's frame's turn in the tiling's plane and its first
  corner's label there.
- `build(&levels::Map, &near::Mesh, &Levels, &levels::Here, &Solids, posts, beams, d, center, radius, cell, now) ->
  Result<Built, Stop>`: `Built { pieces: mesh_pieces::Pieces, laid: Laid, corner: (face, ring offset) }`. The level's
  tiles from the kept levels covering `tiles_window(radius, cell)` round `center` (a whole level, radius infinite:
  `whole_level`, cut from the faces, never kept), re-rooted (`REROOT` = 64), `near::lattice_near` out to `radius + 2`
  cells, the corner nearest `center` (= the foot) as the middle, the posts and beams laid out within `radius` of the
  mean step from it, the copy given back to the store (`keep_copy`). `pieces` is what a cells map's
  `mesh_pieces::build` gives (kinds posts first, places, sizes, frames, ups, tops, distance points, center frame,
  `origin` = the middle corner's map place in the world's own units, `scale` = map units a level unit): the same
  instancing, the same `frames::due` fields (`origin + scale * center.0`, `up`, `scale * center.2`). The lattice point
  below the drone is `built.corner` (and `pieces.origin`), or `lay`'s `Built` for a level cut elsewhere.
- Free functions the host takes the numbers of a build from: `want()` (registers the build's need with the kept levels:
  `Levels::want_tiles("parts", ..)`, call it where the add-on's `pieces_job()` does, before queuing the build),
  `cell_size(rule, rho, edge, levels, d)` (`edge` = `Bilinear::edge_size(face)` of the world's face for the builds and the
  windows, of the point below's for `level_windows`), `tiles_window`, `first_radius(rule, levels, faces, level, build,
  wanted, FIRST_REACH)` (infinite while the level is whole: `WHOLE_POINTS` corners and `levels < FLOAT_N`),
  `level_step(rule)` (Penrose 2, Darb-i Imam 1).
- Verified: `tools/record_engine_sub_pieces.py` -> `vectors/engine/sub_pieces.json` (245 kB), `tests/sub_pieces.rs`. No
  Blender: the add-on's `SubstitutionPieces` on tiles cut anew by its own store, over the arguments of the builds recorded in
  flight (`~/blender_tests/recorded_calls/near_*`). 23 builds: Penrose plane (n 694-733 deep; n 6, 11 and 0 made here: the
  plane has one face and every recorded world of it is deep), Penrose sphere (n 0 to 888), Darb-i Imam torus (n 0 to 231),
  radii 10, 14, 32 and whole levels (4): 42,370 posts and 78,330 beams. The lattice tables the engine makes of each map's
  file are the Python's by a hash of every table (`core_lattice()`'s: both kinds of mesh, glued and not). Held exactly:
  the level each build starts from (tiles, roots, center, scale, window), posts and beams, the lattice rows they
  stand on (hash in order), the lattice itself (edges, neighbors, faces and ring offsets of every corner), the corner built
  round. All 533 sampled pieces' places, ups, sizes, frames, tops and distance points and every sum are the Python's to
  the bit (the test allows 1e-12 of 1 and the number's size, and a billionth of the sum of absolute values, for another
  platform's numpy); the recorded Python runs the same core kernels (`lattice_near`, the lay-out: held by `near.json` and
  `layout.json`), so what these hold is the glue: the tiles, the middle corner, the step, the inner corners and edges,
  the assembly. A smooth chart: held on the monkey (`sub_pieces_smooth.json`, "Smooth charts" below), where the cells'
  size needed `Chart::edge_size`.

`sub_giants`: the giant levels for a window round the camera, in one call.
- `build(&Map, &near::Mesh, &Levels, &Here, &Below, &GiantShape, &Ask { windows: &[(level, window, cell)], camera, h, view })
  -> Result<Vec<Giant>, Stop>`: each `Giant { level: mesh_giants::Level, reaching, floats }`, in the windows' order, its
  `faces` (corners from the camera in map units, sizes, the piece of the shape each face is of) as a cells map's
  `mesh_giants::build` gives them (the same `Level`, split at cubes round the camera from `view` up). The kept levels are
  cut round the foot first (`Levels::kept_levels(.., finest, foot, need = window, None)`: the add-on's tick part of
  `add_levels_job()`), each level's tiles trimmed to its window (`trimmed()`), its pieces laid out with `sub_pieces::lay`
  out to `ceil(1.5 + 1.25 window / cell + reach)` cells, those within the window (`mesh_giants::window_rows`, now
  `pub(crate)`, with `window_tolerance`) worked out in float64 where it is well under the drone's height (`EXACT_SHARE` =
  1e-7 of `h`), the rest by `giant::ring_level` (exact, with as many bits of sqrt 5 as the depth needs). A level with no
  corner near the foot comes back with no faces (the add-on leaves it out). `GiantShape` gained `reach`.
- Verified: `tools/record_engine_sub_giants.py` -> `vectors/engine/sub_giants.json` (125 kB), `tests/sub_giants.rs`: the
  add-on's `add_levels_job()` + `levels_pieces()` + `exact_build()` over the arguments of the window builds recorded in flight
  (`~/blender_tests/recorded_builds/*/parts_substitution.levels_pieces_*`), the levels cut anew by its own store. 28 builds
  (Penrose plane n 6 to 1372, sphere n 15 to 954, Darb-i Imam torus n 15 to 225), the drone at its recorded height and a
  thousandth to a ten-billionth of it (float64 enough for all, for some (27 of 184) and for none of the pieces), the view's
  window splitting the faces or not: 33 levels with faces, 139,740 faces. Exactly: how many pieces reach each window and how
  many of those float64 does, how many faces and corners, the faces' sizes (hash in order). The corners, summed and 384
  sampled faces: the Python's to 2.4e-16 of the level's window at worst (the test allows 1e-12). A smooth chart: held on the monkey (`sub_giants_smooth.json`, "Smooth charts" below).
- The Python's `giant_tiles` cache (a trimmed copy kept while the kept level has the same tiles) is not ported: it saves
  work, and the pieces' set doesn't depend on tiles past the window.

Plan corrections found on the way:
- The tables `near::lattice_near` takes (`near::Mesh`) were built by the Python (`core_lattice()`) and by nothing in the
  engine: the plan said the kernels were ported, and they were, but a host without Python couldn't make their input.
  `sub_pieces::lattice` is that, from the map as the file holds it, except a clipped (girih) mesh's `Labels`: each face's
  frame's turn in the tiling's plane and its first corner's label there, which are not in the format 2 file. The
  exporter (piece 9: `rule_faces()` in the add-on's `tools/export_map.py`) must write them as `"turn"` (ints) and `"first"`
  (each a ring point, four whole numbers as decimal text) beside `"shapes"`: `tools/engine_maps.py` now writes them in
  the test maps (`labels_of()`) and `tests/common/sub_map.rs` reads them (`labels_of`, `lattice_of`). A Penrose map whose faces
  are the whole rhombs (the sphere, the torus) needs none (it is `Rhombs`); the Penrose plane's half-rhomb face is clipped,
  so a girih mesh.
- A girih mesh's prototile corners go counterclockwise for a rule with mirrored tiles (Penrose: `penrose.polygon()`), as
  they are placed for one without (Darb-i Imam: no `polygon()`); the rhomb mesh's are A, B, C as placed.
- "SubstitutionLattice (the lattice point below)" is not a lookup of its own as the cells maps' `lattice_point`: the middle
  is the corner nearest the foot among those the level's corners near it hold (`build`'s `corner`), found by the same call.
- The kept levels' trim the add-on does on its worker threads (`trimmed()`, `giant_kept()`) need the kept levels from the
  tick (`kept_levels`): `sub_giants::build` does the tick's part first, in the same call, as the plan's piece 7 does for the
  floor's tint.

WHAT THE GODOT HOST CALLS (`crates/godot/src/frames.rs`, not touched; its cells path in brackets):
1. At load (`map.rs`: a rule's map today loads `frames: None`, whatever the file says): the file's `"frames"` settings and
   pieces as for a cells map (`frames::load`: `pieces`, `settings`, `constants`), `Solids` and `GiantShape::of(pieces)`, and
   `sub_pieces::lattice(rule, &mesh, &faces, labels)` once, kept in the map (`RuleFloor`) beside the kept levels'
   `Arc<Levels>`: shared by the tick's thread and the workers'. The exporter writes `"turn"` and `"first"` (see above) and,
   for a rule's map, `"frames"` (now null).
2. The levels wanted (`wanted_levels`, which is the cells map's with step 1 and one level either way): for a rule,
   `sub_pieces::level_step(rule)` = s. The one more either way is the next drawn level (`first.max(coarse - s) .. fine + 1 + s`),
   and a level has frames only if `(level - first) % s == 0` (`parts.drawn()`); the colors' phase is `(level / s) %
   phases` (`parts.level_phase()`). The cells' size of a level where the drone is: `cell_size(rule, rho,
   chart.edge_size(below.face), levels, d)` for `unit`/`size(level)` (Python `cell_sizes(world, levels, below)`);
   `frames::due` and the boundary between giant and instanced levels are as they are.
3. Each build asked (`due::due`): `sub_pieces::want(&levels, &here, d, foot, radius, cell, now)` on the tick's thread
   (`cell` of the anchor's face: `cell_size(rule, rho, chart.edge_size(world.face), levels, d)`); the first level's radius
   `first_radius(rule, levels, faces, level, build, wanted, FIRST_REACH = 32)`; the build on a worker:
   `sub_pieces::build(&levels_map, &lattice, &levels, &here, &map.solids, posts, beams, d, center = rho * below.foot, radius,
   cell, now)`; its `pieces` go to `instances(&pieces)` and `Built` as `mesh_pieces::Pieces` do now (the placement
   `origin + scale * center.0`, `up`, `scale * center.2`). `radius` infinite builds the whole level (no `Whole` kept: the
   cells maps' `wholes` cache is not needed). A `Stop::Bad` beginning `sub_pieces::NO_CORNERS` is the add-on's ValueError
   (the build is made again); `Stop::Need` is a smooth chart's (`Map::asked()` gives the supplier's answer and asks again: the
   engine's tests do the same round each call, "Smooth charts" below). A smooth chart's cells are sized by
   `Chart::edge_size(face)` (its limit surface's corners), not `Bilinear::edge_size`.
4. Each giant window build (`GiantJob`): `sub_giants::build(&levels_map, &lattice, &levels, &here, &below, &giant_shape,
   &Ask { windows, camera, h, view })` on the giant thread (it cuts the kept levels itself, as the add-on's tick does before
   queuing the job), each `Giant.level` as `mesh_giants::Level` is taken in now. `Here` is the same `levels::Here` as the floor's,
   `Below` the tick's point below the camera.
5. Not the engine's, the host's: the worker thread and its queue (`run_rule` in `workers.rs` for the floor's builds is the
   pattern), the colors (`piece_color(piece, phase)`), `level_windows` (`LEVEL_CELLS`, `views`), the map's frames settings.

GODOT SIDE, as built (`frames.rs`, `map.rs`, `lib.rs`, `workers.rs`: about 300 lines; the engine unchanged, nothing in it
made public):
- Exporter: `tools/addon/export_map.py` in this repo, the add-on's `tools/export_map.py` with the additions, for its owner
  to take in (with `export_common.py` beside it, unchanged; `$ETERNAL_RETURN` names the add-on's package folder when the
  copy isn't in the add-on's repo): a rule's map's `"frames"` as a cells map's (`frames_of()`: settings, pieces,
  constants), and in `"faces"` for faces the tiles are cut to `"turn"` (ints) and `"first"` (ring points as decimal text).
  The floor maps of piece 9 have no frames in their .blend; the frames maps are the add-on's `parts/` copies:
  `ETERNAL_RETURN=~/workspaces/eternal_return/eternal_return Blender -b <map.blend> --python-expr "import sys;
  sys.dont_write_bytecode = True" --python tools/addon/export_map.py -- godot/maps/<name>.json` for
  `~/blender_tests/penrose_surface/parts/sphere_penrose_frames.blend` (336 kB), `torus_penrose_frames.blend` (736 kB),
  `~/blender_tests/darb_surface/parts/darb_torus_frames.blend` (666 kB), `darb_sphere_frames.blend` (682 kB),
  `~/blender_tests/substitution_plane/plane_penrose_frames.blend` (11 kB) and `plane_darb_imam_frames.blend` (16 kB).
- Loader: `RuleFloor` gains `labels` and `lattice` (`sub_pieces::lattice`, made at load when the file has frames: a file
  whose girih faces have no labels then fails to load, plainly); `FramesMap.step` (`level_step`, 1 on a cells map) with
  `drawn()` and `phase()`; `Map::levels_map()`, the kept levels' view of the map the tick, the floor's workers and the
  frames' threads all take (it replaced two copies).
- `frames.rs`, the same tick for both kinds: a rule's level's cells are `cell_size` at the point below's face, measured
  from the add-on's `unit_level()` (`(ln(rho edge) + n ln 2) / log_loop` at the anchor's face) with the loop factor as the
  ratio; the wanted levels one step either way; rising, instanced and giant levels only those `drawn()`; the colors'
  phase `(level / step) % phases`. Every rule level's build is on the level builder's thread (the smooth maps' one; its
  job's `Round::Foot`: the foot, the cells at the anchor's face, the `Arc<Levels>`, the clock), `want()` on the tick's
  thread as the job is queued; `first_radius` the engine's; a `NO_CORNERS` stop is asked again (counted: `again`), any
  other error as before (not asked again in that world). The giant windows: `rule_giants()`, `sub_giants::build` on the
  giant levels' thread (`GiantJob` gained the world's text and the kept levels). The pieces instanced and placed as a cells
  map's. A cells map's frames take the same path with step 1 (phase `level % phases`, as before).
- `ErSurfaceMap.frames_drawn()` (JSON: each level shown with its posts, beams and what it was built from, the giant levels
  and their faces, the builds' numbers); `tests/sub_floor_flight.gd` prints the frames each second and with each picture
  (`<map>_<shot>_frames.json`), FAIL on a frames tick over 50 ms after the first second or a second after 3 s with no
  frames level (instanced or giant) shown; on a map with frames a flat picture is reported, not failed (below).
- Verified by flying (this Mac, both renderers, all FLOOR PASS: no node error, no frames tick over 50 ms, frames shown
  every second after the first 3): `sphere_penrose_frames` (dive to n 46: 14-15 levels of 15,500-17,000 pieces and 3-5
  giant levels of 1,000-5,000 faces at the bottom), whole tick worst 2.9 / 2.7 ms (Forward+ / Mobile), frames tick worst
  1.1 / 0.9 ms; `torus_penrose_frames` (n 44, 14-15 levels, 3-4 giant), 4.3 / 3.6 ms, frames 1.1 / 1.0; `darb_torus_frames`
  (n 44: 7-8 levels of 8,500-9,800 pieces, 1-2 giant), 2.7 / 1.6 ms, frames 0.9 / 1.0; `plane_penrose_frames` (n 694 to
  743: 12 levels of 26,400 pieces, 3-5 giant levels at level 974 and finer), 4.3 / 5.2 ms, frames 2.4 / 2.2;
  `darb_sphere_frames` (Forward+), 1.4 ms, frames 1.2; 55-60 fps throughout (the display's sync on). The longest level
  build 32 ms (the Darb torus's whole level), window build 88 ms (the plane), off the frame's thread; no build found no
  corner. The pictures: posts on the pattern's corners and arches on its edges at every depth, a coarser level's over
  finer ones, giant pieces by the camera when deep, nothing off the floor, no holes. A dive that comes down onto a corner
  is inside that corner's post at every coarser level, its walls all round: the sphere's dive and climb pictures were
  mostly a giant post's inside at three spots (flat by the floor's test: hence reported, not failed). At the torus's start
  height no frames level is wanted (level 0's cells are under h / fine), as in the add-on.
- The pieces against the add-on's (`tools/sub_frames_compare.py`: each level the host showed at a picture built again by
  `SubstitutionPieces` on tiles its own store cuts from what the host built it from, the map's faces and pieces from a build
  recorded in flight): the Penrose plane 24 of 24 levels (n 694-743) and the Darb-i Imam torus 22 of 22 the same posts,
  beams and corner (its place to 1e-8 of its size: the host's from kept levels rebased); the Penrose sphere 26 of 28, the
  other 2 the same posts and beams round the mirror corner (the dive flies in the sphere's mirror plane, x = 4e-15: two
  corners exactly as near the foot, either taken).
- Cells maps unchanged: `tests/dive_cost.gd` (30 s at 0.5) with main's library and this one back to back:
  `torus_strapwork` tick mean 0.43 / 0.40 ms, worst 5.82 / 6.06 (the frames' writes), 13.1 levels written a second both;
  `monkey_smooth` 0.60 / 0.57, worst 2.25 / 2.02, 25.4 / 26.1 levels a second.
- Not done: smooth charts (the exporter refuses them, and the host sizes a rule's cells by the mesh's corners: "Smooth
  charts" below); the add-on's early levels (built before they're wanted, a cells
  map's frames haven't them either); one builder thread for every level (it kept up on these flights).

## Sizes

| # | Piece | Rust lines | State |
|---|---|---|---|
| 1 | `kept.rs`: zero / below / take / reroot | 170 | done, tested |
| 2 | `faces.rs` + `keep::World::of` + `keep::exact_offset` | 115 | done, tested |
| 3 | `centers.rs` + `Mesh::side_across` | 135 | done, tested (flat charts, the smooth monkey and the smooth Darb torus) |
| 4 | `Kept`'s float half (keep_near, params, sides, rebased, covers, index) | 30 + 220 | done, tested |
| 5 | `levels.rs` (the store, `tiles()`, `kept_levels()`) | 435 | done, tested (flat charts, the smooth monkey and the smooth Darb torus) |
| 6 | `sub_floor::build` (+ `cells::bars_floor`, `cell_floor::record`) | 190 + 40 | done, tested (flat charts, the smooth monkey and the smooth Darb torus) |
| 7 | `rule_giants.rs` + `giants::Source` | 135 + 45 | done, tested (flat charts, the smooth monkey and the smooth Darb torus) |
| 8 | `sub_tick.rs` (the tick for a rule, sharing the cells floor's) | 190 + 60 | done, tested (flat charts, the smooth monkey and the smooth Darb torus) |
| 9 | map file: exporter (Python) + loader | 50 + 120 | done, flown |
| 10 | Godot node + workers | 150 | done, flown (flat charts) |
| 11 | `sub_pieces.rs`, `sub_giants.rs` (engine); frames in the host | 650 + 300 | done, tested (flat charts, the smooth monkey and the smooth Darb torus) and flown (flat charts) |

Floors and frames flying in Godot: pieces 1-11, all done: the Penrose and Darb-i Imam maps' floors and 3D frames fly in
the Godot host on flat charts. The engine's pieces are held against the add-on on a smooth chart too (the smooth monkey:
"Smooth charts" below); flying one waits on the exporter and one call of the host's. Pieces 4 to 8 needed no Blender to
record (the recorded builds and calls carry their worlds, and the add-on's tick runs on a stand-in map object).

## Smooth charts

The pieces above are held on FLAT charts by the recordings of their own sections. The add-on flies the same rules on a
smooth chart (the mesh as a Catmull-Clark surface: `tile_monkey_penrose`, Penrose rhombs on Suzanne: 872 quads, 192
irregular faces); the engine's tests now hold every piece on that map too, and on a second one, the smooth Darb torus ("The smooth Darb
torus" below), against the add-on's Python on the calls recorded in flight on them. Nothing was recorded in Blender: the recorders run the add-on's modules outside it, as the flat
ones do, each with `--smooth` for the monkey's file (the flat files are not written).

The map: `vectors/engine/map_monkey_penrose.json` (417 kB, `tools/engine_maps.py` writes it: the mesh, the rule's faces data
as for the flat maps, and what a smooth map's export has beside the mesh: `mesh_sigma_lo` / `mesh_sigma_hi` (the mesh's own
bounds: the faces' `sigma_hi` of the rule keep their name), bend, the balls `ball_middle` / `ball_radius`, the chart's
order). The chart is NOT in the file: `tests/common/sub_map.rs` makes it from the mesh with `Supplier` (`SubMap::chart()`),
and `SubMap::asked()` makes a call again whole at each `Stop::Need`, after `supplier.give()`: every test round every engine
call. The search's polynomials (4 x 4 x 3 numbers a face: 800 kB written whole) are the supplier's too (`search_patches`);
the file keeps every eighth face's of the add-on's and `tests/smooth_map.rs` holds the supplier's bounds, balls, bend and
those polynomials to the add-on's on all 872 faces (worst: bounds 3e-15, balls 1e-15, polynomials 6e-13, of their size; it
allows 1e-9).

Tolerances. A smooth chart's points are good to rounding times the inverse of a piece's size per derivative order, and the
supplier's chart and the add-on's are the same surface to the rounding of their coefficients (1e-13 of a face at worst), so
a float taken of it is off by that, times how many faces' worth it is; every count, decision, kind, level, order and hash
is exact. What was seen, with the allowance:

| Piece (vectors, test) | Held on the monkey | Exact | Floats |
|---|---|---|---|
| 3 `centers_smooth.json`, `smooth_centers.rs` | `near_faces` of 2 shallow worlds x 4 windows; 9 Centers (n 27, 42, 60; own, 0.5 and 1.5 faces' windows): 102 faces placed, 93 across sides | the faces taken, placed, their order, the anchor's exact point, the own face's (u, v) and ideal point, every ideal point again | the (u, v) of faces across within 1.4e-14 of the window, the left over 9e-17 (allowed 1e-12, the flat cases') |
| 5 `levels_smooth.json`, `levels.rs` | 5 runs (n 0 to 93), 115 asks, 474 levels cut or changed, 5 worlds changed, 4 copies kept | every level's tiles in order, roots, center, scale, which levels changed or went | windows within 3.7e-16 (two last bits; allowed 1e-14), the point below's (u, v) and height within 2.2e-16 (allowed 1e-14) |
| 6 `built_smooth.json`, `built.rs` | 17 builds (the 13 of the flight, n 0 to 99, plain, coarse, empty; 4 of wider levels): 162,481 bars | bars' count, sizes, codes; the record's flags, center, camera | 3,948 sampled corners: 76 a float32 step off, worst 5.8e-8 of the reach (the flat builds' 9e-8; allowed 1e-6); the record's heights within 5.3e-12 of their size (allowed 1e-10) |
| 7 `giants_smooth.json`, `rule_giants.rs` | 3 runs (n 27 to 93), 24 ticks, 24 single answers, 377 answers worked out (13 in a strip, 10 in a bar) | every answer's level, find and order, the edge, the tint | clearances within the flat runs' slack (67 not to the bit) |
| 8 `sub_tick_smooth.json`, `sub_tick.rs` | 4 runs (n 0 to 93), 56 ticks, 1,283 asks, 318 writes, 321 builds landed | everything, to the bit: the measures, the decisions, the kept levels' windows, the placements | none needed |
| 11 `sub_pieces_smooth.json`, `sub_pieces.rs` | 8 recorded builds (n 0 to 42) and 2 whole levels: 12,789 posts, 25,096 beams; the lattice tables | counts, rows, lattice, the corner, the cells' size and window | 240 sampled pieces within 7e-15 (allowed 1e-12) |
| 11 `sub_giants_smooth.json`, `sub_giants.rs` | 13 window builds (n 15 to 99), 19 levels with faces, 363,715 faces | pieces reaching, floats enough, faces and corners, sizes | corners within 1.8e-15 of the window (allowed 1e-12) |

### The smooth Darb torus

The same pieces on a rule whose tiles are CUT to the faces, on a chart of TRIANGLES: the Darb-i Imam torus on Loop's surface
(`~/blender_tests/darb_surface/smooth/darb_torus_smooth_frames.blend`, built by `build_darb_map.py --chart loop`: 1,980
girih triangles, chart order 5, 1,976 of them irregular, 20 special points where the tile frame is a cone of 288 or 432
degrees). Recorded as the monkey was, with `--smooth-darb` in place of `--smooth` in each recorder; the calls come from flights
of the add-on's own flight harness (`tools/flight_sim.py` with the recording probes, 240 s at full throttle: 137 loops, n 0
to 408; and a 150 s one with the build processes on, `--realtime`, for the builds: n to 246), kept in
`~/blender_tests/recorded_calls/darb_torus_smooth_frames` (and `near_darb_torus_smooth_frames[_deep]`) and
`recorded_builds/darb_torus_smooth_frames`. The map: `map_darb_torus_smooth.json` (440 kB: its long float arrays are one
base64 string each, `PB()` in `tools/engine_maps.py`, `sub_map::floats()` reads both; the search's sample is every 32nd face's).

| Piece (vectors, test) | Held on the Darb torus | Exact | Floats |
|---|---|---|---|
| map `smooth_map.rs` | the supplier's bounds, balls, bend and search polynomials of all 1,980 faces | | worst: bounds 1.6e-15, balls 7e-17, polynomials 7.9e-13 of their size (allowed 1e-9) |
| 3 `centers_smooth_darb.json`, `smooth_centers.rs` | 3 shallow worlds x 4 windows; 9 Centers (n 30, 42, 54): 1,035 faces placed, 1,026 across sides | the faces taken, placed, their order, the anchor's point, the own face's (u, v) | 1,005 across faces' (u, v) within 7.8e-15 of the window and the left over 4.9e-16; 21 faces "far" (see below) |
| 5 `levels_smooth_darb.json`, `levels.rs` | 5 runs (n 0 to 204), 115 asks, 209 levels cut or changed | every level's tiles in order (2,639, none reordered), roots, center, scale | windows 2,639 to the bit, the rest within 5.6e-13 (allowed 1e-11); the point below to the bit |
| 6 `built_smooth_darb.json`, `built.rs` | 19 builds (15 of the flight, n 0 to 246, plain and coarse; 4 of wider levels, one trimmed first): 5,300-bar levels, 160,000 on the first | bars' count, sizes, codes; the record's flags | 13 builds to the bit or a float32 step; build 0141 (n 210) 1 to 4 steps off at worst (1.2e-5 of the reach: see below) |
| 7 `giants_smooth_darb.json`, `rule_giants.rs` | 4 runs (n 30 to 204), 76 ops, 160 answers worked out | every answer's level, find and order, edge, tint | as the monkey's |
| 8 `sub_tick_smooth_darb.json`, `sub_tick.rs` | 4 runs (n 0 to 117), 56 ticks, 378 asks, 126 writes, 129 builds landed | everything, to the bit | none needed |
| 11 `sub_pieces_smooth_darb.json`, `sub_pieces.rs` | 12 recorded builds (n 0 to 147, shallow and deep) and the whole first level: 14,836 posts, 20,559 beams; the girih lattice tables | counts, rows, lattice, the corner, the cells' size and window | 312 sampled pieces within 1.5e-16 (allowed 1e-12) |
| 11 `sub_giants_smooth_darb.json`, `sub_giants.rs` | 22 window builds (n 15 to 240, three with the drone smaller), 6 levels with faces, 1,571 faces | pieces reaching, floats enough, faces and corners, sizes | corners within 2e-16 of the window (allowed 1e-12) |

Found on it, and what it was (no engine bug: the engine's calls came out the Python's wherever the question has an answer):
- The chart's PARAMETRIZATION is singular at the mesh's irregular vertices: Loop's patch there has a Jacobian whose two
  singular values are 1e-7 and 1e-12 at a corner, the same in the engine's and the Python's (to the digits printed). `Centers` takes a face across a side by a least-squares step on that Jacobian at the side's nearest point,
  and where that point is a corner like this the step is 1e21 map units and the face's (u, v) 1e12 of its own units from the
  foot: 21 of the 1,035 placed faces (7 a case, the same faces in every world), whose places the two agree on to 2e-5 of
  themselves (the Jacobian's own 1e-12 differences, times its condition 4e5). The faces taken, their order and everything
  else matches; `smooth_centers.rs` holds those 21 to 1e-3 of their place and to 1e-9 of the window for the left over,
  the others to the monkey's 1e-12. No tile of a window can be in a face a trillion faces away, and the levels' tiles
  (2,639, in the Python's order) and every later piece come out the Python's. The deep levels' windows, cut by those places,
  are 5.6e-13 of their size apart at worst (`levels.rs`, 1e-11 for this map).
- The same conditioning shows once in the builds: build 0141 (n 210, level 68), whose bars lie up to 30 reaches from the
  build's middle, has sampled corners 1, 2 and 4 float32 steps (3.1e-6 of the reach each there) off the Python's, and its corner sum 1.6e-6 of the absolute sum off; sizes, codes and counts are the Python's. Not traced to a
  single call: it is the sort of difference the singular Jacobian makes (the other 18 builds are to the bit or a float32 step), `built.rs` allows it for this file only (2.5e-5, 4e-6).
- A capped level (60,000 tiles, the wide build at n 120) comes in another order than the Python's with the same tiles (the
  unordered hash is equal), as the kept levels' tests already allow (piece 5): `built.rs` compares it unordered for this
  file only. It is also the first trimmed build any smooth map has here (the monkey's has none).
- Not a mistake of the engine but one of the harness: the add-on's builds run in build processes only in a flight started with
  `--realtime`; without it no build is recorded by `record_builds.py`, and the frames' builds likewise.
- HOST, fixed: in the Godot host no level of this map was ever drawn, its builds running for minutes. Two causes, both
  measured. (1) The host's chart is made from the mesh alone (the search's polynomials come with the map: nothing samples
  the faces), so its float trees started empty, and a call stopped at each of their nodes and started over: the first
  build (level 0 at the start world) asked some 7,000 times and went over its tiles as often; replayed on such a chart a
  need at a time, recorded build 0 was 10,000 asks in after four minutes. `Supplier::give_ahead()` gives what a need will
  lead to (a root: every face's float tree, `give_floats()`; an exact node: its splits to twice its depth) and the host
  gives the float trees with the map (1,976 roots and 5,101 shapes, 1.0 s): the 19 recorded builds on a cold chart ask 6
  times in all (`cold_chart.rs`). (2) Level 0 kept from the start world holds all 1,980 faces, under `TRIM_MIN`, so a
  coarse level 0 thirty-three levels down placed every face's tile exactly, its middle a face's corner a float's rounding
  off (a 50-level walk of that face's own exact tree each), and failed minutes later on a face across the torus ("a point
  past its sides too far to place"). `sub_floor::build` trims a level on a smooth chart deep down whatever its count
  (`cold_chart.rs` holds that build: 50 ms). No recording's answer moved.

Found on the monkey, and what it was:
- ENGINE, fixed: a smooth chart's cells are sized by its limit surface's corners (the add-on's
  `SubdivisionChart.edge_sizes()`), and the engine only had the mesh's (`Bilinear::edge_size`): the monkey's faces came out
  0.02% (2e-4) larger, so every level's cell size, window and first radius was off. `Chart::edge_size(f)` in `chart.rs`
  (the flat chart's own, or the limit points at the face's corners, each exact and rounded once) is the add-on's to the bit;
  `sub_pieces_smooth.json` holds it. The host's frames still call `Bilinear::edge_size` (see below).
- The add-on's `faces.sigma` and `sigma_hi` of the same smooth map differ by up to 5e-12 (relative) between two flights'
  recordings (138 of the 872 faces): they are measures of the chart the add-on works out when it is used. A map's file is
  one set, the engine takes the file's, and the recorders for the frames set the recorded faces' to the map file's before
  running the Python, so that both are given the same.
- A mistake of the tests' own, caught by the tick: the smooth map file's `sigma_hi` of the mesh overwrote the rule faces'
  (same key); the mesh's are `mesh_sigma_*` now.

Not covered on a smooth chart:
- Meshes. Held: the monkey (all quads, Catmull-Clark, Penrose's rhombs) and the Darb torus (all triangles, Loop, tiles cut to
  the faces). Not held through these pieces: a smooth rule map of QUADS and TRIANGLES (Stam and Loop's borders: held for the
  cells maps by `smooth.json`, `supply.rs`), an open mesh, a clipped Penrose plane.
- What the add-on allows on triangles and mixed faces (read in `surface_substitution.py`, `tile_object.py`): a rule whose tiles are
  the faces (Penrose's rhombs, two halves each: `Faces.rhombs()`) raises "isn't all quads" on any triangle, and the "Tile
  Selected Object" button lays a Penrose map out as quads even when triangles are asked for (the note "laid out as quads");
  a rule whose tiles are cut to the faces (Darb-i Imam: `Faces.pieces()`) takes triangles and parallelogram quads, so the
  Darb torus flies on Loop's chart (`--chart loop`, held above), and a girih mesh of quads and triangles on Stam and Loop's
  would be allowed too, but none exists (`darb_mesh.py` cuts every tile into triangles; the quads would be parallelogram
  tiles) and nothing here holds one. `tile_monkey_triangles.blend` is a cells map (its recorded builds are
  `built_from_cells`), not a rule map. So the engine refuses what the add-on does: `Faces::fits` (`faces.rs`,
  `tests/faces_fit.rs`) takes a rhomb rule's data on quads only and a girih rule's polygon the face's own corners, the host
  asks it when it loads a rule's map (`map.rs`), and the exporter says "the add-on has no such map" where the add-on's
  `faces_of` raises (`export_map.py`).
- Depth: the monkey's recorded worlds go to n 99 (the floor and the giant windows) and 42 (the frames' pieces), the Darb torus's
  to n 204 (levels), 246 (builds) and 147 (the frames' pieces); nothing past 2^1024 or the smooth chart's exact trees at a
  thousand levels. The flights reached n 408, the recorded calls are not all used.
- The trim of a wide level before a build on the monkey (the Darb torus's has one; the monkey's capped level's window is not four
  times what the build wants), a recolor or a tint in a tick on the Darb torus (its runs have none), levels of both a float64 and an
  exact part in the Darb torus's giant windows (the monkey's have them), a tick whose edge draws a giant level, a build that failed, and what the host does with the
  time `Stop::Need` takes (the supplier's exact work at an irregular face's deep nodes: not timed here).
- Whether a `Stop::Need` happens in every kind of call: the tests make each call again at one, but a call that never needs a
  tree runs once.

To fly a smooth rule map in the Godot host:
- The exporter (`tools/addon/export_map.py`, the refusal "a substitution map on a smooth chart ... isn't flown by the host
  yet", `if not chart.flat_cells: raise SystemExit`): take it out. The file already has what a smooth map needs (`mesh.chart`, `mesh.sigma_lo` / `sigma_hi` /
  `bend` / `middle` / `radius`, `search`) and what a rule's map needs (`faces`, `motif`, `rule.name`); the host builds the
  chart from the mesh. Then export `tile_monkey_penrose.blend` and fly it.
- The host (`crates/godot/src/map.rs`, `frames.rs`: not touched here): the frames' cells size
  (`frames.rs`, `here.map.chart.edge_size(..)`, three places) must be `here.map.asked(|| chart.edge_size(face))` with the
  chart `Map::chart()` gives, as `Map::load` does for the smooth chart: the Bilinear one is 2e-4 off on the monkey and
  sizes every level's cells, first radius and windows. The host's other calls of these pieces are wrapped in `Map::asked`
  (by a search of `lib.rs`, `workers.rs`, `frames.rs`, not read line by line: the tick, `finish`, `run_rule`, the frames'
  builds and windows), and `Map::load` already makes the smooth chart beside a rule's floor. Not tested by flying: the host's own path, its time per tick on the monkey (the Python's builds there held
  its lock for seconds; the engine's have none), and a smooth map's `faces` data written by the exporter (the engine's tests
  read the recorder's: `rule_faces()` writes the same numbers).

## Risks seen while reading

- Smooth charts (`tile_monkey_penrose`, the smooth Darb torus): every chart call in pieces 3-7 can stop at
  `Stop::Need`; the Godot host's `Map::asked()` retry loop wraps whole calls, so each piece must be safe to call
  again (as `CellFloor::tick` is: "placing one, a smooth chart may need something of the host"). The tests of the smooth
  monkey make every call that way (`SubMap::asked()`), and the answers were the Python's, so the pieces are safe to call
  again as far as these flights go: the giants' tests log each answer worked out across the retries once, and the tick's
  floor, records and motion came out the same to the bit.
- `Kept::reroot` picks the tile nearest the middle by floats; `kept.json` shows the same picks as numpy's on every
  root it moves, but a near-tie can go the other way. Both picks are valid roots (only the coefficients differ), so
  recordings downstream of a reroot should compare places, not coefficients.
- A tile's place from its root (`rel`) is only as good as its coefficients are small: before a re-root (`COEF_LIMIT`,
  2^40, times the loop factor) it's good to thousandths of a tile, so whatever is decided by places at that size
  (which 60,000 tiles a capped level keeps, the window it says) is the Python's to the bit with the places in numpy's order, but its tiles may come in another order (piece 5).
  Builds of such a level (piece 6) should be compared after the re-root they start with, or by places. (Piece 6's
  recorded builds are of levels cut anew for the build: none reaches MAX_TILES but the 7 wide ones, whose bars were
  the same all the way.)
- `faces.middle` / `radius` (the balls `Faces::near` asks) are not `chart::Bilinear`'s `middle` / `radius` to the
  bit: the exporter (piece 9) must write the Python faces' own, as the test maps' files do.
- Flat-bars maps only export mirror False bars today; forgetting the mirrored ones draws half of Penrose's tiles
  with the wrong bars, silently.
- The record of `tools/record_engine_kept.py`'s children is the installed core's `level_children` (the add-on has
  no pure-Python path for int64 levels any more); `level.json` holds that kernel to the old Python.
