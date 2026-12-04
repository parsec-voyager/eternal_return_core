extends Node
## An endless fractal flown deep and back (main.gd --map=res://maps/sierpinski.fractal.json or gem_galaxy.fractal.json
## --test=res://tests/fractal_flight.gd --out=<folder>, in a window: headless Godot draws nothing; with
## --rendering-method mobile, the Quest's renderer; tools/godot_test.sh opens it behind the other windows): fly.gd's
## free flight autopilot dives at the closest point on what's drawn at DIVE of its distances a second, auto scale
## shrinking the drone and the map's loops keeping it within the scene's scales, through LOOPS loops; then, held where
## it is with auto scale off, the drone grows CLIMB octaves a second, the loops climbing, back past where it started by
## PAST loops (the anchor's random digits made up as it climbs). Every frame is watched: no error logged, the distance
## a number, the drone's true distance from what's drawn (the map's zoom) without a jump at the loops and recenters,
## its tick (tick_cost(): the drone's frame and the map's) no longer than TICK_MOST ms after the first second; every
## second the levels held and their cells are printed, and a second with no cell held fails. At a few moments (SHOTS:
## the start, loops down, the bottom, half way up, the top) the drone is held until no build is waiting and the view
## saved without the HUD and the text (<map>_<name>.png), checked not to be one flat color, and with them
## (<map>_<name>_hud.png). Prints each leg's frame rate (the display's sync off), then FRACTAL PASS or FAIL, and quits.

const Args := preload("res://args.gd")

## The dive: so many loops deep, at fly.gd's dive of DIVE distances a second, looking DIVE_LOOK degrees under the way
## up (fly.gd's own)
const LOOPS := 24
const DIVE := 2.0
const DIVE_LOOK := 51.3
## The climb: the drone grows CLIMB octaves a second where it is, until PAST loops above where it started
const CLIMB := 4.0
const PAST := 4
## Pictures on the way down at these loops (and at the bottom), and on the way up half way (and at the top)
const DOWN_SHOTS := [8, 16]
## Frames a held drone waits at least, and at most HOLD_LIMIT s for its builds to land
const SETTLE := 8
const HOLD_LIMIT := 4.0
## The longest tick allowed after the first second (ms)
const TICK_MOST := 50.0
## A picture is one flat color if its most common color covers more than FLAT of it, or it has fewer than COLORS colors
## (6 bits a channel, every STRIDE-th pixel)
const FLAT := 0.9
const COLORS := 16
const STRIDE := 7
## Seconds a leg may take before the flight is taken as stuck
const LEG_LIMIT := 120.0
## The drone's true distance from what's drawn (the map's zoom, decades) changes no faster than ZOOM_RATE decades a
## second, and a frame's change by no more than JUMP besides: a loop relabels the world, it doesn't move the drone (one
## that jumped by the loop's factor of 2 would change it 0.3 at once)
const ZOOM_RATE := 3.0
const JUMP := 0.05


## Godot's errors while it flies (any error, or a warning of the node's)
class Errors extends Logger:
	var lock := Mutex.new()
	var found := PackedStringArray()

	func _log_error(function: String, file: String, line: int, code: String, rationale: String, _editor_notify: bool,
			error_type: int, _script_backtraces: Array) -> void:
		var text := "%s %s:%d %s %s" % [function, file, line, code, rationale]
		if error_type != Logger.ERROR_TYPE_WARNING or text.contains("ErFractal"):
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
## The flight's clock (s, holds left out), the ticks over TICK_MOST after the first second and the worst of them, this
## second's ticks, and the seconds with no cell held
var flown := 0.0
var over := 0
var worst := 0.0
var worst_at := 0.0
var worst_cost := {}
var second := {"ticks": 0, "sum": 0.0, "worst": 0.0}
var printed := 0.0
var bare := 0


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
	print("FRACTAL %s%s" % [text, "" if passed else " (FAIL)"])
	failed = failed or not passed


