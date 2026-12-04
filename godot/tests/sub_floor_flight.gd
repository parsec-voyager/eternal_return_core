extends Node
## A substitution rule's map (Penrose, Darb-i Imam: tools/export_map.py's format 2) flown down and back up (main.gd
## --map=res://maps/sphere_penrose.json --test=res://tests/sub_floor_flight.gd --out=<folder>, in a window: headless
## Godot draws nothing; with --rendering-method mobile, the Quest's renderer): fly.gd's free flight autopilot dives for
## DIVE_TIME s (--dive-time=<s>) at DIVE heights a second (--dive=), looking DIVE_LOOK degrees under the horizon, then
## climbs back to the world and height it started at (at most CLIMB_LIMIT s), the frame rate of each printed (the
## display's sync on unless --disable-vsync is given before the --). Every frame its tick is watched
## (tick_cost()) and the node's errors and warnings; every second the levels drawn are printed (how many, their range
## of d, the bars of each). At a few times on the way (SHOTS: seconds into the dive; the middle of the climb and its
## top) the drone is held (the camera's speed 0) until its floor has settled (no build waiting or under way, at most
## HOLD_LIMIT s), and the view saved (<map>_<name>.png), checked not to be one flat color, with the levels drawn there
## (<map>_<name>.json: levels_drawn(), what each level was built from, which the add-on's tools/sub_floor_compare.py
## builds again with its Python). A map with 3D frames in its file (frames_drawn() not null) also has its frames
## printed each second (the instanced levels shown, their range and pieces, the giant levels drawn and their faces) and
## saved with each picture (<map>_<name>_frames.json). Then FLOOR PASS, or FLOOR FAIL for an error of the node, a tick
## over TICK_MOST ms after the first second, a second with no level drawn, a picture of one flat color (on a map with
## frames only reported: the drone may be inside a giant post), or on a map with frames a frames tick over TICK_MOST
## ms after the first second or a second after FRAMES_GRACE with no frames level shown (instanced or giant); and quits. Its ticks are measured as tests/dive_cost.gd's (the mesh layout checked
## first: see _ready()).

const Args := preload("res://args.gd")

## The dive: so many seconds, at DIVE heights a second (fly.gd's free flight: toward the surface, gliding along the
## view half that), looking DIVE_LOOK degrees under the horizon; the climb at the same rate, looking CLIMB_LOOK under it
const DIVE_TIME := 30.0
const DIVE := 0.8
const DIVE_LOOK := 51.3
const CLIMB_LOOK := 30.0
const CLIMB_LIMIT := 120.0
## The pictures: at these seconds into the dive (its last at the bottom), and on the climb at its middle and its top
const SHOTS := [0.0, 10.0, 20.0, 30.0]
## A held drone's floor is taken as settled once no build waits or is under way for SETTLE frames, or after HOLD_LIMIT s
const SETTLE := 8
const HOLD_LIMIT := 4.0
## The longest tick allowed after the first second (ms), the whole tick's and the frames' part of it
const TICK_MOST := 50.0
## A map with frames shows a level of them (instanced or giant) every second after so many seconds
const FRAMES_GRACE := 3.0
## A picture is one flat color if its most common color covers more than FLAT of it, or it has fewer than COLORS colors
## (6 bits a channel, every STRIDE-th pixel)
const FLAT := 0.9
const COLORS := 16
const STRIDE := 7


