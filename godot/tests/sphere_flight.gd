extends Node
## A sphere map of either layout and motif flown deep and back (main.gd --map=res://maps/sphere_cube.sphere.json, the
## cube's stars, or sphere_ico.sphere.json, the icosahedron's, sphere_cube_sierpinski.sphere.json and
## sphere_ico_sierpinski.sphere.json their Sierpinski motifs', --test=res://tests/sphere_flight.gd --out=<folder>, in a
## window: headless Godot draws nothing; with --rendering-method mobile, the Quest's renderer): fly.gd's autopilot (its
## free flight's dive, which this test steers by its dive and look, and ends) from the globe down through at least LOOPS
## of the map's loops, then back up to the globe, every frame watched: no error logged, the map's height a number, the
## drone's true height (its zoom) without a jump at the loops. At a few depths on the way the drone is held
## (set_frozen), looking toward the horizon, and the view saved twice: without the HUD and the text (<map>_<name>.png,
## the map's name, as sphere_cube_globe.png), checked not to be one flat color, and with them (<map>_<name>_hud.png), to
## see the floor's horizon against the HUD's horizon line. Prints the frame rate of the dive and of the climb (the
## display's sync off), then SPHERE PASS or FAIL, and quits.

const Args := preload("res://args.gd")

## The dive: at least this many loops deep, at fly.gd's dive of DIVE heights a second, looking DIVE_LOOK degrees under
## the horizon (fly.gd's own)
const LOOPS := 40
const DIVE := 3.0
const DIVE_LOOK := 51.3
## The climb back to the globe: CLIMB heights a second, looking nearly level (the glide along the view holds it down)
const CLIMB := 3.0
const CLIMB_LOOK := 20.0
## The pictures look this far under the horizon (the globe's further down, to take all of it in), SETTLE frames after
## the drone is held
const SHOT_LOOK := 25.0
const GLOBE_LOOK := 70.0
const SETTLE := 8
## The depths (the world's n) pictures are taken at on the way down and on the way up, besides the globe, the bottom and
## the globe again
const DOWN_SHOTS := [30, 60, 90]
const UP_SHOTS := [60]
## A picture is one flat color if its most common color covers more than FLAT of it, or it has fewer than COLORS colors
## (6 bits a channel, every STRIDE-th pixel)
const FLAT := 0.9
const COLORS := 16
const STRIDE := 7
## Seconds a leg may take before the flight is taken as stuck
const LEG_LIMIT := 240.0
## The drone's true height (the map's zoom: decades under the globe's radius) changes no faster than this many decades a
## second, and a frame's change by no more than JUMP besides: a loop relabels the world, it doesn't move the drone (one
## that jumped by the loop's factor of 8 would change it 0.9 at once)
const ZOOM_RATE := 3.0
const JUMP := 0.05


## Godot's errors while it flies (any error, or a warning of the node's)
class Errors extends Logger:
	var lock := Mutex.new()
	var found := PackedStringArray()

	func _log_error(function: String, file: String, line: int, code: String, rationale: String, _editor_notify: bool,
			error_type: int, _script_backtraces: Array) -> void:
		var text := "%s %s:%d %s %s" % [function, file, line, code, rationale]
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


func _ready() -> void:
	main = get_parent()
	for argument in Args.user():
		if argument.begins_with("--out="):
			out = argument.trim_prefix("--out=")
	OS.add_logger(errors)
	DisplayServer.window_set_vsync_mode(DisplayServer.VSYNC_DISABLED)
	Engine.max_fps = 0
	# fly.gd's free flight autopilot, steered and ended here
	main.camera.autopilot = 1.0e9
	run.call_deferred()


func check(passed: bool, text: String) -> void:
	print("%s%s" % [text, "" if passed else " (FAIL)"])
	failed = failed or not passed


