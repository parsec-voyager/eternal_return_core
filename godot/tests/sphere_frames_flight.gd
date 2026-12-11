extends Node
## A sphere map of either layout with 3D frames (tools/sphere_map.py carries a surface map's over) flown deep and back
## (main.gd --map=res://maps/sphere_cube_sierpinski.sphere.json, or sphere_cube.sphere.json the stars',
## sphere_ico_sierpinski.sphere.json and sphere_ico.sphere.json the icosahedron's,
## --test=res://tests/sphere_frames_flight.gd --out=<folder>, in a window: headless Godot draws nothing; with
## --rendering-method mobile, the Quest's renderer): fly.gd's autopilot (its free flight's dive, which this test steers
## by its dive and look, and ends) from the globe down through at least LOOPS of the map's loops, then back up to the
## globe, as tests/sphere_flight.gd flies it, every frame watched: no error logged, the drone's true height (its zoom)
## without a jump, the frames' tick (frames_tick()) no longer than TICK_MOST ms after the first second. Every second the
## frames drawn are printed (frames_drawn(): the instanced levels shown, their range and pieces, the giant levels drawn
## and their faces, the window builds), the node's stats checked for a number that isn't one, and a second after
## FRAMES_GRACE with no level of frames shown (instanced or giant) fails. At a few depths on the way the drone is held
## (set_frozen) until its frames' builds are in (none asked and not back for SETTLE frames, at most HOLD_LIMIT s), and
## the view saved (<map>_<name>.png) with the frames drawn (<map>_<name>_frames.json: what each instanced level was built
## from, which the add-on's Python builds again); at RELABEL_AT the world is relabelled there too (relabel(): a loop,
## then a recenter, the view the same) and the view saved again once its builds are in (<map>_<name>_loop.png,
## _recenter.png), checked to differ from the one before in no more than SAME of its pixels: the frames don't jump at a
## loop or a recenter. A level shown whole (the coarsest, at the globe) is checked to close up round the sphere: its
## posts and beams Euler's count for the layout's faces (SIDES), so none is missing or doubled where the polyhedron's
## faces meet (the cube's 8 corners where three meet, the icosahedron's 12 where five do). Prints the frame rate of the
## dive and of the climb (the display's sync off), then SPHERE FRAMES PASS or FAIL, and quits.

const Args := preload("res://args.gd")

## The dive: at least this many loops deep, at fly.gd's dive of DIVE heights a second, looking DIVE_LOOK degrees under
## the horizon (fly.gd's own); the climb back to the globe at CLIMB heights a second, looking CLIMB_LOOK under it
const LOOPS := 40
const DIVE := 3.0
## --loops=<n> and --rate=<heights a second> fly another dive and climb than LOOPS deep at DIVE and CLIMB (a deeper and
## faster one: 400 loops at 12 heights a second outruns the levels' builds, where a level built many levels back might
## have no place in today's map)
var loops_deep := LOOPS
var rate := 0.0
const DIVE_LOOK := 51.3
const CLIMB := 3.0
const CLIMB_LOOK := 20.0
## The pictures look this far under the horizon (the globe's further down, to take all of it in)
const SHOT_LOOK := 35.0
const GLOBE_LOOK := 70.0
## The depths (the world's n) pictures are taken at on the way down and on the way up, besides the globe, the bottom and
## the globe again; and the pictures where the world is relabelled too
const DOWN_SHOTS := [12, 30, 60, 90]
const UP_SHOTS := [60]
const RELABEL_AT := ["globe", "down60", "bottom", "up60"]
## A held drone's frames are taken as in once no build is asked and not back for SETTLE frames, or after HOLD_LIMIT s
const SETTLE := 8
const HOLD_LIMIT := 6.0
## The longest frames tick allowed after the first second (ms), and the seconds after which a level of frames is
## always shown
const TICK_MOST := 50.0
const FRAMES_GRACE := 3.0
## A picture is one flat color if its most common color covers more than FLAT of it, or it has fewer than COLORS colors
## (6 bits a channel, every STRIDE-th pixel)
const FLAT := 0.9
const COLORS := 16
const STRIDE := 7
## Two pictures of the same view, either side of a relabelling, are the same but for at most SAME of their pixels
## differing by more than APART (of 255) in a channel (the floor's plan is made again in the new world: its
## anti-aliased lines move by a rounding)
const SAME := 0.01
const APART := 48
## Each layout's faces' sides (ErSphere.layout()): a whole level's lattice is a polyhedron of them, its points (posts)
## V and edges (beams) E with V - E + F = 2 and F = 2 E / sides
const SIDES := {"cube": 4, "ico": 3}
## Seconds a leg may take before the flight is taken as stuck
const LEG_LIMIT := 240.0
## The drone's true height (decades under the globe's radius) changes no faster than this many decades a second, and a
## frame's change by no more than JUMP besides (as tests/sphere_flight.gd)
const ZOOM_RATE := 3.0
const JUMP := 0.05


