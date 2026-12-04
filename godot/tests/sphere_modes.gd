extends Node
## The sphere maps' ways of drawing, timed on the same view (main.gd --map=res://maps/sphere_cube.sphere.json
## --test=res://tests/sphere_modes.gd --window, in a window: headless Godot draws nothing; with Godot's --disable-vsync,
## and with --rendering-method mobile, the Quest's renderer; --out=<folder> saves the pictures): each layout's map with
## each motif, the stars' and the Sierpinski motifs' (MAPS) at a
## few depths (VIEWS: the globe, 2^20, 2^20 by a corner, 2^60 and 2^120, the drone taken down by ErSphere's descend()
## and held, looking toward the horizon, the camera held still too), at each of SIZES (the root viewport drawn at that
## size: 2064 x 2208 is a Quest 3 eye's), each mode (MODES): every pixel (the tile pass on, as a map draws by default),
## the lower resolution pass at a half and at a quarter of the pixels across and down, and at a half through a lens as
## wide as a headset's from a camera aside of the view's (as a headset's pass is taken from between its eyes). Each
## mode's frame time with the display's sync off: the median of ROUNDS times of FRAMES frames, the modes timed one after
## another, forward then backward, so whatever else the Mac's GPU is doing weighs on all alike. Printed ("MODES"): each
## mode's frame time and its share of every pixel's; how each lower resolution picture differs from every pixel's, and
## the one from aside from the half: on how many pixels (a channel more than SLACK of 255 apart), how many of those are
## next to a line's edge (within EDGE_REACH pixels of neighbors more than EDGE of 255 apart in the picture compared
## with), and on how many blocks of BLOCK x BLOCK pixels the light (linear, averaged over the block) is more than
## BLOCK_SLACK of 255 apart. A lower resolution picture draws a thin line over its bigger pixels, fainter and wider, so
## many pixels along lines differ, but the light each block gets stays about the same; a picture shifted, a level left
## out or a color in the wrong light would change it.
## Checked: no error logged, the pass drawn and read at each share asked, the picture with every pixel the same again
## after the pass (no trace of it: at most HELD_SLACK of the pixels 1 of 255 apart), at least NEAR_EDGES of each
## comparison's differing pixels next to an edge, and at most MOST_BLOCKS of its blocks apart (but the quarter's).
## Pictures: <map>_<view>_<width>x<height>_<mode>.png. Then SPHERE MODES PASS or FAIL, and quits. --maps=<names> and
## --views=<names> (comma separated: sphere_cube, 2^20, ...) take only those.

const Args := preload("res://args.gd")

const MAPS := ["res://maps/sphere_cube.sphere.json", "res://maps/sphere_ico.sphere.json",
		"res://maps/sphere_cube_sierpinski.sphere.json", "res://maps/sphere_ico_sierpinski.sphere.json"]
## name, how deep (the world's n at least), whether by a corner, how far under the horizon the view looks (degrees)
const VIEWS := [["globe", 0, false, 70.0], ["2^20", 20, false, 25.0], ["corner", 20, true, 25.0],
		["2^60", 60, false, 25.0], ["2^120", 120, false, 25.0]]
const SIZES := [Vector2i(1280, 720), Vector2i(2064, 2208)]
## name, the share of the pixels, the pass's lens (the tangents of its half angles across and up: a headset's, as
## ErSphere's in one; 0: the view's own)
const MODES := [["full", 1.0, 0.0, 0.0], ["half", 0.5, 0.0, 0.0], ["quarter", 0.25, 0.0, 0.0], ["aside", 0.5, 1.5, 1.35]]
## How far aside of the view's camera the last mode's pass is taken from (camera heights over the sphere, the camera's
## axes)
const ASIDE := Vector3(0.1, 0.03, 0.02)
## Frames a view settles in after it's moved or resized, and after a mode is set (the pass's picture is read from the
## second frame it's drawn at its size); frames timed each time, and how many times each mode
const SETTLE := 12
const SWITCH := 6
const FRAMES := 15
const ROUNDS := 3
## The most octaves descend() takes a frame, and how far off a corner's direction the drone is put (radians)
const STEP := 12.0
const OFF_CORNER := 1.0 / 4194304.0
## Channels further apart than SLACK (of 255) differ; a differing pixel is next to a line's edge if, within EDGE_REACH
## pixels of it, every pixel's picture has two neighbors more than EDGE apart
const SLACK := 8
const EDGE := 24
const EDGE_REACH := 2
const EDGE_SAMPLE := 17
## Blocks of BLOCK x BLOCK pixels (a power of 2) differ if their light, averaged, is more than BLOCK_SLACK apart in a
## channel (linear, of 255)
const BLOCK := 16
const BLOCK_SLACK := 6
## The least share of a comparison's differing pixels next to a line's edge, the most share of its blocks apart, and the
## share of the pixels the picture with every pixel may be 1 of 255 apart from itself after the pass
const NEAR_EDGES := 0.8
const MOST_BLOCKS := 0.05
const HELD_SLACK := 0.0001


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
var views: Array = VIEWS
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
		elif argument.begins_with("--views="):
			var names := argument.trim_prefix("--views=").split(",")
			views = VIEWS.filter(func(view): return view[0] in names)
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
		print("SPHERE MODES FAIL: run it in a window (headless Godot draws nothing)")
		get_tree().quit(1)
		return
	print("SPHERE MODES renderer %s, %s" % [RenderingServer.get_current_rendering_method(), RenderingServer.get_video_adapter_name()])
	var root := get_tree().root
	root.content_scale_mode = Window.CONTENT_SCALE_MODE_VIEWPORT
	root.content_scale_aspect = Window.CONTENT_SCALE_ASPECT_IGNORE
	for path: String in maps:
		for view: Array in views:
			# Each map from its start for the globe and the corner (and the first view), the depths one after another
			if view[0] == "globe" or view[0] == "corner" or view == views[0]:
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
	map.set_resolution(1.0, false)
	main.show_text(false)
	main.hud.visible = false
	return true