func run() -> void:
	if DisplayServer.get_name() == "headless":
		print("SPHERE FAIL: run it in a window (headless Godot draws nothing)")
		get_tree().quit(1)
		return
	var map = main.map
	if map == null or map.get_class() != "ErSphere" or map.depth() < 0:
		check(false, "no sphere map loaded from %s" % main.map_path)
		finish()
		return
	var camera: Camera3D = main.camera
	var start_height: float = map.height()
	print("SPHERE start: %s, %s layout, %s motif: %s" % [map.selected_name(), map.layout(), map.motif(), map.stats()])
	await shoot("globe", GLOBE_LOOK)
	# Down through LOOPS loops
	camera.dive = DIVE
	camera.look = DIVE_LOOK
	var dive := await fly_until(func(): return map.loops() >= LOOPS, DOWN_SHOTS.duplicate(), true)
	if dive.is_empty():
		finish()
		return
	var deepest: int = map.depth()
	await shoot("bottom", SHOT_LOOK)
	# Back up to the globe, and as high over it as the flight started
	camera.dive = -CLIMB
	camera.look = CLIMB_LOOK
	var climb := await fly_until(func(): return map.depth() == 0 and map.height() >= start_height, UP_SHOTS.duplicate(), false)
	if climb.is_empty():
		finish()
		return
	await shoot("top", GLOBE_LOOK)
	print("SPHERE dive: %d loops, to N = 2^%d units, in %.1f s, %d frames, %.0f fps" % [
			LOOPS, deepest, dive[1], dive[0], dive[0] / dive[1]])
	print("SPHERE climb: back to the globe in %.1f s, %d frames, %.0f fps" % [climb[1], climb[0], climb[0] / climb[1]])
	check(deepest >= LOOPS, "the dive went %d of the unit's halvings deep" % deepest)
	check(map.loops() == 0 and map.depth() == 0, "back at the globe: %d loops, depth %d" % [map.loops(), map.depth()])
	finish()


## Flies frame by frame until done() is true, watching each frame (the height a number, the true height without jumps)
## and taking the pictures due on the way (shots: the depths, passed going down or up): the frames flown and their
## seconds (the pictures' time left out), or an empty array if the height stopped being a number, the drone jumped or
## the leg took longer than LEG_LIMIT
func fly_until(done: Callable, shots: Array, down: bool) -> Array:
	var frames := 0
	var seconds := 0.0
	var last := Time.get_ticks_usec()
	var zoom: float = main.map.zoom()
	# The delta of the frame flown since the last look (this resumes before each frame's flight, so what it sees was
	# flown the frame before, by that frame's delta: after a picture, one that holds the time its saving took)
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
		if absf(zoomed - zoom) > ZOOM_RATE * step + JUMP:
			check(false, "the drone jumped %.3f decades in a frame of %.1f ms: %s" % [zoomed - zoom, 1000.0 * step, main.map.stats()])
			return []
		zoom = zoomed
		step = get_process_delta_time()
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


## The view held and saved, without the HUD and the text (checked not to be one flat color) and with them
func shoot(title: String, look: float) -> void:
	var map = main.map
	var camera: Camera3D = main.camera
	map.set_frozen(true)
	var looked: float = camera.look
	camera.look = look
	var shown := [main.readout.visible, main.hud.visible]
	main.show_text(false)
	main.hud.visible = false
	for i in SETTLE:
		await get_tree().process_frame
	await RenderingServer.frame_post_draw
	var image := get_viewport().get_texture().get_image()
	image.convert(Image.FORMAT_RGB8)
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
	check(share <= FLAT and colors.size() >= COLORS, "%s: %d colors, the most common on %.1f%% of the view | %s" % [
			title, colors.size(), 100.0 * share, map.stats()])
	main.hud.visible = true
	for i in 3:
		await RenderingServer.frame_post_draw
	var with_hud := get_viewport().get_texture().get_image()
	if out != "":
		DirAccess.make_dir_recursive_absolute(out)
		image.save_png(out.path_join("%s_%s.png" % [map.selected_name(), title]))
		with_hud.save_png(out.path_join("%s_%s_hud.png" % [map.selected_name(), title]))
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
	print("SPHERE %s" % ("FAIL" if failed else "PASS"))
	OS.remove_logger(errors)
	get_tree().quit(1 if failed else 0)