## Godot's errors while it flies (any error, or a warning of the node's)
class Errors extends Logger:
	var lock := Mutex.new()
	var found := PackedStringArray()

	func _log_error(function: String, file: String, line: int, code: String, rationale: String, _editor_notify: bool,
			error_type: int, _script_backtraces: Array) -> void:
		var text := "%s %s:%d %s %s" % [function, file, line, code, rationale]
		if error_type != Logger.ERROR_TYPE_WARNING or text.contains("ErSurfaceMap"):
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
var dive_time := DIVE_TIME
var dive := DIVE
var errors := Errors.new()
var failed := false
var name_ := ""
## The flight's clock (s, holds left out), the ticks over TICK_MOST after the first second and the worst of them
var flown := 0.0
var over := 0
var worst := 0.0
var worst_at := 0.0
## This second's ticks (count, sum, worst), and the seconds with no level drawn
var second := {"ticks": 0, "sum": 0.0, "worst": 0.0}
var printed := 0.0
var bare := 0
## A map with frames: whether it has them, its frames ticks over TICK_MOST after the first second and the worst, and the
## seconds after FRAMES_GRACE with no frames level shown
var has_frames := false
var frames_over := 0
var frames_worst := 0.0
var frames_bare := 0


func _ready() -> void:
	main = get_parent()
	for argument in Args.user():
		if argument.begins_with("--out="):
			out = argument.trim_prefix("--out=")
		elif argument.begins_with("--dive-time="):
			dive_time = float(argument.trim_prefix("--dive-time="))
		elif argument.begins_with("--dive="):
			dive = float(argument.trim_prefix("--dive="))
	OS.add_logger(errors)
	# The layout the levels are written in held against Godot's own conversion, as tests/dive_cost.gd does first: its
	# ticks are then comparable with dive_cost's. (Without it every surface uploaded waits for the renderer, 10 to 24 ms
	# of the tick on this Mac, on a cells map as on a rule's: something its Godot meshes leave set up.)
	if ClassDB.class_has_method("ErSurfaceMap", "check_mesh_data"):
		var differs: String = ClassDB.class_call_static("ErSurfaceMap", "check_mesh_data")
		print("FLOOR mesh data: %s" % ("the same as Godot's conversion" if differs == "" else "DIFFERS: " + differs))
	# fly.gd's free flight autopilot, steered and ended here
	main.camera.autopilot = 1.0e9
	run.call_deferred()


func check(passed: bool, text: String) -> void:
	print("FLOOR %s%s" % [text, "" if passed else " (FAIL)"])
	failed = failed or not passed


## The world's level now (trace(): "n <levels> ...")
func depth() -> int:
	return int(main.map.trace().split(" ")[1])


## The levels drawn now (levels_drawn()), parsed
func drawn() -> Dictionary:
	var parsed = JSON.parse_string(main.map.levels_drawn())
	return parsed if parsed is Dictionary else {}


## The frames drawn now (frames_drawn()), parsed ({} for a map with none)
func frames_now() -> Dictionary:
	if not main.map.has_method("frames_drawn"):
		return {}
	var parsed = JSON.parse_string(main.map.frames_drawn())
	return parsed if parsed is Dictionary else {}


## The frames drawn in a line: the instanced levels shown (how many, their range, their pieces), the giant levels
## drawn (how many, their range, their faces), the window builds and the builds asked again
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
	return text + "; %d windows, %d asked again" % [int(frames.get("windows", 0)), int(frames.get("again", 0))]


## The levels drawn in a line: how many with an object, their d range, each one's bars
func levels_line(levels: Dictionary) -> String:
	var ds := []
	var bars := []
	for level in levels.get("drawn", []):
		if level["object"]:
			ds.append(int(level["d"]))
			bars.append(int(level.get("bars", -1)))
	if ds.is_empty():
		return "no level drawn"
	return "%d levels drawn (d %d..%d), bars %s" % [ds.size(), ds.min(), ds.max(), ",".join(bars.map(func(b): return str(b)))]