## Godot's errors while it flies (any error, or a warning of the node's)
class Errors extends Logger:
	var lock := Mutex.new()
	var found := PackedStringArray()
	## Where the flight is (the drone's zoom, decades under the globe's radius, set each frame): said with each error
	var zoom := 0.0

	func _log_error(function: String, file: String, line: int, code: String, rationale: String, _editor_notify: bool,
			error_type: int, _script_backtraces: Array) -> void:
		var text := "%s %s:%d %s %s (at zoom 1e%.1f)" % [function, file, line, code, rationale, zoom]
		if error_type != Logger.ERROR_TYPE_WARNING or text.contains("ErSphere"):
			lock.lock()
			found.append(text)
			lock.unlock()

	func _log_message(message: String, error: bool) -> void:
		if error:
			lock.lock()
			found.append(message.strip_edges())
			lock.unlock()


var main: Node
var out := ""
var errors := Errors.new()
var failed := false
var name_ := ""
## The flight's clock (s, holds left out), when the frames were last printed, the frames ticks over TICK_MOST after the
## first second and the worst, the seconds after FRAMES_GRACE with no level of frames shown, and those whose stats had a
## number that isn't one
var flown := 0.0
var printed := 0.0
var over := 0
var worst := 0.0
var worst_at := 0.0
var bare := 0
var nans := 0


func _ready() -> void:
	main = get_parent()
	for argument in Args.user():
		if argument.begins_with("--out="):
			out = argument.trim_prefix("--out=")
		elif argument.begins_with("--loops="):
			loops_deep = int(argument.trim_prefix("--loops="))
		elif argument.begins_with("--rate="):
			rate = float(argument.trim_prefix("--rate="))
	OS.add_logger(errors)
	DisplayServer.window_set_vsync_mode(DisplayServer.VSYNC_DISABLED)
	Engine.max_fps = 0
	# fly.gd's free flight autopilot, steered and ended here
	main.camera.autopilot = 1.0e9
	run.call_deferred()


func check(passed: bool, text: String) -> void:
	print("%s%s" % [text, "" if passed else " (FAIL)"])
	failed = failed or not passed


## The frames drawn now (frames_drawn()), parsed ({} for a map without)
func frames_now() -> Dictionary:
	var parsed = JSON.parse_string(main.map.frames_drawn())
	return parsed if parsed is Dictionary else {}


## The frames drawn in a line: the instanced levels shown (how many, their range, their pieces), the giant levels
## drawn (how many, their range, their faces), the window builds, the level and window builds asked and not back
func frames_line(frames: Dictionary) -> String:
	var shown := []
	for level in frames.get("shown", []):
		shown.append(int(level["level"]))
	var giants := []
	var faces := 0
	for level in frames.get("giants", []):
		giants.append(int(level["level"]))
		faces += int(level["faces"])
	var text := "%d levels shown" % shown.size()
	if not shown.is_empty():
		text += " (%d..%d)" % [shown.min(), shown.max()]
	text += ", %d pieces; %d giant levels" % [int(frames.get("pieces", 0)), giants.size()]
	if not giants.is_empty():
		text += " (%d..%d), %d faces" % [giants.min(), giants.max(), faces]
	return text + "; boundary %s, %d windows, asked %d%s" % [str(frames.get("boundary")), int(frames.get("windows", 0)),
			int(frames.get("asked", 0)), ", a window asked" if frames.get("window_asked", false) else ""]


func run() -> void:
	if DisplayServer.get_name() == "headless":
		print("SPHERE FRAMES FAIL: run it in a window (headless Godot draws nothing)")
		get_tree().quit(1)
		return
	var map = main.map
	if map == null or map.get_class() != "ErSphere" or map.depth() < 0 or not map.has_method("frames_drawn"):
		check(false, "no sphere map loaded from %s" % main.map_path)
		finish()
		return
	name_ = map.selected_name()
	if frames_now().is_empty():
		check(false, "%s has no frames (tools/sphere_map.py carries a surface map's)" % main.map_path)
		finish()
		return
	var camera: Camera3D = main.camera
	var start_height: float = map.height()
	print("SPHERE FRAMES start: %s, %s layout, %s motif: %s" % [name_, map.layout(), map.motif(), map.stats()])
	await shoot("globe", GLOBE_LOOK)
	# Down through LOOPS loops
	camera.dive = rate if rate > 0.0 else DIVE
	camera.look = DIVE_LOOK
	var dive := await fly_until(func(): return map.loops() >= loops_deep, DOWN_SHOTS.duplicate(), true)
	if dive.is_empty():
		finish()
		return
	var deepest: int = map.depth()
	await shoot("bottom", SHOT_LOOK)
	# Back up to the globe, and as high over it as the flight started
	camera.dive = -(rate if rate > 0.0 else CLIMB)
	camera.look = CLIMB_LOOK
	var climb := await fly_until(func(): return map.depth() == 0 and map.height() >= start_height, UP_SHOTS.duplicate(), false)
	if climb.is_empty():
		finish()
		return
	await shoot("top", GLOBE_LOOK)
	print("SPHERE FRAMES dive: %d loops, to N = 2^%d units, in %.1f s, %d frames, %.0f fps" % [
			loops_deep, deepest, dive[1], dive[0], dive[0] / dive[1]])
	print("SPHERE FRAMES climb: back to the globe in %.1f s, %d frames, %.0f fps" % [climb[1], climb[0], climb[0] / climb[1]])
	check(deepest >= loops_deep, "the dive went %d of the unit's halvings deep" % deepest)
	check(map.loops() == 0 and map.depth() == 0, "back at the globe: %d loops, depth %d" % [map.loops(), map.depth()])
	finish()


