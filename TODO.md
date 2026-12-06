# Eternal Return: the to-do list

One list for the add-on (`eternal_return`) and the engine and Godot host (`eternal_return_core`), in priority order:
the top is worked on first. Nothing is parked, only lower down. The order follows what would be noticed most when
flying, and changes as interests do. Kept current as items move.

Last updated: 2026-12-04.

Marks: `[x]` done, `[~]` under way, `[ ]` not started.

## 1. Land what's in flight

- [x] Smooth Darb-i Imam torus flies in Godot (a smooth chart's trees given ahead; deep coarse levels trimmed).
- [x] Test flights' windows stay out of the way (`tools/godot_test.sh`: the app hidden as a test starts).
- [x] Fractal maps (Sierpinski, gem galaxy) in Rust and Godot (`<name>.fractal.json`, `tests/fractal_flight.gd`).
- [x] Mandelbrot: the reference search, the rainbow palette, filaments, color cycling (read from the map file).
- [x] Mandelbrot settings in the panel (View tab, on a Mandelbrot map: palette, color density and speed, filament
  glow, smooth filaments, resolution, skip-ahead), saved per map.
- [x] Mandelbrot: the next reference's orbit iterated as many steps a frame as fit half a millisecond (a hard
  dive's orbit frames over 1 ms: 20 of 303 before, 1 of 334 after).
- [x] Frames' view reach (arches of every size out to where the camera looks): behind a View Reach switch in
  View > Performance, off by default (some ten times the pieces: 54 to 37 frames a second on an M1 on a Penrose
  sphere, and on a smooth map two ticks over 50 ms: see item 3).
- [x] Headset build with all of the above installed (4 December, 14:13): every map loads and shows something
  (`tests/xr_maps.gd`); warm, dives at 73 frames a second on both fractal maps, the Mandelbrot and the planet sphere.
- [x] The fractal maps, both planet spheres and the Mandelbrot seen in the headset's own pictures, each in a dive at
  72 to 73 frames a second (pictures over adb are black once the headset has lain awake for hours: taken soon after
  it's unlocked, they're right).
- [x] The smooth maps' dives in the headset read cool (40 to 41 C, GPU level 4 to 5): the smooth Darb-i Imam torus
  72 with no dips, the smooth Penrose monkey 72 (a few seconds at 64 to 69). The stretches at 45 seen warm were the
  headset's own throttle (GPU level 3 at 46 to 50 C).
- [x] Planet image on the headset (`tools/quest_planet.sh`: its pyramid, 521 MB, in the app's storage; the cube
  planet sphere dives at 73 frames a second).
- [x] The plane of triangles in the headset (63.5 cool at its start, 54 in a dive): now 72 at its start with
  room to spare (10.2 ms of GPU, 93% busy, at 43 C; 11.4 ms and 99% without the changes, the same session) and 71
  in a dive (69 at least; 66 and 63 without). What did it, all three the user asked for (5 December):
  - Detail counts pieces (the panel's Most Pieces: thousands at Detail 100%, 24 in the headset, no limit on the
    screen): when the levels would draw more than the budget, every level is built that much less far. The plane
    of triangles: 26,500 pieces to 11,200, 1.76 million triangles to 1.02 million. It trims a torus's or a
    sphere's deep dive too (16,800 to 10,700 pieces); a map under its budget isn't touched.
  - Plainer Far Arches (on in the headset): each piece drawn with the coarsest solid whose error stays under 14
    pixels where it stands. A fifth fewer triangles on a torus's start; nothing on the plane maps once the budget
    is on (their levels then end before an arch may go plain: 8 cells out).
  - The HUD's screen layer drawn again only when it changes. Splitting it into small layers was tried and lost:
    the compositor takes some 0.5 ms a layer whatever its size.
  And foveation (medium), about 1 ms. Warm, the headset's own clocks still take 2 ms or more from every map.
- [x] The 2 x 2 strapwork plane's start in the headset: 72 cool with foveation on (11.3 ms; 65 before). It was at
  the edge of 72 (1.04 million triangles), tipped either way by the headset's own state: its memory clock alone
  (3196 or 2736 MHz, the headset's doing) is 2 ms of a frame.
- [x] A number pad in the headset's panel (point at a number's value and pull the trigger), and a number with no
  limits kept exact in its box (-9.81 was kept as -9.81006).
- [x] The Earth's sky worked out for each of the headset's eyes (from space, a plain blue disc stood beside the
  globe; placed from the head alone, it still sat a different way in each eye).
- [x] The Earth's auto scale by the nearest surface again, as on every map (Scale By in the panel's Earth section;
  Valley Height still there).