func run() -> void:
	if DisplayServer.get_name() == "headless":
		print("FLOOR FAIL: run it in a window (headless Godot draws nothing)")
		get_tree().quit(1)
		return
	var map = main.map
	if map == null or map.get_class() != "ErSurfaceMap" or not map.has_method("levels_drawn"):
		check(false, "no surface map loaded from %s" % main.map_path)
		finish()
		return
	name_ = main.map_path.get_file().get_basename()
	var camera: Camera3D = main.camera
	# The first point below and the first levels
	while map.height() <= 0.0 or map.up() == Vector3.ZERO:
		await get_tree().process_frame
	var start_depth := depth()
	var start_height: float = map.height()
	has_frames = not frames_now().is_empty()
	print("FLOOR start: %s, world n %d, height %s, %s: %s" % [name_, start_depth, String.num_scientific(start_height), "with frames" if has_frames else "no frames", map.stats()])
	camera.look = DIVE_LOOK
	camera.dive = dive
	var shots := SHOTS.duplicate()
	var began := flown
	var frames := 0
	var seconds := 0.0
	while flown - began < dive_time or not shots.is_empty():
		if not shots.is_empty() and flown - began >= minf(shots[0], dive_time):
			var at: float = shots.pop_front()
			await shoot("bottom" if at >= dive_time else "dive%02d" % int(at))
			continue
		var step := await frame()
		frames += 1
		seconds += step
	var bottom := depth()
	print("FLOOR dive: %.0f s to world n %d (from %d), %d frames, %.0f fps" % [dive_time, bottom, start_depth, frames, frames / maxf(seconds, 1e-3)])
	# Back up to the world and the height it started at, a picture half way
	camera.look = CLIMB_LOOK
	camera.dive = -dive
	var middle := false
	frames = 0
	seconds = 0.0
	began = flown
	while not (depth() <= start_depth and map.height() >= start_height):
		if flown - began > CLIMB_LIMIT:
			check(false, "the climb back took longer than %.0f s: %s" % [CLIMB_LIMIT, map.stats()])
			break
		if not middle and depth() <= (start_depth + bottom) / 2:
			middle = true
			await shoot("up_middle")
			continue
		var step := await frame()
		frames += 1
		seconds += step
	print("FLOOR climb: back to world n %d in %.0f s, %d frames, %.0f fps" % [depth(), flown - began, frames, frames / maxf(seconds, 1e-3)])
	await shoot("top")
	check(bottom > start_depth, "the dive went from world n %d to %d" % [start_depth, bottom])
	finish()


## A frame flown and watched: the tick (over TICK_MOST after the first second), and once a second the levels drawn
## (none drawn after the first second fails). Returns the frame's seconds.
func frame() -> float:
	await get_tree().process_frame
	var step := get_process_delta_time()
	flown += step
	watch_tick()
	if flown - printed >= 1.0:
		printed = flown
		var levels := drawn()
		var line := levels_line(levels)
		var n: int = maxi(second["ticks"], 1)
		print("FLOOR t %.0f: n %d, height %s, %s; builds waiting %d under way %d; tick mean %.2f most %.2f ms (%s)" % [
				flown, depth(), String.num_scientific(main.map.height()), line, levels.get("waiting", 0), levels.get("running", 0), second["sum"] / n, second["worst"], parts(second.get("cost", {}))])
		second = {"ticks": 0, "sum": 0.0, "worst": 0.0}
		if flown > 1.0 and line == "no level drawn":
			bare += 1
			check(false, "t %.0f: no level drawn" % flown)
		if has_frames:
			var frames := frames_now()
			print("FRAMES t %.0f: %s" % [flown, frames_line(frames)])
			if flown > FRAMES_GRACE and frames.get("shown", []).is_empty() and frames.get("giants", []).is_empty():
				frames_bare += 1
				check(false, "t %.0f: no frames level shown" % flown)
	return step


func watch_tick() -> void:
	var cost: Dictionary = main.map.tick_cost()
	var tick: float = cost["total"]
	second["ticks"] += 1
	second["sum"] += tick
	if tick > second["worst"]:
		second["worst"] = tick
		second["cost"] = cost
	if flown > 1.0:
		if tick > worst:
			worst = tick
			worst_at = flown
		if tick > TICK_MOST:
			over += 1
			print("FLOOR t %.2f: a tick of %.1f ms (%s)" % [flown, tick, main.map.tick_cost()])
		var frames_tick: float = cost.get("frames", 0.0)
		frames_worst = maxf(frames_worst, frames_tick)
		if has_frames and frames_tick > TICK_MOST:
			frames_over += 1
			print("FRAMES t %.2f: a frames tick of %.1f ms" % [flown, frames_tick])


