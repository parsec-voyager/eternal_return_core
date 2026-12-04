extends Node
## The sphere maps' tile pass against none (main.gd --map=res://maps/sphere_cube.sphere.json
## --test=res://tests/sphere_tiles_check.gd --window, in a window: headless Godot draws nothing; with Godot's
## --disable-vsync, and with --rendering-method mobile, the Quest's renderer): each layout's map with each motif (MAPS,
## each loaded by main.gd's load_map(); --maps=<names>, comma separated, takes only those: sphere_cube, ...) at a few
## depths (VIEWS: the globe as the map starts, 2^20, 2^60 and 2^120 units deep, and 2^20 by a corner,
## where three of the cube's faces meet or five of the icosahedron's), the drone taken down by ErSphere's descend() and
## held there (set_frozen), looking toward the horizon, where the most levels are drawn, and the camera held still too
## (fly.gd aims it, then stops). At each, at each of SIZES (the root viewport drawn at that size whatever the window's:
## Window.content_scale_size; 2064 x 2208 is a Quest 3 eye's), the view drawn without the tile pass and with it, back
## to back:
## - the pictures: the same pixel for pixel, but for at most SLACK of them no more than 1 of 255 apart (the tile pass
##   only leaves out levels that paint nothing, and painting nothing leaves a color as it was, bit for bit); and the
##   one without the pass the same again at the end, so the view held still
## - the tile pass's picture (the main pass's mask), read back at the first size: whole numbers from -2048 to 2047
##   only (sphere_tile_pass.gdshaderinc), and how many of the levels drawn its tiles keep, on average
## - the frame time of each, the pass's own included (the display's sync off): the median of PAIRS times of FRAMES
##   frames each way, timed off, on, on, off, off, on, ... so whatever else the Mac is doing weighs on both alike
## Saves the pictures with --out=<folder> (<map>_<view>_<width>x<height>_<off|on>.png). Prints each of those, then
## SPHERE TILES PASS or FAIL, and quits.

const Args := preload("res://args.gd")

## The stars' maps and the Sierpinski motifs' (tools/sphere_map.py writes them)
const MAPS := ["res://maps/sphere_cube.sphere.json", "res://maps/sphere_ico.sphere.json",
		"res://maps/sphere_cube_sierpinski.sphere.json", "res://maps/sphere_ico_sierpinski.sphere.json"]
## name, how deep (the world's n at least), whether by a corner, how far under the horizon the view looks (degrees)
const VIEWS := [["globe", 0, false, 70.0], ["2^20", 20, false, 25.0], ["2^60", 60, false, 25.0],
		["2^120", 120, false, 25.0], ["corner", 20, true, 25.0]]
const SIZES := [Vector2i(1280, 720), Vector2i(2064, 2208)]
## Frames a view settles in after it's moved or resized, and after the pass is switched (its picture is read from the
## second frame it's drawn); frames timed each time, and how many times each way (off then on, then on then off, ...)
const SETTLE := 12
const SWITCH := 6
const FRAMES := 15
const PAIRS := 6
## The most octaves descend() takes a frame
const STEP := 12.0
## The share of a picture's pixels that may be 1 of 255 apart with the pass and without
const SLACK := 0.0001
## How far off a corner's direction the drone is put (radians: at 2^20 a quarter of a unit)
const OFF_CORNER := 1.0 / 4194304.0


## Godot's errors (any error, or a warning of the node's)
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
var maps: Array = MAPS
var errors := Errors.new()
var failed := false


func _ready() -> void:
	main = get_parent()
	for argument in Args.user():
		if argument.begins_with("--out="):
			out = argument.trim_prefix("--out=")
		elif argument.begins_with("--maps="):
			var names := argument.trim_prefix("--maps=").split(",")
			maps = MAPS.filter(func(path): return path.get_file().get_slice(".", 0) in names)
	OS.add_logger(errors)
	DisplayServer.window_set_vsync_mode(DisplayServer.VSYNC_DISABLED)
	Engine.max_fps = 0
	# fly.gd's autopilot, so a controller doesn't fly the drone: its glide does nothing to a held map
	main.camera.autopilot = 1.0e9
	main.camera.dive = 0.0
	run.call_deferred()


func check(passed: bool, text: String) -> void:
	print("%s%s" % [text, "" if passed else " (FAIL)"])
	failed = failed or not passed


func frames(n: int) -> void:
	for i in n:
		await RenderingServer.frame_post_draw


