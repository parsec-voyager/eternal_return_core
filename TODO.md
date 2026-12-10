# Eternal Return: the to-do list

One list for the add-on (`eternal_return`) and the engine and Godot host (`eternal_return_core`), in priority order:
the top is worked on first. Nothing is parked, only lower down. The order follows what would be noticed most when
flying, and changes as interests do. Kept current as items move.

Last updated: 2026-12-09.

Marks: `[~]` under way, `[ ]` not started. A finished item is deleted (the user's rule, 6 December 2026: git's
history has what was done).

## 1. Land what's in flight

- [~] The floor keeps up with a dive on the smooth and Darb maps (the user's, 9 December; the headset battery,
  `tools/quest_battery.sh`, found it on `darb_torus_smooth_frames`, and the Mac fails it too): the dive onto an
  extraordinary vertex of the Loop chart stuck (the point below was the vertex, 7 units off, with the surface at the camera)
  and is FIXED in the core (`Smooth.vertex_fix`, on in the Godot host: `surface_level` on the dive 0 of 1,800 frames off,
  depth 87 reached; the point below over a vertex right to depth 27, both the walk and the search of every face, in
  `tests/darb_surface_deep.rs`). Still open: the floor lags the dive (finest level about a third of the depth: the Darb
  floor builds fast enough, or queued so the finest levels the drone needs come first), depth 30 and past over a vertex
  (2.99 for 3 at 30; at 33 the expansions branch is wrong), and the add-on's Python has no such fix (Blender still
  sticks; porting it lets `Smooth.vertex_fix` go, with the parity vectors recorded again). The plug: every smooth and Darb map's flight tests on the Mac per change (not only the map being
  touched), and a check that the finest level is within a few of the depth after a dive.
- [~] Two pictures that jump outside a loop or a recenter in the headset's 60 s autopilot dive (`xr_loops`): on
  `darb_torus_smooth_frames` and `monkey_penrose_smooth`. Looked at whole (9 December night: `xr_loops --out` now saves the
  six frames before and after a jump; one `monkey_penrose_smooth` dive recorded and replayed): the two jumps are NOT pieces
  popping in. The frame-piece and giant-window counts don't change across them, and the strips show the camera sweeping
  past a huge flat slab's edge (a teal face filling half the view leaves it in 3 to 5 frames): real motion the detector
  reads as a jump. Replaying under five frames settings (build/ahead/margin/lead/fine) gave 1 to 3 such events each, no
  setting better (the same setting varies as much between runs). So there's no pop-in on this map to fix without a fade;
  open: tell the detector a slab sweeping by from a piece appearing (e.g. count only changes where the piece set
  changed), then look at the other map for a real pop-in.
- [ ] The smooth knot from inside (the user's, 8 and 9 December, headset screenshots): the strapwork pattern missing or
  flickering on the floor, and a giant slab of a frame suspended in the sky (a guess: a giant window's cut edge; a test:
  Detail 100). Neither reproduced on the Mac or in the headset's battery; the stats line now prints placed / faint /
  wants to catch it the next time it's seen.
- [ ] `monkey_smooth` at 7 to 11 frames a second in a fast dive in the headset.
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
- [ ] Whole levels of frames at no cost, and a third. Two of the coarsest levels stand all over the shape now
  (Whole Frame Levels, 7 December; the second outside Most Pieces, or it starved the levels round the drone). In
  the headset that is free on the strapwork torus (70.8 frames a second in its dive for 71.1) and costs the
  smooth knot's dive 6 (58.1 for 64.5); a third level holds 72 at a map's start, 45,000 pieces, and isn't tried
  in a dive outside the budget. To have them for nothing: far pieces drawn much cheaper (a box for a beam, a
  square post: some 85 triangles a piece now).
  Measured with tests/xr_whole.gd. The user's aim: "the scaling visuals to look no different than if these crazy
  geometries existed in real life", without costing significant frames.
- [ ] The headset's display going from 72 to 90 Hz by itself. Seen in tests on 7 December: lying on a table, its
  controllers asleep, the headset raises the rate some 35 seconds after a launch, as it changes how it tracks
  input; the app then runs at exactly 45 frames a second, and asked for 72 again the headset stays at 90. Not
  known to happen on a head, flying by radio: the log now says a change of rate (`xr: the display's refresh rate
  is ... now`), so the next flights' logs tell. If it does: find what holds 72 (the input mode, a hand tracking
  setting), or make 90 reachable.
- [ ] View Reach on a smooth map: its ticks over 50 ms found and fixed.
- [ ] Then: Detail back toward 100% in the headset, View Reach on by default if it fits, the icosahedron
  Sierpinski sphere from 67 to 72 frames a second.

## 4. Plane maps' slow start in the headset

- [~] Mostly gone on the 4 December build: the 3 x 3 Inferno plane and the Penrose plane start at 72 frames a
  second (plane maps started at 38 to 63 before the mesh upload and CPU fixes of that day).
- [ ] Its last two maps are under item 1: the plane of triangles, and the 2 x 2 strapwork plane's start.

## 5. Pointed throttle on the Quest controllers

- [ ] The hand whose grip is squeezed points the throttle; grip pressure is the amount, the triggers add more.

## 6. The look

- [ ] Outlines and materials against Blender's.
- [ ] A late fine level fading in over a few frames, not appearing at once.
- [ ] A coarse pillar filling the view at a map's start or low over a lattice.
- [ ] The fractal maps' colors as Blender's (its emission, MatCap and sun term; Godot lights them with its own sun).
- [ ] Should the frames count as ground for auto scale?

## 7. New combinations

- [ ] Frames on the Earth maps (standing on the tiles' ground).
- [ ] Google's 3D tiles on a sphere map.

## 8. Smaller port pieces

- [ ] Exact places past a float's range for a sphere map's instanced frames levels (very deep dives).
- [ ] The frames' fade (no exported map uses it).
- [ ] A waiting frames build asked again round a newer point.
- [ ] The Mandelbrot's own auto resolution folded into the shared one.
- [ ] Panel leftovers: "Saved for this map" note on the View tab, long attribution wrapping, `--tiles=` and
  `--over=` read through `Args.user()`, cycling maps onto the Earth starting a new Google session.

## 9. Blender on the Rust engine

Godot already calls the engine; this makes Blender call it too, so each feature is written once.

- [ ] Blender's tick as one call into the engine (the scheduler and worker threads in Rust).
- [ ] The add-on's flight features as a thin caller over the core.
- [ ] The giant functions redesigned (`parts.settle`, `surface_substitution.settle`, `level_bars`, `Tileset.walked`,
  `build_level`).
- [ ] Each Python module deleted once its Rust version has flown in Blender; `build_process.py` and
  `background.py` removed.

## 10. Housekeeping

- [ ] Map format and host interface written up as a spec with vectors.
- [ ] An aarch64 (Quest) CI job; a 72 to 90 Hz budget as a formal target.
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