## The drone taken to a view (sphere_tiles_check.gd's): over a corner first if it's one (from the globe), then down to
## its depth, aimed by fly.gd and held still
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
	main.camera.set_process(true)
	main.camera.look = view[3]
	await frames(SETTLE)
	main.camera.set_process(false)
	return true


## The drone moved at the globe to as high over the corner of its layout nearest the point below it, a little off it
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


## A layout's corners' directions from the sphere's center (map axes): the cube's eight, the icosahedron's twelve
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


## A mode set: its share (held) and its pass's lens
func set_mode(map, mode: Array) -> void:
	map.set_resolution(mode[1], false)
	map.set_low_lens(mode[2], mode[3], ASIDE)


## A view at each size: every mode's frame time and picture, the lower resolution ones against every pixel's
func measure(view: Array) -> void:
	var map = main.map
	var root := get_tree().root
	for size: Vector2i in SIZES:
		root.content_scale_size = size
		set_mode(map, MODES[0])
		await frames(SETTLE)
		var title := "%s %s %dx%d" % [map.selected_name(), view[0], size.x, size.y]
		print("%s: %s" % [title, map.stats()])
		var pictures := {}
		var ms := {}
		for mode: Array in MODES:
			ms[mode[0]] = []
		for r in ROUNDS:
			var order := MODES.duplicate()
			if r % 2 == 1:
				order.reverse()
			for mode: Array in order:
				set_mode(map, mode)
				await frames(SWITCH)
				if not pictures.has(mode[0]):
					pictures[mode[0]] = shot(title, view, size, mode[0], map, mode[1])
				var began := Time.get_ticks_usec()
				await frames(FRAMES)
				ms[mode[0]].append((Time.get_ticks_usec() - began) / (1000.0 * FRAMES))
		# Every pixel again: the same picture as before the pass
		set_mode(map, MODES[0])
		await frames(SWITCH)
		var again := root.get_texture().get_image()
		again.convert(Image.FORMAT_RGB8)
		var full: float = median(ms["full"])
		var line := "MODES %s:" % title
		for mode: Array in MODES:
			var m: float = median(ms[mode[0]])
			line += " %s %.2f ms (%.0f%%, %.1f to %.1f)," % [mode[0], m, 100.0 * m / maxf(full, 1e-6), ms[mode[0]].min(), ms[mode[0]].max()]
		print(line.trim_suffix(","))
		held(title, pictures["full"], again)
		# (the quarter's light only said: its pixels' many lines of several levels each, painted one over another, add
		# up to other light than the view's pixels' few, most in the icosahedron's dense motifs)
		for pair in [["half", "full", true], ["quarter", "full", false], ["aside", "half", true]]:
			var found := differing(pictures[pair[1]], pictures[pair[0]])
			var light := blocks(pictures[pair[1]], pictures[pair[0]])
			check(found[1] >= NEAR_EDGES and (light[0] <= MOST_BLOCKS or not pair[2]), "MODES %s: %s differs from %s on %.2f%% of the pixels, %.0f%% of them next to a line's edge; its light on %.2f%% of the blocks, by at most %d of 255" % [
					title, pair[0], pair[1], 100.0 * found[0], 100.0 * found[1], 100.0 * light[0], light[1]])
	set_mode(map, MODES[0])


## The view's picture now (8 bits a channel), saved if asked, with the pass drawn and read at share (but at 1)
func shot(title: String, view: Array, size: Vector2i, mode: String, map, share: float) -> Image:
	var stats: String = map.stats()
	var want := "resolution %.2f" % share
	check(stats.contains(want) and not stats.contains("not read"), "%s, %s: %s" % [title, mode, stats.substr(stats.find("resolution")).get_slice(", height", 0)])
	var image := get_tree().root.get_texture().get_image()
	image.convert(Image.FORMAT_RGB8)
	if out != "":
		DirAccess.make_dir_recursive_absolute(out)
		image.save_png(out.path_join("%s_%s_%dx%d_%s.png" % [map.selected_name(), view[0].replace("^", ""), size.x, size.y, mode]))
	return image