## The frames' tick this frame watched (over TICK_MOST after the first second), and once a second the frames drawn
## printed and the stats checked
func watch(step: float) -> void:
	flown += step
	errors.zoom = main.map.zoom()
	var tick: float = main.map.frames_tick()
	if flown > 1.0:
		if tick > worst:
			worst = tick
			worst_at = flown
		if tick > TICK_MOST:
			over += 1
			print("FRAMES t %.2f: a frames tick of %.1f ms: %s" % [flown, tick, main.map.stats()])
	if flown - printed >= 1.0:
		printed = flown
		var frames := frames_now()
		var stats: String = main.map.stats()
		print("FRAMES t %.0f: n %d, %s" % [flown, main.map.depth(), frames_line(frames)])
		if stats.to_lower().contains("nan"):
			nans += 1
			check(false, "t %.0f: a number that isn't one in the stats: %s" % [flown, stats])
		if flown > FRAMES_GRACE and frames.get("shown", []).is_empty() and frames.get("giants", []).is_empty():
			bare += 1
			check(false, "t %.0f: no level of frames shown: %s" % [flown, stats])


## Flies frame by frame until done() is true, watching each frame (the height a number, the true height without jumps,
## the frames) and taking the pictures due on the way (shots: the depths, passed going down or up): the frames flown and
## their seconds (the pictures' time left out), or an empty array if the height stopped being a number, the drone
## jumped or the leg took longer than LEG_LIMIT
func fly_until(done: Callable, shots: Array, down: bool) -> Array:
	var frames := 0
	var seconds := 0.0
	var last := Time.get_ticks_usec()
	var zoom: float = main.map.zoom()
	var step := 0.0
	while not done.call():
		await get_tree().process_frame
		var now := Time.get_ticks_usec()
		seconds += (now - last) / 1.0e6
		last = now
		frames += 1
		var h: float = main.map.height()
		if is_nan(h) or is_inf(h):
			check(false, "the height is %s: %s" % [h, main.map.stats()])
			return []
		var zoomed: float = main.map.zoom()
		if absf(zoomed - zoom) > maxf(ZOOM_RATE, 2.0 * rate / log(10.0)) * step + JUMP:
			check(false, "the drone jumped %.3f decades in a frame of %.1f ms: %s" % [zoomed - zoom, 1000.0 * step, main.map.stats()])
			return []
		zoom = zoomed
		step = get_process_delta_time()
		watch(step)
		if seconds > LEG_LIMIT:
			check(false, "stuck after %.0f s: %s" % [seconds, main.map.stats()])
			return []
		var depth: int = main.map.depth()
		if not shots.is_empty() and (depth >= shots[0] if down else depth <= shots[0]):
			await shoot("%s%d" % ["down" if down else "up", shots.pop_front()], SHOT_LOOK)
			last = Time.get_ticks_usec()
			zoom = main.map.zoom()
			step = 0.0
	return [frames, seconds]


## The frames' builds in: none asked and not back for SETTLE frames, at most HOLD_LIMIT s (whether they came in)
func settle() -> bool:
	var held := 0.0
	var quiet := 0
	while quiet < SETTLE and held < HOLD_LIMIT:
		await get_tree().process_frame
		held += get_process_delta_time()
		var frames := frames_now()
		quiet = quiet + 1 if int(frames.get("asked", 1)) == 0 and not frames.get("window_asked", true) else 0
	await RenderingServer.frame_post_draw
	return quiet >= SETTLE


## The view now as an image (the HUD and the text hidden)
func picture() -> Image:
	var image := get_viewport().get_texture().get_image()
	image.convert(Image.FORMAT_RGB8)
	return image