func run() -> void:
	if DisplayServer.get_name() == "headless":
		print("SPHERE TILES FAIL: run it in a window (headless Godot draws nothing)")
		get_tree().quit(1)
		return
	print("SPHERE TILES renderer %s, %s" % [RenderingServer.get_current_rendering_method(), RenderingServer.get_video_adapter_name()])
	var root := get_tree().root
	root.content_scale_mode = Window.CONTENT_SCALE_MODE_VIEWPORT
	root.content_scale_aspect = Window.CONTENT_SCALE_ASPECT_IGNORE
	for path: String in maps:
		for view: Array in VIEWS:
			# Each map from its start for the globe and the corner, the depths one after another
			if view[0] == "globe" or view[0] == "corner":
				if not await start(path):
					finish()
					return
			if not await reach(view):
				continue
			await measure(view)
	finish()


## The map at path loaded from its start, held, the text and the HUD hidden
func start(path: String) -> bool:
	if main.map == null or main.map_path != path or main.map.depth() != 0:
		main.load_map(path)
	await frames(SETTLE)
	var map = main.map
	if map == null or map.get_class() != "ErSphere" or map.depth() < 0:
		check(false, "no sphere map loaded from %s" % path)
		return false
	map.set_frozen(true)
	main.show_text(false)
	main.hud.visible = false
	return true


## The drone taken to a view: over a corner first if it's one (from the globe), then down to its depth
func reach(view: Array) -> bool:
	var map = main.map
	main.camera.set_process(true)
	if view[2]:
		over_corner()
		await frames(2)
	var limit := 400
	while map.depth() < view[1] and limit > 0:
		map.descend(STEP)
		await get_tree().process_frame
		limit -= 1
	if map.depth() < view[1]:
		check(false, "%s %s: down to only 2^%d (%s)" % [map.selected_name(), view[0], map.depth(), map.stats()])
		return false
	# Aimed by fly.gd, then held still: aiming a held camera every frame, it turns back and forth by a rounding, which
	# moves a few hundred pixels' worth of lines' edges from one frame to the next
	main.camera.set_process(true)
	main.camera.look = view[3]
	await frames(SETTLE)
	main.camera.set_process(false)
	return true


## The drone moved at the globe (N = 1 unit) to as high over a corner of its layout as it is, the corner nearest the
## point below it, a little off the corner (OFF_CORNER), so it isn't the anchor
func over_corner() -> void:
	var map = main.map
	var radius := float(JSON.parse_string(FileAccess.get_file_as_string(main.map_path))["rho"])
	var h: float = map.height()
	var up: Vector3 = map.up()
	var center := -up * (h + radius)
	# (map axes: x, -z, y of Godot's)
	var from_center := -center.normalized()
	var at := Vector3(from_center.x, -from_center.z, from_center.y)
	var best := Vector3.ZERO
	for corner in corners(map.layout()):
		if corner.dot(at) > best.dot(at):
			best = corner
	var aim := (best + OFF_CORNER * (at - best)).normalized()
	var delta := center + Vector3(aim.x, aim.z, -aim.y) * (radius + h)
	map.set_frozen(false)
	map.fly(delta, 1.0 / 60.0)
	map.set_frozen(true)


## A layout's corners' directions from the sphere's center (map axes): the cube's eight, the icosahedron's twelve (one
## at x, its neighbors at x = 1 / sqrt(5), as the shader's V_DOMAIN0..2)
func corners(layout: String) -> Array[Vector3]:
	var found: Array[Vector3] = []
	if layout == "ico":
		var x := 1.0 / sqrt(5.0)
		var r := 2.0 / sqrt(5.0)
		found.append(Vector3(1.0, 0.0, 0.0))
		found.append(Vector3(-1.0, 0.0, 0.0))
		for k in 5:
			var a := deg_to_rad(72.0 * k)
			found.append(Vector3(x, r * cos(a), r * sin(a)))
			found.append(Vector3(-x, r * cos(a + deg_to_rad(36.0)), r * sin(a + deg_to_rad(36.0))))
	else:
		for k in 8:
			found.append(Vector3(1.0 if k & 1 else -1.0, 1.0 if k & 2 else -1.0, 1.0 if k & 4 else -1.0).normalized())
	return found