## The levels held now (levels_drawn()), parsed
func drawn() -> Dictionary:
	var parsed = JSON.parse_string(main.map.levels_drawn())
	return parsed if parsed is Dictionary else {}


func levels_line(levels: Dictionary) -> String:
	var held := []
	for level in levels.get("levels", []):
		held.append(int(level["level"]))
	if held.is_empty():
		return "no level held"
	return "%d levels (%d..%d), %d cells, %d builds asked" % [held.size(), held.min(), held.max(), int(levels.get("cells", 0)), int(levels.get("asked", 0))]


func run() -> void:
	if DisplayServer.get_name() == "headless":
		print("FRACTAL FAIL: run it in a window (headless Godot draws nothing)")
		get_tree().quit(1)
		return
	var map = main.map
	if map == null or map.get_class() != "ErFractal":
		check(false, "no fractal map loaded from %s" % main.map_path)
		finish()
		return
	name_ = main.map_path.get_file().trim_suffix(".json").trim_suffix(".fractal")
	var camera: Camera3D = main.camera
	# The first closest point and levels
	var waited := 0
	while (map.height() <= 0.0 or int(drawn().get("cells", 0)) == 0) and waited < 600:
		await get_tree().process_frame
		waited += 1
	print("FRACTAL start: %s: %s" % [name_, map.stats()])
	await shoot("start")
	# Down through LOOPS loops
	camera.dive = DIVE
	camera.look = DIVE_LOOK
	var shots := DOWN_SHOTS.duplicate()
	var down_shot := func() -> String:
		if not shots.is_empty() and map.loops() >= shots[0]:
			return "down%02d" % shots.pop_front()
		return ""
	var dive := await fly_until(func(): return map.loops() >= LOOPS, down_shot)
	if dive.is_empty():
		finish()
		return
	await shoot("bottom")
	var bottom: int = map.loops()
	# Back up: held where it is, auto scale off, the drone grown CLIMB octaves a second
	var speed: float = camera.speed
	camera.speed = 0.0
	map.set_setting("control_settings", "auto_scale", "false")
	var middle := [bottom / 2]
	var up_shot := func() -> String:
		if not middle.is_empty() and map.loops() <= middle[0]:
			middle.clear()
			return "up_middle"
		return ""
	var climb := await fly_until(func(): return map.loops() <= -PAST, up_shot, CLIMB)
	map.set_setting("control_settings", "auto_scale", "true")
	camera.speed = speed
	if climb.is_empty():
		finish()
		return
	await shoot("top")
	print("FRACTAL dive: %d loops in %.1f s, %d frames, %.0f fps" % [bottom, dive[1], dive[0], dive[0] / maxf(dive[1], 1e-3)])
	print("FRACTAL climb: back %d loops in %.1f s, %d frames, %.0f fps" % [bottom - map.loops(), climb[1], climb[0], climb[0] / maxf(climb[1], 1e-3)])
	check(bottom >= LOOPS, "the dive went %d loops deep" % bottom)
	check(map.loops() <= -PAST, "the climb came back to %d loops" % map.loops())
	finish()


## Flies frame by frame until done() is true (growing the drone grow octaves a second, if any), watching each frame and
## taking the pictures shot() names on the way: the frames flown and their seconds (the pictures' time left out), or an
## empty array if the distance stopped being a number, the drone jumped or the leg took longer than LEG_LIMIT
func fly_until(done: Callable, shot: Callable, grow := 0.0) -> Array:
	var frames := 0
	var seconds := 0.0
	var last := Time.get_ticks_usec()
	var zoom: float = main.map.zoom()
	# (the delta of the frame flown since the last look: after a picture, one that holds the time its saving took)
	var step := 0.0
	while not done.call():
		await get_tree().process_frame
		var now := Time.get_ticks_usec()
		seconds += (now - last) / 1.0e6
		last = now
		frames += 1
		flown += get_process_delta_time()
		watch()
		var h: float = main.map.height()
		if is_nan(h) or is_inf(h) or h <= 0.0:
			check(false, "the distance is %s: %s" % [h, main.map.stats()])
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
		var title: String = shot.call()
		if title != "":
			await shoot(title)
			last = Time.get_ticks_usec()
			zoom = main.map.zoom()
			step = 0.0
		elif grow != 0.0:
			# (grown here, before this frame's ticks: after a picture's wait the frame has been drawn, and the map's
			# tick would only come after the next look)
			main.map.grow(grow * get_process_delta_time())
	return [frames, seconds]