func median(values: Array) -> float:
	var sorted := values.duplicate()
	sorted.sort()
	var n := sorted.size()
	return 0.0 if n == 0 else sorted[n / 2] if n % 2 == 1 else 0.5 * (sorted[n / 2 - 1] + sorted[n / 2])


## Every pixel's picture the same again after the pass: at most HELD_SLACK of the pixels 1 of 255 apart
func held(title: String, before: Image, after: Image) -> void:
	var a := before.get_data()
	var b := after.get_data()
	var differ := 0
	var worst := 0
	for i in range(0, mini(a.size(), b.size()), 3):
		var off := maxi(absi(a[i] - b[i]), maxi(absi(a[i + 1] - b[i + 1]), absi(a[i + 2] - b[i + 2])))
		if off > 0:
			differ += 1
			worst = maxi(worst, off)
	check(a.size() == b.size() and worst <= 1 and differ <= HELD_SLACK * a.size() / 3, "MODES %s: full again after the pass, %d pixels differ, by at most %d of 255" % [title, differ, worst])


## The share of the pixels with a channel further apart than SLACK, and the share of those next to a line's edge in
## the reference's picture (within EDGE_REACH pixels of two neighbors more than EDGE apart), sampled: every
## EDGE_SAMPLE-th differing pixel (the share is the same to a fraction of a percent, in a fraction of the time)
func differing(reference: Image, other: Image) -> Array:
	var a := reference.get_data()
	var b := other.get_data()
	if a.size() != b.size() or a.is_empty():
		return [1.0, 0.0]
	var width := reference.get_width()
	var height := reference.get_height()
	var count := 0
	var sampled := 0
	var at_edges := 0
	for i in range(0, a.size(), 3):
		if absi(a[i] - b[i]) > SLACK or absi(a[i + 1] - b[i + 1]) > SLACK or absi(a[i + 2] - b[i + 2]) > SLACK:
			count += 1
			if count % EDGE_SAMPLE == 0:
				var p := i / 3
				sampled += 1
				if near_edge(a, width, height, p % width, p / width):
					at_edges += 1
	return [count / float(a.size() / 3), at_edges / float(sampled) if sampled > 0 else 1.0]


## The share of BLOCK x BLOCK blocks whose light (linear, averaged over the block) is more than BLOCK_SLACK apart in a
## channel, and the most it is apart (of 255)
func blocks(reference: Image, other: Image) -> Array:
	var averaged := []
	for picture: Image in [reference, other]:
		var copy := picture.duplicate() as Image
		copy.srgb_to_linear()
		# (each halving averages 2 x 2 pixels)
		var size := BLOCK
		while size > 1:
			copy.shrink_x2()
			size /= 2
		averaged.append(copy.get_data())
	var a: PackedByteArray = averaged[0]
	var b: PackedByteArray = averaged[1]
	if a.size() != b.size() or a.is_empty():
		return [1.0, 255]
	var apart := 0
	var worst := 0
	for i in range(0, a.size(), 3):
		var off := maxi(absi(a[i] - b[i]), maxi(absi(a[i + 1] - b[i + 1]), absi(a[i + 2] - b[i + 2])))
		worst = maxi(worst, off)
		if off > BLOCK_SLACK:
			apart += 1
	return [apart / float(a.size() / 3), worst]


## Whether a picture's pixel (x, y) is within EDGE_REACH pixels of two neighbors (along a row or a column) more than
## EDGE apart in a channel
func near_edge(data: PackedByteArray, width: int, height: int, x: int, y: int) -> bool:
	for v in range(maxi(y - EDGE_REACH, 0), mini(y + EDGE_REACH + 1, height)):
		for u in range(maxi(x - EDGE_REACH, 0), mini(x + EDGE_REACH + 1, width)):
			var i := 3 * (v * width + u)
			if u + 1 < width:
				var j := i + 3
				if absi(data[i] - data[j]) > EDGE or absi(data[i + 1] - data[j + 1]) > EDGE or absi(data[i + 2] - data[j + 2]) > EDGE:
					return true
			if v + 1 < height:
				var j := i + 3 * width
				if absi(data[i] - data[j]) > EDGE or absi(data[i + 1] - data[j + 1]) > EDGE or absi(data[i + 2] - data[j + 2]) > EDGE:
					return true
	return false


func finish() -> void:
	errors.lock.lock()
	var logged := errors.found.duplicate()
	errors.lock.unlock()
	for text in logged:
		print("error: %s" % text)
	check(logged.is_empty(), "%d errors logged" % logged.size())
	print("SPHERE MODES %s" % ("FAIL" if failed else "PASS"))
	OS.remove_logger(errors)
	get_tree().quit(1 if failed else 0)
