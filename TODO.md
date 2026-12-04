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
- [ ] Mandelbrot: the next reference's orbit off the frame's thread or in smaller chunks (deep in a hard dive its
  frames take up to 3.9 ms where 1 ms is the budget).
- [x] Frames' view reach (arches of every size out to where the camera looks): behind a View Reach switch in
  View > Performance, off by default (some ten times the pieces: 54 to 37 frames a second on an M1 on a Penrose
  sphere, and on a smooth map two ticks over 50 ms: see item 2).
- [~] Headset build with all of the above installed (installed: the build through the smooth Darb fix; the fractal
  maps and what follows need a new one).
- [ ] The smooth maps' dives in the headset read again with it cool (warm, at 48 to 50 C, the headset itself
  dropped to 45 frames a second for 14 s stretches with the app's frame time under budget).
- [ ] Planet image on the headset (its pyramid, 521 MB, pushed to the app's storage).

## 2. Cheaper frames far away and small on screen

Frames maps are bound by the GPU in the headset (Detail at 70% there to hold 72 frames a second).

- [ ] First, measure in the headset what binds a frames map: triangles, pixels filled or draw calls (an upper-bound
  flight with the pieces' solids replaced by the plainest ones). A piece is 12 to about 110 triangles already, and
  only the finest two or three levels' pieces are small on screen, so the gain has to be shown before it's built.
- [ ] Levels of detail for the frames' pieces: fewer triangles for pieces small on screen.
- [ ] View Reach on a smooth map: its ticks over 50 ms found and fixed.
- [ ] Then: Detail back toward 100% in the headset, View Reach on by default if it fits, the icosahedron
  Sierpinski sphere from 67 to 72 frames a second.

## 3. Plane maps' slow start in the headset

- [x] Not seen on the 4 December build: three plane maps start at 72 frames a second in the headset and a plane
  dive holds 71 (they started at 38 to 63 before the mesh upload and CPU fixes of that day).

## 4. Pointed throttle on the Quest controllers

- [ ] The hand whose grip is squeezed points the throttle; grip pressure is the amount, the triggers add more.

## 5. The look

- [ ] Outlines and materials against Blender's.
- [ ] A late fine level fading in over a few frames, not appearing at once.
- [ ] A coarse pillar filling the view at a map's start or low over a lattice.
- [ ] The fractal maps' colors as Blender's (its emission, MatCap and sun term; Godot lights them with its own sun).
- [ ] Should the frames count as ground for auto scale?

## 6. New combinations

- [ ] Frames on the Earth maps (standing on the tiles' ground).
- [ ] Google's 3D tiles on a sphere map.

## 7. Smaller port pieces

- [ ] Exact places past a float's range for a sphere map's instanced frames levels (very deep dives).
- [ ] The frames' fade (no exported map uses it).
- [ ] A waiting frames build asked again round a newer point.
- [ ] The Mandelbrot's own auto resolution folded into the shared one.
- [ ] Panel leftovers: "Saved for this map" note on the View tab, long attribution wrapping, `--tiles=` and
  `--over=` read through `Args.user()`, cycling maps onto the Earth starting a new Google session.

## 8. Blender on the Rust engine

Godot already calls the engine; this makes Blender call it too, so each feature is written once.

- [ ] Blender's tick as one call into the engine (the scheduler and worker threads in Rust).
- [ ] The add-on's flight features as a thin caller over the core.
- [ ] The giant functions redesigned (`parts.settle`, `surface_substitution.settle`, `level_bars`, `Tileset.walked`,
  `build_level`).
- [ ] Each Python module deleted once its Rust version has flown in Blender; `build_process.py` and
  `background.py` removed.

## 9. Housekeeping

- [ ] Map format and host interface written up as a spec with vectors.
- [ ] An aarch64 (Quest) CI job; a 72 to 90 Hz budget as a formal target.
- [ ] PC VR confirmed.
- [ ] Old agent worktrees cleared out.

## 10. Later ideas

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
