# Eternal Return: the to-do list

One list for the add-on (`eternal_return`) and the engine and Godot host (`eternal_return_core`), in priority order:
the top is worked on first. Nothing is parked, only lower down. The order follows what would be noticed most when
flying, and changes as interests do. Kept current as items move.

Last updated: 2026-12-10.

Marks: `[~]` under way, `[ ]` not started. A finished item is deleted (the user's rule, 6 December 2026: git's
history has what was done).

## 1. Land what's in flight

- [ ] The smooth knot (the user's, 8 to 10 December, headset screenshots): the strapwork pattern missing or flickering
  on the floor: not reproduced; `tests/surface_under_design.gd --glide` reads the design's share of the view along a
  glide, and every flight is logged now (`tools/flights.sh`), to be followed again when it's seen. And the giant block
  hanging in the sky: found (10 December, the user's flight followed again on the Mac to the screenshot's moment):
  one of the map's biggest beams lying on the floor where the surface rises ahead like a hillside, some 20 km off in
  drone meters; the fog has taken the far floor's fine design, and the huge dark beam still shows against it. Drawn
  where it is. The user's to say whether it should look otherwise (far giant pieces taken by the fog sooner than their
  distance says would not be as it would look in real air).
- [ ] A 0.3 to 0.4 s stall in `monkey_smooth`'s autopilot dive, some 21 to 25 s in (10 December, the Mac: 2 of 6
  runs, View Reach off; once with 14 to 24 frames a second for 5 s before it): one renderer call blocking, with the
  ticks themselves cheap. Possibly the user's 7 to 11 frames a second in a fast dive in the headset. `dive_cost.gd`
  now counts pipelines compiled while drawing (a stall of its own on Metal) and logs each second's most triangles
  and draw calls a frame and the video memory: 4 more runs, none stalled (2 of 10 so far), 0 pipelines compiled;
  the frame rate follows the triangles (1.4 million a frame at the start, 120 a second; 5.6 million at 16 to 19 s,
  56 to 61), where the stalled runs fell to 14 to 24: most likely the renderer's staging buffer waiting on a GPU
  already behind. In the headset the same dive's loops test runs (the battery). Next time it stalls, the log says
  what was drawn; a capture (Metal's, Godot's visual profiler) if that doesn't.
  (8 more runs on 10 December, View Reach on and off in turn too: none stalled; 2 of 18 in all.)