- [x] The fractal maps' jitter in flight: a rebuilt level's cells flashed out of place for a frame, some ten times
  a second (its nodes were placed a frame late); a sphere map's frames stood a frame behind its floor the same way.
- [x] The panel worked by a gamepad or a radio that flies: a gamepad's Panel button (Menu / Start), then the d-pad
  or left stick, A, B and the bumpers; a radio's stick command (both sticks held down and inward), then the right
  stick, the left stick's left and right for the tabs and its push up to press.
- [x] A radio's channel given as 0 to 1 on the headset (Android's throttle axis: Lens Clip on axis 6 went one way)
  stretched to its whole travel.
- [x] The radio's panel control after the first try in the headset: the page scrolls with the setting it's on,
  either stick works it from a tenth of its travel, the tabs are the row above a tab's first setting, and an X
  beside Pause shuts the panel.
- [x] The panel by a controller, second round: the sticks only move (up, down, left and right to the nearest thing
  that way, nothing out of reach; on a slider left and right change its number), the click (the radio's axis 7, a
  gamepad's A) presses: a switch flipped, a button pressed, a tab shown, a number typed on its pad; a throttle
  stick with no spring moves the panel by how far it's moved.
- [x] A radio's own switch or button opens the panel (it sends channels 9 and up as buttons: a spare switch put
  on channel 9 in the radio's mixes, then Assign in the Controller tab); the stick command stays a choice.
- [x] Tried with the real radio, on the Mac and in the headset (the user's, 4 December: "everything looks
  good"): the panel's switch (SE), the sticks and the click in the panel, a map chosen from its card, Lens Clip on
  axis 6.
- [x] A gamepad flown by its axes (Fly With on the radio's choice, an Xbox pad connected): its sticks on the right
  gimbals of the HUD, the right way up, and the panel worked the gamepad's way (Start, the left stick or D-pad, A,
  B). They went by a radio's axis order (the user's, 5 December: "the gamepad gimbal axes are wrong, in the hud
  and also when navigating the ui"). `tests/pad_by_axes.gd`. To hear: that it's right now, and the radio as it was.
- [x] The gamepad (the user's, 5 December): its d-pad moves the panel a step a press (it went two); its throttle is
  thirds of the full 100 newtons (33 by the bumper, 67 with a trigger, 100 with both), not of the map's Maximum
  Thrust, which the panel hides while a gamepad flies; a missing Spectators' View setting no longer throws in its
  frame. `tests/pad_switches.gd`. The Quest's controllers' throttle is still thirds of Maximum Thrust (not asked).
- [x] A controller still works the panel while the flight's paused; a choice's list opens for a radio's click or a
  gamepad's A (up and down through it, a press takes one, B backs out).
- [x] The panel's numbers without sliders (the number itself clicked and typed, a controller's press opens its
  pad, left and right nudge it), a Quit button beside Pause (its second press leaves the app), and the flight
  going on as the controls were when the panel opened (the user's, 5 December).
- [x] Auto Deselect and the click on the Earth, the spheres, the fractals and the Mandelbrot floor, as on a surface
  map (the user's, 5 December: they were always selected): the click let go lets the map go, a click at the sky
  selects nothing, and nothing selected the drone flies free at its size. `tests/deselect_check.gd`. Let go, the drone flies through them all, the
  Earth, a sphere and the Mandelbrot floor too (`tests/deselect_through.gd`); a fractal's world still loops.
- [x] The core's CI green again on every platform (the wheels workflow failed on Linux and Windows from 4
  December, 52 runs: the tests added since hold a build or a number to the add-on's last bit, recorded on a Mac,
  and the other systems' math libraries round a tangent, a hypotenuse or an arc tangent another way in a few
  cases). Those 16 tests run on a Mac only; the workflow runs every test file whatever fails.
- [~] A fast drone no longer flies through what auto scale measures to (the user's, 5 December; the gamepad's 100
  newtons made it reachable): a step carries it at most half the way there (the core's `approach_share()`; an
  ordinary flight the same to the bit), and a surface map's world keeps up with a dive that fast.
  `tests/fast_approach.gd`: none through on the torus, the scenes or a sphere at 30 to 1000 newtons. Left, the
  user's to say: the Earth at 20 frames a second and 1000 newtons, grown up to a slope, still slides under it
  (closing it would cap skimming along a surface at 50 clearances a second); the add-on's own flight has the
  same hold since add-on 4b6b172 (a recorded input, so replays stay exact).
- [x] Either Quest controller works the panel (the one whose trigger was pulled last points, clicks, scrolls and
  drags; the pull that takes the beam over clicks nothing): `tests/xr_hands.gd` passes in the headset (5
  December). The user's to try.
- [x] The plain surface under the design on bent quads (the user's Penrose sphere, 5 December: "the black plane is
  sitting above the penrose design"). The levels draw the design's bars alone, on the faces' own lattice; the plain
  between them is the map's surface, which was each face's corners' polygon until a face was a quarter of the reach
  (four clip ends) across. A sphere's quads aren't flat: 3 to 13 levels down their two triangles stood meters over
  the design, and a drone could fly between the two. A flat chart's quad is now split while its bend is over a five
  hundredth of its distance from the camera (`World::face_about()`, 5 to 21 ms a build). `tests/surface_under_design.gd`
  draws each depth with and without the surface: 22 to 49% of the design seen before, all of it now, on 15 maps.
- [x] The Quest controllers' throttle as a gamepad's (the user's, 5 December): thirds of the full 100 newtons (a
  grip squeezed up to 33, 67 with a trigger, 100 with both; the left grip back), whatever the map's Maximum Thrust,
  which the panel hides while they fly. `tests/xr_throttle.gd` passes in the headset.
- [x] The same on smooth maps (found with it, older): their plain surface was the mesh's flat faces while the design
  lies on the curve between them. From inside they covered the design (the knot: 0 to 3% of it seen at its first
  depths, the smooth monkey 8 to 18%); from outside facets stood beside it. A smooth cell is now split while the
  curve between its corners is over a five hundredth of its distance from the camera, on the chart's float points
  while floats hold them (the exact ones took 0.4 to 0.6 s a build and never ended on the smooth Darb torus). Its
  surface is 35 to 80 thousand triangles (70 to 420 ms a build on its thread), uploaded 8192 corners a tick (whole:
  13 to 15 ms of a frame; a step: under 0.4 ms). `tests/surface_under_design.gd --inside`: all of the design seen on
  12 maps from outside and inside. In the headset the frame rate is as it was (the build before and this one
  turn about, 6 December: the smooth monkey 68 to 69 a second either way, its dips to the low 60s both; the
  smooth Darb torus 71.6 both). The user's to fly.
- [x] Four from the user's flight of 6 December ("it seems like there are testing gaps here"), each with the test
  that would have caught it:
  - A click selects what's seen. On a body with hollows the click's ray was traced by the point below's height,
    which isn't how far the surface is: on the monkey a third of the rays across the view were wrong, and on a
    smooth one a ray straight at it ran on inside ("i cant select the monkey at all"). A click's ray is now tried
    against the map's own surface as it's drawn (`rays.rs`, a tree of boxes over its polygons).
    `tests/click_what_you_see.gd`: a grid of rays in 15 views against the picture, on all 23 surface maps.
  - A fast drone doesn't fly through what it has selected, from the side either. A step through the surface was
    told by the point below at its two ends: skimming one part into another, the end was still over the first.
    Told now by the surface as it's drawn (the step's ray, a margin short of it for how far off the chart's own it
    may be), and by the point below, the nearer taken. `tests/fast_at_what_you_see.gd`: a grid of places across
    the body at 100 newtons; the old way 2 of 8 through on the monkey, 6 of 12 on the smooth one, 2 of 9 on the
    knot; none on the 23 maps now.
  - The floor hides the frames from inside. Its layers were pushed back in depth from under the surface too, so
    what stands on its far side showed through it and the floor closed over it as the drone came near. From under
    it they're drawn that much nearer instead (and a tenth more: the frames' feet are sunk into it). A coarse
    level's long beam that cuts under a curved surface is still there to see.
  - The Earth's blue orb, again: the sky's planet was worked out in the map's tick from the frame before's eyes and
    scale, and the headset's are set after it. Still, the two agree, and every test was still; flying fast under
    auto scale the planet was a frame's change of size off (2.7% at 2.5% a frame). Set again once the head is
    placed. `tests/xr_air.gd` in the headset (made-up tiles, no Google): the old way 2.7% off, now none.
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

- [x] Every map kind reports its flight state and follows one (surface, scene, fractal, sphere, Mandelbrot, Earth),
  from the worlds' exact texts. Checked by a following map drawing the same frames as an autopilot flight through
  loops, recenters and the deepest dives (a fractal 24 loops deep, the sphere past 2^1000, a deep Mandelbrot, the
  Earth on the synthetic tiles). Done for surface maps and scenes (4 December: the shared drone state, `--spectator`,
  `--record-state`, `--replay-state`, `tools/follow_compare.sh`; a follower's near frames are the pilot's, 31 to
  62 dB over whole flights replayed in real time, follow() 25 microseconds a frame), and for the Mandelbrot (its
  exact mapping and its look's settings and clock sent; a dive to 1e30: 76 dB, a color level at most) and the Earth
  (the pose alone; on the synthetic tiles one far pixel apart), for sphere maps (the world's exact text; a shader sphere past 2^1100 the same to the
  pixel, one with frames 28 to 34 dB, specks at far levels' rims) and fractals (the anchor, which carries the
  digits made up climbing, and the loops; 24 loops down and 4 above the start: 65 dB). Seen on the way: a giant frames level built from a standing start on the smooth monkey lacked
  a face right under the camera (to look at).
- [x] The link (`link.gd`): a datagram a frame over Wi-Fi to every spectator found on the network (pilot and
  spectator each announce themselves; a headset hears no broadcast, so the spectator answers it straight), a
  stream down the cable (`adb reverse tcp:47475 tcp:47475`). Every packet a whole state, with the pilot's frames'
  time, its map's file and its own line (the head's turn, the view asked for). Checked between two windows of
  the Mac with a fifth of the packets dropped (`tools/link_check.sh`), and with the headset as the pilot (5
  December): over Wi-Fi 1751 states with 1 lost, over the cable none lost, the headset at 72 frames a second
  while sending, the Mac loading the pilot's map by itself.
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
- [ ] The Mac's view on a living-room screen over AirPlay to an Apple TV (the Mac takes it as a display): tried
  once spectator mode runs, its delay noted. HDMI stays the way for anything timed to music; a PS5 can't take a
  picture from a Mac or a headset.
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

- [x] Measured in the headset what binds a frames map (4 December, `tests/xr_bind.gd`, warm, GPU at 545 MHz):
  the triangles drawn on screen, some 6 ms of GPU a million. Not pixels (the pieces at half size, a quarter of
  the pixels: no faster; the foveation: nothing; the order drawn in: nothing), not triangles out of view (6 culling
  chunks a side for 3 draw 1.39 million triangles for 1.87 million and gain 0.8 ms; 9 a side lose it again to
  draw calls, which cost). The plane of triangles' start: 15.4 ms a frame (52 frames a second), 4.3 of it with
  nothing drawn, 4.3 the floor, the rest the frames' 1.46 million triangles: a plane has every coarser level up to
  the clip end standing round the drone, four to six times a torus's pieces. Without the pieces under 128 pixels
  across 13.1 ms; without those under 256 pixels 8.9 ms and 72 frames a second: the pieces 128 to 256 pixels
  across are most of it, so a level of detail has to reach that size to pay.
- [x] Levels of detail for the frames' pieces (Plainer Far Arches: a piece's own, chosen as its level is laid
  out, by a 14-pixel error; Godot's own simplifier makes the solids). What it leaves: pieces chosen from the eye
  as the drone moves would give a budgeted plane another 12% (an experiment, not kept); solids made for it, not
  simplified, could go plain nearer.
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
