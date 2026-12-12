# Eternal Tide: the to-do list

One list for the add-on (`eternal_tide_blender`) and the engine and Godot host (`eternal_tide`), in priority order:
the top is worked on first. Nothing is parked, only lower down. The order follows what would be noticed most when
flying, and changes as interests do. Kept current as items move.

Last updated: 2026-12-12.

Marks: `[~]` under way, `[ ]` not started. A finished item is deleted (the user's rule, 6 December 2026: git's
history has what was done).

## At a glance

Every open item in one line, in the list's order (`[~]` under way). A1 is section 3's "Only what's seen drawn".

1. Land what's in flight
   - [~] Build-free floor, cells maps (11 December): the headset's numbers.
   - [~] Build-free floor, substitution maps (option B, 12 December): speed work, the headset's numbers.
   - [~] The headset's main thread in fast dives: research, then the user's choice on more cores.
   - [ ] What the batteries found on 11 December (Penrose plane past the fastest dive, frames behind, ...).
   - [ ] The Penrose plane's floor changing in the floor dive at 3 heights a second.
   - [ ] `monkey_smooth`'s rare 0.3 s stall.
   - [ ] 72 frames a second in the headset on every map.
   - [ ] The frames behind a fast dive in the headset.
   - [ ] The spectator view tried in the user's VJ software.
   - [~] A fast drone no longer flying through auto scale's target.
   - [ ] The Earth's scaling beyond the nearest surface.
2. Spectator view: spectator mode, Syphon out, the headset sending its flight, the drone's body for chase views.
3. Cheaper frames far away and small on screen
   - [~] The floor's levels a tenth as far apart in depth (waits on the user's flights).
   - [ ] **A1: Only what's seen drawn** (waits on the user's word):
     1. Levels kept whole: nothing past the floor or the fog.
     2. The farthest pieces as boxes.
     3. The floor's far levels cheaper.
     4. One rule for every level (in view, short of the fog, over a pixel; detail by size on screen): levels kept
        whole, the instanced/giant split and three settings retired.
     5. Antialiasing in the headset.
   - [ ] The headset's display going from 72 to 90 Hz by itself.
   - [ ] View Reach's slow ticks on smooth maps.
   - [ ] Then View Reach on by default, the icosahedron Sierpinski sphere at 72.
4. Plane maps' slow start in the headset: nothing open.
5. Pointed throttle on the Quest controllers.
6. The look: pops where builds land late; a fine frames level changing as it lands; outlines and cavity against
   Blender's; frames as ground for auto scale?
7. New combinations: frames on the Earth maps; Google's 3D tiles on a sphere map.
8. Smaller port pieces: nothing open.
9. Blender on the Rust engine.
10. Housekeeping: the add-on into this repo and the internal names; the far-side vertex case; a 72 to 90 Hz budget;
    PC VR; old worktrees.
11. Later ideas: faces of five or more sides, cosmetics, a hyperbolic map.

Waiting on a verdict: see the end of the list.

## 1. Land what's in flight