- [ ] The frames behind a fast dive in the headset (the user's flights of 10 December, from their logs: two to nine
  levels a second down a smooth map): a level's build takes 1 to 4 s of the headset's CPU (the longest 3.9 s on the
  smooth Darb torus), four under way at once, so the frames round the drone are those of some levels back. The hitches
  of those flights are mended (the frames' lead found on the builder's thread, the chart asked ahead of the drone, a
  far start searched not walked: 27 frames a second and 150 ms frames at a map's top, now 56 and 66); the builds' own
  time is not. `tests/xr_yoyo.gd` flies it. Where the time goes (the user's flight followed again on the Mac, each
  build over 0.3 s logged, "SLOW BUILD": 45 of them in 75 s, 0.3 to 2 s each on an M1 for 900 to 3,400 pieces, none
  asking the chart again): in the slowest, `Levels::tiles()`, the level's tiles cut from the finest kept level over
  the window with the levels between (0.9 to 1.7 s of a 0.9 to 2 s build; a cut another build is making is waited
  for, the floor's builds cut the same levels), then `lay()`'s `near::pieces_near()` and `distinct()` (20 to 620 ms,
  up to 0.2 ms a piece). Next: the levels a dive will want cut ahead of it, off the builds (as the chart is asked
  ahead since 10 December), and the cut itself profiled.
- [ ] The spectator view tried in Resolume or VDMX (the user's): spectator mode's picture goes out over Syphon
  (`ErSyphon`, only while an app reads): pick Eternal Return as a source, look at its colors and orientation, a
  steady 60, the delay beside the music. Left after it: the Syphon framework signed for a distributed app.
- [~] A fast drone no longer flies through what auto scale measures to (the user's, 5 December; the gamepad's 100
  newtons made it reachable): a step carries it at most half the way there (the core's `approach_share()`; an
  ordinary flight the same to the bit), and a surface map's world keeps up with a dive that fast.
  `tests/fast_approach.gd`: none through on the torus, the scenes or a sphere at 30 to 1000 newtons. Left, the
  user's to say: the Earth at 20 frames a second and 1000 newtons, grown up to a slope, still slides under it
  (closing it would cap skimming along a surface at 50 clearances a second); the add-on's own flight has the
  same hold since add-on 4b6b172 (a recorded input, so replays stay exact).
- [ ] The Earth's scaling, beyond the nearest surface. Two wishes: in a city, sized by altitude, so skimming along
  buildings' edges and diving up and down them doesn't shrink the drone; in the Alps, sized by altitude to an extent,
  but with the mountains' scale felt when skipping off their tops. Ideas, none built:
  - Only what's the drone's size counts: the distance to the ground as smoothed at the drone's own scale (the
    tiles' coarser levels), so a building or a summit passed is too small to count, and what's flown at and stayed
    on resolves as the drone shrinks onto it. One setting: how many drone sizes across a feature must be to count
    (0: the nearest surface). About a day; could serve every map.
  - Slow to shrink, quick to grow: the nearest surface, with the drone's shrinking limited in its own time, so a
    pass by a wall or over a summit is too brief to shrink it. About an hour, on every map; skimming one long wall
    would still shrink it in the end. A cheap first try of the idea above.
  - Sideways counts less: the nearest surface with level distances stretched, so walls beside the drone look
    further than the ground below. Fixes the city, not a summit.

## 2. Spectator view: the flight at 1080p60 on the Mac, for VJ output

The Mac runs the app as a follower (`--spectator`). The pilot (the headset, or a second window for tests) sends its
flight's state every frame: the map, the world's exact text, the drone's pose, size and clip, what's selected, the
head's turn. The Mac's map follows it and builds at the Mac's own detail. It never flies the drone itself, so the two
can't drift apart (their math libraries, their builds' timing and the Earth's tile loads all differ).

- [~] Spectator mode (`spectator.gd`; the panel's Spectators section, or `--spectator`): 1920 x 1080 at 60 frames
  a second (50 a setting) whatever the window, full screen on a display chosen, no HUD, out over Syphon while an
  app reads. Smoothed by showing the flight one update and the packets' unevenness behind, between the states
  either side of each frame's moment (not predicting): a pilot at 72 a second turning steadily, four fifths of the
  spectator's frames within 0.2% of its rate (32% spread as they came). Four views: the drone's camera, the
  pilot's head, chase, head orbit (keys 1 to 4 and C, the panel, or a Quest button: Spectators' View, unassigned
  till the user picks one), a dart standing in for the drone. Frame times at 1080p on the M1 Air (recorded
  flights followed): a steady 60 on the torus, a scene, a fractal and the Mandelbrot at half resolution; a sphere
  with frames 1.7% of its frames over 25 ms. Thirty minutes of the torus's flight followed, the Mac doing nothing
  else: 60.0 frames a second every minute, no frame over 17 ms after the first, no thermal warning (flying the
  pilot's deep dive as well on the same Mac, it followed at 51 to 59). The panel's switches checked
  (`tests/spectator_switch.gd`). Left: the views tuned by the user's eye
  (how far behind, how fast the chase turns); tried in Resolume or VDMX; holding a view from the Quest button.
- [~] Syphon out to Resolume or VDMX, written in the extension. The spike works (4 December): Godot's own Metal
  texture handed to a Syphon server each frame with no copy through the CPU, 1920x1080, about 0.2 ms of a 10.6 ms
  frame on the M1; a Syphon client received the app's picture, the right way up and colours (`ErSyphon`,
  `tools/fetch_syphon.sh` builds Syphon without Xcode, `tests/syphon_out.gd`). Left: wired into spectator mode
  (published only while an app is reading), tried in Resolume or VDMX itself, the framework signed for a
  distributed app. Spout or NDI later for the Framework Desktop (no Syphon on Windows or Linux).
- [~] In the headset: the Quest sends its state and the head's turn (Send to Spectators in its panel): done, at
  no cost to its frame rate (72 on the torus and a sphere with frames while sending). Left: flown by the user with
  the Mac beside it, the delay judged by eye (the two clocks differ, so it can't be read off the packets), the
  views tuned.
- [ ] The drone's body for the chase views, chosen once spectator mode works.

## 3. Cheaper frames far away and small on screen

Frames maps are bound by the GPU in the headset (Detail at 70% there to hold 72 frames a second).

- [~] The floor's levels a tenth as far apart in depth (7 December, the user's trial: "ill see how i like it"): a
  frame's sunk foot shows through the floor less (the plain surface 2% of its distance back, where it was 0.6% for
  every level drawn). Waiting on the user's flights: do they like it, and do far lines flicker in the headset
  (levels 0.06% apart are told apart to some 600 drone meters there)? If the feet still show: frames drawn from
  their ground up from outside too, which is exact; a floor of one layer (the design painted in the surface's
  shader) is the experiment offered beyond that.
- [ ] Only what's seen drawn (the user's plan, 10 December: "all frames load that are in view in front of the fog,
  facing me, and I facing them", lower detail as they get further and go into the fog, at 72 frames a second in the
  headset and 60 at 1080p for the spectator's picture; nothing seen may change, only what couldn't be seen stops being
  drawn). Waits on the user's go. Where it stands: a level's pieces are in 3 x 3 chunks the view culls whole; a level
  kept whole stands all over the shape, the far side of the body too, hidden only by depth; pieces a little way off
  have half their triangles in the headset (Plainer Far Arches); the headset draws 20,000 to 22,700 pieces on the
  smooth knot and monkey from 15 levels down and up, at 37 to 55 frames a second (the GPU: 31 to 41 ms a frame in the
  flights' logs), under Detail 70% and Most Pieces 24. In order, each measured in the headset before the next:
  1. What's behind the body not drawn: the map's own surface as the occluder, on any shape (the biggest saving:
     about half of every level kept whole).
  2. The view's culling finer: more chunks a level where that costs fewer draw calls than it saves pieces.
  3. The farthest pieces as boxes (some 85 triangles a piece now, 12 then), held to the same picture by comparing
     the two.
  4. Then Whole Frame Levels past 2 and Detail toward 100% as far as 72 frames a second allows (a third whole level
     is some 45,000 pieces, and in a dive it takes up Most Pieces: measured with tests/xr_whole.gd).
  5. Antialiasing in the headset, a setting of its own: none on the 3D view now (each eye is drawn at 2064 x 2208,
     some 25 pixels a degree; far thin lines stair-step and shimmer, which reads as grain); 2x or 4x, its cost
     measured.
- [ ] The headset's display going from 72 to 90 Hz by itself. Seen in tests on 7 December: lying on a table, its
  controllers asleep, the headset raises the rate some 35 seconds after a launch, as it changes how it tracks
  input; the app then runs at exactly 45 frames a second, and asked for 72 again the headset stays at 90. Not
  known to happen on a head, flying by radio: the log now says a change of rate (`xr: the display's refresh rate
  is ... now`), so the next flights' logs tell. If it does: find what holds 72 (the input mode, a hand tracking
  setting), or make 90 reachable.
- [ ] View Reach on a smooth map: its slow ticks. Found (10 December, `tests/dive_cost.gd` on `monkey_smooth`, the
  autopilot's dive, 1280x720 on the M1): with View Reach the frame rate falls to 22 a second and stays (61 to 121
  without), the GPU drawing the bigger levels; 24 to 67 ticks a dive over 20 ms (worst 46), each a renderer call
  waiting a frame for the saturated render thread, not the upload's size (126k corners take it 0.8 ms without View
  Reach; capping uploads at two surfaces a tick changed nothing). So the fix is the GPU's cost: the item above
  (cheaper far frames).