## A view at each size: its pictures with the tile pass and without, the pass's picture, and both frame times
func measure(view: Array) -> void:
	var map = main.map
	var root := get_tree().root
	for size: Vector2i in SIZES:
		root.content_scale_size = size
		map.set_tile_pass(false)
		await frames(SETTLE)
		var title := "%s %s %dx%d" % [map.selected_name(), view[0], size.x, size.y]
		print("%s: %s" % [title, map.stats()])
		var pictures := {}
		var ms := {"off": [], "on": []}
		for pair in PAIRS:
			for on in ([false, true] if pair % 2 == 0 else [true, false]):
				var mode := "on" if on else "off"
				map.set_tile_pass(on)
				await frames(SWITCH)
				# The first picture each way, and the last without the pass again: that the view held still
				var shot := mode if not pictures.has(mode) else "again" if not on and pair == PAIRS - 1 else ""
				if shot != "":
					var image := root.get_texture().get_image()
					image.convert(Image.FORMAT_RGB8)
					pictures[shot] = image
					if out != "" and shot != "again":
						DirAccess.make_dir_recursive_absolute(out)
						image.save_png(out.path_join("%s_%s_%dx%d_%s.png" % [map.selected_name(), view[0].replace("^", ""), size.x, size.y, mode]))
					if on and size == SIZES[0]:
						check_mask(title, map)
				var began := Time.get_ticks_usec()
				await frames(FRAMES)
				ms[mode].append((Time.get_ticks_usec() - began) / (1000.0 * FRAMES))
		var without := median(ms["off"])
		var with := median(ms["on"])
		print("TILES %s: %.2f ms a frame without the pass, %.2f ms with (%.0f%%; the medians of %d times each, %.1f to %.1f ms without, %.1f to %.1f with)" % [
				title, without, with, 100.0 * with / maxf(without, 1e-6), PAIRS, ms["off"].min(), ms["off"].max(), ms["on"].min(), ms["on"].max()])
		compare(title + ", held", pictures["off"], pictures["again"], "without the pass again")
		compare(title, pictures["off"], pictures["on"], "with the tile pass")
	map.set_tile_pass(true)


func median(values: Array) -> float:
	var sorted := values.duplicate()
	sorted.sort()
	var n := sorted.size()
	return 0.0 if n == 0 else sorted[n / 2] if n % 2 == 1 else 0.5 * (sorted[n / 2 - 1] + sorted[n / 2])


## A picture against the one without the pass (drawn how: what's said of it): the same, but for at most SLACK of the
## pixels 1 of 255 apart
func compare(title: String, without: Image, with: Image, how: String) -> void:
	var a := without.get_data()
	var b := with.get_data()
	if a.size() != b.size():
		check(false, "%s: the pictures aren't the same size" % title)
		return
	var differ := 0
	var worst := 0
	for i in range(0, a.size(), 3):
		var off := maxi(absi(a[i] - b[i]), maxi(absi(a[i + 1] - b[i + 1]), absi(a[i + 2] - b[i + 2])))
		if off > 0:
			differ += 1
			worst = maxi(worst, off)
	var pixels := a.size() / 3
	check(worst <= 1 and differ <= SLACK * pixels, "%s: %s, %d of %d pixels differ from without it, by at most %d of 255" % [title, how, differ, pixels, worst])


## The tile pass's picture: whole numbers from -2048 to 2047 in every channel, and how many levels its tiles keep
func check_mask(title: String, map) -> void:
	var tiles: SubViewport = map.get_node_or_null("tiles")
	if tiles == null:
		check(false, "%s: no tile pass" % title)
		return
	var image := tiles.get_texture().get_image()
	var size := image.get_size()
	# (the levels drawn: the number before "levels to" in the stats)
	var head: String = map.stats().get_slice(" levels to", 0)
	var levels := int(head.substr(head.rfind(" ") + 1))
	var wrong := 0
	var kept := 0
	var everything := 0
	var none := 0
	for y in size.y:
		for x in size.x:
			var c := image.get_pixel(x, y)
			var count := 0
			for v: float in [c.r, c.g, c.b, c.a]:
				if v != roundf(v) or v < -2048.0 or v > 2047.0:
					wrong += 1
					continue
				var word := int(v) + 2048
				while word != 0:
					count += word & 1
					word >>= 1
			kept += count
			if count == 48:
				everything += 1
			elif count == 0:
				none += 1
	var texels := size.x * size.y
	check(texels > 0 and wrong == 0, "%s: the tile pass's picture (%dx%d, %s) has %d channels that aren't whole numbers from -2048 to 2047" % [title, size.x, size.y, image.get_format(), wrong])
	print("TILES %s: its tiles keep %.1f levels of the %d drawn on average (every level on %.1f%% of them, none on %.1f%%)" % [title, kept / float(maxi(texels, 1)), levels, 100.0 * everything / maxf(texels, 1), 100.0 * none / maxf(texels, 1)])


func finish() -> void:
	errors.lock.lock()
	var logged := errors.found.duplicate()
	errors.lock.unlock()
	for text in logged:
		print("error: %s" % text)
	check(logged.is_empty(), "%d errors logged" % logged.size())
	print("SPHERE TILES %s" % ("FAIL" if failed else "PASS"))
	OS.remove_logger(errors)
	get_tree().quit(1 if failed else 0)