- [~] The floor in the user's fastest dives: a cells map's levels drawn with no builds (11 December, the Godot host:
  `crates/engine/src/ground.rs`, `crates/godot/src/patches.rs`). Their knot flight of 10 December has dives of 16
  levels a second while the drone goes 40 of its own heights a second over the floor; a level's build lands 0.2 to
  0.3 s after it's asked, 8 to 12 heights on, so no fine level was ever where the drone was (the floor black or one
  color for a frame or a few). Now each level is placed every frame by its lattice under the drone: the fine and
  middle ones one shared mesh of the cells' motif (a patch), the coarse ones their bars cut to a box round the foot,
  and the plain surface under them pushed back by its floats' error when it's levels old. Near a side of the drone's
  face the faces across it (round a corner, all of them) are drawn the same way, each cut at its own sides, so a
  dive down a mesh's edge needs no builds either (`torus_strapwork` starts its drone over one). Flown 14 s with only
  the floor drawn, frames with under a fifth of the usual pattern, built and now: the knot at 16 levels a second 12
  and 0, the triangles' plane 124 of 287 and 0 (31 and 42 to 54 frames a second), the smooth monkey 74 and 0; the
  strapwork torus from its start 20 of 515 and 0; the user's own flight followed again, its fastest second 0.016 of
  pattern and 0.079. Fewer triangles a frame than the builds (the plane 2.0 and 3.0 million with every pass
  counted). `--built-floor` flies the old way.
  Left:
  - The headset, measured 11 December (30 s autopilot dives, the frames drawn too, built and now): at some 15
    levels a second the strapwork torus 65.5 and 67.5 frames a second (8 and 2 of 26 s under 65), `ico_triangles`
    63.3 and 67.2 (20 and 4 under 65); the knot at 8 levels a second 67.9 and 68.4; the user's knot flight followed
    again 70.4 as before. Fewer triangles a frame (the torus 0.92 and 1.01 million). At 35 levels a second, over
    twice the user's fastest, the torus is 42 to 45 either way: the tick is 11 ms there (decide 4.5, the frames 5).
    The patches cut at a face's sides cost nothing seen. Left for the eye: the user's own fast dives.
  - Where it's still built: a level whose cells are too big for its face's bend (the top dozen levels of a torus
    of flat trapezoids, any smooth map's first few), and where two corners or opposite sides of a face are in
    reach at once (the top of every map).
  - A backdrop that changed color in one frame, once: `plane_2x2_triangles`, the battery's 30 s floor dive (3
    heights a second), 6.7 s in: the part of the view behind the bars went from one level's color to the next's
    (16% of the picture; `/tmp/er_mac_battery3` that day, gone with the folder). Not seen in two more runs. The plain
    surface's tint is the engine's (the core it takes to hold the view), what's drawn over it the host's cuts: the
    two may differ for a frame as the holding level changes.
  - What's left in a slow dive on the Mac, 30 s with only the floor drawn: 0 to 5 changes of over 1% of the
    picture a map, the most 4 to 6% (the built floor's are as many there). Some are a cut level's outlined cells
    moving to where the drone is at a re-cut, all at once where a patch's move a cell at a time.
  - The substitution maps (Penrose, Darb) have no lattice to place a patch by: their floors are built as before.
  - The coarse levels are cut again every few levels of a dive (0.2 to 0.4 ms each, one a tick): 0.3 to 0.7 ms of
    a tick in all.
  - Blender's floor is built as before (its frame rate is parked; the user flies in Godot).
- [~] The build-free floor for substitution maps (Penrose, Darb-i Imam): option B, the user's go on 12 December.
  What the cells maps got on 11 December, by the rule's own tiling (`crates/engine/src/sub_ground.rs`,
  `crates/godot/src/sub_patches.rs`): what a tile becomes j levels down is the same for every tile of its kind and
  mirroring, turned as the tile is (a supertile: tested for both rules, Darb-i Imam's decagons as drawn, their
  outlines' strips cut otherwise); each level is its supertiles' meshes (made once) placed at the tiles j levels
  up near the foot (a rung a level: the kept levels' own cut from the level above, roots moved near the foot, kept
  while it covers), a node a level, face, kind, mirroring and outlined-or-not, its instances (and which are
  outlined, by the drone's distance) written again only when the foot or the drone's height has moved on; a level
  whose tiles are bigger than the sight cut near the foot (the cells' cut, `ground::Cutter`); a face whose sides
  come in cut at them in the shader; a level's share shown eased over 4 frames. Each node's origin is the foot (at a
  face's root, some millions of map units off, a coarse level came out over the camera: the floor all one color).
  What a build draws by its window was first kept so each frame in the shader: the bars along the window's edge came
  and went as the drone moved, some 150 pops in the battery's floor dive (built 2); written per supertile, 2.
  Measured on the Mac (fast dive at 16 heights a second, the floor alone, frames under a fifth of the median
  pattern, built and now): the Penrose plane 78 and 0 (0 at 32 too, built 102), the Penrose torus 84 and 0, the
  Penrose sphere 76 and 0, the smooth Penrose monkey 0 and 0; the Darb-i Imam torus 4 and 4 (its pattern 0.032 and
  0.034). At a moment of a dive held till its builds are in: the plane 1 to 1.9% of pixels apart (a fine level reaches
  a little further than a build's window), the Darb torus 0.08 and 0.15% (two built runs: 0.09%). The tick's own share
  some 2.3 ms on the Mac in that dive.
  The headset (12 December, the build before the speed work below): order, level and hover pass on the plane, the
  smooth monkey and the smooth Darb torus, and the frames keep up as never before (the plane's fast dive 0.3 s
  behind, 30 s the day before); but the plane's fast dive at 36 frames a second (66 built), the monkey's 64 (70):
  the main thread is the limit (97% of its core; the app has cores 3 to 5 of the six, the system and every other
  app 0 to 2). Of the main thread our tick was 60% (placing the supertiles 18.5%, of it 12.8% MultiMesh counts set
  anew; the rungs' and near cuts 13.8%; the frames 13.7%; powers of phi worked out in big numbers 7.6%) and
  Godot's drawing 40%. The smooth Darb torus's fast dive with only the floor drawn failed there (37 of 740 frames
  under a fifth of its pattern; 0 the day before), passing on the Mac: its curved faces are built, and builds lag
  at the lower frame rate.
  Since (the Mac's fast dive, the floor's share of the tick 3.8 to 1.8 ms): a node written again for the drone's
  height only when a tile's outlined-or-not would change (a band of heights kept with it), MultiMeshes with spare
  room (the count set only when it outgrows it: setting it makes the buffers anew; the frames' too), powers of phi
  kept by exponent (worked out in numbers as many digits as the dive is deep, the frames asking every level's
  twice a tick: part of the tick growing with depth), and a loop's last world kept placed. A rung cut from the rung
  above by its own frames instead of exactly was tried and taken out: on curved maps it kept too few tiles, and the
  levels cut from those fewer still, till the Penrose torus's fine levels had none (the battery's fast dives blank).
  Left:
  - The headset: the speed work measured there, the smooth Darb torus's fast dive again.
  - A face across a side on a curved map is drawn by its own frame at its root (a smooth face past the patches'
    flatness is built as before: the smooth monkey's coarse levels, the smooth Darb torus's).
  - Blender's floor is built as before (its frame rate is parked, as for the cells maps).
- [~] The headset's main thread in fast dives (12 December, the plane's fast dive at 16 heights a second, the build
  before the speed work: 36 frames a second, the main thread 97% of its core). The app is given cores 3 to 5 of the
  six (the system, the compositor, tracking, the browser and every other app run on 0 to 2, so nothing the app does
  takes their CPU; only heat, the battery and memory's bandwidth are shared); in that dive cores 3 to 5 were 80 to 90%
  busy (the main thread, two builders at 81 and 29%, the giant levels' thread 16%). The main thread: our tick 60%,
  Godot's drawing and the driver 40%. Next: the speed work's build measured there; then, on the user's choice (they
  want the research's results and the costs first), using more of the app's cores (a worker cutting the floor's
  levels ahead of the dive; Godot's render thread, which 4.7 calls experimental), weighed against the frames' builds
  on the same cores; or fewer floor nodes (Godot's drawing goes by them).
- [ ] What the batteries found on 11 December (`tools/mac_battery.sh`, `tools/quest_battery.sh`: since that day
  they fly every map at the pilot's fastest and twice it, and the pilot's own flights again at their speed and
  twice it; all the user's to have mended before A1), most seen first:
  - The Penrose plane's floor past the user's fastest dive: `plane_penrose_frames` FAST FAIL on the Mac at 16
    heights a second (35 loops, some 50 of its levels a second: one and a half times the user's fastest), 55 to 85
    frames of 700 to 870 with under a fifth of the pattern; at 12 heights a second 5 of 931, at 8 and 4 none. The
    headset's picture-read fast dive passes (its frame rate is lower, so the dive is slower). A substitution map's
    floor is built, no lattice to place a patch by: two dozen of its 55 levels are being built again at once, a
    million corners waiting for the uploads, which take two surfaces a tick before the renderer stalls. Most
    rebuilds are the outlines following the drone and levels built higher up and now four times too big
    ("overbuilt"). Tried and taken out on 11 December: no overbuilt rebuilds in a fast dive (worse at every speed:
    those builds do more than draw less), uploads for a time budget a tick (the renderer stalls). The user chose the
    build-free floor for substitution maps (above) over no outline rebuilds while diving.
  - The frames behind in fast dives, in the headset: the smooth Darb torus 7.8 s of 28 (its finest level up to 8
    behind), `ico_triangles` in the user's own flight 6.9 s of 117, the torus and `ico_triangles` in the
    autopilot's dive all the time (below). The user's smooth Penrose monkey flight of 11 December (20 minutes,
    some 250 levels down): a frames level behind a second or more in 110 of its 139 seconds at 72 Hz (and nearly
    all at 90), the longest 28.6 s, up to 75 levels behind; the floor behind 33 s, up to 164 builds waiting.
  - The headset's tick in deep fast dives, still growing with the depth (profiled 12 December: simpleperf, the
    autopilot's dive at 32 heights a second). Mended that day: placing worlds (the giant levels keep a world a loop,
    all placed again at every loop; now kept with their exact points, and powers of two by shifts): the end of a
    30 s dive some 1400 levels down, the strapwork torus 58 to 61 frames a second, `ico_triangles` 55 (30 before,
    under the profiler). Left, by the profile: the frames' giant levels walk every level of the dive each tick
    (`frames::Giants::tick`, 13% of the main thread, a level's checks each), their writes and MultiMesh counts (14%),
    and the places themselves (14%: still a thousand differences and quotients a loop a thousand levels down, each
    as long as the dive is deep). The Mac's decide at 1250 levels down 0.9 ms (4.4 before).
  - The headset's refresh rate: in the user's flights of 11 December it went 72 -> 90 Hz by itself in stretches of
    15 s and more (18 of a smooth monkey's 20 minutes; Earth's 4 s), the app then at exactly half of 90. Since 12
    December the app asks for 72 from its first second (and again on any other): three test dives stayed at 72 where
    two had gone to 90 15 s in. The next flights' logs say whether it holds on a head (their seconds' "hz").
  - The smooth Darb torus's floor behind 3 to 4 s of the user's flight followed again in the headset (6 s on the
    Mac).
  - One-frame changes of a substitution map's floor in the slow dive (3 heights a second, the floor alone, the
    Mac): the smooth Darb torus 7, the most 30% of the picture; the smooth Penrose monkey 11, the most 13%; the
    Penrose plane's most 20%.
  - A flight followed again isn't the flight: the user's torus and `ico_triangles` flights of 10 December ran 66.6
    and 59.3 frames a second in their own logs and 70 followed again. Their flights of 11 December on that day's
    build: at 72 Hz `ico_triangles` 64.1 (66.7 in its first 100 levels, 50 to 51 diving 100 to 800 down: the places
    above), the torus 65.4; at 90 Hz 45. Their next flights, at 72 Hz with the places mended, say what's left.
- [ ] The Penrose plane's changes in a fast dive (`plane_penrose_frames`, `--autopilot=50 --dive=3 --only=floor`,
  20 s: 3 of over 1% of the picture, the most 9%): not looked at. The cells maps have none since 11 December (the
  smooth knot and monkey, the strapwork torus and plane, `ico_triangles`: 0 each), two things mended that day:
  - The far bars' paints. A level's far cells are drawn with the design's cores alone and its near ones with the
    outlined pieces, and the cores' paints were numbered apart from the colors' table: the strapwork's diamonds were
    the palette's color far off and their own near, changing color as a level was built again (the knot: 12 to 29
    changes in 20 s; the user's "strapwork pattern missing or flickering" in part). Taken for the outlines landing
    late: with the map's outlines off there is one motif, so they went. Tried on that reading and taken out, each
    with the count unchanged: outline faces faded by distance in the shader, a level keeping its window when built
    again, a stepless fade, a fading level blended over what's under it, and the re-cut's margin, the shrinking
    rebuilds and the quality builds' priority by the map's tunables. Kept: `settle::Tunables::dive_lead`.
  - The write budget. The add-on's tick writes so many faces at most, a fade's step counted as its level's; in the
    Godot host a write costs nothing (the mesh is uploaded before the floor has it, a fade's step is a shader's
    number), and under the budget a level's fade step used up the tick: on the triangles' strapwork 28 finished
    builds stood waiting, coarse levels seconds late over the tint (5 to 12 changes, the most 13%), and the
    strapwork plane's at its loops were the same (6 to 15). The host has no budget now.
- [ ] A 0.3 to 0.4 s stall in `monkey_smooth`'s autopilot dive, some 21 to 25 s in: 2 of 18 runs on 10 December
  morning, none in the 12 since that evening's fixes (the longest frame after the start 19 to 33 ms; each run's
  flight log kept by second). Most likely the frames' lead, a walk of 100 to 460 ms in the tick on a far start,
  which went to the builder's thread that day. Seen again, the flight's log says where the frame's time went.
- [ ] 72 frames a second in the headset on every map (the user's goal, 10 December: "60 on Mac, 72 on Quest for
  everything"). Their two long flights of that evening, from their logs: `torus_strapwork` 11 minutes, a third of
  its seconds under 65 frames a second (the least 44); `ico_triangles` 18 minutes, over half under 65 (the least 21).
  No hitches (the longest frames 28 and 138 ms): the GPU. A second holds 72 where its frames' GPU time is 11 to 12
  ms, 60 to 68 at 14, 45 to 60 at 17 to 19, and the pieces drawn are the same in every band (10,000 to 10,900): it
  is what fills the view, not how many pieces. (The "app's work" of 40 to 55 ms in the headset's logs is the wait
  for the compositor's next frame, not the CPU.)
  Measured that night (`tests/xr_gpu.gd` at a moment of the user's own flight, `--replay-from`, `--replay-hold`;
  `tools/gpu_segments.py`): at the 572nd second of the `ico_triangles` flight the lit materials took the GPU 23.9 ms
  a frame (32 frames a second) and Blender's look, unshaded, 12.1 (63): Godot's lighting was half the frame. And the
  app had never asked the headset for a performance level: it flew with the GPU at 456 MHz of its 640 and the CPU
  under its top; it asks for the sustained high one now (`xr.gd` perform()). With both, `xr_yoyo.gd`: the smooth
  knot's mean 55 to 67 frames a second (its least 37 to 48), the smooth monkey's 45 to 63 (22 to 36), the smooth Darb
  torus's 67 to 70 (56 to 67, no second under 65). Left at that heavy moment, of 12.1 ms: the floor 2.6, the frames
  3.2, the fog in the materials 1.3; foveation changes little now; the 3D scale costs (an upscale pass).
  What's left is the triangles (11 December, the dive-and-climb test's log, which now says each second's most
  triangles and draw calls): the headset's low seconds on the knot and the monkey, 36 to 56 frames a second, are
  those with 2.5 to 2.8 million triangles in view, and its later rounds, which held 72, look at less (0.1 to 1.8
  million: the test drifts off the body; "the first pass" was not the cause). Of the monkey's 2.45 million under
  the headset's settings (`tests/draw_counts.gd`): the floor and the plain surface 0.96, the two levels of frames
  kept whole 0.63, the other frames 1.03 (0.43 more without Plainer Far Arches). The view's culling by finer
  chunks saves 3 to 5% (5 x 5 and 7 x 7 for 3 x 3, at two and three times the draw calls): not worth it. So
  section 3's plan ("Only what's seen drawn"), in the order it has there.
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
  up to 0.2 ms a piece). Since (10 December, late): the host builds a dive's levels before they're wanted, as the
  add-on does (its early levels, which the host had never had), led by how long a build takes to land, and its
  builder takes the level the drone will be at first where it took the coarsest: the user's Darb flight followed
  again on the Mac, the frames' finest level behind the drone 6 to 11 of 72 s where it was 19 to 20
  (`flight_report.py`'s "the frames ... behind"). In the headset, the same flight followed: behind 15 of 72 s
  where it was 25. Then (11 December) a frames build no longer waits for the floor's cut of its level
  (`Levels::tiles_apart()`: it had stood idle a third of its time): flown six times in turn on the Mac, the frames'
  finest level behind 14 to 19 of 75 s waiting and 7 to 8 cutting their own, the floor no further behind. A second
  builder thread changed nothing (`--builders=2`). Then the chart's own work in a build (`Smooth::point()`,
  `evaluate()`: most of what was left): a point of an irregular face walked down its face's tree to the first
  regular piece, taking the trees' lock some ten times, six threads at it; each thread now keeps the last leaves its
  walks ended on, and a point inside one is on it with no walk (the same leaf, the same numbers). The user's Darb
  flight followed again on the Mac: builds over 0.3 s, 35 to 45 in 75 s and up to 2 s before, 12 to 14 and up to
  0.8 s; the frames' finest level behind 1.6 and 2.4 of 75 s (7 to 8 before, 19 to 20 on 9 December), the floor
  behind 1 s for 3 to 5. Left: the same flight followed in the headset (25 s behind of 72 at first, 15 with the
  early builds; not measured since), whose cores are a third as fast.
- [ ] The spectator view tried in Resolume or VDMX (the user's): spectator mode's picture goes out over Syphon
  (`ErSyphon`, only while an app reads): pick Eternal Tide as a source, look at its colors and orientation, a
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
### A1: Only what's seen drawn

Waits on the user's word. The rule (the user, 12 December): no frames outside the view drawn, wherever not drawing
them makes it faster. In order, each measured in the headset before the next:

- [ ] 1. A level kept whole drawn only where it can be seen: not its pieces on the other side of the floor (the map's
  own surface as the occluder, on any shape: about half of every level kept whole), nor those past the fog (where it
  leaves under a 255th of their color, so the picture can't change).
- [ ] 2. The farthest pieces as boxes (some 85 triangles a piece now, 12 then), held to the same picture by
  comparing the two.
- [ ] 3. The floor's far levels cheaper: a substitution map's supertiles (option B) can take a plainer mesh where
  they're far, chosen per supertile as outlined or not is now.
- [ ] 4. One rule for every level (the user, 12 December): a piece drawn where it's in view, not behind the body,
  short of where the fog hides it, and over about a pixel across; its detail by its size on the screen. A level's
  pieces are then drawn out to a distance in proportion to their size, about as many pieces for every level, so the
  cost goes with the levels in view and not the map's size; looking straight down, only the levels that can be seen.
  Levels kept whole go (a special case for the user's frames vanishing far off, 7 December: under the rule a coarse
  level's pieces stand till they're a pixel or in the fog), and with them the split between the instanced levels and
  the giant ones, and the settings Whole Frame Levels, Most Pieces and Detail, one setting in their place (the size
  on the screen under which a piece is a box or not drawn). Then that setting as fine as 72 frames a second allows.
- [ ] 5. Antialiasing in the headset, a setting of its own: none on the 3D view now (each eye is drawn at 2064 x
  2208, some 25 pixels a degree; far thin lines stair-step and shimmer, which reads as grain); 2x or 4x, its cost
  measured.

Background. The user's plan of 10 December: "all frames load that are in view in front of the fog, facing me, and I
facing them", lower detail as they get further and go into the fog, at 72 frames a second in the headset and 60 at
1080p for the spectator's picture; nothing seen may change, only what couldn't be seen stops being drawn. Where it
stands: a level's pieces are in 3 x 3 chunks the view culls whole; a level kept whole stands all over the shape, the
far side of the body too, hidden only by depth; pieces a little way off have half their triangles in the headset
(Plainer Far Arches); the headset draws 20,000 to 22,700 pieces on the smooth knot and monkey from 15 levels down and
up, at 37 to 55 frames a second (the GPU: 31 to 41 ms a frame in the flights' logs), under Detail 70% and Most Pieces
24. The view's culling stays by 3 x 3 chunks: finer chunks were measured on 11 December (3 to 5% fewer pieces for two
to three times the draw calls) and are not done. Where the triangles are (11 December, the monkey under the headset's
settings, 2.45 million): the floor and the plain surface 0.96, the two levels kept whole 0.63, the other frames 1.03.
A1 is the GPU's side; fast dives in the headset are bound by its CPU (section 1).

### Around A1

- [ ] The headset's display going from 72 to 90 Hz by itself: seen only lying on a table (7 December: some 35 s
  after a launch, the controllers asleep; the app then runs at 45 frames a second, and asked for 72 again the
  headset stays at 90). Not in the user's four flights of 10 December, 34 minutes on a head with the radio (no
  second over 74 frames a second). Each second of a flight's log says the display's rate now, and
  `flight_report.py` says a change: if one shows, find what holds 72 (the input mode, a hand tracking setting), or
  make 90 reachable.
- [ ] View Reach on a smooth map: its slow ticks. Found (10 December, `tests/dive_cost.gd` on `monkey_smooth`, the
  autopilot's dive, 1280x720 on the M1): with View Reach the frame rate falls to 22 a second and stays (61 to 121
  without), the GPU drawing the bigger levels; 24 to 67 ticks a dive over 20 ms (worst 46), each a renderer call
  waiting a frame for the saturated render thread, not the upload's size (126k corners take it 0.8 ms without View
  Reach; capping uploads at two surfaces a tick changed nothing). So the fix is the GPU's cost: the item above
  (cheaper far frames).
- [ ] Then: View Reach on by default if it fits, the icosahedron Sierpinski sphere from 67 to 72 frames a second
  (Detail's way back toward 100% is A1's step 4).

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
- [ ] Outlines against Blender's, and a Solid view's cavity (the user's scenes have it on: ridges lighter, valleys
  darker, worked out on the screen). (Lit as Blender since 10 December: the frames' pieces, the floors and the
  fractal maps' cells by the Rendered look, `look.gdshaderinc`; a scene map's objects by its own file's view, the
  MatCap of its Solid view, the map's "look".)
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

- [ ] Once section 9 is done: the add-on moved into this repo as `blender/`, its history kept and its own GPL-3
  license beside the MIT of the rest; `eternal_tide_blender` archived. With it, the internal names: the extension
  id `eternal_return` (a new id is a new extension: its preferences start fresh), the operator prefix `er`, the
  crates and the Python module `eternal_return_core`, `eternal_return.gdextension`, and the Android package
  `org.eternalreturn.flight` (a new package is a new app on the Quest: `profile.json` and the map caches carried over).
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