- [ ] Then: Detail back toward 100% in the headset, View Reach on by default if it fits, the icosahedron
  Sierpinski sphere from 67 to 72 frames a second.

## 4. Plane maps' slow start in the headset

Nothing open. (10 December, the headset: the plane of triangles, the 2 x 2 strapwork plane, the 3 x 3 Inferno plane
and the Penrose plane each hold 72 frames a second from their third second, the first two the app's own start, and
through a 30 s dive: the longest frame 15 to 19 ms.)

## 5. Pointed throttle on the Quest controllers

- [ ] The hand whose grip is squeezed points the throttle; grip pressure is the amount, the triggers add more.

## 6. The look

- [ ] Pops where builds land late (10 December, the Mac's battery run with other work loading the Mac):
  `darb_torus_frames` 5 pops in 60 s, the most 7% of the picture, where a quiet run has none (the most 0.4%); and
  `surface_level.gd` on `monkey_triangles_smooth` failing 1 run in 4 quiet ones (7 frames 25 to 35% off early in the
  dive, a surface build of 1.3 to 1.7 s at the start). Both are late builds: what the headset's slower CPU sees more
  of.
- [ ] A fine level of frames seen changing as its build lands (10 December, `xr_loops`' still view: each frame drawn
  again from the frame before's camera, so only what the map changed shows): one pop in a 60 s dive on
  `monkey_triangles_smooth`, 1.1% of the picture, the finest lattice in view thinner after a build; none on
  `monkey_smooth` or the smooth Darb torus, and loops and recenters change under 0.5% of the picture. The lone jumps
  `xr_loops` counted before were the camera passing through a piece (the still view's change there: 0). Goes with
  section 3's plan (what's drawn at a level's rim).
- [ ] Outlines and materials against Blender's: the frames' pieces and the floors lit as Blender's Rendered look lights
  them (`look.gdshaderinc`: the color times the MatCap and the sun's term, which the fractal maps have since 10
  December, within 1% of Blender's own picture of the same view); then the outlines.
- [ ] The plane of triangles starts inside a giant piece (10 December: every map's start pictured; it's the one
  whose view is filled, three flat colors). Its anchor is 2/5, 2/5 of its triangle, and the camera 6 units back
  from it lands in a coarse level's piece. With the anchor at the triangle's middle (1/3, 1/3: the middle of a
  triangle at every level) the start is open (tried on a copy of the map file). Waits on the user's go: the test
  map's .blend is rebuilt with it and exported again. (Low over a lattice a coarse piece can fill the view too:
  pieces flown into stay drawn, by design.)
- [ ] Should the frames count as ground for auto scale?

## 7. New combinations

- [ ] Frames on the Earth maps (standing on the tiles' ground).
- [ ] Google's 3D tiles on a sphere map.

## 8. Smaller port pieces

Nothing open. (Exact places for a sphere map's instanced levels: none needed. Both layouts flown 1200 halvings deep at
twice the usual rate, 10 December: no built level ever without a place, which `sphere_frames_flight.gd` now fails on.)

## 9. Blender on the Rust engine

Godot already calls the engine; this makes Blender call it too, so each feature is written once.

- [ ] Blender's tick as one call into the engine (the scheduler and worker threads in Rust).
- [~] The add-on's flight features as a thin caller over the core (R6's Blender half: flight.py's FlightFeatures, 2,000
  lines that read and write the drone directly, becomes a caller of the same flight Godot's host flies). In so far
  (10 December): `_native.Features` (the core's features.rs) flies the 13 recorded add-on flights (vectors/features)
  within the core's tolerances; the Godot host's flight front end is its own crate, `eternal_return_flight` (the
  scene's settings made into a flight, scaling configs, the selection's rules, the drone flown by raw axes), and the
  binding has it as `_native.Scene` and `_native.Drone` (test_engine.py's test_drone). Then, each checked first:
  - [~] b. The shadow run in the add-on: tools/core_shadow_probe.py (a flight_sim probe; tools/core_shadow_all.py flies
    every recorded scenario and the maps' flights) flies a `Drone` beside the add-on's own flight, each tick from the
    add-on's pose at its start (Drone.follow()), by the raw axes it read and a `Scene` of the scene's settings as the
    exporter writes them, the selection measured as the add-on measures it (an object's origin and mesh, a sphere's or
    surface map's center and point below, an endless fractal's shapes), the host's own moves given to it as relabels
    (a map's loops and recenters, an endless anchor's, Keep Drone at Origin's world moves), the flight sticks at rest
    but while orbiting (the add-on's physics moves the drone between ticks), gravity's pull compared by starting each
    tick with the velocity the add-on's pull takes away in a step (what's left is how far apart the pulls are), the
    physics' frame the Drone object's turn, a click's config in the settings the Scene is made from (the scale's limits
    a tick later, as the add-on reads them before its click), each config also applied by the core
    (Scene.apply_config(), as stage c will) and its settings checked against the add-on's. Agreeing tick by tick (10
    December, to float32's rounding), all in tools/core_shadow_all.py: the 13 recorded scenarios, wrap, dives at the
    flat Darb torus's vertex (loops, recenters, full throttle: stop at surface's crossing), the cube sphere (a loop),
    the gem galaxy (28 loops, recenters, the world moved), gravity (toward the selection, to its mesh with auto scale
    and tidal lock, let go down the drone's own Z; on the Habitat along its turned Split Axes; on the Earth to the
    ground below), scaling configs (the Gyre's and the Habitat's clicked, one whose scale range loops the drone into
    it, a let go's default_config), Mandelbrot (a dive of 82 loops, a climb of 29) and the Earth planet (loops by 8,
    recenters). Left: the Earth of 3D tiles streams no tiles headless (no window draws), so its flight there measures
    to the valley level it starts with, not the ground: its valley levels (sphere.follow_base()) want a flight with
    tiles, in a window.
  - [~] c. The switch: the add-on's Extras has "Fly by the Core (Experimental)" (flight_options.core_flight, off by
    default; add-on df2f1fe, core 0.22.0 shipped): on, the drone is flown by a `Drone` once a frame (fly_core_frame():
    the 0.01 s ticks beat against the 1/60 s frames, a judder; once a frame, even), its pose written to the rig and
    get_camera_matrix(); the add-on keeps picking, the selection and its configs, the HUD (readouts from the core's
    state()), Record Camera, Keep Drone at Origin (Drone.rescale()), the sound, and the maps' own moves (add-on 92f5884:
    sphere, surface and endless maps' loops and recenters decided by the add-on's own code, their drone part given to the
    core's drone as relabels, as the shadow does; the core's flight never held at the limits on a map whose world
    loops, as Godot's). Checked (tools/core_flight_check.py, against the add-on's own flight): the 13 recorded
    scenarios 0.3 to 1% apart (the per-frame against per-tick physics); the Darb torus, the cube sphere, the Blue
    Marble Earth and the gem galaxy dives the same loops and recenters, heights 0.2 to 3.5% apart, no jumps; off, frame
    for frame the same as before. Then (add-on 3b53b84) a Mandelbrot floor (the add-on's loops and mandelbrot.loop(), the
    core's drone relabeled about the point below: the dive 82/84 loops, no jump) and an Earth of 3D tiles
    (sphere.floor_move() as the core's floor(), follow_base() a tick at a time; untested with tiles, which don't stream
    headless), and the add-on's scale limits kept on a scene without a loop (the core kept none there: a minute of
    scaling down took Blender's float32 drone to scale 0). Falls back only with Record (inputs) on or a parented
    Drone. The scale's limits without a loop, the core's side: the flight crate's Live::set_hold_limits(), the binding's
    `Scene(..., hold_limits=True)` (the scene's limits held where it doesn't loop, never on a surface map; the core's
    features hold any finite limits, and now fit them with nothing selected too, as fit_scale_range()). The add-on
    flies by it since core 0.23.0 (add-on fb68596: its held_limits() keeps its own clamps, the loop by 1 retired).
    A review's four
    findings fixed (add-on 6765045..23470b5: the tilt at rest, the HUD's readouts in the add-on's meters, the scale
    held where a map's host can't loop, Reset Scale and Reset Locations mid-flight). Left: those two fallbacks, a world
    moved off its first coordinates before a flight (the core's drone drifts toward the target, the add-on's flies
    straight: the same on main before the fixes, tools/probes/reset_mid_flight.py shows it), the maps' loops in the frame-change handler in a windowed Blender, and the
    user's flight with the sticks (the Earth's tiles and a Mandelbrot floor among them).
  - [ ] d. flight.py's own pose math deleted (scale(), _loop_scale(), auto_scale(), tidal_lock(), orbit(),
    gravity_pull(), stop_at_surface(), the odometer, controls.convert()), and the features vectors recorded from the
    core's side from then on.
- [ ] The giant functions redesigned (`parts.settle`, `surface_substitution.settle`, `level_bars`, `Tileset.walked`,
  `build_level`).
- [ ] Each Python module deleted once its Rust version has flown in Blender; `build_process.py` and
  `background.py` removed.

## 10. Housekeeping

- [ ] The point below a camera far to the side of a vertex of many faces, still inside its first cell, deep down: from
  2^150 cells a cell by face 594's vertex of the smooth Darb torus is 1e13 units, and a camera 1e9 units to the side
  of the vertex gets the vertex for its foot (the search's rungs from a vertex start a cell out; none inside one).
  Tested on 10 December: right to 1e6 units to the side at every depth to 2^300, and right at any depth to 2^100.
  Not reached by flying: a dive would have to be aimed at the vertex to one part in 2^129, or fly 3e8 heights
  sideways from it. Rungs inside a cell (3^-k) would mend it.
- [ ] A 72 to 90 Hz budget as a formal target.
- [ ] PC VR confirmed.
- [ ] Old agent worktrees cleared out.

## 11. Later ideas

- [ ] Faces of five or more sides taken as they are (today a build script cuts them into triangles).
- [ ] Cosmetics, if seen: beam ends on uneven meshes, pinholes on bent quads' floors, speckled crossings far away,
  strapwork bends on arbitrary meshes.
- [ ] A hyperbolic map, as a separate place to fly.

## Waiting on a verdict

- Detail at 70% in the headset; half-resolution sphere maps.
- The Penrose and Darb-i Imam maps' look in Godot against Blender's.
- The sphere frames' departures from the add-on (motion measured from the point below, the first level at least 1,
  the corner guard).
- The deep trim on smooth maps (a coarse floor level deep down is cut to what's near the drone, where the add-on
  would not).