## A tick's parts of a tenth of a ms or more (tick_cost()), in a few words
func parts(cost: Dictionary) -> String:
	var out := []
	for part in ["below", "decide", "finish", "surface", "world", "writes", "frames", "upload", "upload_take"]:
		if cost.get(part, 0.0) >= 0.1:
			out.append("%s %.2f" % [part, cost[part]])
	return ", ".join(out)


## The drone held till its floor settles, the view saved (checked not to be one flat color) with the levels drawn
func shoot(title: String) -> void:
	var map = main.map
	var camera: Camera3D = main.camera
	var speed: float = camera.speed
	camera.speed = 0.0
	var shown := [main.readout.visible, main.hud.visible]
	main.show_text(false)
	main.hud.visible = false
	var held := 0.0
	var quiet := 0
	while quiet < SETTLE and held < HOLD_LIMIT:
		await get_tree().process_frame
		held += get_process_delta_time()
		watch_tick()
		var levels := drawn()
		quiet = quiet + 1 if levels.get("waiting", 1) == 0 and levels.get("running", 1) == 0 else 0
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
	var levels_json: String = map.levels_drawn()
	var levels = JSON.parse_string(levels_json)
	var flat := not (share <= FLAT and colors.size() >= COLORS)
	var line := "%s (held %.1f s%s): %d colors, the most common on %.1f%% of the view; n %d, %s" % [
			title, held, "" if quiet >= SETTLE else ", not settled", colors.size(), 100.0 * share, depth(), levels_line(levels if levels is Dictionary else {})]
	if flat and has_frames:
		# (with frames, a flat view is the drone inside a giant piece, its walls all round: a dive that comes down onto
		# a corner of the mesh is inside that corner's post at every coarser level. Reported, not failed.)
		print("FLOOR %s (flat: inside a piece of the frames)" % line)
	else:
		check(not flat, line)
	if out != "":
		DirAccess.make_dir_recursive_absolute(out)
		image.save_png(out.path_join("%s_%s.png" % [name_, title]))
		var file := FileAccess.open(out.path_join("%s_%s.json" % [name_, title]), FileAccess.WRITE)
		file.store_string(levels_json)
		file.close()
		if has_frames:
			file = FileAccess.open(out.path_join("%s_%s_frames.json" % [name_, title]), FileAccess.WRITE)
			file.store_string(map.frames_drawn())
			file.close()
	if has_frames:
		print("FRAMES %s: %s" % [title, frames_line(frames_now())])
	main.show_text(shown[0])
	main.hud.visible = shown[1]
	camera.speed = speed


func finish() -> void:
	errors.lock.lock()
	var logged := errors.found.duplicate()
	errors.lock.unlock()
	for text in logged:
		print("FLOOR error: %s" % text)
	check(logged.is_empty(), "%d errors logged" % logged.size())
	check(over == 0, "%d ticks over %.0f ms after the first second (worst %.2f ms at %.1f s)" % [over, TICK_MOST, worst, worst_at])
	check(bare == 0, "%d seconds with no level drawn" % bare)
	if has_frames:
		check(frames_over == 0, "%d frames ticks over %.0f ms after the first second (worst %.2f ms)" % [frames_over, TICK_MOST, frames_worst])
		check(frames_bare == 0, "%d seconds after %.0f s with no frames level shown" % [frames_bare, FRAMES_GRACE])
	print("FLOOR %s" % ("FAIL" if failed else "PASS"))
	OS.remove_logger(errors)
	get_tree().quit(1 if failed else 0)