## The frame's tick watched (over TICK_MOST after the first second), and once a second the levels held (none fails)
func watch() -> void:
	var cost: Dictionary = main.map.tick_cost()
	var tick: float = cost["total"]
	second["ticks"] += 1
	second["sum"] += tick
	second["worst"] = maxf(second["worst"], tick)
	if flown > 1.0:
		if tick > worst:
			worst = tick
			worst_at = flown
			worst_cost = cost
		if tick > TICK_MOST:
			over += 1
			print("FRACTAL t %.2f: a tick of %.1f ms (%s)" % [flown, tick, cost])
	if flown - printed >= 1.0:
		printed = flown
		var levels := drawn()
		var n: int = maxi(second["ticks"], 1)
		print("FRACTAL t %.0f: %d fps, %d loops, distance %s, %s; tick mean %.2f most %.2f ms; %s" % [
				flown, Engine.get_frames_per_second(), main.map.loops(), String.num_scientific(main.map.height()),
				levels_line(levels), second["sum"] / n, second["worst"], main.map.stats()])
		second = {"ticks": 0, "sum": 0.0, "worst": 0.0}
		if flown > 1.0 and int(levels.get("cells", 0)) == 0:
			bare += 1
			check(false, "t %.0f: no cell held" % flown)


## The drone held till no build is waiting, the view saved without the HUD and the text (checked not to be one flat
## color) and with them
func shoot(title: String) -> void:
	var map = main.map
	map.set_frozen(true)
	var shown := [main.readout.visible, main.hud.visible]
	main.show_text(false)
	main.hud.visible = false
	var held := 0.0
	var quiet := 0
	while quiet < SETTLE and held < HOLD_LIMIT:
		await get_tree().process_frame
		held += get_process_delta_time()
		quiet = quiet + 1 if map.settled() else 0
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
	check(share <= FLAT and colors.size() >= COLORS, "%s (held %.1f s%s): %d colors, the most common on %.1f%% of the view; %s | %s" % [
			title, held, "" if quiet >= SETTLE else ", not settled", colors.size(), 100.0 * share, levels_line(drawn()), map.stats()])
	main.hud.visible = true
	for i in 3:
		await RenderingServer.frame_post_draw
	var with_hud := get_viewport().get_texture().get_image()
	if out != "":
		DirAccess.make_dir_recursive_absolute(out)
		image.save_png(out.path_join("%s_%s.png" % [name_, title]))
		with_hud.save_png(out.path_join("%s_%s_hud.png" % [name_, title]))
	main.show_text(shown[0])
	main.hud.visible = shown[1]
	map.set_frozen(false)


func finish() -> void:
	errors.lock.lock()
	var logged := errors.found.duplicate()
	errors.lock.unlock()
	for text in logged:
		print("FRACTAL error: %s" % text)
	check(logged.is_empty(), "%d errors logged" % logged.size())
	check(over == 0, "%d ticks over %.0f ms after the first second (worst %.2f ms at %.1f s: %s)" % [over, TICK_MOST, worst, worst_at, worst_cost])
	check(bare == 0, "%d seconds with no cell held" % bare)
	print("FRACTAL %s" % ("FAIL" if failed else "PASS"))
	OS.remove_logger(errors)
	get_tree().quit(1 if failed else 0)