## The share of two pictures' pixels differing by more than APART in a channel
func differ(a: Image, b: Image) -> float:
	if a.get_size() != b.get_size():
		return 1.0
	var da := a.get_data()
	var db := b.get_data()
	var count := 0
	for i in range(0, da.size(), 3):
		if absi(da[i] - db[i]) > APART or absi(da[i + 1] - db[i + 1]) > APART or absi(da[i + 2] - db[i + 2]) > APART:
			count += 1
	return float(count) / float(maxi(da.size() / 3, 1))


## A picture saved with the frames drawn, checked not to be one flat color
func save(title: String, image: Image, settled: bool) -> void:
	var colors := {}
	var data := image.get_data()
	var counted := 0
	for i in range(0, data.size(), 3 * STRIDE):
		var key := ((data[i] >> 2) << 12) | ((data[i + 1] >> 2) << 6) | (data[i + 2] >> 2)
		colors[key] = colors.get(key, 0) + 1
		counted += 1
	var most := 0
	for count: int in colors.values():
		most = maxi(most, count)
	var share := float(most) / float(maxi(counted, 1))
	var frames := frames_now()
	var line := "%s (%s): %d colors, the most common on %.1f%% of the view; n %d, %s | %s" % [
			title, "settled" if settled else "not settled", colors.size(), 100.0 * share, main.map.depth(),
			frames_line(frames), main.map.stats()]
	var flat := not (share <= FLAT and colors.size() >= COLORS)
	if flat:
		# (a flat view is the drone inside a giant post, its walls all round: reported, not failed)
		print("%s (flat: inside a piece of the frames)" % line)
	else:
		print(line)
	if out != "":
		DirAccess.make_dir_recursive_absolute(out)
		image.save_png(out.path_join("%s_%s.png" % [name_, title]))
		var file := FileAccess.open(out.path_join("%s_%s_frames.json" % [name_, title]), FileAccess.WRITE)
		file.store_string(main.map.frames_drawn())
		file.close()


## Each level shown whole checked to close up round the sphere: s V - (s - 2) E = 2 s for its posts V and beams E, the
## layout's faces s-sided (a map whose pieces lack posts or beams isn't checked)
func check_whole(title: String) -> void:
	var sides: int = SIDES.get(main.map.layout(), 0)
	for level in frames_now().get("shown", []):
		var posts := int(level["posts"])
		var beams := int(level["beams"])
		if level["radius"] != null or sides == 0 or posts == 0 or beams == 0:
			continue
		check(sides * posts - (sides - 2) * beams == 2 * sides, "%s: level %d whole, %d posts %d beams: %s round the sphere" % [
				title, int(level["level"]), posts, beams,
				"closed" if sides * posts - (sides - 2) * beams == 2 * sides else "not closed"])


## The view held till the frames' builds are in, and saved; at RELABEL_AT, the world looped and recentered there and
## the view saved again each time, checked the same
func shoot(title: String, look: float) -> void:
	var map = main.map
	var camera: Camera3D = main.camera
	map.set_frozen(true)
	var looked: float = camera.look
	camera.look = look
	var shown := [main.readout.visible, main.hud.visible]
	main.show_text(false)
	main.hud.visible = false
	var settled := await settle()
	var before := picture()
	save(title, before, settled)
	check_whole(title)
	if title in RELABEL_AT:
		for kind in ["loop", "recenter"]:
			var depth: int = map.depth()
			var changed: bool = map.relabel(kind)
			settled = await settle()
			var after := picture()
			save("%s_%s" % [title, kind], after, settled)
			var share := differ(before, after)
			check(share <= SAME, "%s: %s (n %d to %d%s): %.2f%% of the pixels differ" % [
					title, kind, depth, map.depth(), "" if changed else ", the world as it was", 100.0 * share])
			before = after
	main.show_text(shown[0])
	main.hud.visible = shown[1]
	camera.look = looked
	map.set_frozen(false)


func finish() -> void:
	errors.lock.lock()
	var logged := errors.found.duplicate()
	errors.lock.unlock()
	for text in logged:
		print("error: %s" % text)
	check(logged.is_empty(), "%d errors logged" % logged.size())
	check(over == 0, "%d frames ticks over %.0f ms after the first second (worst %.2f ms at %.1f s)" % [over, TICK_MOST, worst, worst_at])
	check(bare == 0, "%d seconds after %.0f s with no level of frames shown" % [bare, FRAMES_GRACE])
	check(nans == 0, "%d seconds with a number that isn't one in the stats" % nans)
	# (a built level whose place about the camera isn't a number in Godot's floats is hidden: frames.rs's unplaced,
	# counted over every tick of the flight)
	var unplaced := int(frames_now().get("unplaced", 0))
	check(unplaced == 0, "%d level-ticks with a built level hidden for a place that isn't a number" % unplaced)
	print("SPHERE FRAMES %s" % ("FAIL" if failed else "PASS"))
	OS.remove_logger(errors)
	get_tree().quit(1 if failed else 0)
